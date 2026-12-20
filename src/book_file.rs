//! Keep the catalog spelling for annotations and history. On storage that
//! distinguishes composed and decomposed names, retry only a unique, canonically
//! equivalent regular file in the very same directory.
use std::{
    fs::{self, File, Metadata},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

fn equivalent(name: &str, names: impl Iterator<Item = io::Result<PathBuf>>) -> io::Result<PathBuf> {
    let normalized: String = name.nfd().collect();
    let mut found = None;
    for other in names {
        let path = other?;
        let Some(actual) = path.file_name().and_then(|s| s.to_str()) else { continue };
        if actual.nfd().eq(normalized.chars()) && found.replace(path).is_some() {
            return Err(io::Error::new(ErrorKind::InvalidData, "표기가 같은 파일이 여러 개입니다."));
        }
    }
    found.ok_or_else(|| io::Error::from(ErrorKind::NotFound))
}

pub fn locate(path: &Path) -> io::Result<(PathBuf, Metadata)> {
    match path.symlink_metadata() {
        Ok(info) => return Ok((path.to_owned(), info)),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let dir = path.parent().ok_or(ErrorKind::NotFound)?;
    let name = path.file_name().and_then(|s| s.to_str()).ok_or(ErrorKind::NotFound)?;
    let other = equivalent(name, fs::read_dir(dir)?.map(|e| e.map(|entry| entry.path())))?;
    let meta = other.symlink_metadata()?;
    if !meta.is_file() { return Err(ErrorKind::InvalidData.into()); }
    Ok((other, meta))
}

pub fn open(path: &Path) -> io::Result<File> {
    match File::open(path) {
        Err(original) if original.kind() == ErrorKind::NotFound => {
            let (alternate, meta) = locate(path)?;
            if !meta.is_file() || alternate == path { return Err(original); }
            let mut options = File::options();
            #[cfg(target_os = "macos")]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW);
            }
            options.read(true).open(alternate)
        }
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_is_exact_except_for_unicode_normalization() {
        let nfd: String = "하늘 1.epub".nfd().collect();
        let paths = |entries: &[&str]| entries.iter().map(|s| Ok(PathBuf::from(s))).collect::<Vec<_>>().into_iter();
        assert_eq!(equivalent("하늘 1.epub", paths(&["하늘 2.epub", &nfd])).unwrap(), PathBuf::from(&nfd));
        assert_eq!(equivalent("하늘 1.epub", paths(&[&nfd, "하늘 1.epub"])).unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(equivalent("하늘 1.epub", paths(&["하늘 1.EPUB", "하늘 01.epub", "하늘1.epub"])).unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn only_siblings_are_considered_and_bytes_are_untouched() {
        let root = tempfile::tempdir().unwrap();
        let actual = root.path().join("소리.txt".nfd().collect::<String>());
        let requested = root.path().join("소리.txt");
        fs::write(&actual, "내용").unwrap();
        assert_eq!(crate::load(&requested).unwrap(), "내용".as_bytes());
        assert_eq!(locate(&requested).unwrap().1.len(), 6);
        assert!(open(&root.path().join("missing/소리.txt")).is_err());
        assert!(locate(&root.path().join("다른소리.txt")).is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(actual).unwrap(), "내용");
    }

    #[test]
    fn text_limit_applies_to_the_file_being_read() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("권.txt");
        File::create(&path).unwrap().set_len(96 * 1024 * 1024 + 1).unwrap();
        assert!(crate::load_text(&path).unwrap_err().to_string().contains("96 MiB"));
    }
}

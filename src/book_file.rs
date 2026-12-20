//! Keep the catalog spelling for annotations and history. On storage that
//! distinguishes composed and decomposed names, retry only a unique, canonically
//! equivalent regular file in the very same directory.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs::{self, File, Metadata},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::OnceLock,
};
use unicode_normalization::UnicodeNormalization;

#[derive(Default)]
struct Names(HashMap<String, Option<OsString>>);

impl Names {
    fn add(&mut self, name: OsString) {
        let Some(actual) = name.to_str() else { return };
        self.0.entry(actual.nfd().collect()).and_modify(|s| *s = None).or_insert(Some(name));
    }

    fn equivalent(&self, name: &OsStr) -> io::Result<&OsStr> {
        let key: String = name.to_str().ok_or(ErrorKind::NotFound)?.nfd().collect();
        self.0.get(&key).ok_or(ErrorKind::NotFound)?.as_deref().ok_or_else(|| {
            io::Error::new(ErrorKind::InvalidData, "표기가 같은 파일이 여러 개입니다.")
        })
    }
}

/// Scoped to one lookup or verification pass. A disconnected share can have
/// thousands of missing entries under one parent, so list that parent once.
pub struct Directory {
    path: PathBuf,
    names: OnceLock<io::Result<Names>>,
}

impl Directory {
    fn new(path: PathBuf) -> Self {
        Self { path, names: OnceLock::new() }
    }

    pub fn root(path: &Path) -> io::Result<Self> {
        if !path.symlink_metadata()?.is_dir() { return Err(ErrorKind::InvalidData.into()); }
        Ok(Self::new(path.to_owned()))
    }

    fn resolve(&self, name: &OsStr) -> io::Result<(PathBuf, Metadata)> {
        if Path::new(name).file_name() != Some(name) { return Err(ErrorKind::InvalidInput.into()); }
        let exact = self.path.join(name);
        match exact.symlink_metadata() {
            Ok(info) => return Ok((exact, info)),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let names = self.names.get_or_init(|| {
            let mut names = Names::default();
            for entry in fs::read_dir(&self.path)? { names.add(entry?.file_name()); }
            Ok(names)
        }).as_ref().map_err(io::Error::kind)?;
        let other = self.path.join(names.equivalent(name)?);
        let info = other.symlink_metadata()?;
        Ok((other, info))
    }

    pub fn folder(&self, name: &OsStr) -> io::Result<Self> {
        let (path, info) = self.resolve(name)?;
        if !info.is_dir() { return Err(ErrorKind::InvalidData.into()); }
        Ok(Self::new(path))
    }

    pub fn file(&self, name: &OsStr) -> io::Result<(PathBuf, Metadata)> {
        let (path, info) = self.resolve(name)?;
        if !info.is_file() { return Err(ErrorKind::InvalidData.into()); }
        Ok((path, info))
    }
}

pub fn locate(path: &Path) -> io::Result<(PathBuf, Metadata)> {
    match path.symlink_metadata() {
        Ok(info) => return Ok((path.to_owned(), info)),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut dir = path.parent().ok_or(ErrorKind::NotFound)?;
    let mut missing = Vec::new();
    let mut parent = loop {
        let base = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
        match Directory::root(base) {
            Ok(found) => break found,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                missing.push(dir.file_name().ok_or(ErrorKind::NotFound)?);
                dir = dir.parent().ok_or(ErrorKind::NotFound)?;
            }
            Err(e) => return Err(e),
        }
    };
    for name in missing.into_iter().rev() { parent = parent.folder(name)?; }
    parent.file(path.file_name().ok_or(ErrorKind::NotFound)?)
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
        let name = OsStr::new("하늘 1.epub");
        let mut names = Names::default();
        for other in ["하늘 1.EPUB", "하늘 2.epub", "하늘 01.epub", "하늘1.epub"] { names.add(other.into()); }
        assert_eq!(names.equivalent(name).unwrap_err().kind(), ErrorKind::NotFound);
        names.add(nfd.clone().into());
        assert_eq!(names.equivalent(name).unwrap(), OsStr::new(&nfd));
        names.add(name.to_owned());
        assert_eq!(names.equivalent(name).unwrap_err().kind(), ErrorKind::InvalidData);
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
    fn folder_names_must_match_component_by_component() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("구름/하늘".nfd().collect::<String>());
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("소리.txt"), "내용").unwrap();
        assert_eq!(crate::load_text(&temp.path().join("구름/하늘/소리.txt")).unwrap(), "내용".as_bytes());
        let root = Directory::root(temp.path()).unwrap();
        assert!(root.folder(OsStr::new("..")).is_err());
        assert!(root.folder(OsStr::new("구름/하늘")).is_err());
        assert!(root.folder(OsStr::new("구름1")).is_err());
    }

    #[test]
    fn large_book_snapshot_survives_truncation_and_disconnection() {
        use std::io::{Seek, SeekFrom, Write};

        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("바다.pdf");
        let len = 24 * 1024 * 1024 + 7_usize;
        let boundary = len.div_ceil(3);
        let offsets = [0, boundary - 1, boundary, 2 * boundary - 1, 2 * boundary, len - 1];
        let mut file = File::create(&path).unwrap();
        for (index, offset) in offsets.iter().enumerate() {
            file.seek(SeekFrom::Start(*offset as u64)).unwrap();
            file.write_all(&[index as u8 + 1]).unwrap();
        }
        drop(file);
        let bytes = crate::load_book(&path).unwrap();
        #[cfg(target_os = "macos")]
        assert!(matches!(bytes, crate::BookBytes::Pages(_)));
        fs::write(&path, b"replacement").unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(bytes.as_ref().len(), len);
        for (index, offset) in offsets.iter().enumerate() {
            assert_eq!(bytes.as_ref()[*offset], index as u8 + 1);
        }
    }

    #[test]
    fn book_buffer_respects_size_limits_and_keeps_small_sources_in_memory() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("작은 책.epub");
        fs::write(&path, b"first").unwrap();
        let bytes = crate::load_book(&path).unwrap();
        assert!(matches!(bytes, crate::BookBytes::Owned(_)));
        let empty = File::create(&path).unwrap();
        assert!(crate::load_book(&path).is_err());
        empty.set_len(1024 * 1024 * 1024 + 1).unwrap();
        assert!(crate::load_book(&path).is_err());
        assert_eq!(bytes.as_ref(), b"first");
    }

    #[test]
    fn text_limit_applies_to_the_file_being_read() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("권.txt");
        File::create(&path).unwrap().set_len(96 * 1024 * 1024 + 1).unwrap();
        assert!(crate::load_text(&path).unwrap_err().to_string().contains("96 MiB"));
    }
}

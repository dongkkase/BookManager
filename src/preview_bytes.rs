//! A parser must not retain a map of a mutable book on a removable drive.
//! Keep large previews in private snapshots. Only the pages used by the
//! renderer have to stay resident, even when a PDF has a large image stream.
use std::{fs::File,io::{self,Read,Seek}};
use anyhow::{Result,ensure};

pub const SMALL:u64=16<<20;
pub const MAX:u64=1<<30;

pub fn read(mut file:File)->Result<crate::BookBytes> {
    let info=file.metadata()?;
    let len=info.len();
    ensure!(info.is_file() && (1..=MAX).contains(&len),"도서 크기를 확인하세요.");
    file.rewind()?;
    let bytes=if len<=SMALL {
        let mut bytes=vec![0;len as usize];
        file.read_exact(&mut bytes)?;
        bytes.into()
    } else {
        let snapshot=private_copy(&file,len)?;
        ensure!(snapshot.metadata()?.len()==len,"임시 파일을 확인할 수 없습니다.");
        // Only the anonymous copy is mapped. No source handle or path is shared
        // with the parser and the snapshot has no other writer.
        let pages=unsafe {memmap2::MmapOptions::new().len(len as usize).map_copy(&snapshot)?};
        crate::BookBytes::Pages(pages)
    };
    let after=file.metadata()?;
    ensure!(after.len()==len && info.modified().ok()==after.modified().ok(),"미리보기 도중 책이 변경되었습니다.");
    Ok(bytes)
}

fn private_copy(file:&File,len:u64)->io::Result<File> {
    #[cfg(target_os="macos")]
    if let Ok(copy)=apfs_clone(file,&std::env::temp_dir()) {return Ok(copy);}
    let mut scratch=tempfile::tempfile()?;
    if io::copy(&mut file.take(len),&mut scratch)?!=len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(scratch)
}

#[cfg(target_os="macos")]
fn apfs_clone(file:&File,base:&std::path::Path)->io::Result<File> {
    use std::{fs,os::{fd::AsRawFd,unix::fs::PermissionsExt}};
    let dir=tempfile::Builder::new().permissions(fs::Permissions::from_mode(0o700)).tempdir_in(base)?;
    let parent=File::open(dir.path())?;
    // Both descriptors stay alive for the call and the destination is a
    // single constant filename relative to a fresh, owner-only directory.
    let status=unsafe {libc::fclonefileat(file.as_raw_fd(),parent.as_raw_fd(),c"preview".as_ptr(),0)};
    if status!=0 {return Err(io::Error::last_os_error());}
    let path=dir.path().join("preview");
    let clone=File::open(&path)?;
    fs::remove_file(path)?;
    Ok(clone)
}

#[cfg(test)]
mod tests {
    use super::{File,SMALL,read};
    use std::io::{Seek,SeekFrom,Write};

    #[test]
    fn private_preview_is_independent_after_the_original_is_changed() {
        let mut source=tempfile::tempfile().unwrap();
        let end=SMALL+4096;
        source.seek(SeekFrom::Start(end)).unwrap();
        source.write_all(b"book").unwrap();
        let pages=read(File::try_clone(&source).unwrap()).unwrap();
        source.set_len(0).unwrap();
        assert_eq!(&pages.as_ref()[end as usize..],b"book");
    }

    #[test]
    fn rejects_oversized_or_empty_files_before_allocating_storage() {
        let source=tempfile::tempfile().unwrap();
        assert!(read(source.try_clone().unwrap()).is_err());
        source.set_len(super::MAX+1).unwrap();
        assert!(read(source).is_err());
    }
}

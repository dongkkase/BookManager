//! Native file manager integration. Only absolute paths are passed as
//! arguments and the operating system reports whether the request succeeded.
use std::path::Path;
use anyhow::{Result,ensure};

pub(crate) mod viewer;

pub(crate) fn folder(path:&Path,simulate:bool)->Result<()> {
    ensure!(path.is_absolute() && path.is_dir(),"저장 폴더를 찾을 수 없습니다.");
    if simulate {return Ok(());}
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::{core::{PCWSTR,w},Win32::UI::{Shell::ShellExecuteW,WindowsAndMessaging::SW_SHOWNORMAL}};
        let target:Vec<_>=path.as_os_str().encode_wide().chain([0]).collect();
        // ShellExecute borrows the NUL-terminated path for this call only.
        let handle=unsafe{ShellExecuteW(None,w!("explore"),PCWSTR(target.as_ptr()),None,None,SW_SHOWNORMAL)};
        ensure!(handle.0 as isize>32,"탐색기에서 폴더를 열지 못했습니다.");
    }
    #[cfg(not(windows))]
    {
        let program=if cfg!(target_os="macos"){"/usr/bin/open"}else{"xdg-open"};
        let status=std::process::Command::new(program).arg(path).output()?;
        ensure!(status.status.success(),"파일 관리자에서 폴더를 열지 못했습니다.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn folder_requires_an_existing_absolute_directory() {
        let tmp=tempfile::tempdir().unwrap();
        let file=tmp.path().join("test");
        std::fs::write(&file,[]).unwrap();
        assert!(super::folder(tmp.path(),true).is_ok());
        assert!(super::folder(&file,true).is_err());
        assert!(super::folder(std::path::Path::new("."),true).is_err());
        assert!(super::folder(&tmp.path().join("missing"),true).is_err());
    }
}

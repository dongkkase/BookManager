//! Native file manager integration. Only absolute paths are passed as
//! arguments and the operating system reports whether the request succeeded.
use std::path::Path;
use anyhow::{Result,ensure};

pub(crate) mod viewer;

pub(crate) fn browser(link:&str)->bool {
    if link.len()>8192 || link.chars().any(|c|c.is_control() || c.is_whitespace() || c=='\\'){return false;}
    let Ok(url)=url::Url::parse(link) else{return false;};
    if !matches!(url.scheme(),"http"|"https") || url.host_str().is_none()
        || url.password().is_some() || !url.username().is_empty() || url.port().is_some(){return false;}
    open_link(url.as_str())
}

fn everything_link(folder: &str) -> Option<String> {
    use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
    // Match encodeURIComponent in the legacy Everything handler. The whole
    // folder name is one query, even when it contains another URL.
    const ESCAPES: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.')
        .remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
    let query = folder.trim();
    (!query.is_empty()).then(|| format!("es:{}", utf8_percent_encode(query, ESCAPES)))
}

pub(crate) fn search_everything(folder: &str) -> bool {
    everything_link(folder).is_some_and(|url| open_link(&url))
}

fn open_link(url: &str) -> bool {
    #[cfg(windows)]
    {
        use windows::{core::{PCWSTR,w},Win32::UI::{Shell::ShellExecuteW,WindowsAndMessaging::SW_SHOWNORMAL}};
        let arg:Vec<_>=url.encode_utf16().chain([0]).collect();
        // Both strings are NUL-terminated for the lifetime of the ShellExecute call.
        let result=unsafe{ShellExecuteW(None,w!("open"),PCWSTR(arg.as_ptr()),None,None,SW_SHOWNORMAL)};
        result.0 as isize>32
    }
    #[cfg(not(windows))]
    {
        let program=if cfg!(target_os="macos"){"/usr/bin/open"}else{"xdg-open"};
        std::process::Command::new(program).arg(url).output().is_ok_and(|v|v.status.success())
    }
}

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
    fn everything_encodes_the_folder_as_a_single_query() {
        assert!(super::everything_link("  ").is_none());
        assert_eq!(super::everything_link(" (Book 1)! #2 & 100% ").as_deref(), Some("es:(Book%201)!%20%232%20%26%20100%25"));
        for query in ["작품 [특별] #1 & 2", "100% \"제목\"?", "file:///example", "C:\\책", "javascript:alert(1)"] {
            let link = super::everything_link(query).unwrap();
            let text = link.strip_prefix("es:").unwrap();
            assert!(!text.contains([':', '/', '\\', '?', '#', ' ']));
            assert_eq!(percent_encoding::percent_decode_str(text).decode_utf8().unwrap(), query);
        }
    }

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

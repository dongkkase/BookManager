//! Platform roots and per-user shortcuts. Resolve redirected folders through
//! the OS without requiring the user to register a library.
use std::path::{Path,PathBuf};

#[derive(Debug,Clone,Copy)]
pub(crate) enum Shortcut { Desktop, Documents, Downloads, Home }

impl Shortcut {
    pub(crate) fn location(self)->Option<PathBuf> {
        if matches!(self,Self::Home) {return std::env::home_dir();}
        special(self).or_else(||Some(std::env::home_dir()?.join(match self {
            Self::Desktop=>"Desktop",Self::Documents=>"Documents",Self::Downloads=>"Downloads",Self::Home=>"",
        })))
    }
}

#[cfg(target_os="macos")]
fn special(kind:Shortcut)->Option<PathBuf> {
    use objc2_foundation::{NSFileManager,NSSearchPathDirectory as Directory,NSSearchPathDomainMask};
    let name=match kind {
        Shortcut::Desktop=>Directory::DesktopDirectory,
        Shortcut::Documents=>Directory::DocumentDirectory,
        Shortcut::Downloads=>Directory::DownloadsDirectory,
        Shortcut::Home=>return None,
    };
    let paths=NSFileManager::defaultManager().URLsForDirectory_inDomains(name,NSSearchPathDomainMask::UserDomainMask);
    Some(PathBuf::from(paths.firstObject()?.path()?.to_string()))
}

#[cfg(windows)]
fn special(kind:Shortcut)->Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::{UI::Shell::*,System::Com::CoTaskMemFree};
    let key=match kind {
        Shortcut::Desktop=>FOLDERID_Desktop,
        Shortcut::Documents=>FOLDERID_Documents,
        Shortcut::Downloads=>FOLDERID_Downloads,
        Shortcut::Home=>FOLDERID_Profile,
    };
    // The shell returns a CoTaskMem-allocated, null terminated path on success.
    unsafe {
        let text=SHGetKnownFolderPath(&key,KF_FLAG_DONT_VERIFY,None).ok()?;
        let path=PathBuf::from(std::ffi::OsString::from_wide(text.as_wide()));
        CoTaskMemFree(Some(text.0.cast()));
        Some(path)
    }
}

#[cfg(not(any(windows,target_os="macos")))]
fn special(_:Shortcut)->Option<PathBuf> {None}

#[cfg(any(windows,test))]
fn drives(mask:u32)->Vec<PathBuf> {
    (0..26).filter(|i|mask&(1<<i)!=0)
        .map(|i|PathBuf::from(format!("{}:\\",char::from(b'A'+i)))).collect()
}

#[cfg(windows)]
pub(super) fn roots()->Vec<PathBuf> {
    // Query the drive bitmap only. Reading each volume here could hang on a network mount.
    let mask=unsafe {windows_sys::Win32::Storage::FileSystem::GetLogicalDrives()};
    let mut paths=drives(mask);
    if paths.is_empty() {
        let drive=std::env::var("SystemDrive").unwrap_or_else(|_|"C:".into());
        paths.push(PathBuf::from(format!("{drive}\\")));
    }
    paths
}

#[cfg(not(windows))]
pub(super) fn roots()->Vec<PathBuf> {vec![PathBuf::from("/")]}

pub(super) fn key(path:&Path)->PathBuf {
    #[cfg(windows)]
    {
        let text=path.to_string_lossy().replace('/',"\\").to_lowercase();
        let normalized=if let Some(host)=text.strip_prefix(r"\\?\unc\") {format!(r"\\{host}")}
            else {text.trim_start_matches(r"\\?\").to_owned()};
        crate::snapshot::key(Path::new(&normalized))
    }
    #[cfg(not(windows))]
    crate::snapshot::key(path)
}

#[cfg(test)]
mod tests {
    use super::{drives,key,roots};
    use std::path::Path;

    #[test]
    fn roots_include_each_drive_once_and_preserve_display_paths() {
        assert_eq!(drives((1<<2)|(1<<25)|(1<<5)),[Path::new("C:\\"),Path::new("F:\\"),Path::new("Z:\\")]);
        assert!(drives(0).is_empty());
        assert_eq!(key(Path::new("books/가")),key(Path::new("books/가")));
        assert!(roots().iter().all(|p|p.is_absolute()));
        #[cfg(windows)]
        assert_eq!(key(Path::new(r"\\?\UNC\Office\Books")),key(Path::new(r"\\office\books")));
    }
}

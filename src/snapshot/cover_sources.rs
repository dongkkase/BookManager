//! A database thumbnail lives with the catalog. Merely showing a shelf
//! must not open a network book to identify it or extract a missing image.
use crate::library::Folder;

#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn classify(folders: &[Folder], mut mounts: Vec<(PathBuf, bool)>) -> Vec<bool> {
    // A local disk may be nested under a share or vice versa. Compare path
    // components, never raw string prefixes, and keep the spelling in the DB.
    mounts.sort_by_key(|(path, _)| std::cmp::Reverse(path.as_os_str().len()));
    folders.iter().map(|folder| {
        let path = super::key(&folder.path);
        mounts.iter().find(|(root, _)| path.starts_with(root)).is_some_and(|(_, remote)| *remote)
    }).collect()
}

#[cfg(target_os = "macos")]
fn mounts() -> Vec<(PathBuf, bool)> {
    use std::{ffi::{CStr, OsStr}, os::unix::ffi::OsStrExt};
    // SAFETY: With a null buffer getfsstat returns the required record count.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if !(1..=4096).contains(&count) { return Vec::new(); }
    let capacity = count as usize + 8;
    let mut records = Vec::<libc::statfs>::with_capacity(capacity);
    let bytes = capacity * std::mem::size_of::<libc::statfs>();
    // SAFETY: The owned, aligned buffer has room for exactly this many bytes.
    // NOWAIT reads the kernel table without querying each network server.
    let written = unsafe { libc::getfsstat(records.as_mut_ptr(), bytes as i32, libc::MNT_NOWAIT) };
    if written <= 0 || written as usize > capacity { return Vec::new(); }
    // SAFETY: The successful call initialized the first 'written' records.
    unsafe { records.set_len(written as usize); }
    records.iter().filter_map(|record| {
        let name = record.f_mntonname.map(|c| c as u8);
        let bytes = CStr::from_bytes_until_nul(&name).ok()?.to_bytes();
        let path = Path::new(OsStr::from_bytes(bytes));
        let remote = record.f_flags & libc::MNT_LOCAL as u32 == 0;
        path.is_absolute().then(|| (super::key(path), remote))
    }).collect()
}

#[cfg(target_os = "linux")]
fn mounts() -> Vec<(PathBuf, bool)> {
    let data = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    data.lines().filter_map(|line| {
        let mut fields = line.split_ascii_whitespace();
        let dir = fields.nth(1)?.replace("\\040", " ").replace("\\011", "\t")
            .replace("\\012", "\n").replace("\\134", "\\");
        let remote = matches!(fields.next()?, "cifs" | "smb3" | "nfs" | "nfs4" | "fuse.sshfs" | "davfs" | "ceph");
        Some((super::key(Path::new(&dir)), remote))
    }).collect()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn network_folders(folders: &[Folder]) -> Vec<bool> {
    let locations = mounts();
    if locations.iter().any(|(_, remote)| *remote) { classify(folders, locations) } else { Vec::new() }
}

#[cfg(windows)]
pub(super) fn network_folders(folders: &[Folder]) -> Vec<bool> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_REMOTE: u32 = 4;
    let mut cache = [None; 26];
    folders.iter().map(|folder| {
        let Some(Component::Prefix(prefix)) = folder.path.components().next() else { return false; };
        match prefix.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) if d.is_ascii_alphabetic() => {
                let letter = d.to_ascii_uppercase();
                *cache[(letter - b'A') as usize].get_or_insert_with(|| {
                    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
                    // SAFETY: A NUL-terminated drive root lives through the call.
                    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
                })
            }
            _ => false,
        }
    }).collect()
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(super) fn network_folders(_: &[Folder]) -> Vec<bool> { Vec::new() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_most_specific_mount_decides_whether_to_read_the_book() {
        let volumes = vec![
            (PathBuf::from("/"), false),
            (super::super::key(Path::new("/Volumes/서재")), true),
            (super::super::key(Path::new("/Volumes/서재/외장")), false),
        ];
        let folders = ["/", "/Volumes/서재", "/Volumes/서재/pdf", "/Volumes/서재2", "/Volumes/서재/외장/책"]
            .map(|path| Folder { path: PathBuf::from(path), ..Default::default() });
        assert_eq!(classify(&folders, volumes), [false, true, true, false, false]);
    }
}

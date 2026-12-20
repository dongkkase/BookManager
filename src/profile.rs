//! The Rust profile owns local preferences and recovery copies. The primary
//! catalog is shared with the existing app unless an isolated profile is used.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

fn support() -> PathBuf {
    let home = std::env::home_dir().expect("사용자 폴더를 찾지 못했습니다.");
    #[cfg(target_os = "macos")]
    return home.join("Library/Application Support");
    #[cfg(windows)]
    return std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Local"));
    #[cfg(not(any(target_os = "macos", windows)))]
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"))
}

pub fn root() -> PathBuf {
    std::env::var_os("BM_NATIVE_PROFILE").map(PathBuf::from)
        .unwrap_or_else(|| support().join("BookManager Rust"))
}

pub fn source() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("BM_LEGACY_DATA") {
        return (!value.is_empty()).then(|| PathBuf::from(value));
    }
    // Automated runs and other profiles never silently access the user's real library.
    if std::env::var_os("BM_NATIVE_PROFILE").is_some() {
        return None;
    }
    #[cfg(target_os = "macos")]
    return Some(support().join("BookManager/BookManagerData"));
    #[cfg(not(target_os = "macos"))]
    std::env::current_exe().ok()?.parent().map(|dir| dir.join("BookManagerData"))
}

pub fn previous() -> Option<PathBuf> {
    (std::env::var_os("BM_NATIVE_PROFILE").is_none() && std::env::var_os("BM_LEGACY_DATA").is_none())
        .then(|| support().join("BookManager Native"))
}

pub fn annotation_source() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("BM_LEGACY_ANNOTATIONS") {
        return (!path.is_empty()).then(|| PathBuf::from(path));
    }
    if std::env::var_os("BM_NATIVE_PROFILE").is_some() || std::env::var_os("BM_LEGACY_DATA").is_some() {
        return None;
    }
    Some(legacy_user_data()?.join("Local Storage/leveldb"))
}

pub(crate) fn legacy_user_data() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = support();
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(not(any(target_os = "macos", windows)))]
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|p| p.join(".config")))?;
    Some(base.join("BookManager"))
}

pub fn ensure_private(path: &Path) -> Result<()> {
    ensure!(path.is_absolute() && !path.is_symlink(), "Rust 전용 데이터 경로를 확인해 주세요.");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(path)?;
    #[cfg(unix)]
    ensure!(path.metadata()?.permissions().mode() & 0o077 == 0, "개인 전용 폴더를 지정해 주세요. 다른 사용자의 접근 권한이 있습니다.");
    Ok(())
}

pub fn open_private(path: &Path) -> Result<File> {
    ensure!(!path.is_symlink(), "데이터 경로가 링크입니다.");
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    Ok(options.write(true).read(true).create(true).truncate(false).open(path)?)
}

pub fn publish(path: &Path, data: &[u8]) -> Result<()> {
    let root = path.parent().context("저장할 폴더가 없습니다.")?;
    ensure_private(root)?;
    ensure!(!path.is_symlink(), "데이터 경로가 링크입니다.");
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(data)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

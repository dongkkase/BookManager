//! Only immutable, validated snapshots become visible to the catalog.
//! SQLite recovery, including WAL checkpointing, happens on private copies.
use crate::{library::Library, profile, snapshot::{self, Snapshot}};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::{fs, io::ErrorKind, path::{Path, PathBuf}, time::SystemTime};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) size: u64,
    time: SystemTime,
    #[cfg(unix)]
    inode: (u64, u64, i64, i64),
}

pub(crate) fn identity(file: &Path) -> Result<Option<Identity>> {
    let attr = match file.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    ensure!(attr.is_file(), "가져올 항목이 일반 파일이 아닙니다.");
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(Some(Identity {
        size: attr.len(),
        time: attr.modified()?,
        #[cfg(unix)]
        inode: (attr.dev(), attr.ino(), attr.ctime(), attr.ctime_nsec()),
    }))
}

fn settings(config: &Path, source: &Path) -> Result<Value> {
    let attrs = identity(config)?.context("기존 앱의 설정 파일이 없습니다.")?;
    ensure!(attrs.size <= 64 * 1024 * 1024, "기존 설정 파일이 너무 큽니다.");
    let raw: Value = serde_json::from_slice(&fs::read(config)?)?;
    let mut out = json!({});
    for field in ["libraries", "favorites", "folder_favorites"] {
        out[field] = Value::Array(raw[field].as_array().into_iter().flatten().filter_map(|v| {
            let s = v.as_str()?;
            let path = Path::new(s);
            (path.is_absolute() && !path.components().any(|c| c == std::path::Component::ParentDir))
                .then(|| Value::String(s.to_owned()))
        }).collect());
    }
    ensure!(out["libraries"].as_array().is_some_and(|a| !a.is_empty()), "기존 앱에 등록된 서재가 없습니다.");
    out["library_entries"] = Value::Array(raw["library_entries"].as_array().into_iter().flatten()
        .filter_map(|entry| Some(json!({
            "path": entry["path"].as_str()?,
            "alias": entry["alias"].as_str().unwrap_or(""),
            "group": entry["group"].as_str().unwrap_or(""),
        }))).collect());
    for field in ["motion_preference", "app_color_mode", "app_accent", "folder_view_mode", "folder_sort_order", "folder_sort_key"] {
        if let Some(word) = raw[field].as_str() {
            out[field] = Value::String(word.to_owned());
        }
    }
    if let Some(size) = raw["folder_item_scales"]["thumbnail"].as_f64() {
        out["folder_item_scales"] = json!({"thumbnail": size.clamp(1., 100.)});
    }
    out["thumbnail_directory"] = json!(source.join("thumbnails"));
    out["imported_at"] = json!(chrono::Utc::now().to_rfc3339());
    Ok(out)
}

fn copy_private(from: &Path, to: &Path) -> Result<()> {
    ensure!(!to.try_exists()? && !to.is_symlink(), "복제할 파일이 이미 있습니다.");
    fs::copy(from, to)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(to, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn copy_database(source: &Path, dir: &Path, filename: &str) -> Result<PathBuf> {
    let original = source.join(filename);
    let wal = source.join(format!("{filename}-wal"));
    let journal = source.join(format!("{filename}-journal"));
    let stamp = || -> Result<_> { Ok((identity(&original)?, identity(&wal)?, identity(&journal)?)) };
    let before = stamp()?;
    ensure!(before.0.as_ref().is_some_and(|v| v.size > 0), "기존 데이터베이스가 없습니다.");
    ensure!(!before.2.as_ref().is_some_and(|v| v.size != 0), "기존 앱의 저장이 끝난 후 다시 시도하세요.");
    let db = dir.join(filename);
    copy_private(&original, &db)?;
    let has_wal = before.1.as_ref().is_some_and(|w| w.size != 0);
    let local_wal = dir.join(format!("{filename}-wal"));
    if has_wal {
        copy_private(&wal, &local_wal)?;
    }
    ensure!(stamp()? == before, "복사하는 동안 기존 DB가 변경됐습니다. 잠시 후 다시 시도하세요.");
    {
        let con = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .context("사본을 열 수 없습니다.")?;
        con.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
        if has_wal {
            let busy: i64 = con.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
            ensure!(busy == 0, "사본의 저장 기록을 합칠 수 없습니다.");
        }
        let ok: String = con.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
            .context("사본의 무결성 검사를 실행할 수 없습니다.")?;
        ensure!(ok == "ok", "복사한 DB가 무결성 검사를 통과하지 못했습니다.");
    }
    ensure!(identity(&local_wal)?.is_none_or(|v| v.size == 0), "사본에 반영되지 않은 기록이 있습니다.");
    for side in [local_wal, dir.join(format!("{filename}-shm"))] {
        if side.try_exists()? { fs::remove_file(side)?; }
    }
    fs::File::open(&db)?.sync_all()?;
    Ok(db)
}

// The 0.4 preview can be running. Do not open its live DB with SQLite or share a writer.
fn import_reading(previous: &Path, target: &Path) -> Result<()> {
    let dest = target.join("Reader.sqlite");
    if dest.try_exists()? || !previous.join("Reader.sqlite").is_file() {
        return Ok(());
    }
    let staging = tempfile::tempdir_in(target)?;
    let db = copy_database(previous, staging.path(), "Reader.sqlite")?;
    {
        let conn = snapshot::open_immutable(&db)?;
        conn.prepare("SELECT book,field,json,updated FROM storage LIMIT 0")?;
        if conn.table_exists(None, "completed")? { conn.prepare("SELECT book,date FROM completed LIMIT 0")?; }
        if conn.table_exists(None, "activity")? { conn.prepare("SELECT date,book,seconds FROM activity LIMIT 0")?; }
    }
    // Link inside the same filesystem with create-new semantics, never replacing local work.
    if let Err(err) = fs::hard_link(db, dest)
        && err.kind() != ErrorKind::AlreadyExists {
        return Err(err.into());
    }
    Ok(())
}

pub fn from_source(source: &Path, target: &Path, previous: Option<&Path>) -> Result<Library> {
    let source = source.canonicalize().context("기존 서재 데이터 폴더를 찾지 못했습니다.")?;
    ensure!(!target.starts_with(&source) && !source.starts_with(target), "원본과 별개의 폴더를 지정하세요.");
    profile::ensure_private(target)?;
    let target = target.canonicalize()?;
    ensure!(!target.starts_with(&source) && !source.starts_with(&target), "원본과 별개의 폴더를 지정하세요.");
    let lock = profile::open_private(&target.join(".import-lock"))?;
    lock.try_lock().context("다른 창에서 서재를 가져오는 중입니다.")?;
    let config = source.join("config.json");
    let before = identity(&config)?;
    let prefs = settings(&config, &source)?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let staging = builder.prefix("snapshot-").tempdir_in(&target)?;
    let path = copy_database(&source, staging.path(), "library.db").context("서재 DB 가져오기에 실패했습니다.")?;
    ensure!(identity(&config)? == before, "복사하는 동안 설정이 변경됐습니다. 잠시 후 다시 시도하세요.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o400))?;
    }
    #[cfg(not(unix))]
    drop(path);
    profile::publish(&staging.path().join("preferences.json"), &serde_json::to_vec(&prefs)?)?;
    let lib = Snapshot::load(staging.path().to_owned()).context("기존 서재 구조를 읽을 수 없습니다.")?;
    if let Some(old) = previous {
        import_reading(old, &target).context("이전 Rust판의 독서 기록을 가져올 수 없습니다.")?;
    }
    let name = staging.path().file_name().unwrap().to_string_lossy();
    profile::publish(&target.join("current"), name.as_bytes())?;
    let _ = staging.keep();
    Ok(lib)
}

pub fn refresh() -> Result<Library> {
    let source = profile::source().context("기존 앱의 데이터 위치를 확인하세요.")?;
    from_source(&source, &profile::root(), profile::previous().as_deref())
}

pub fn open_or_import() -> Result<Option<Library>> {
    if let Some(root) = snapshot::current()? {
        return Snapshot::load(root).map(Some);
    }
    if profile::source().is_some_and(|p| p.join("config.json").is_file() && p.join("library.db").is_file()) {
        return refresh().map(Some);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_database_with_an_empty_wal_is_adopted_once() {
        let old = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let path = old.path().join("Reader.sqlite");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE storage(book,field,json,updated);
            CREATE TABLE completed(book,date);
            CREATE TABLE activity(date,book,seconds);
            INSERT INTO storage VALUES('example','state','{}',0);
            PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
        let image = fs::read(&path).unwrap();
        import_reading(old.path(), target.path()).unwrap();
        let copied = target.path().join("Reader.sqlite");
        assert!(copied.is_file());
        assert_eq!(fs::read(&path).unwrap(), image);
        let local = Connection::open(&copied).unwrap();
        local.execute("DELETE FROM storage", []).unwrap();
        import_reading(old.path(), target.path()).unwrap();
        assert_eq!(local.query_row("SELECT count(*) FROM storage", [], |r| r.get::<_, usize>(0)).unwrap(), 0);
        assert_eq!(db.query_row("SELECT count(*) FROM storage", [], |r| r.get::<_, usize>(0)).unwrap(), 1);
    }
}

//! Only immutable, validated snapshots become visible to the catalog.
//! SQLite recovery, including WAL checkpointing, happens on private copies.
use crate::{library::Library, profile, snapshot::{self, Snapshot}, startup::Progress};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::{fs, io::ErrorKind, path::{Path, PathBuf}, time::SystemTime};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Identity {
    pub(crate) size: u64,
    time: SystemTime,
    #[cfg(windows)]
    #[serde(default)]
    created:Option<SystemTime>,
    #[cfg(unix)]
    inode: (u64, u64, i64, i64),
}

impl Identity {
    pub(crate) fn modified_time(&self) -> f64 {
        self.time.duration_since(SystemTime::UNIX_EPOCH).map_or(0., |d|d.as_secs_f64())
    }

    pub(crate) fn modified_seconds(&self) -> i64 {
        self.time.duration_since(SystemTime::UNIX_EPOCH).map_or(0,|d|d.as_secs() as i64)
    }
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
        #[cfg(windows)]
        created:attr.created().ok(),
        #[cfg(unix)]
        inode: (attr.dev(), attr.ino(), attr.ctime(), attr.ctime_nsec()),
    }))
}

pub(crate) fn favorite_key(path: &str) -> String {
    path.trim().trim_end_matches(['/', '\\']).to_lowercase()
}

pub(crate) fn settings(config: &Path, source: &Path) -> Result<Value> {
    let attrs = identity(config)?.context("기존 앱의 설정 파일이 없습니다.")?;
    ensure!(attrs.size <= 64 * 1024 * 1024, "기존 설정 파일이 너무 큽니다.");
    let raw: Value = serde_json::from_slice(&fs::read(config)?)?;
    let mut out = json!({});
    let mut names = serde_json::Map::new();
    // The legacy config manager picks one list before passing it to the UI.
    // An explicitly empty favorites array is authoritative too.
    let favorites = raw["favorites"].as_array().or_else(|| raw["folder_favorites"].as_array());
    let mut seen = std::collections::HashSet::new();
    for (field, list) in [("libraries", raw["libraries"].as_array()), ("favorites", favorites)] {
        out[field] = Value::Array(list.into_iter().flatten().filter_map(|v| {
            let s = v.as_str().or_else(|| {
                if field == "libraries" { None } else { v["path"].as_str() }
            })?;
            let s = if field == "favorites" { s.trim() } else { s };
            let path = Path::new(s);
            if !path.is_absolute() || path.components().any(|c| c == std::path::Component::ParentDir) { return None; }
            if field == "favorites" && !seen.insert(favorite_key(s)) { return None; }
            if let Some(name) = v["name"].as_str()
                .map(str::trim).filter(|name| !name.is_empty() && name.len() <= 4096) {
                names.entry(s).or_insert_with(|| Value::String(name.to_owned()));
            }
            Some(Value::String(s.to_owned()))
        }).collect());
    }
    if !names.is_empty() { out["favorite_names"] = Value::Object(names); }
    ensure!(raw["libraries"].as_array().is_some_and(|a|a.is_empty() || out["libraries"][0].is_string()), "기존 앱의 서재 설정을 확인하세요.");
    out["library_entries"] = Value::Array(raw["library_entries"].as_array().into_iter().flatten()
        .filter_map(|entry| Some(json!({
            "path": entry["path"].as_str()?,
            "alias": entry["alias"].as_str().unwrap_or(""),
            "group": entry["group"].as_str().unwrap_or(""),
        }))).collect());
    let settings=crate::preferences::Values::read(&raw);
    out["archive_actions"]=serde_json::to_value(&settings.archive)?;
    out["panel_options"]=serde_json::to_value(settings)?;
    for field in ["last_tab_id","last_tab_index"] {
        if let Some(id)=raw[field].as_str().filter(|v|v.len()<=32 && field=="last_tab_id") {
            out[field]=json!(id);
        } else if let Some(n)=raw[field].as_u64().or_else(||raw[field].as_str()?.parse::<u64>().ok()).filter(|n|*n<6) {
            out[field]=if field=="last_tab_id" {json!(n.to_string())} else {json!(n)};
        }
    }
    for field in ["motion_preference", "app_color_mode", "app_accent", "folder_view_mode", "folder_sort_order",
        "folder_sort_key", "folder_group_key", "folder_search_scope", "folder_detail_panel_position",
        "folder_last_source", "folder_last_collection_id", "app_background", "app_style", "app_radius", "font_family"] {
        if let Some(word) = raw[field].as_str().filter(|s| s.len() <= 512) {
            out[field] = Value::String(word.to_owned());
        }
    }
    for key in ["folder_left_panel_width", "folder_detail_panel_height", "folder_detail_panel_width",
        "font_scale",
        "width", "height", "x", "y", "viewer_x", "viewer_y", "viewer_width", "viewer_height"] {
        if let Some(n) = raw[key].as_i64() { out[key] = json!(n); }
    }
    for key in ["app_surface_brightness", "app_surface_opacity", "app_top_glow", "app_pattern_scale", "app_pattern_density"] {
        if raw[key].is_number() { out[key] = raw[key].clone(); }
    }
    for key in ["is_maximized", "viewer_is_maximized", "backup_on"] {
        if let Some(b) = raw[key].as_bool() { out[key] = json!(b); }
    }
    for key in ["thumbnail", "tile", "table"] {
        if let Some(size) = raw["folder_item_scales"][key].as_f64() {
            out["folder_item_scales"][key] = json!(size.clamp(10., if key == "table" { 100. } else { 150. }));
        }
    }
    if let Some(path)=raw["last_library_move_target"].as_str().filter(|p|Path::new(p).is_absolute() && p.len()<=32768) {
        out["last_library_move_target"]=json!(path);
    }
    if let Some(path) = raw["last_selected_library"].as_str().filter(|p| Path::new(p).is_absolute() && p.len() <= 32768) {
        out["last_selected_library"] = json!(path);
    }
    let mut places = Vec::new();
    for key in ["folder_last_path", "last_folder_path", "last_selected_folder_path", "last_selected_library"] {
        if let Some(path) = raw[key].as_str().filter(|p| Path::new(p).is_absolute() && p.len() <= 32768)
            && !places.contains(&path) {
            places.push(path);
        }
    }
    out["folder_locations"] = json!(places);
    for (key, max) in [("folder_search_history", 20), ("folder_goto_history", 15)] {
        let mut seen = std::collections::HashSet::new();
        let entries = raw[key].as_array().into_iter().flatten().filter_map(Value::as_str)
            .map(str::trim).filter(|s| !s.is_empty() && s.len() <= 32768)
            .filter(|s| key == "folder_search_history" || Path::new(s).is_absolute())
            .filter(|s| seen.insert(*s)).take(max).collect::<Vec<_>>();
        out[key] = json!(entries);
    }
    crate::columns::import(&raw, &mut out);
    out["thumbnail_directory"] = json!(source.join("thumbnails"));
    Ok(out)
}

// A Windows file copy would inherit the source's read-only attribute. Create
// a fresh writable file for SQLite recovery and never change the original.
#[cfg(any(windows, test))]
fn copy_to_new_file(from: &Path, to: &Path, size: u64, mut advance: impl FnMut(u64)) -> Result<()> {
    use std::io::{Read, Write};
    let mut input = fs::File::open(from)?;
    let mut output = fs::File::create_new(to)?;
    let mut buffer = vec![0; size.min(1024 * 1024) as usize];
    let mut remaining = size;
    while remaining > 0 {
        let len = remaining.min(buffer.len() as u64) as usize;
        input.read_exact(&mut buffer[..len])?;
        output.write_all(&buffer[..len])?;
        remaining -= len as u64;
        advance(len as u64);
    }
    Ok(())
}

fn copy_private(from: &Path, to: &Path, size: u64, advance: &mut impl FnMut(u64)) -> Result<()> {
    ensure!(!to.try_exists()? && !to.is_symlink(), "복제할 파일이 이미 있습니다.");
    #[cfg(windows)]
    copy_to_new_file(from, to, size, advance)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Preserve copy-on-write cloning on APFS.
        ensure!(fs::copy(from, to)? == size, "DB 파일 크기가 변경되었습니다.");
        fs::set_permissions(to, fs::Permissions::from_mode(0o600))?;
        advance(size);
    }
    Ok(())
}

pub(crate) fn copy_database(source: &Path, dir: &Path, filename: &str) -> Result<PathBuf> {
    let original = source.join(filename);
    let wal = source.join(format!("{filename}-wal"));
    let journal = source.join(format!("{filename}-journal"));
    let stamp = || -> Result<_> { Ok((identity(&original)?, identity(&wal)?, identity(&journal)?)) };
    let before = stamp()?;
    let size = before.0.as_ref().map_or(0, |v| v.size);
    ensure!(size > 0, "기존 데이터베이스가 없습니다.");
    ensure!(!before.2.as_ref().is_some_and(|v| v.size != 0), "기존 앱의 저장이 끝난 후 다시 시도하세요.");
    let db = dir.join(filename);
    let wal_size = before.1.as_ref().map_or(0, |v| v.size);
    let total = size + wal_size;
    let mut done = 0;
    let mut advance = |amount| {
        done += amount;
        Progress::Copying { done, total }.report();
    };
    advance(0);
    copy_private(&original, &db, size, &mut advance).context("DB 파일을 복사할 수 없습니다.")?;
    let local_wal = dir.join(format!("{filename}-wal"));
    if wal_size > 0 {
        copy_private(&wal, &local_wal, wal_size, &mut advance).context("DB 저장 기록을 복사할 수 없습니다.")?;
    }
    ensure!(stamp()? == before, "복사하는 동안 기존 DB가 변경됐습니다. 잠시 후 다시 시도하세요.");
    Progress::Checking.report();
    {
        let con = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .context("사본을 열 수 없습니다.")?;
        con.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
        if wal_size > 0 {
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
    profile::sync_staged_database(&db)?;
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

fn revision(source: &Path) -> Result<Value> {
    let base = identity(&source.join("library.db"))?.context("기존 데이터베이스가 없습니다.")?;
    let wal = identity(&source.join("library.db-wal"))?.filter(|i| i.size > 0);
    ensure!(identity(&source.join("library.db-journal"))?.is_none_or(|j| j.size == 0),
        "기존 앱에서 저장 중입니다.");
    Ok(serde_json::to_value((base, wal))?)
}

fn from_source(source: &Path, target: &Path, previous: Option<&Path>, automatic: bool) -> Result<Library> {
    let source = source.canonicalize().context("기존 서재 데이터 폴더를 찾지 못했습니다.")?;
    ensure!(!target.starts_with(&source) && !source.starts_with(target), "원본과 별개의 폴더를 지정하세요.");
    profile::ensure_private(target)?;
    let target = target.canonicalize()?;
    ensure!(!target.starts_with(&source) && !source.starts_with(&target), "원본과 별개의 폴더를 지정하세요.");
    let lock = profile::open_private(&target.join(".import-lock"))?;
    lock.try_lock().context("다른 창에서 서재를 가져오는 중입니다.")?;
    let config = source.join("config.json");
    let before = identity(&config)?;
    let mut prefs = settings(&config, &source)?;
    let version = revision(&source)?;
    prefs["source_revision"] = version.clone();
    let current = if automatic { snapshot::current()? } else { None };
    let mut reusable = None;
    if let Some(root) = &current {
        let mut saved: Value = serde_json::from_slice(&fs::read(root.join("preferences.json"))?)?;
        ensure!(saved["thumbnail_directory"] == prefs["thumbnail_directory"],
            "연결된 원본이 달라졌습니다. 라이브러리 메뉴에서 다시 가져오세요.");
        if saved["source_revision"] == version {
            if let Some(fields) = saved.as_object_mut() { fields.remove("imported_at"); }
            if saved == prefs && identity(&config)? == before && revision(&source)? == version
                && let Ok(lib) = Snapshot::load(root.to_owned()) {
                return Ok(lib);
            }
            let previous = root.join("library.db");
            if previous.is_file() && !previous.is_symlink() && saved != prefs {
                reusable = Some(previous);
            }
        }
    }
    prefs["imported_at"] = json!(chrono::Utc::now().to_rfc3339());
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let prefix = if automatic { "snapshot-auto-" } else { "snapshot-" };
    let staging = builder.prefix(prefix).tempdir_in(&target)?;
    let name = staging.path().file_name().unwrap().to_string_lossy();
    let shared = reusable.is_some_and(|path| fs::hard_link(path, staging.path().join("library.db")).is_ok());
    if !shared {
        let path = copy_database(&source, staging.path(), "library.db").context("서재 DB 가져오기에 실패했습니다.")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o400))?;
        }
        #[cfg(not(unix))]
        drop(path);
    }
    if automatic {
        profile::publish(&staging.path().join(".native-auto"), name.as_bytes())?;
    }
    profile::publish(&staging.path().join("preferences.json"), &serde_json::to_vec(&prefs)?)?;
    let mut lib = Snapshot::load(staging.path().to_owned()).context("기존 서재 구조를 읽을 수 없습니다.")?;
    ensure!(identity(&config)? == before && revision(&source)? == version,
        "복사하는 동안 기존 데이터가 변경됐습니다. 잠시 후 다시 시도하세요.");
    if let Some(old) = previous {
        import_reading(old, &target).context("이전 Rust판의 독서 기록을 가져올 수 없습니다.")?;
    }
    profile::publish(&target.join("current"), name.as_bytes())?;
    let published = staging.keep();
    if automatic {
        lib.sync = Sync::Updated;
        retire_copies(&target, &published, current.as_deref());
    }
    Ok(lib)
}

pub fn refresh() -> Result<Library> {
    let source = profile::source().context("기존 앱의 데이터 위치를 확인하세요.")?;
    from_source(&source, &profile::root(), profile::previous().as_deref(), false)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sync {
    #[default]
    Current,
    Shared,
    Updated,
    Offline,
    Deferred,
}

impl Sync {
    pub fn message(self) -> Option<&'static str> {
        match self {
            Self::Current | Self::Shared => None,
            Self::Updated => Some("기존 서재의 최신 데이터를 반영했습니다."),
            Self::Offline => Some("기존 서재가 연결되지 않아 마지막으로 확인한 서재를 열었습니다."),
            Self::Deferred => Some("기존 데이터 갱신을 보류하고 직전 서재를 열었습니다. 저장이 끝나면 F5로 다시 확인하세요."),
        }
    }
}

pub fn open_or_import() -> Result<Option<Library>> {
    let current = snapshot::current()?;
    let source = profile::source();
    let mut state = Sync::Current;
    if let Some(source) = source {
        if source.join("config.json").is_file() && source.join("library.db").is_file() {
            match from_source(&source, &profile::root(), profile::previous().as_deref(), true) {
                Ok(lib) => return Ok(Some(lib)),
                Err(e) if current.is_none() => return Err(e),
                Err(_) => state = Sync::Deferred,
            }
        } else {
            state = Sync::Offline;
        }
    }
    let Some(root) = current else { return Ok(None); };
    let mut lib = Snapshot::load(root)?;
    lib.sync = state;
    Ok(Some(lib))
}

pub fn hold(root: &Path) -> Result<Option<fs::File>> {
    let marker = root.join(".native-auto");
    if identity(&marker)?.is_none() { return Ok(None); }
    let file = fs::File::open(marker)?;
    file.try_lock_shared()?;
    Ok(Some(file))
}

// Only our cache generations are replaceable. Manual imports and directories
// with extra files are never pruned. A library or reader can pin its generation.
fn retire_copies(target: &Path, published: &Path, previous: Option<&Path>) {
    let Ok(entries) = fs::read_dir(target) else { return };
    for item in entries.flatten() {
        let path = item.path();
        if path == published || Some(path.as_path()) == previous || path.is_symlink() || !path.is_dir() { continue; }
        let Some(name) = path.file_name().and_then(|s| s.to_str()).filter(|s| s.starts_with("snapshot-auto-"))
            else { continue };
        let marker = path.join(".native-auto");
        if marker.is_symlink() || !marker.is_file() || !marker.metadata().is_ok_and(|m| m.len() <= 128)
            || fs::read(&marker).ok().as_deref() != Some(name.as_bytes()) { continue; }
        let Ok(file) = profile::open_private(&marker) else { continue };
        if file.try_lock().is_err() { continue; }
        let files = ["library.db", "preferences.json", ".native-auto"].map(|s| path.join(s));
        if files.iter().any(|p| p.is_symlink() || !p.is_file())
            || !fs::read_dir(&path).is_ok_and(|mut dir| dir.all(|e| e.is_ok_and(|v| files.contains(&v.path())))) {
            continue;
        }
        if fs::remove_file(&files[0]).is_ok() && fs::remove_file(&files[1]).is_ok() {
            drop(file);
            let _ = fs::remove_file(marker);
            let _ = fs::remove_dir(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_copy_reports_written_bytes_and_keeps_the_source_read_only() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let original = dir.path().join("original.db");
        let copy = dir.path().join("copy.db");
        let data = vec![42; 1024 * 1024 + 17];
        fs::write(&original, &data)?;
        let permissions = original.metadata()?.permissions();
        let mut read_only = permissions.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&original, read_only)?;

        let mut writes = Vec::new();
        copy_to_new_file(&original, &copy, data.len() as u64, |size| writes.push(size))?;
        assert_eq!(writes, [1024 * 1024, 17]);
        assert!(original.metadata()?.permissions().readonly());
        assert!(copy_to_new_file(&original, &copy, 1, |_| {}).is_err());
        profile::sync_staged_database(&copy)?;
        assert_eq!(fs::read(copy)?, data);
        assert_eq!(fs::read(&original)?, data);
        fs::set_permissions(original, permissions)?;
        Ok(())
    }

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

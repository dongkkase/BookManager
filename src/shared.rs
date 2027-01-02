//! The existing catalog owns shared book, list and progress data. A validated
//! snapshot is the fallback. This module never creates or migrates the source DB.
use crate::{import::{self, Sync, identity}, library::Library, profile, snapshot::{self, Snapshot}};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::Value;
use std::{fs, path::{Path, PathBuf}, sync::Arc, time::Duration};
use unicode_normalization::UnicodeNormalization;

mod progress;
mod positions;
pub(crate) mod metadata;
mod lists;
mod config;
pub(crate) use config::Services;
pub(crate) mod recents;
mod providers;
mod sharing;
pub(crate) mod voice;
mod paths;
pub(crate) use paths::{change_local_paths, undo_local_paths};
mod tree;
pub(crate) mod scan;
mod watch;
pub(crate) use watch::Revision;
pub use progress::{Progress, Update, History};
pub(crate) use progress::ProgressChanged;
pub(crate) use progress::{ReadingRecord,save_record};

pub(crate) fn progress_key(db:&Connection,path:&Path)->Result<String> {
    if let Some(found)=progress::state_path(db,path)? {return Ok(found);}
    Ok(file_key(db,path)?.unwrap_or(key(path)?))
}
pub(crate) use lists::{ListEdit, mark_metadata};

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct Shared(Arc<Binding>);

struct Binding {
    source: PathBuf,
    backup: PathBuf,
    device: Option<String>,
    #[cfg(unix)]
    file: (u64, u64),
}

fn device(db: &Connection) -> Result<Option<String>> {
    Ok(db.query_row("SELECT NULLIF(value,'') FROM library_meta WHERE key='reading_device_id'",
        [], |r| r.get(0)).optional()?.flatten())
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

// Use SQLite's live WAL and locks, including when an older app has just exited.
// An immutable URI on a live database could silently ignore committed records.
pub(crate) fn open_existing(path: &Path, write: bool) -> Result<Connection> {
    let open = |flags| -> rusqlite::Result<Connection> {
        let db = Connection::open_with_flags(path, flags
            | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.busy_timeout(Duration::from_millis(1500))?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY; PRAGMA mmap_size=0;")?;
        Ok(db)
    };
    if write { return Ok(open(OpenFlags::SQLITE_OPEN_READ_WRITE)?); }
    let read = || -> rusqlite::Result<Connection> {
        let db = open(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("PRAGMA query_only=ON; PRAGMA schema_version;")?;
        Ok(db)
    };
    let first = read();
    // Apple SQLite cannot create missing WAL sidecars on a read-only handle.
    // Let SQLite initialize them without creating, editing or checkpointing the DB.
    #[cfg(target_os = "macos")]
    if matches!(&first, Err(e) if e.sqlite_error_code() == Some(rusqlite::ErrorCode::CannotOpen)) {
        use rusqlite::config::DbConfig;
        let name = path.file_name().context("DB 파일명")?.to_string_lossy();
        let sibling = |ext: &str| identity(&path.with_file_name(format!("{name}-{ext}")));
        let files = [sibling("wal")?, sibling("shm")?];
        if sibling("journal")?.is_none() && files.iter().any(Option::is_none) {
            let guard = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
            guard.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
            guard.busy_timeout(Duration::from_millis(1500))?;
            guard.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA schema_version;")?;
            return Ok(read()?);
        }
    }
    Ok(first?)
}

fn key(path: &Path) -> Result<String> {
    ensure!(path.is_absolute() && !path.components().any(|c| c == std::path::Component::ParentDir),
        "등록된 경로를 확인해 주세요.");
    let text = path.to_str().context("경로를 읽을 수 없습니다.")?;
    ensure!(text.len() <= 131072 && !text.contains('\0'), "경로를 읽을 수 없습니다.");
    if cfg!(target_os = "macos") { Ok(text.nfd().collect()) } else { Ok(text.to_owned()) }
}

// Prefer the stored spelling. Do not join two distinct files with similar names.
pub(crate) fn file_key(db: &Connection, path: &Path) -> Result<Option<String>> {
    let normalized = key(path)?;
    let exact = path.to_str().unwrap();
    let mut find = db.prepare_cached("SELECT path FROM files WHERE path IN (?1,?2,?3) ORDER BY path=?1 DESC LIMIT 2")?;
    let matches = find.query_map(params![exact, normalized, normalized.nfc().collect::<String>()],
        |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(matches.len() < 2 || matches[0] == exact, "비슷한 도서 경로가 두 개 이상 있습니다.");
    Ok(matches.into_iter().next())
}

impl Shared {
    fn bind(source: PathBuf, backup: PathBuf) -> Result<Self> {
        let settings: Value = serde_json::from_slice(&fs::read(backup.join("preferences.json"))?)?;
        ensure!(settings["thumbnail_directory"].as_str().map(Path::new) == Some(&source.join("thumbnails")),
            "기존 서재의 연결 경로가 달라졌습니다.");
        let readonly = snapshot::open(&backup)?;
        let device = device(&readonly)?;
        #[cfg(unix)]
        let file = {
            use std::os::unix::fs::MetadataExt;
            let stat = source.join("library.db").symlink_metadata()?;
            let copy = backup.join("library.db").symlink_metadata()?;
            ensure!((stat.dev(), stat.ino()) != (copy.dev(), copy.ino()), "서재 복구본이 원본과 연결되어 있습니다.");
            (stat.dev(), stat.ino())
        };
        let bound = Self(Arc::new(Binding {
            source, backup, device,
            #[cfg(unix)]
            file,
        }));
        bound.verify_paths()?;
        Ok(bound)
    }

    fn verify_paths(&self) -> Result<()> {
        let dir = &self.0.source;
        ensure!(!dir.is_symlink() && dir.is_dir() && !self.0.backup.is_symlink()
            && self.0.backup.join("library.db").is_file() && !self.0.backup.join("library.db").is_symlink(),
            "서재 연결 또는 복구 사본을 확인하세요.");
        let db = dir.join("library.db").symlink_metadata()?;
        ensure!(db.is_file() && db.len() >= 512, "기존 서재 DB를 찾을 수 없습니다.");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!((db.dev(), db.ino()) == self.0.file, "서재 DB가 교체되었습니다. F5로 다시 연결하세요.");
        }
        for name in ["library.db-wal", "library.db-shm", "library.db-journal"] {
            identity(&dir.join(name))?;
        }
        Ok(())
    }

    fn connect(&self, write: bool) -> Result<Connection> {
        self.verify_paths()?;
        let db = open_existing(&self.0.source.join("library.db"),write)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA cache_size=-4096;")?;
        ensure!(self.0.device.is_none() || device(&db)? == self.0.device, "기존 서재 식별자가 바뀌었습니다.");
        self.verify_paths()?;
        Ok(db)
    }

    pub(crate) fn read(&self) -> Result<Connection> { self.connect(false) }

    pub(crate) fn profile_scope(&self) -> [u8;32] {
        use sha2::{Digest,Sha256};
        let mut hash=Sha256::new();
        hash.update(self.0.source.as_os_str().as_encoded_bytes());
        hash.update([0]);
        hash.update(self.0.device.as_deref().unwrap_or_default().as_bytes());
        hash.finalize().into()
    }

    pub(crate) fn data_folder(&self) -> &Path { &self.0.source }

    pub(crate) fn content_path(&self) -> Result<PathBuf> {
        self.verify_paths()?;
        Ok(self.0.source.join("content_index/content.db"))
    }

    pub(crate) fn write<T>(&self, action: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        self.write_linked(None,|tx,_|action(tx))
    }

    fn write_linked<T>(&self,root:Option<&Path>,action:impl FnOnce(&Transaction,bool)->Result<T>)->Result<T> {
        self.write_checked(root,None,action)
    }

    fn write_checked<T>(&self,root:Option<&Path>,wait:Option<Duration>,action:impl FnOnce(&Transaction,bool)->Result<T>)->Result<T> {
        let mut db = self.connect(true).context("기존 서재 DB에 접근할 수 없습니다.")?;
        if let Some(wait)=wait {db.busy_timeout(wait)?;}
        let mut guard=None;
        let mut local=false;
        if let Some(root)=root {
            profile::ensure_private(root)?;
            let reader=profile::open_private(&root.join(".annotations-lock"))?;
            reader.try_lock().context("열린 뷰어를 닫고 다시 시도하세요.")?;
            guard=Some(reader);
            local=paths::attach(&db,"reader",&root.join("Reader.sqlite"))? && paths::has(&db,"reader.storage","book")?;
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)
            .context("기존 앱에서 저장 중입니다. 잠시 후 다시 시도하세요.")?;
        let value = action(&tx,local)?;
        self.verify_paths()?;
        tx.commit()?;
        drop(guard);
        Ok(value)
    }

    fn load(&self) -> Result<Library> {
        let config = self.0.source.join("config.json");
        let before = identity(&config)?;
        let prefs = import::settings(&config, &self.0.source)?;
        let mut db = self.read()?;
        let version = self.revision()?;
        let tx = db.transaction()?;
        tx.prepare("SELECT item_id, revision, device_id, updated_at, retain_outside_library FROM reading_states LIMIT 0")?;
        tx.prepare("SELECT name_key FROM reading_lists LIMIT 0")?;
        let mut lib = Snapshot::decode_live(self.0.backup.clone(), &serde_json::to_vec(&prefs)?, &tx, Some(self))?;
        lib.registrations=scan::registry::parse(&prefs)?;
        lib.scan_states=self.states(&tx,&lib.registrations)?;
        tx.commit()?;
        ensure!(identity(&config)? == before, "기존 서재의 설정이 변경됐습니다.");
        lib.shared = Some(self.clone());
        lib.source_version = Some(version);
        lib.sync = Sync::Shared;
        Ok(lib)
    }
}

pub fn open() -> Result<Option<Library>> {
    let Some(source) = profile::source() else { return import::open_or_import(); };
    let Some(source) = source.canonicalize().ok().filter(|d| d.join("library.db").is_file()) else {
        return import::open_or_import();
    };
    let mut backup = snapshot::current()?;
    if backup.as_ref().is_none_or(|p| {
        fs::read(p.join("preferences.json")).ok().and_then(|v| serde_json::from_slice::<Value>(&v).ok())
            .is_none_or(|meta| meta["source_revision"].is_null())
    }) {
        let Some(lib) = import::open_or_import()? else { return Ok(None) };
        if matches!(lib.sync, Sync::Offline | Sync::Deferred) { return Ok(Some(lib)); }
        backup = snapshot::current()?;
    }
    let root = backup.context("서재를 연결하기 전 복구 사본이 필요합니다.")?;
    match Shared::bind(source, root.clone()).and_then(|link| link.load()) {
        Ok(lib) => Ok(Some(lib)),
        Err(error) => {
            eprintln!("기존 서재 연결 보류 · {error}");
            let mut lib = Snapshot::load(root)?;
            lib.sync = Sync::Deferred;
            Ok(Some(lib))
        }
    }
}

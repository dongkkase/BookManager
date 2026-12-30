//! A disposable, per-profile store. Never open Electron's .api_cache.db or
//! the catalogue here. All SQLite work runs on the search/image workers.
use super::{CacheKey, CAP};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Mutex, time::{Duration, Instant}};

const WEEK: i64 = 7 * 24 * 60 * 60 * 1000;
const APP_ID: i64 = 0x424D5343;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Page = 1,
    Image = 2,
}

impl Kind {
    fn budget(self) -> i64 {
        match self { Self::Page => 64 << 20, Self::Image => 192 << 20 }
    }
}

pub(super) type Id = [u8; 32];

impl CacheKey {
    pub(super) fn id(&self) -> Id {
        // No query, credential, or raw library path in the index. Include
        // the provider options and credential revision used for the request.
        let identity = serde_json::to_vec(&(
            self.scope, self.source.name(), super::type_key(self.media), &self.query,
            self.page, &self.options, self.credential_revision,
        )).expect("serializable search key");
        Sha256::digest(identity).into()
    }
}

pub(super) fn image_id(url: &str) -> Id {
    Sha256::digest(url.as_bytes()).into()
}

pub(super) struct Store {
    root: PathBuf,
    connection: Mutex<Option<Connection>>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Store {
    pub(super) fn new(root: PathBuf) -> Self {
        Self { root, connection: Mutex::new(None) }
    }

    fn connect(&self) -> Result<Connection> {
        crate::profile::ensure_private(&self.root)?;
        // /var on macOS is an alias for /private/var. Resolve the already
        // checked parent only, leaving the final file subject to NOFOLLOW.
        #[cfg(unix)]
        let root = self.root.canonicalize()?;
        #[cfg(not(unix))]
        let root = &self.root;
        let path = root.join("search-v1.sqlite3");
        let file = crate::profile::open_private(&path)?;
        let empty = file.metadata()?.len() == 0;
        let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.busy_timeout(Duration::from_millis(300))?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
        if empty {
            db.pragma_update(None, "application_id", APP_ID)?;
        }
        let id: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
        ensure!(id == APP_ID, "검색 캐시 파일 형식이 다릅니다.");
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS cache (
                 kind INTEGER NOT NULL, id BLOB NOT NULL, created INTEGER NOT NULL,
                 payload BLOB NOT NULL, size INTEGER NOT NULL, UNIQUE(kind,id)
             );
             CREATE INDEX IF NOT EXISTS age ON cache(created);
             CREATE INDEX IF NOT EXISTS sizes ON cache(kind,created,size);"
        )?;
        Ok(db)
    }

    fn access<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut guard = self.connection.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() { *guard = Some(self.connect()?); }
        f(guard.as_mut().unwrap())
    }

    pub(super) fn read(&self, kind: Kind, id: &Id) -> Option<(Vec<u8>, Instant)> {
        self.access(|db| {
            let start = Instant::now();
            let current = now();
            Ok(db.query_row(
                "SELECT payload,created FROM cache WHERE kind=?1 AND id=?2
                 AND created>?3 AND created<=?4 AND length(payload)<=?5",
                params![kind as i64, id, current - WEEK, current, CAP],
                |row| {
                    let created: i64 = row.get(1)?;
                    Ok((row.get(0)?, start + Duration::from_millis((created + WEEK - current) as u64)))
                }
            ).optional()?)
        }).ok().flatten()
    }

    pub(super) fn write(&self, kind: Kind, id: &Id, bytes: &[u8], current: impl FnOnce() -> bool) {
        if bytes.is_empty() || bytes.len() > CAP { return; }
        // Purge takes this same gate before advancing the in-memory generation.
        // A request started before a purge cannot repopulate the emptied store.
        let _ = self.access(|db| {
            if !current() { return Ok(()); }
            Self::insert(db,kind,id,bytes,now(),kind.budget())
        });
    }

    fn insert(db: &mut Connection, kind: Kind, id: &Id, bytes: &[u8], time: i64, budget: i64) -> Result<()> {
        let tx = db.transaction()?;
        let kind = kind as i64;
        tx.execute("DELETE FROM cache WHERE created<=?1 OR created>?2", params![time - WEEK, time])?;
        tx.execute("INSERT OR REPLACE INTO cache(kind,id,created,payload,size) VALUES(?1,?2,?3,?4,?5)",
            params![kind,id,time,bytes,bytes.len()])?;
        // Summing the covering index avoids visiting the BLOB pages on every insertion.
        let (used, count): (i64, i64) = tx.query_row(
            "SELECT sum(size),count(*) FROM cache WHERE kind=?1", [kind], |row| Ok((row.get(0)?, row.get(1)?))
        )?;
        if used > budget || count > 4096 {
            tx.execute(
                "DELETE FROM cache WHERE rowid IN (
                    SELECT rowid FROM (
                        SELECT rowid, SUM(size) OVER (ORDER BY created DESC,rowid DESC) used,
                               ROW_NUMBER() OVER (ORDER BY created DESC,rowid DESC) n
                        FROM cache WHERE kind=?1
                    ) WHERE used>?2 OR n>4096
                )", params![kind,budget])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn purge(&self, invalidate: impl FnOnce()) -> Result<()> {
        let mut guard = self.connection.lock().unwrap_or_else(|e| e.into_inner());
        invalidate();
        if guard.is_none() {
            if !self.root.join("search-v1.sqlite3").try_exists()? { return Ok(()); }
            *guard = Some(self.connect()?);
        }
        guard.as_ref().unwrap().execute_batch("DELETE FROM cache; VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{ALL, Access, Hit, Provider::*, http::{Client, check::Mock}, tests::reply};
    use crate::publication::metadata::Media;
    use super::super::{Cache, fetch, thumbnail_with};
    use serde_json::json;
    use std::{path::Path, sync::{Arc, atomic::AtomicBool}};

    fn pool(path: &Path) -> Mutex<Cache> {
        Mutex::new(Cache {
            store: Some(Arc::new(Store::new(path.join("cache")))), ..Default::default()
        })
    }

    #[test]
    fn reopens_pages_for_all_providers_without_storing_the_key_or_the_search_term() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut access = Access::read(&json!({"api_keys":{
            "yes24":"yes","vine":"key","hardcover":"Bearer book","google":"never-store-credential"
        }}));
        let cancel = AtomicBool::new(false);
        let offline = Mock(|_| anyhow::bail!("request after reopen"));
        let never_store = "never store this search";
        let media = |p| match p {
            Audible | AudNexus | Libro => Media::Audio,
            Amazon => Media::Book,
            _ => Media::Comic,
        };
        let mut saved = Vec::new();
        {
            let first = pool(dir.path());
            let client = Client { access: &access, cancel: &cancel, transport: &Mock(reply) };
            for p in ALL {
                let result = fetch(&first, &client, p, media(p), never_store, 1)?;
                assert!(!result.items.is_empty(), "{p:?}");
                saved.push(serde_json::to_vec(&result)?);
            }
        }
        let bytes = std::fs::read(dir.path().join("cache/search-v1.sqlite3"))?;
        for term in [never_store, "never-store-credential", "Bearer book"] {
            assert!(!bytes.windows(term.len()).any(|w| w == term.as_bytes()));
        }
        let again = pool(dir.path());
        let client = Client { access: &access, cancel: &cancel, transport: &offline };
        for (p, original) in ALL.into_iter().zip(saved) {
            let result = fetch(&again, &client, p, media(p), never_store, 1)
                .unwrap_or_else(|err| panic!("{p:?} not restored: {err}"));
            assert_eq!(serde_json::to_vec(&result)?, original, "{p:?}");
        }
        assert!(fetch(&again, &client, Google, Media::Comic, never_store, 2).is_err());
        access.scope[0] = 1;
        let client = Client { access: &access, cancel: &cancel, transport: &offline };
        assert!(fetch(&again, &client, OpenLibrary, Media::Comic, never_store, 1).is_err());
        let other = Access::read(&json!({"api_keys":{"google":"changed"}}));
        let client = Client { access: &other, cancel: &cancel, transport: &offline };
        assert!(fetch(&again, &client, Google, Media::Comic, never_store, 1).is_err());
        assert!(fetch(&again, &client, Hardcover, Media::Comic, never_store, 1).is_err());
        Ok(())
    }

    #[test]
    fn retries_empty_results_and_does_not_store_a_page_that_completed_after_purge() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let pool = pool(dir.path());
        let access = Access::read(&serde_json::Value::Null);
        let cancel = AtomicBool::new(false);
        let empty = Mock(|_| Ok(r#"{"docs":[]}"#.into()));
        let client = Client { access: &access, cancel: &cancel, transport: &empty };
        let query = |c: &Client| fetch(&pool, c, OpenLibrary, Media::Book, "바다", 1);
        assert!(query(&client)?.items.is_empty());
        let db = pool.lock().unwrap().store.clone().unwrap();
        let late = Mock(|request| {
            db.purge(|| pool.lock().unwrap().clear())?;
            reply(request)
        });
        let pending = Client { transport: &late, ..client };
        assert_eq!(query(&pending)?.items.len(), 1);
        assert!(query(&client)?.items.is_empty());
        let fresh = Client { transport: &Mock(reply), ..client };
        assert_eq!(query(&fresh)?.items.len(), 1);
        assert_eq!(query(&client)?.items.len(), 1);
        Ok(())
    }

    #[test]
    fn keeps_separate_limits_and_does_not_extend_seven_days_on_read() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Store::new(dir.path().join("cache"));
        let id = [1; 32];
        let other = [2; 32];
        let image = Kind::Image;
        let page = Kind::Page;
        db.access(|db| {
            let start = now() - WEEK + 15_000;
            Store::insert(db, image, &id, b"ABC", start, 3)?;
            Store::insert(db, page, &id, b"123", start, 4)?;
            Store::insert(db, page, &other, b"456", start, 4)
        })?;
        assert!(db.read(page, &id).is_none());
        assert_eq!(db.read(page, &other).unwrap().0, b"456");
        let (value, expires) = db.read(image, &id).unwrap();
        assert_eq!(value, b"ABC");
        assert!(expires <= Instant::now() + Duration::from_secs(15));
        db.access(|db| {
            db.execute("UPDATE cache SET created=?1", [now() - WEEK])?;
            Ok(())
        })?;
        assert!(db.read(image, &id).is_none());
        assert!(db.read(page, &other).is_none());
        db.write(image, &id, b"old", || false);
        assert!(db.read(image, &id).is_none());
        Ok(())
    }

    #[test]
    fn covers_survive_restart_but_not_a_purge_or_an_abandoned_request() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut hit = Hit::new(OpenLibrary, "표지");
        hit.cover("https://covers.openlibrary.org/b/id/41.jpg");
        let cancel = AtomicBool::new(false);
        let bytes = include_bytes!("../../../assets/app.png");
        let first = pool(dir.path());
        let db = first.lock().unwrap().store.clone().unwrap();
        let id = image_id(&hit.covers[0]);
        db.write(Kind::Image, &id, b"broken image", || true);
        assert!(thumbnail_with(&first, &hit, &cancel, |_| Some(bytes.to_vec())).is_some());
        drop(first);
        drop(db);
        let again = pool(dir.path());
        assert!(thumbnail_with(&again, &hit, &cancel, |_| None).is_some());
        let db = again.lock().unwrap().store.clone().unwrap();
        db.purge(|| again.lock().unwrap().clear())?;
        assert!(thumbnail_with(&again, &hit, &cancel, |_| None).is_none());
        assert!(thumbnail_with(&again, &hit, &cancel, |_| {
            db.purge(|| again.lock().unwrap().clear()).unwrap();
            Some(bytes.to_vec())
        }).is_some());
        assert!(thumbnail_with(&again, &hit, &cancel, |_| None).is_none());
        assert!(db.read(Kind::Image, &id).is_none());
        Ok(())
    }

    #[test]
    fn leaves_unrelated_databases_untouched_on_read_write_and_purge() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("cache");
        crate::profile::ensure_private(&root)?;
        let path = root.join("search-v1.sqlite3");
        Connection::open(&path)?.execute_batch("CREATE TABLE unrelated(id);")?;
        let before = std::fs::read(&path)?;
        let store = Store::new(root);
        let id = [0; 32];
        assert!(store.read(Kind::Page, &id).is_none());
        store.write(Kind::Page, &id, b"ignored", || true);
        assert!(store.purge(|| {}).is_err());
        assert_eq!(before, std::fs::read(path)?);
        Ok(())
    }
}

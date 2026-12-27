//! A hidden recent item keeps its last position. A reset explicitly replaces it.
use super::*;
use crate::shared::Update;
pub(crate) use super::positions::Changes;
use rusqlite::{OptionalExtension, TransactionBehavior};
use serde_json::json;
use std::path::PathBuf;
use unicode_normalization::UnicodeNormalization;

fn remember(db: &mut Connection, items: &[(String, i64)], stamp: &str) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS hidden_positions (
        item_id TEXT PRIMARY KEY, revision INTEGER NOT NULL, dismissed TEXT NOT NULL
    )")?;
    {
        let mut put = tx.prepare("INSERT INTO hidden_positions VALUES(?1,?2,?3)
            ON CONFLICT(item_id) DO UPDATE SET revision=excluded.revision,dismissed=excluded.dismissed")?;
        for (id, revision) in items {
            put.execute(params![id, revision.checked_add(1), stamp])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn keep(items: &[(String, i64)], stamp: &str) -> Result<()> {
    remember(&mut connect()?, items, stamp)
}

fn lookup(db: &Connection, id: &str, revision: i64) -> Option<String> {
    db.query_row("SELECT dismissed FROM hidden_positions WHERE item_id=?1 AND revision=?2",
        params![id, revision], |r| r.get::<_, String>(0)).ok().filter(|stamp| !stamp.is_empty())
}

pub(crate) fn retained(id: &str, revision: i64) -> Option<String> {
    let root = profile();
    let path = root.join("Reader.sqlite");
    if !path.is_file() || root.is_symlink() || path.is_symlink() { return None; }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;").ok()?;
    lookup(&db, id, revision)
}

#[derive(PartialEq)]
pub(crate) struct History(Vec<(String, i64, Option<String>)>);

fn visible(db: &Connection) -> Result<History> {
    let mut query = db.prepare("SELECT book,updated,CAST(json_extract(json,'$.updatedAt') AS TEXT) FROM storage WHERE book<>'' AND field='state'
        AND coalesce(json_extract(json,'$.hiddenRecent'),0)=0 ORDER BY book")?;
    Ok(History(query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?))
}

pub(crate) fn history() -> Result<History> {
    visible(&connect()?)
}

impl History {
    pub(crate) fn count(&self) -> usize { self.0.len() }

    pub(crate) fn clear(self) -> Result<usize> {
        let lock = annotation_lock()?;
        lock.try_lock().map_err(|_| anyhow::anyhow!("열린 책과 오디오북을 닫은 뒤 다시 시도하세요."))?;
        clear(&mut connect()?, self)
    }
}

fn clear(db: &mut Connection, expected: History) -> Result<usize> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure!(visible(&tx)? == expected, "독서 이력이 바뀌었습니다. 내역을 다시 확인해 주세요.");
    let changed = tx.execute("UPDATE storage SET json=json_set(json,'$.hiddenRecent',json('true'))
        WHERE book<>'' AND field='state' AND coalesce(json_extract(json,'$.hiddenRecent'),0)=0", [])?;
    ensure!(changed == expected.count(), "처리할 수 없는 기록이 있습니다.");
    tx.commit()?;
    Ok(changed)
}

pub(crate) struct Target {
    pub id: usize,
    pub path: PathBuf,
    pub pages: u32,
    pub duration: f64,
}

pub(crate) fn change(targets: &[Target], action: Update) -> Result<Changes> {
    let lock = annotation_lock()?;
    lock.try_lock_shared().map_err(|_| anyhow::anyhow!("주석을 가져오는 중입니다. 잠시 후 다시 시도하세요."))?;
    update(&mut connect()?, targets, action)
}

fn update(db: &mut Connection, targets: &[Target], action: Update) -> Result<Changes> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let now = Local::now();
    let mut changes = Changes::default();
    let day = now.date_naive().to_string();
    let mut completions = 0;
    for target in targets {
        let key = target.path.to_string_lossy().nfd().collect::<String>();
        if action == Update::Forget {
            if tx.execute("UPDATE storage SET json=json_set(json,'$.hiddenRecent',json('true'))
                WHERE book=?1 AND field='state'", [&key])? == 1 {
                changes.hide(target.id);
            }
            continue;
        }
        let previous: Option<(String, i64)> = tx.query_row("SELECT json,updated FROM storage WHERE book=?1 AND field='state'",
            [&key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let old: Value = serde_json::from_str(previous.as_ref().map_or("{}", |v| &v.0))?;
        let done = action == Update::Read;
        let fraction = if done { 1. } else { 0. };
        let mut value = json!({
            "completed":done, "unread":!done, "updatedAt":now.timestamp_millis(),
            "scrollPercent":fraction * 100., "locator":{"kind":"normalized","normalizedPosition":fraction}
        });
        if crate::audio::supports(&target.path) {
            let duration = old["durationSeconds"].as_f64().filter(|d| *d > 0.).unwrap_or(target.duration);
            let position = duration * fraction;
            value["durationSeconds"] = json!(duration);
            value["positionSeconds"] = json!(position);
            value["locator"] = json!({"kind":"audio-time","positionSeconds":position});
            for k in ["volume", "speed", "playbackRate", "bookmark"] {
                if let Some(v) = old.get(k) { value[k] = v.clone(); }
            }
        } else {
            let pages = old["pageCount"].as_u64().filter(|n| *n > 0).unwrap_or(u64::from(target.pages));
            value["pageCount"] = json!(pages);
            value["pageIndex"] = json!(if done { pages.saturating_sub(1) } else { 0 });
        }
        // Manual status changes keep the last reading date and the activity log.
        let updated = previous.map_or(now.timestamp_millis(), |v| v.1);
        tx.execute("INSERT INTO storage(book,field,json,updated) VALUES(?1,'state',?2,?3)
            ON CONFLICT(book,field) DO UPDATE SET json=excluded.json", params![key, value.to_string(), updated])?;
        changes.record(target.id, updated, &value);
        if done {
            completions += tx.execute("INSERT OR IGNORE INTO completed(book,date) VALUES(?1,?2)", params![key, day])?;
        }
    }
    tx.commit()?;
    changes.completed = (completions > 0).then_some((day, completions));
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dismissed_position_matches_one_revision_only() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        remember(&mut db, &[("id".to_string(), 6)], "now")?;
        assert_eq!(lookup(&db, "id", 7).as_deref(), Some("now"));
        assert_eq!(lookup(&db, "id", 6), None);
        assert_eq!(lookup(&db, "id", 8), None);
        assert_eq!(lookup(&db, "other", 7), None);
        Ok(())
    }

    #[test]
    fn hide_and_reset_are_distinct_and_clearing_rechecks_changes() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE storage(book TEXT,field TEXT,json TEXT,updated INTEGER,PRIMARY KEY(book,field));
            CREATE TABLE completed(book TEXT PRIMARY KEY,date TEXT);
            INSERT INTO storage VALUES('a.mp3','state','{\"positionSeconds\":45,\"durationSeconds\":180,\"playbackRate\":1.5}',1),
            ('a.mp3','audio-bookmarks','[12,34]',2),('b.pdf','state','{\"pageIndex\":18,\"pageCount\":90}',3);")?;
        let targets = [
            Target { id: 0, path: "a.mp3".into(), pages: 0, duration: 0. },
            Target { id: 1, path: "b.pdf".into(), pages: 0, duration: 0. },
        ];
        let read = |db: &Connection, key: &str| -> Result<Value> {
            let raw: String = db.query_row("SELECT json FROM storage WHERE book=? AND field='state'", [key], |r| r.get(0))?;
            Ok(serde_json::from_str(&raw)?)
        };
        let before = visible(&db)?;
        update(&mut db, &targets[..1], Update::Forget)?;
        assert_eq!(read(&db, "a.mp3")?["positionSeconds"], 45);
        assert_eq!(visible(&db)?.count(), 1);
        assert!(clear(&mut db, before).is_err());
        let all = visible(&db)?;
        assert_eq!(clear(&mut db, all)?, 1);
        assert_eq!(read(&db, "b.pdf")?["pageIndex"], 18);
        update(&mut db, &targets, Update::Read)?;
        assert_eq!(read(&db, "a.mp3")?["positionSeconds"], 180.);
        assert_eq!(read(&db, "b.pdf")?["pageIndex"], 89);
        assert_eq!(visible(&db)?.count(), 2);
        update(&mut db, &targets, Update::Reset)?;
        assert_eq!(read(&db, "b.pdf")?["pageIndex"], 0);
        assert_eq!(read(&db, "a.mp3")?["playbackRate"], 1.5);
        assert_eq!(db.query_row("SELECT json FROM storage WHERE field='audio-bookmarks'", [], |r| r.get::<_,String>(0))?, "[12,34]");
        assert_eq!(db.query_row("SELECT count(*) FROM completed", [], |r| r.get::<_,usize>(0))?, 2);
        Ok(())
    }
}

//! Keep viewer-specific data local. A linked book commits its shared state to the existing catalog.
use super::{Session,Preferences,Mark};
use anyhow::{Result,ensure};
use serde_json::Value;
use std::path::Path;
use crate::library::{Library, Note};
use crate::snapshot::profile;
use chrono::Local;
use rusqlite::{Connection, OptionalExtension, params};

pub(super) fn annotation_lock() -> Result<std::fs::File> {
    let dir = profile();
    crate::profile::ensure_private(&dir)?;
    crate::profile::open_private(&dir.join(".annotations-lock"))
}

pub(super) fn connect() -> Result<Connection> {
    let dir = profile();
    crate::profile::ensure_private(&dir)?;
    let path = dir.join("Reader.sqlite");
    ensure!(!dir.is_symlink() && !path.is_symlink(), "invalid reader profile");
    crate::profile::open_private(&path)?;
    let db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF;
         PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS storage (
             book TEXT NOT NULL, field TEXT NOT NULL, json TEXT NOT NULL,
             updated INTEGER NOT NULL, PRIMARY KEY(book,field)
         );
         CREATE TABLE IF NOT EXISTS completed (
             book TEXT PRIMARY KEY, date TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS activity (
             date TEXT NOT NULL, book TEXT NOT NULL, seconds REAL NOT NULL,
             PRIMARY KEY(date,book)
         );")?;
    Ok(db)
}

pub fn restore(session:&mut Session)->Result<()> {
    let db=connect()?;
    let mut q=db.prepare("SELECT field,json FROM storage WHERE book=?1 OR (book='' AND field=?2)")?;
    let mut rows=q.query(params![session.key(),format!("prefs:{}",session.kind)])?;
    while let Some(row)=rows.next()? {
        let json=row.get_ref(1)?.as_str()?;
        match row.get_ref(0)?.as_str()? {
            "state"=>session.resume=serde_json::from_str(json)?,
            "bookmarks"=>session.marks=serde_json::from_str(json)?,
            "highlights"=>session.highlights=serde_json::from_str(json)?,
            _=>session.prefs=serde_json::from_str(json).unwrap_or_default(),
        }
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct Record {
    pub state:Value,
    pub prefs:Preferences,
    pub marks:Vec<Mark>,
    pub highlights:Vec<Mark>,
    pub elapsed:f64,
}

fn write(db:&mut Connection,book:&str,kind:&str,record:Record, progress:Option<&mut crate::shared::Progress>)->Result<()> {
    let linked = progress.is_some();
    let remote = progress.map(|p| p.save(kind, &record.state, record.elapsed)).transpose();
    let prefs=format!("prefs:{kind}");
    save_fields(db, book, &record.state, record.elapsed, linked, &[
        (book,"bookmarks",serde_json::to_string(&record.marks)?),
        (book,"highlights",serde_json::to_string(&record.highlights)?),
        ("",prefs.as_str(),serde_json::to_string(&record.prefs)?),
    ])?;
    remote.map(|_| ())
}

pub fn audio_resume(book: &str) -> Result<Option<Value>> {
    let db = connect()?;
    let state: Option<String> = db.query_row("SELECT json FROM storage WHERE book=?1 AND field='state'",
        [book], |r| r.get(0)).optional()?;
    Ok(state.map(|v| serde_json::from_str(&v)).transpose()?)
}

pub fn audio_save(book: &str, state: &Value, elapsed: f64, progress: Option<&mut crate::shared::Progress>) -> Result<()> {
    let linked = progress.is_some();
    let remote = progress.map(|p| p.save("audio", state, elapsed)).transpose();
    save_fields(&mut connect()?, book, state, elapsed, linked, &[])?;
    remote?;
    super::VERSION.fetch_add(1, std::sync::atomic::Ordering::Release);
    Ok(())
}

fn save_fields(db: &mut Connection, book: &str, state: &Value, elapsed: f64, linked: bool, fields: &[(&str, &str, String)]) -> Result<()> {
    let tx=db.transaction()?;
    let timestamp=Local::now();
    let date=timestamp.date_naive().to_string();
    let resume = (book, "state", state.to_string());
    for (key,field,json) in std::iter::once(&resume).chain(fields) {
        ensure!(json.len()<=8*1024*1024,"저장할 독서 기록이 너무 큽니다.");
        tx.execute(
            "INSERT INTO storage(book,field,json,updated) VALUES (?1,?2,?3,?4)
             ON CONFLICT(book,field) DO UPDATE SET json=excluded.json,updated=excluded.updated",
            params![key,field,json,timestamp.timestamp_millis()])?;
    }
    if !linked && state["completed"].as_bool()==Some(true) {
        tx.execute("INSERT OR IGNORE INTO completed (book,date) VALUES (?1,?2)",params![book,date])?;
    }
    if !linked && elapsed>0. {
        tx.execute(
            "INSERT INTO activity(date,book,seconds) VALUES (?1,?2,?3)
             ON CONFLICT(date,book) DO UPDATE SET seconds=seconds+excluded.seconds",
            params![date,book,elapsed.min(60.)])?;
    }
    tx.commit()?;
    Ok(())
}

// The UI never waits on SQLite during a turn. Flush only when leaving the book.
pub(super) struct Writer {
    channel:Option<crossbeam_channel::Sender<Record>>,
    handle:Option<std::thread::JoinHandle<()>>,
    pub failed:std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Writer {
    pub fn new(session:&Session)->Self {
        use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
        let (tx,rx)=crossbeam_channel::unbounded();
        let book=session.key();
        let kind=session.kind;
        let mut progress = session.progress.clone();
        let failed=Arc::new(AtomicBool::new(false));
        let flag=failed.clone();
        let handle=std::thread::spawn(move ||{
            let Ok(mut db)=connect() else {flag.store(true,Ordering::Relaxed);return;};
            while let Ok(record)=rx.recv() {
                if write(&mut db,&book,kind,record,progress.as_mut()).is_err() {
                    flag.store(true,Ordering::Relaxed);
                } else {
                    super::VERSION.fetch_add(1, Ordering::Release);
                }
            }
        });
        Self{channel:Some(tx),handle:Some(handle),failed}
    }

    pub fn save(&self,record:Record) {
        if let Some(tx)=&self.channel {let _=tx.send(record);}
    }

    pub fn finish(&mut self) {
        self.channel.take();
        if let Some(worker)=self.handle.take(){let _=worker.join();}
    }
}

impl Drop for Writer {
    fn drop(&mut self) {self.finish();}
}

pub fn refresh(lib: &mut Library) -> Result<()> {
    crate::snapshot::Snapshot::reload_progress(lib)?;
    apply(lib)
}

pub fn apply(lib: &mut Library) -> Result<()> {
    if !lib.local || !profile().join("Reader.sqlite").is_file() {
        return Ok(());
    }
    let root = profile();
    let path = root.join("Reader.sqlite");
    ensure!(!root.is_symlink() && !path.is_symlink(), "invalid reader profile");
    // Retain committed WAL entries from an open reader. A clean, checkpointed copy
    // can be inspected without creating even transient SQLite journal files.
    let db = if root.join("Reader.sqlite-wal").metadata().is_ok_and(|m| m.len() > 0) {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
        db
    } else {
        crate::snapshot::open_immutable(&path)?
    };
    let mut query = db.prepare("SELECT book,field,json,updated FROM storage WHERE book<>'' ORDER BY updated")?;
    let mut rows = query.query([])?;
    lib.notes.clear();
    for b in &mut lib.books {
        b.marks = 0;
    }
    while let Some(row) = rows.next()? {
        let Some(id) = lib.lookup(Path::new(row.get_ref(0)?.as_str()?)) else { continue };
        let b = &mut lib.books[id];
        let v: Value = serde_json::from_str(row.get_ref(2)?.as_str()?).unwrap_or_default();
        match row.get_ref(1)?.as_str()? {
            "state" if lib.shared.is_none() => {
                let count = v["pageCount"].as_u64().unwrap_or_default();
                if let Some(seconds) = v["positionSeconds"].as_f64() {
                    let duration = v["durationSeconds"].as_f64().unwrap_or_default();
                    b.percent = if v["completed"] == true { 100 }
                        else { (seconds * 100. / duration.max(1.)).round().clamp(1., 99.) as u8 };
                    lib.activity.positions.insert(id, format!("{} / {}", crate::audio::clock(seconds), crate::audio::clock(duration)));
                } else if count == 0 {
                    continue;
                } else {
                    let page = v["pageIndex"].as_u64().unwrap_or_default().min(count - 1);
                    b.pages = count.min(u32::MAX as u64) as u32;
                    lib.activity.positions.insert(id, format!("{} / {}p", page + 1, count));
                    b.percent = if v["completed"] == true || (v["completed"].is_null() && page + 1 == count) { 100 }
                        else { ((page + 1) as f64 * 100. / count as f64).round().clamp(1., 99.) as u8 };
                }
                lib.recent.retain(|&i| i != id);
                lib.recent.insert(0, id);
                lib.activity.dates[0].insert(id,row.get(3)?);
                lib.reading.retain(|&i| i != id);
                lib.finished.retain(|&i| i != id);
                if b.percent == 100 {
                    lib.finished.insert(0, id);
                } else {
                    lib.reading.insert(0, id);
                }
            }
            field @ ("highlights" | "bookmarks") => {
                if let Some(items) = v.as_array() {
                    b.marks = b.marks.saturating_add(items.len().min(255) as u8);
                    for item in items {
                        let Some(text) = ["text", "quote", "label", "note"].iter().find_map(|k| item[*k].as_str())
                            else { continue };
                        let created_at = item["createdAt"].as_str().unwrap_or("").to_owned();
                        let date = if created_at.as_bytes().get(10) == Some(&b'T') {
                            created_at.chars().take(10).collect()
                        } else { created_at.clone() };
                        lib.notes.push((id, Note {
                            text: text.to_owned(),
                            page: item["pageIndex"].as_u64().unwrap_or_default().min(999999) as u32 + 1,
                            date, created_at, bookmark: field == "bookmarks",
                        }));
                    }
                }
            }
            _ => {}
        }
    }
    lib.notes.reverse();
    lib.activity.checking = false;
    lib.activity.resume = None;
    // Older preview profiles stored positions before the daily activity tables existed.
    // Inspecting such a profile must not run a schema migration.
    if lib.shared.is_some() || !db.table_exists(None, "activity")? { return Ok(()); }
    let mut local = std::collections::HashMap::<String, Vec<(usize, f64)>>::new();
    let mut query = db.prepare("SELECT date,book,seconds FROM activity")?;
    let mut active = query.query([])?;
    while let Some(r) = active.next()? {
        if let Some(id) = lib.lookup(Path::new(r.get_ref(1)?.as_str()?)) {
            local.entry(r.get(0)?).or_default().push((id, r.get(2)?));
        }
    }
    lib.activity.local_days = local.iter().map(|(day, items)| {
        (day.clone(), items.iter().map(|item| item.1).sum())
    }).collect();
    lib.activity.local_daily = local;
    lib.activity.local_completed.clear();
    if db.table_exists(None, "completed")? {
        let mut query = db.prepare("SELECT date,book FROM completed")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            if lib.lookup(Path::new(row.get_ref(1)?.as_str()?)).is_some() {
                *lib.activity.local_completed.entry(row.get(0)?).or_default() += 1;
            }
        }
    }
    Ok(())
}

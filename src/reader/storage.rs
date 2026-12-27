//! Keep viewer-specific data local. A linked book commits its shared state to the existing catalog.
use super::{Session,Preferences,Mark,Arc};
use anyhow::{Result,ensure};
use serde_json::Value;
use std::path::Path;
use crate::library::{Library, Note};
use crate::snapshot::{Position, profile};
use chrono::Local;
use rusqlite::{Connection, params};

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

const PENDING:&str="shared-pending-v1";

pub fn restore(session:&mut Session)->Result<(Value,Option<String>)> {
    let mut archived=Value::Null;
    let mut pending=None;
    let db=connect()?;
    let mut q=db.prepare("SELECT field,json FROM storage WHERE book=?1 OR (book='' AND field=?2)")?;
    let mut rows=q.query(params![session.key(),format!("prefs:{}",session.kind)])?;
    while let Some(row)=rows.next()? {
        let json=row.get_ref(1)?.as_str()?;
        match row.get_ref(0)?.as_str()? {
            "state"=>session.resume=serde_json::from_str(json)?,
            "bookmarks"=>session.marks=serde_json::from_str(json)?,
            "highlights"=>session.highlights=serde_json::from_str(json)?,
            "comic-flow" if session.kind=="comic"=>session.singles=Arc::new(serde_json::from_str(json).unwrap_or_default()),
            "legacy-position"=>archived=serde_json::from_str(json).unwrap_or_default(),
            PENDING if session.shared.is_some() && json.len()<=8*1024*1024=>pending=Some(json.to_owned()),
            key if key.starts_with("prefs:")=>session.prefs=serde_json::from_str(json).unwrap_or_default(),
            _=>{}
        }
    }
    Ok((archived,pending))
}

#[derive(Clone)]
pub(super) struct Record {
    pub state:Value,
    pub singles:Arc<std::collections::HashSet<String>>,
    pub prefs:Preferences,
    pub marks:Vec<Mark>,
    pub highlights:Vec<Mark>,
    pub elapsed:f64,
}

fn write(db:&mut Connection,book:&str,kind:&str,record:Record, saved: &mut [Vec<Mark>;2], progress:Option<&crate::shared::Progress>)->Result<()> {
    let linked = progress.is_some();
    let prefs=format!("prefs:{kind}");
    let mut fields = vec![("",prefs.as_str(),serde_json::to_string(&record.prefs)?)];
    if let Some(raw)=progress.and_then(crate::shared::Progress::checkpoint) {
        fields.push((book,PENDING,raw.to_owned()));
    }
    if kind=="comic" {
        let mut names=record.singles.iter().collect::<Vec<_>>();
        names.sort_unstable();
        fields.push((book,"comic-flow",serde_json::to_string(&names)?));
    }
    // Opening a book must not change an annotation's revision just because a
    // previous build serialized its keys in a different order.
    let changed = [record.marks,record.highlights];
    for (i, name) in ["bookmarks","highlights"].into_iter().enumerate() {
        if saved[i]!=changed[i] {
            fields.push((book,name,serde_json::to_string(&changed[i])?));
        }
    }
    let mut archive = Vec::new();
    if saved[1].len()>=super::annotations::LIMIT && changed[1].len()==super::annotations::LIMIT && saved[1]!=changed[1] {
        let mut kept:Vec<_>=changed[1].iter().collect();
        for item in &saved[1] {
            if let Some(index)=kept.iter().position(|m| m.source_id==item.source_id && m.created_at==item.created_at
                && m.text==item.text && m.color==item.color && m.marker_color==item.marker_color) {
                kept.swap_remove(index);
            } else {
                archive.push(serde_json::to_string(item)?);
            }
        }
    }
    save_fields(db,book,&record.state,record.elapsed,linked,&fields,&archive)?;
    *saved=changed;
    Ok(())
}

pub fn audio_resume(book:&str)->Result<(std::fs::File,crate::audio::state::Saved)> {
    let lock=annotation_lock()?;
    lock.try_lock_shared().map_err(|_|anyhow::anyhow!("독서 기록을 가져오는 중입니다. 잠시 후 다시 시도하세요."))?;
    let db=connect()?;
    let mut saved=crate::audio::state::Saved::default();
    let mut query=db.prepare("SELECT field,json FROM storage WHERE
        (book=?1 AND field IN ('state','legacy-position','audio-bookmarks')) OR (book='' AND field='prefs:audio')")?;
    let mut rows=query.query([book])?;
    while let Some(row)=rows.next()? {
        let json=row.get_ref(1)?.as_str()?;
        match row.get_ref(0)?.as_str()? {
            "state"=>saved.local=serde_json::from_str(json)?,
            "legacy-position"=>saved.imported=serde_json::from_str(json)?,
            "audio-bookmarks"=>saved.marks=Some(serde_json::from_str(json)?),
            "prefs:audio"=>saved.prefs=serde_json::from_str(json)?,
            _=>{}
        }
    }
    Ok((lock,saved))
}

pub fn audio_options(book:&str,prefs:&Value,marks:&[f64])->Result<()> {
    let mut db=connect()?;
    let tx=db.transaction()?;
    for (key,field,json) in [("","prefs:audio",prefs.to_string()),(book,"audio-bookmarks",serde_json::to_string(marks)?)] {
        tx.execute("INSERT INTO storage(book,field,json,updated) VALUES(?1,?2,?3,?4)
            ON CONFLICT(book,field) DO UPDATE SET json=excluded.json,updated=excluded.updated
            WHERE storage.json<>excluded.json",params![key,field,json,Local::now().timestamp_millis()])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn audio_save(book:&str,state:&Value,elapsed:f64,progress:Option<&mut crate::shared::Progress>)->Result<()> {
    let linked=progress.is_some();
    if let Some(p)=progress {p.save("audio",state,elapsed)?;}
    else {save_fields(&mut connect()?,book,state,elapsed,false,&[],&[])?;}
    super::VERSION.fetch_add(1,std::sync::atomic::Ordering::Release);
    if linked {save_fields(&mut connect()?,book,state,0.,true,&[],&[])?;}
    Ok(())
}

fn save_fields(db: &mut Connection, book: &str, state: &Value, elapsed: f64, linked: bool, fields: &[(&str, &str, String)], archive: &[String]) -> Result<()> {
    let tx=db.transaction()?;
    let timestamp=Local::now();
    let date=timestamp.date_naive().to_string();
    if !archive.is_empty() {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS archived_highlights(book TEXT,updated INTEGER,json TEXT)")?;
        for json in archive {
            tx.execute("INSERT INTO archived_highlights VALUES(?1,?2,?3)",params![book,timestamp.timestamp_millis(),json])?;
        }
    }
    let resume = (book, "state", state.to_string());
    for (key,field,json) in std::iter::once(&resume).chain(fields) {
        ensure!(json.len()<=8*1024*1024,"저장할 독서 기록이 너무 큽니다.");
        tx.execute(
            "INSERT INTO storage(book,field,json,updated) VALUES (?1,?2,?3,?4)
             ON CONFLICT(book,field) DO UPDATE SET json=excluded.json,updated=excluded.updated
             WHERE storage.field='state' OR storage.json<>excluded.json",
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

enum WriteTask {
    Save(Box<Record>),
    Delete(Origin,bool,crossbeam_channel::Sender<Result<()>>),
}

// Page turns enqueue snapshots. An explicit note removal has to be ordered
// after pending snapshots and acknowledged before showing it as removed.
pub(super) struct Writer {
    channel:Option<crossbeam_channel::Sender<WriteTask>>,
    handle:Option<std::thread::JoinHandle<()>>,
    status:Arc<std::sync::atomic::AtomicU8>,
    pub changes:async_channel::Receiver<()>,
}

const OK:u8=0;
const WAITING:u8=1;
const CHANGED:u8=2;
const FAILED:u8=3;

fn save_error(error:&anyhow::Error)->u8 {
    if error.is::<crate::shared::ProgressChanged>() {CHANGED} else {FAILED}
}

impl Writer {
    pub fn save_status(&self)->(bool,bool) {
        let status=self.status.load(std::sync::atomic::Ordering::Acquire);
        (status==WAITING,matches!(status,CHANGED|FAILED))
    }

    pub fn notice(&self)->Option<&'static str> {
        match self.status.load(std::sync::atomic::Ordering::Acquire) {
            WAITING=>Some("서재가 사용 중입니다. 독서 기록 저장을 다시 시도합니다."),
            CHANGED=>Some("독서 기록이 변경되었습니다. 책을 다시 열어 주세요."),
            FAILED=>Some("독서 기록 저장 실패"),
            _=>None,
        }
    }

    pub fn new(session:&Session)->Self {
        use std::sync::atomic::{AtomicU8,Ordering};
        use std::time::{Duration,Instant};
        use crossbeam_channel::RecvTimeoutError;
        let status=Arc::new(AtomicU8::new(OK));
        let (changed,changes)=async_channel::bounded(1);
        if session.proof {
            return Self{channel:None,handle:None,status,changes};
        }
        let (tx,rx)=crossbeam_channel::unbounded();
        let book=session.key();
        let kind=session.kind;
        let mut progress = session.progress.clone();
        let mut saved = [session.marks.clone(),session.highlights.clone()];
        let flag=status.clone();
        let handle=std::thread::spawn(move ||{
            let report=|value| {
                if flag.swap(value,Ordering::Release)!=value {let _=changed.try_send(());}
            };
            let Ok(mut db)=connect() else {report(FAILED);return;};
            let mut remote=OK;
            let mut local_failed=false;
            let mut deadline=Instant::now();
            loop {
                let waiting=remote==OK && progress.as_ref().is_some_and(crate::shared::Progress::waiting);
                report(if local_failed {FAILED} else if waiting {WAITING} else {remote});
                let task=if waiting {
                    if Instant::now()>=deadline {Err(RecvTimeoutError::Timeout)}
                    else {rx.recv_deadline(deadline)}
                } else {rx.recv().map_err(|_|RecvTimeoutError::Disconnected)};
                let record = match task {
                    Ok(WriteTask::Save(value)) => *value,
                    Ok(WriteTask::Delete(origin,bookmark,reply)) => {
                        let index=origin.index;
                        let same=book==*origin.book;
                        let result=remove_from(&mut db,origin,bookmark);
                        if result.is_ok() {
                            let list=&mut saved[usize::from(!bookmark)];
                            if same && index<list.len() { list.remove(index); }
                            super::VERSION.fetch_add(1,Ordering::Release);
                        }
                        let _=reply.send(result);
                        continue;
                    }
                    Err(reason)=>{
                        // Closing flushes once, even with many page turns waiting.
                        // On a continued lock the checkpoint remains in Reader.sqlite.
                        if waiting && let Some(p)=progress.as_mut() {
                            match p.retry(kind) {
                                Ok(Some(raw))=>{
                                    super::VERSION.fetch_add(1,Ordering::Release);
                                    if db.execute("DELETE FROM storage WHERE book=?1 AND field=?2 AND json=?3",
                                        params![book,PENDING,raw]).is_err() {local_failed=true;}
                                }
                                Ok(None)=>deadline=Instant::now()+Duration::from_secs(1),
                                Err(e)=>remote=save_error(&e),
                            }
                        }
                        if reason==RecvTimeoutError::Disconnected {break;}
                        continue;
                    }
                };
                if remote==OK && let Some(p)=progress.as_mut() {
                    if let Err(error)=p.queue_turn(kind,&record.state,record.elapsed) {
                        remote=save_error(&error);
                    } else if !waiting && p.waiting() {
                        deadline=Instant::now()+Duration::from_secs(1);
                    }
                }
                if write(&mut db,&book,kind,record,&mut saved,progress.as_ref()).is_err() {
                    local_failed=true;
                } else {
                    super::VERSION.fetch_add(1, Ordering::Release);
                }
            }
        });
        Self{channel:Some(tx),handle:Some(handle),status,changes}
    }

    #[cfg(test)]
    pub fn connected(&self)->bool {self.channel.is_some() || self.handle.is_some()}

    pub fn save(&self,record:Record) {
        if let Some(tx)=&self.channel {let _=tx.send(WriteTask::Save(Box::new(record)));}
    }

    pub(super) fn remove(&self, origin: Origin, bookmark: bool) -> Result<()> {
        let Some(sender) = self.channel.as_ref() else { anyhow::bail!("뷰어가 닫히고 있습니다.") };
        ensure!(sender.is_empty(),"뷰어 저장이 끝나면 다시 시도하세요.");
        let (tx,rx) = crossbeam_channel::bounded(1);
        sender.send(WriteTask::Delete(origin,bookmark,tx)).map_err(|_|anyhow::anyhow!("주석 저장에 실패했습니다."))?;
        rx.recv().map_err(|_|anyhow::anyhow!("주석 삭제를 확인하지 못했습니다."))?
    }

    pub fn finish(&mut self) {
        self.channel.take();
        if let Some(worker)=self.handle.take(){let _=worker.join();}
    }
}

impl Drop for Writer {
    fn drop(&mut self) {self.finish();}
}

#[derive(Clone,PartialEq,Eq)]
pub struct Origin {
    pub(super) book: std::sync::Arc<str>,
    raw: std::sync::Arc<str>,
    revision: i64,
    pub(super) index: usize,
}

fn remove_from(db: &mut Connection, origin: Origin, bookmark: bool) -> Result<()> {
    let field = if bookmark { "bookmarks" } else { "highlights" };
    let mut items = serde_json::from_str::<Vec<Value>>(&origin.raw)?;
    ensure!(origin.index<items.len(),"삭제할 주석을 찾지 못했습니다.");
    items.remove(origin.index);
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let updated = Local::now().timestamp_millis().max(origin.revision.saturating_add(1));
    let changed = tx.execute("UPDATE storage SET json=?1,updated=?2
        WHERE book=?3 AND field=?4 AND updated=?5 AND json=?6",
        params![serde_json::to_string(&items)?,updated,&*origin.book,field,origin.revision,&*origin.raw])?;
    ensure!(changed==1,"주석이 변경되었습니다. F5로 다시 불러온 뒤 확인하세요.");
    // Keep legacy_annotations intact. A later scan must not resurrect this item.
    tx.commit()?;
    Ok(())
}

pub fn remove(note: Note) -> Result<()> {
    let Some(origin) = note.stored else { anyhow::bail!("저장된 주석만 삭제할 수 있습니다.") };
    let lock = annotation_lock()?;
    lock.try_lock().map_err(|_| anyhow::anyhow!("열린 뷰어를 닫고 다시 시도하세요."))?;
    remove_from(&mut connect()?, origin, note.bookmark)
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
    lib.annotation_count = 0;
    lib.note_read_errors = 0;
    lib.note_revision = lib.note_revision.wrapping_add(1);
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
                let (position, completed) = if let Some(elapsed) = v["positionSeconds"].as_f64() {
                    let duration = v["durationSeconds"].as_f64().unwrap_or_default();
                    (Position::Audio { elapsed, duration }, v["completed"] == true)
                } else if count == 0 {
                    continue;
                } else {
                    let page = v["pageIndex"].as_u64().unwrap_or_default().min(count - 1);
                    b.pages = count.min(u32::MAX as u64) as u32;
                    let completed = v["completed"] == true || (v["completed"].is_null() && page + 1 == count);
                    let scroll = v["scrollPercent"].as_f64().unwrap_or_default();
                    (Position::Pages { index: page.min(u64::from(b.pages - 1)) as u32, count: b.pages, scroll }, completed)
                };
                b.percent = if completed { 100 } else { position.percent().clamp(1, 99) };
                lib.activity.positions.insert(id, position);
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
                let Some(items) = v.as_array() else { lib.note_read_errors+=1; continue };
                if items.is_empty() { continue; }
                let raw: std::sync::Arc<str> = row.get_ref(2)?.as_str()?.into();
                let book: std::sync::Arc<str> = row.get_ref(0)?.as_str()?.into();
                let revision = row.get(3)?;
                for (index,item) in items.iter().enumerate() {
                    let Some(text) = ["text","quote","label","note"].iter().find_map(|k| item[*k].as_str())
                        .filter(|s| !s.trim().is_empty()) else { lib.note_read_errors+=1; continue };
                    let created_at = item["createdAt"].as_str().unwrap_or("").to_owned();
                    let timestamp = crate::notes::timestamp(&created_at,item["sourceId"].as_str().unwrap_or_default());
                    let color = |field: &str| item[field].as_u64().filter(|&v|v<12).map(|v| v as usize);
                    b.marks = b.marks.saturating_add(1);
                    lib.annotation_count += usize::from(field == "highlights");
                    lib.notes.push((id,Note {
                        text:text.to_owned(),
                        page:item["pageIndex"].as_u64().unwrap_or_default().min(999999) as u32 + 1,
                        date:crate::notes::day(timestamp), created_at, timestamp,
                        bookmark:field=="bookmarks", color:color("color").unwrap_or_default(), marker_color:color("markerColor"),
                        stored:Some(Origin { book:book.clone(), raw:raw.clone(), revision, index }),
                    }));
                }
            }
            _ => {}
        }
    }
    lib.notes.reverse();
    lib.notes.sort_by_cached_key(|(_,note)| std::cmp::Reverse(note.time()));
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

#[cfg(test)]
mod removal_tests {
    use super::{Origin,remove_from,Connection,Result};

    #[test]
    fn rolling_limit_keeps_a_local_copy_and_idle_saves_preserve_revision() -> Result<()> {
        use super::{Mark,Record,write};
        let mut db=Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));")?;
        let old:Mark=serde_json::from_value(serde_json::json!({
            "pageIndex":1,"text":"같은 글","color":0,"start":0,"end":3,
            "createdAt":"2024-01-01","extra":true
        }))?;
        let mut saved=[Vec::new(),vec![old;300]];
        let mut list=saved[1].clone();
        list[0].text="새 문장".into();
        let next=Record {singles:Default::default(),state:serde_json::json!({}),prefs:Default::default(),marks:Vec::new(),highlights:list,elapsed:0.};
        write(&mut db,"book","text",next.clone(),&mut saved,None)?;
        db.execute("UPDATE storage SET updated=7 WHERE field='highlights'",[])?;
        write(&mut db,"book","text",next,&mut saved,None)?;
        assert_eq!(db.query_row("SELECT updated FROM storage WHERE field='highlights'",[],|r|r.get::<_,i64>(0))?,7);
        let (n,value):(i64,String)=db.query_row("SELECT count(*),json FROM archived_highlights",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
        assert_eq!(n,1);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&value)?["extra"],true);
        Ok(())
    }

    #[test]
    fn changed_note_is_not_deleted_and_other_values_are_preserved() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));")?;
        let raw = r#"[{"text":"changed"},{"text":"keep","unknown":42}]"#;
        db.execute("INSERT INTO storage VALUES('doc','highlights',?1,2)",[raw])?;
        let origin = Origin {book:"doc".into(),raw:raw.into(),revision:2,index:0};
        assert!(remove_from(&mut db,Origin {revision:1,..origin.clone()},false).is_err());
        assert!(remove_from(&mut db,Origin {raw:"[{}]".into(),..origin.clone()},false).is_err());
        remove_from(&mut db,origin.clone(),false)?;
        assert!(remove_from(&mut db,origin,false).is_err());
        let result:String = db.query_row("SELECT json FROM storage",[],|r|r.get(0))?;
        assert_eq!(result,r#"[{"text":"keep","unknown":42}]"#);
        Ok(())
    }
}

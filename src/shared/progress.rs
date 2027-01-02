use super::*;
use chrono::{DateTime, Days, Local, TimeZone, Utc};
use serde_json::json;
use uuid::Uuid;

mod pending;
pub(crate) use pending::ProgressChanged;

#[derive(Debug)]
pub(crate) struct GoalChanged;

impl std::fmt::Display for GoalChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("다른 창에서 월간 목표를 변경했습니다. F5로 다시 확인하세요.")
    }
}

impl std::error::Error for GoalChanged {}

// The legacy list shows 50 rows, but its clear command affects *all* rows,
// including books outside the current roots. Confirm the complete count and
// check the exact revisions again before soft-deleting any of them.
#[derive(PartialEq, Eq)]
pub struct History(Vec<(String, i64)>);

impl History {
    fn read(db: &Connection) -> Result<Self> {
        let mut query = db.prepare("SELECT item_id,revision FROM reading_states WHERE deleted_at='' ORDER BY item_id")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(Self(rows.collect::<rusqlite::Result<_>>()?))
    }

    pub fn count(&self) -> usize { self.0.len() }
}

#[derive(Clone)]
pub struct Progress {
    link: Shared,
    path: String,
    version: Option<(String, i64)>,
    indexed: bool,
    retain: bool,
    activity_epoch: Option<String>,
    file: Option<import::Identity>,
    pending: Option<Arc<pending::Buffer>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Update {
    Read,
    Reset,
    Forget,
}

fn version(db: &Connection, path: &str) -> Result<Option<(String, i64)>> {
    Ok(db.query_row("SELECT item_id,revision FROM reading_states WHERE file_path=?1", [path],
        |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

pub(super) fn state_path(db: &Connection, path: &Path) -> Result<Option<String>> {
    let normalized = key(path)?;
    Ok(db.query_row("SELECT file_path FROM reading_states WHERE file_path IN (?1,?2,?3)
        ORDER BY file_path=?1 DESC, last_read_at DESC LIMIT 1",
        params![path.to_str(),normalized,normalized.nfc().collect::<String>()], |r| r.get(0)).optional()?)
}

fn epoch(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT current_epoch_id FROM local_reading_activity_identity LIMIT 1", [], |r| r.get(0))?)
}

fn add_interval(db: &Connection, path: &str, epoch: &str, mut from: i64, to: i64) -> Result<()> {
    while from < to {
        let date = DateTime::from_timestamp_millis(from).context("독서 시간을 확인하세요.")?
            .with_timezone(&Local).date_naive();
        let end = date.checked_add_days(Days::new(1)).and_then(|day| day.and_hms_opt(0, 0, 0))
            .and_then(|midnight| Local.from_local_datetime(&midnight).earliest())
            .map(|next| next.timestamp_millis()).filter(|n| *n > from).unwrap_or(to).min(to);
        db.execute("INSERT INTO reading_daily_activity(date,path,seconds,reading_epoch_id)
            VALUES(?1,?2,?3,?4) ON CONFLICT(date,path,reading_epoch_id)
            DO UPDATE SET seconds=seconds+excluded.seconds",
            params![date.to_string(), path, (end - from) as f64 / 1000., epoch])?;
        from = end;
    }
    Ok(())
}

// Match Electron's per-book union of intervals. Sessions in two windows must
// not inflate totals. A local midnight splits the interval into two dates.
pub(super) fn activity(db: &Connection, path: &str, from: i64, to: i64) -> Result<()> {
    ensure!(from < to && to.saturating_sub(from) <= 60_000, "독서 시간을 확인하세요.");
    let epoch = epoch(db)?;
    let mut rows = db.prepare_cached("SELECT started_at,ended_at FROM reading_activity_events
        WHERE path=?1 AND reading_epoch_id=?2 AND ended_at>?3 AND started_at<?4 ORDER BY started_at")?;
    let mut cursor = from;
    let intervals = rows.query_map(params![path, &epoch, from, to],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    for pair in intervals {
        let (a, b) = pair?;
        if a > cursor { add_interval(db, path, &epoch, cursor, a)?; }
        cursor = cursor.max(b);
        if cursor >= to { break; }
    }
    if cursor < to { add_interval(db, path, &epoch, cursor, to)?; }
    db.execute("INSERT INTO reading_activity_events(event_id,path,started_at,ended_at,reading_epoch_id)
        VALUES(?1,?2,?3,?4,?5)", params![Uuid::new_v4().to_string(), path, from, to, epoch])?;
    Ok(())
}

fn store(db: &Connection, path: &str, kind: &str, state: &Value, action: Option<Update>, retain: bool) -> Result<()> {
    let last: Option<(String, String)> = db.query_row(
        "SELECT status,last_read_at FROM reading_states WHERE file_path=?1", [path],
        |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
    let timestamp = now();
    // A delayed turn still belongs to the original day. Keep updated_at at
    // commit time for clients that use it to detect a new revision.
    let read_time = state["updatedAt"].as_i64().and_then(DateTime::<Utc>::from_timestamp_millis)
        .filter(|_| action.is_none());
    let read_at = read_time.map(|v| v.to_rfc3339_opts(chrono::SecondsFormat::Millis,true));
    let last_read = last.as_ref().filter(|_| action.is_some()).map_or_else(
        || read_at.as_ref().unwrap_or(&timestamp), |v| &v.1);
    let total = state["pageCount"].as_i64().unwrap_or(0).clamp(0, u32::MAX as i64);
    let duration = state["durationSeconds"].as_f64().unwrap_or_default().max(0.);
    let complete = state["completed"] == true || action == Some(Update::Read);
    let status = if complete { "completed" } else if action == Some(Update::Reset) { "unread" } else { "reading" };
    let page = if action == Some(Update::Read) { (total - 1).max(0) }
        else { state["pageIndex"].as_i64().unwrap_or(0).clamp(0, (total - 1).max(0)) };
    let position = if action == Some(Update::Read) { duration }
        else { state["positionSeconds"].as_f64().unwrap_or(0.).max(0.) };
    let fraction = if complete { 1. } else if kind == "audio" && duration > 0. { (position / duration).min(1.) }
        else if action.is_none() && let Some(percent)=state["scrollPercent"].as_f64() { (percent/100.).clamp(0.,1.) }
        else { page as f64 / (total - 1).max(1) as f64 };
    let mut locator = if kind == "audio" {
        json!({"kind":"audio-time","positionSeconds":position})
    } else if action.is_some() || matches!(kind, "epub" | "text") {
        json!({"kind":"normalized", "normalizedPosition":fraction})
    } else {
        json!({"kind":"page","pageIndex":page,"scrollPercent":fraction*100.})
    };
    // Other BookManager and Readive clients can seek to the same UTF-16
    // position, even when their page count differs from the native layout.
    if action.is_none() && let Some(offset)=state["locator"]["sourceOffset"].as_u64().filter(|v|*v<=u32::MAX as u64) {
        if kind=="text" && state["locator"]["kind"]=="text-offset" {
            locator=json!({"kind":"text-offset","sourceOffset":offset,"normalizedPosition":fraction});
        } else if kind=="epub" && state["locator"]["kind"]=="epub-text"
            && let Some(path)=state["locator"]["sectionHref"].as_str()
            && !path.is_empty() && !path.contains(['\0',':','\\']) && !path.starts_with('/')
            && !path.split('/').any(|s|s=="..") && path.encode_utf16().count()<=2048 {
            locator=json!({"kind":"epub-text","sourceOffset":offset,"sectionHref":path,"normalizedPosition":fraction});
        }
    }
    for attr in ["nativeAnchor", "nativeAddedCover", "nativeScrollFraction"] {
        if let Some(value) = state.get(attr) { locator[attr] = value.clone(); }
    }
    if kind == "comic" && let Some(offset) = state.get("nativeScrollFraction") {
        locator["comicScrollPosition"] = json!({"pageIndex":page, "offsetRatio":offset});
    }
    save_record_at(db,path,ReadingRecord{
        kind,locator:&locator,page,total,scroll:fraction*100.,position,duration,status,last_read,
        timestamp:&timestamp,retain,was_complete:last.as_ref().is_some_and(|v|v.0=="completed"),
    },read_at.as_deref())
}

pub(crate) struct ReadingRecord<'a> {
    pub kind:&'a str,
    pub locator:&'a Value,
    pub page:i64,
    pub total:i64,
    pub scroll:f64,
    pub position:f64,
    pub duration:f64,
    pub status:&'a str,
    pub last_read:&'a str,
    pub timestamp:&'a str,
    pub retain:bool,
    pub was_complete:bool,
}

pub(crate) fn save_record(db:&Connection,path:&str,record:ReadingRecord<'_>)->Result<()> {
    save_record_at(db,path,record,None)
}

fn save_record_at(db:&Connection,path:&str,record:ReadingRecord<'_>,read_at:Option<&str>)->Result<()> {
    let ReadingRecord{kind,locator,page,total,scroll,position,duration,status,last_read,timestamp,retain,was_complete}=record;
    let device = match device(db)? {
        Some(existing) => existing,
        None => {
            let id = Uuid::new_v4().to_string();
            db.execute("INSERT INTO library_meta(key,value) VALUES('reading_device_id',?1)
                ON CONFLICT(key) DO UPDATE SET value=excluded.value", [&id])?;
            id
        }
    };
    db.execute("INSERT INTO reading_states(item_id,file_path,format,locator_json,page_index,page_count,
        scroll_percent,position_seconds,duration_seconds,status,last_read_at,updated_at,device_id,
        revision,deleted_at,retain_outside_library)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,1,'',?14)
        ON CONFLICT(file_path) DO UPDATE SET
        format=excluded.format, locator_json=excluded.locator_json, page_index=excluded.page_index,
        page_count=excluded.page_count, scroll_percent=excluded.scroll_percent,
        position_seconds=excluded.position_seconds, duration_seconds=excluded.duration_seconds,
        status=excluded.status, last_read_at=excluded.last_read_at, updated_at=excluded.updated_at,
        device_id=coalesce(nullif(reading_states.device_id,''), excluded.device_id),
        revision=reading_states.revision+1, deleted_at='',
        retain_outside_library=max(reading_states.retain_outside_library,excluded.retain_outside_library)",
        params![Uuid::new_v4().to_string(), path, kind, locator.to_string(), page, total,
            scroll, position, duration, status, last_read, timestamp, device, retain])?;
    if status=="completed" && !was_complete {
        let completed = read_at.unwrap_or(timestamp);
        let date = read_at.and_then(|s|DateTime::parse_from_rfc3339(s).ok())
            .map(|t|t.with_timezone(&Local)).unwrap_or_else(Local::now).date_naive().to_string();
        db.execute("INSERT OR IGNORE INTO reading_completions(month,path,date,completed_at,reading_epoch_id)
            VALUES(?1,?2,?3,?4,?5)", params![&date[..7], path, date, completed, epoch(db)?])?;
    }
    Ok(())
}

impl Progress {
    pub fn no_record(&self)->bool {self.version.is_none()}

    pub fn begin(link: &Shared, path: &Path) -> Result<Option<(Self, Value)>> {
        let config = import::settings(&link.0.source.join("config.json"),&link.0.source)?;
        let normalized = snapshot::key(path);
        let retain = !config["libraries"].as_array().into_iter().flatten().filter_map(Value::as_str)
            .any(|p|normalized.starts_with(snapshot::key(Path::new(p))));
        let mut db = link.read()?;
        let tx = db.transaction()?;
        let indexed = file_key(&tx,path)?;
        let (path,indexed) = if let Some(p) = indexed { (p,true) } else {
            if !crate::reading::supported(path) || !path.is_file() || path.is_symlink() { return Ok(None); }
            (state_path(&tx,path)?.unwrap_or(key(path)?),false)
        };
        let current = version(&tx, &path)?;
        let mut state = Snapshot::state_from(&tx, Path::new(&path))?.unwrap_or_default();
        // Only a local "remove from recent" action keeps the matching position.
        // A reset, a later sync deletion or a replaced record cannot reuse it.
        if state.is_null() && let Some((id, revision)) = &current
            && let Some(stamp) = crate::reader::storage::recent::retained(id, *revision) {
            state = Snapshot::state_at_revision(&tx, Path::new(&path), &stamp)?.unwrap_or_default();
        }
        let activity_epoch=epoch(&tx).ok();
        let file=identity(Path::new(&path)).ok().flatten();
        tx.commit()?;
        Ok(Some((Self { link: link.clone(), path, version: current, indexed, retain, activity_epoch, file, pending:None }, state)))
    }

    pub fn save(&mut self, kind: &str, state: &Value, elapsed: f64) -> Result<()> {
        self.commit(kind, [(state,elapsed)], None)
    }

    fn commit<'a>(&mut self, kind:&str, entries:impl IntoIterator<Item=(&'a Value,f64)>, wait:Option<Duration>)->Result<()> {
        (self.version,self.activity_epoch) = self.link.write_checked(None,wait,|tx,_| {
            ensure!(version(tx, &self.path)? == self.version, ProgressChanged);
            ensure!(!self.indexed || file_key(tx, Path::new(&self.path))?.as_ref() == Some(&self.path),
                "서재에서 도서 경로가 변경됐습니다.");
            let current_epoch=epoch(tx).ok();
            if self.pending.is_some() {
                ensure!(current_epoch.is_some() && current_epoch==self.activity_epoch, ProgressChanged);
                ensure!(identity(Path::new(&self.path))?==self.file, ProgressChanged);
            }
            for (state,elapsed) in entries {
                let end = state["updatedAt"].as_i64().unwrap_or_else(|| Utc::now().timestamp_millis());
                let ms = (elapsed.clamp(0., 60.) * 1000.).round() as i64;
                store(tx, &self.path, kind, state, None,self.retain)?;
                if ms > 0 { activity(tx, &self.path, end.saturating_sub(ms), end)?; }
            }
            Ok((version(tx, &self.path)?,current_epoch))
        })?;
        Ok(())
    }
}

impl Shared {
    // An external application reports no page turns. Keep the locator exactly
    // as stored (including fields from other clients) and touch the timestamp.
    pub(crate) fn record_external_open(&self,path:&Path)->Result<()> {
        let kind=crate::reader::kind(path).context("지원하지 않는 형식입니다.")?;
        let config=import::settings(&self.0.source.join("config.json"),&self.0.source)?;
        let normalized=snapshot::key(path);
        let retain=!config["libraries"].as_array().into_iter().flatten().filter_map(Value::as_str)
            .any(|p|normalized.starts_with(snapshot::key(Path::new(p))));
        self.write(|tx|{
            let timestamp=now();
            if let Some(current)=state_path(tx,path)? {
                ensure!(tx.execute("UPDATE reading_states SET format=?1, last_read_at=?2, updated_at=?2,
                    revision=revision+1, deleted_at='', retain_outside_library=max(retain_outside_library,?3),
                    status=CASE WHEN status='unread' THEN 'reading' ELSE status END WHERE file_path=?4",
                    params![kind,timestamp,retain,current])?==1,"읽기 기록이 바뀌었습니다.");
                return Ok(());
            }
            let key=file_key(tx,path)?.unwrap_or(key(path)?);
            let locator=json!({"kind":"page","pageIndex":0,"scrollPercent":0});
            save_record(tx,&key,ReadingRecord{kind,locator:&locator,page:0,total:0,scroll:0.,
                position:0.,duration:0.,status:"reading",last_read:&timestamp,timestamp:&timestamp,retain,was_complete:false})
        })
    }

    pub fn history(&self) -> Result<History> { History::read(&self.read()?) }

    pub fn remove_recent(&self, path: &Path, keep: impl FnOnce(&[(String, i64)], &str) -> Result<()>) -> Result<()> {
        self.write(|tx| {
            let Some(path) = state_path(tx, path)? else { return Ok(()); };
            let Some(before) = version(tx, &path)? else { return Ok(()); };
            let stamp = now();
            if tx.execute("UPDATE reading_states SET deleted_at=?1,updated_at=?1,revision=revision+1
                WHERE file_path=?2 AND deleted_at=''", params![&stamp, &path])? == 1 {
                keep(&[before], &stamp)?;
            }
            Ok(())
        })
    }

    pub fn clear_history(&self, expected: History, keep: impl FnOnce(&[(String, i64)], &str) -> Result<()>) -> Result<usize> {
        self.write(|tx| {
            ensure!(History::read(tx)? == expected, "독서 이력이 바뀌었습니다. 내역을 다시 확인해 주세요.");
            let stamp = now();
            let count = tx.execute("UPDATE reading_states SET deleted_at=?1,updated_at=?1,revision=revision+1
                WHERE deleted_at=''", [&stamp])?;
            ensure!(count == expected.count(), "처리할 수 없는 기록이 있습니다.");
            keep(&expected.0, &stamp)?;
            Ok(count)
        })
    }

    pub fn update_reading(&self, paths: &[PathBuf], action: Update) -> Result<()> {
        ensure!(action != Update::Forget, "목록에서 제거할 도서를 한 권 선택하세요.");
        ensure!(!paths.is_empty() && paths.len() <= 10_000, "한 번에 1만 권까지 선택할 수 있습니다.");
        let roots = self.registrations()?.into_iter().map(|r| snapshot::key(&r.path)).collect::<Vec<_>>();
        self.write(|tx| {
            let mut lookup = tx.prepare_cached("SELECT coalesce(nullif(r.page_count,0),f.page_count,0),
                coalesce(nullif(r.duration_seconds,0), f.duration_seconds,0)
                FROM files f LEFT JOIN reading_states r ON f.path=r.file_path WHERE f.path=?1")?;
            for path in paths {
                let normalized = snapshot::key(path);
                let retain = !roots.iter().any(|root| normalized.starts_with(root));
                let kind = if crate::audio::supports(path) { "audio" }
                    else { crate::reader::kind(path).context("지원하지 않는 형식입니다.")? };
                let (name, state) = if let Some(name) = file_key(tx, path)? {
                    let state = lookup.query_row([&name], |row| Ok(json!({
                        "pageCount":row.get::<_,i64>(0).unwrap_or_default(),
                        "durationSeconds":row.get::<_,f64>(1).unwrap_or_default()
                    })))?;
                    (name, state)
                } else {
                    // Directly browsed books can have neither metadata nor a
                    // previous reading state. Record the action without indexing.
                    let name = state_path(tx, path)?.unwrap_or(key(path)?);
                    let state = tx.query_row("SELECT page_count,duration_seconds FROM reading_states
                        WHERE file_path=? AND deleted_at=''", [&name], |r| Ok(json!({
                            "pageCount":r.get::<_,i64>(0)?, "durationSeconds":r.get::<_,f64>(1)?
                        }))).optional()?;
                    if state.is_none() {
                        ensure!(path.is_absolute() && identity(path)?.is_some(), "서재에서 도서 경로가 변경됐습니다.");
                    }
                    (name, state.unwrap_or_default())
                };
                store(tx, &name, kind, &state, Some(action), retain)?;
            }
            Ok(())
        })
    }

    pub fn goal(&self, month: &str, expected: Option<[usize; 2]>, goal: [usize; 2]) -> Result<()> {
        ensure!(chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").is_ok()
            && month.len() == 7 && goal[0] <= 1000 && goal[1] <= 744 * 60, "월간 목표 범위를 확인하세요.");
        self.write(|tx| {
            let current = tx.query_row("SELECT books,minutes FROM reading_monthly_goals WHERE month=?1",
                [month], |row| Ok([row.get(0)?, row.get(1)?])).optional()?;
            ensure!(current == expected, GoalChanged);
            tx.execute("INSERT INTO reading_monthly_goals(month,books,minutes) VALUES(?1,?2,?3)
                ON CONFLICT(month) DO UPDATE SET books=excluded.books, minutes=excluded.minutes",
                params![month, goal[0], goal[1]])?;
            Ok(())
        })
    }
}

//! Calendar projection of the active reading epoch. The local device already
//! contributes daily rows, so its uploaded copy must never count a second time.
use super::*;
use std::cmp::Reverse;

#[derive(Clone,Default)]
pub struct Entry {
    pub book: Option<usize>,
    pub seconds: usize,
    pub completed: bool,
}

#[derive(Default)]
pub struct Synced {
    pub seconds: usize,
    pub turns: usize,
    pub books: usize,
}

#[derive(Default)]
pub struct Statistics {
    entries: HashMap<String,Vec<Entry>>,
    pub synced: HashMap<String,Synced>,
    pub devices: HashMap<String,usize>,
    pub started: String,
    pub last_sync: String,
    pub sync_error: bool,
    pub retrying: bool,
}

fn remote(db: &Connection, today: &str, stats: &mut Statistics) -> Result<()> {
    if !db.table_exists(None, "synced_reading_activity_days")? { return Ok(()); }
    let mut query = db.prepare("SELECT local_date, device_id, duration_seconds, page_turn_count, book_keys_json
        FROM synced_reading_activity_days
        WHERE device_id <> (SELECT source_id FROM local_reading_activity_identity LIMIT 1)
          AND epoch_id = (SELECT current_epoch_id FROM local_reading_activity_identity LIMIT 1)
          AND deleted_at IS NULL AND local_date <= ?1 ORDER BY local_date, device_id")?;
    let mut rows = query.query([today])?;
    let mut by_date = HashMap::<String,Synced>::new();
    let mut devices = HashMap::<String,HashSet<String>>::new();
    let mut keys = HashSet::<String>::new();
    let mut previous = String::new();
    while let Some(row) = rows.next()? {
        let date = row.get_ref(0)?.as_str()?;
        let Some(month) = date.get(..7) else { continue };
        if previous != date {
            keys.clear();
            previous = date.to_owned();
        }
        devices.entry(month.to_owned()).or_default().insert(row.get(1)?);
        let summary = by_date.entry(date.to_owned()).or_default();
        summary.seconds = summary.seconds.saturating_add(row.get::<_,usize>(2)?).min(9_007_199_254_740_991);
        summary.turns = summary.turns.saturating_add(row.get::<_,usize>(3)?);
        let extra = serde_json::from_str::<Vec<String>>(row.get_ref(4)?.as_str()?);
        if let Ok(extra) = extra { keys.extend(extra); } else { stats.sync_error = true; }
        summary.books = keys.len();
    }
    stats.synced = by_date;
    stats.devices = devices.into_iter().map(|(month,set)| (month,set.len())).collect();
    Ok(())
}

fn daily_item(lib: &Library, path: &Path) -> Entry {
    Entry { book: lib.lookup(path), ..Entry::default() }
}

fn epoch(db: &Connection, table: &str) -> Result<&'static str> {
    Ok(if db.table_exists(None,"local_reading_activity_identity")? && db.column_exists(None,table,"reading_epoch_id")? {
        " AND reading_epoch_id=(SELECT current_epoch_id FROM local_reading_activity_identity LIMIT 1)"
    } else { "" })
}

fn order_finished(db: &Connection, lib: &mut Library) -> Result<()> {
    if lib.finished.len() < 2 || !db.column_exists(None,"reading_states","updated_at")?
        || !db.column_exists(None,"reading_completions","completed_at")? { return Ok(()); }
    let mut query = db.prepare("SELECT s.file_path FROM reading_states s
        LEFT JOIN (SELECT path,MAX(completed_at) AS stamp FROM reading_completions GROUP BY path) c ON c.path=s.file_path
        WHERE s.status='completed' AND s.deleted_at='' ORDER BY COALESCE(c.stamp,s.updated_at) DESC,s.file_path")?;
    let mut rows = query.query([])?;
    let mut finished = Vec::with_capacity(lib.finished.len());
    while let Some(row) = rows.next()? {
        if let Some(id) = lib.lookup(Path::new(row.get_ref(0)?.as_str()?)) { finished.push(id); }
    }
    lib.finished = finished;
    Ok(())
}

pub(super) fn load(db: &Connection, lib: &mut Library) -> Result<()> {
    let mut stats = Statistics::default();
    let today = Local::now().date_naive().to_string();
    let mut days = BTreeMap::new();
    let mut completed = BTreeMap::new();
    let filter = epoch(db,"reading_daily_activity")?;
    let mut query = db.prepare(&format!("SELECT date,path,sum(seconds) FROM reading_daily_activity
        WHERE date <= ?1{filter} GROUP BY date,path ORDER BY date,sum(seconds) DESC,path"))?;
    let mut rows = query.query([&today])?;
    let mut entries = HashMap::new();
    while let Some(row) = rows.next()? {
        let date = row.get::<_,String>(0)?;
        let path = Path::new(row.get_ref(1)?.as_str()?);
        let seconds = row.get::<_,f64>(2)?.max(0.);
        *days.entry(date.clone()).or_insert(0.) += seconds;
        let mut item = daily_item(lib,path);
        item.seconds = seconds as usize;
        let list = stats.entries.entry(date.clone()).or_default();
        entries.insert((date,path.to_owned()),list.len());
        list.push(item);
    }
    let roots = lib.roots.iter().map(|&id| key(&lib.folders[id].path)).collect::<Vec<_>>();
    let has_path = db.column_exists(None,"reading_completions","path")?;
    let column = if has_path { "path" } else { "''" };
    let filter = epoch(db,"reading_completions")?;
    let mut query = db.prepare(&format!("SELECT date,{column} FROM reading_completions
        WHERE date <= ?1{filter} ORDER BY date,{column}"))?;
    let mut rows = query.query([&today])?;
    while let Some(row) = rows.next()? {
        let date = row.get::<_,String>(0)?;
        let path = Path::new(row.get_ref(1)?.as_str()?);
        if has_path && !roots.iter().any(|root| key(path).starts_with(root)) { continue; }
        *completed.entry(date.clone()).or_insert(0) += 1;
        if !has_path { continue; }
        let list = stats.entries.entry(date.clone()).or_default();
        if let Some(&index) = entries.get(&(date,path.to_owned())) {
            list[index].completed = true;
        } else {
            list.push(Entry { completed:true, ..daily_item(lib,path) });
        }
    }
    if db.table_exists(None,"library_meta")? {
        let get = |key| db.query_row("SELECT value FROM library_meta WHERE key=?1",[key],|r| r.get::<_,String>(0))
            .optional().ok().flatten().unwrap_or_default();
        stats.started = get("reading_activity_started_at");
        stats.last_sync = get("readive_reading_activity_synced_at");
    }
    if remote(db,&today,&mut stats).is_err() { stats.sync_error = true; }
    let mut query = db.prepare("SELECT month,books,minutes FROM reading_monthly_goals")?;
    lib.activity.goals = query.query_map([],|row| Ok((row.get(0)?,[row.get(1)?,row.get(2)?])))?
        .collect::<rusqlite::Result<_>>()?;
    lib.activity.days = days;
    lib.activity.stats = stats;
    lib.activity.completions = completed;
    order_finished(db,lib)
}

impl Activity {
    // A failed device summary is independent of the local book index. Read only
    // the synced rows so an in-flight retry cannot overwrite a new local session.
    pub(crate) fn read_synced(db: &Connection) -> Result<Statistics> {
        let mut stats = Statistics::default();
        remote(db, &Local::now().date_naive().to_string(), &mut stats)?;
        if db.table_exists(None, "library_meta")? {
            stats.last_sync = db.query_row("SELECT value FROM library_meta WHERE key='readive_reading_activity_synced_at'",
                [], |r| r.get::<_, String>(0)).optional()?.unwrap_or_default();
        }
        Ok(stats)
    }

    pub(crate) fn apply_synced(&mut self, stats: Statistics) {
        self.stats.devices = stats.devices;
        self.stats.synced = stats.synced;
        self.stats.last_sync = stats.last_sync;
        self.stats.sync_error = stats.sync_error;
    }

    pub fn active(&self, date: &str) -> bool {
        self.days.contains_key(date) || self.local_days.contains_key(date) || self.stats.synced.contains_key(date)
    }

    pub fn seconds(&self, date: &str) -> usize {
        let local = self.days.get(date).copied().unwrap_or_default() + self.local_days.get(date).copied().unwrap_or_default();
        (local as usize).saturating_add(self.stats.synced.get(date).map_or(0,|s| s.seconds)).min(9_007_199_254_740_991)
    }

    pub fn entries_for_day(&self, date: &str) -> Vec<Entry> {
        let mut items = self.stats.entries.get(date).cloned().unwrap_or_default();
        if let Some(added) = self.local_daily.get(date) {
            for &(id,time) in added {
                if let Some(entry) = items.iter_mut().find(|e| e.book == Some(id)) {
                    entry.seconds = entry.seconds.saturating_add(time as usize);
                } else {
                    items.push(Entry { book:Some(id), seconds:time as usize, ..Entry::default() });
                }
            }
            items.sort_by_key(|e| Reverse(e.seconds));
        }
        items
    }
}

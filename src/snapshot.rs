//! Read-only decoding shared by a live transaction and the recovery copy.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use anyhow::{Context, Result, ensure};
use chrono::{Duration, Local, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use unicode_normalization::{UnicodeNormalization, is_nfc, is_nfd};

use crate::library::{Book, Collection, Library};
use crate::metadata::Metadata;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Entry {
    path: PathBuf,
    alias: String,
    group: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Preferences {
    libraries: Vec<PathBuf>,
    library_entries: Vec<Entry>,
    favorites: Vec<PathBuf>,
    folder_favorites: Vec<PathBuf>,
    favorite_names: HashMap<PathBuf,String>,
    thumbnail_directory: PathBuf,
    app_color_mode: String,
    app_accent: String,
    motion_preference: String,
    folder_view_mode: String,
    folder_sort_order: String,
    folder_sort_key: String,
    folder_item_scales: HashMap<String, f32>,
    #[serde(flatten)]
    browse: Browse,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Browse {
    pub folder_left_panel_width: Option<f32>,
    pub folder_detail_panel_width: Option<f32>,
    pub folder_detail_panel_height: Option<f32>,
    pub folder_detail_panel_position: String,
    pub folder_last_source: String,
    pub folder_last_collection_id: String,
    pub folder_locations: Vec<PathBuf>,
    pub folder_search_history: Vec<String>,
    pub folder_goto_history: Vec<PathBuf>,
    pub folder_column_layout: Vec<crate::columns::Column>,
    pub folder_saved_layouts: BTreeMap<String, crate::columns::Preset>,
    pub folder_group_key: String,
    pub folder_search_scope: String,
}

#[derive(Default)]
pub struct Display {
    pub dark: bool,
    pub accent: usize,
    pub motion: crate::settings::Motion,
    pub sort: String,
    pub order: String,
    pub view: String,
    pub thumbnail: Option<f32>,
    pub scales: [Option<f32>; 3],
    pub browse: Browse,
}

impl Display {
    pub fn width(&self) -> f32 {
        // Match the nonlinear scale used by BookManager's useFolderGrid.
        let Some(size) = self.thumbnail.filter(|s| s.is_finite()) else { return 110. };
        let size = size.clamp(10., 150.);
        (72. + size * 0.52 + (size - 75.).max(0.)).round()
    }
}

#[derive(Default)]
pub struct Snapshot {
    _lease: Option<std::fs::File>,
    pub display: Display,
    pub root: PathBuf,
    thumbnails: PathBuf,
    covers: Vec<Box<str>>,
    pub metadata: Metadata,
    pub counts: [usize; 2],
}

#[derive(Default)]
pub struct Activity {
    pub dates: [HashMap<usize, i64>; 3],
    pub days: BTreeMap<String, f64>,
    pub local_days: BTreeMap<String, f64>,
    pub completions: BTreeMap<String, usize>,
    pub goals: HashMap<String, [usize; 2]>,
    pub positions: HashMap<usize, String>,
    pub daily: HashMap<String, Vec<(usize, f64)>>,
    pub local_daily: HashMap<String, Vec<(usize, f64)>>,
    pub local_completed: HashMap<String, usize>,
}

pub fn profile() -> PathBuf {
    crate::profile::root()
}

pub fn current() -> Result<Option<PathBuf>> {
    let profile = profile();
    let file = profile.join("current");
    ensure!(!profile.is_symlink() && !file.is_symlink(), "잘못된 서재 연결입니다.");
    if !file.try_exists()? {
        return Ok(None);
    }
    let name = std::fs::read_to_string(file)?;
    let name = name.trim();
    ensure!(name.starts_with("snapshot-") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        "서재 사본의 경로가 잘못되었습니다.");
    let dir = profile.join(name);
    ensure!(dir.is_dir() && !dir.is_symlink(), "서재 사본이 없습니다.");
    Ok(Some(dir))
}

pub fn open(root: &Path) -> Result<Connection> {
    open_immutable(&root.join("library.db"))
}

// The full catalog scan can stall on thousands of small reads from a new
// APFS clone. Hint sequential ranges to the OS while SQLite reads the copy.
// The caller owns the only strong token and drops it when the scan ends.
#[cfg(target_os = "macos")]
fn read_ahead(path: &Path) -> Option<Arc<()>> {
    use std::{fs::OpenOptions, mem::MaybeUninit, os::{fd::AsRawFd, unix::fs::OpenOptionsExt}};
    const CHUNK: u64 = 8 * 1024 * 1024;
    let file = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || !meta.permissions().readonly() || meta.len() < 4 * CHUNK { return None; }
    let mut fs = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: This descriptor remains open and fstatfs fills the result on success.
    if unsafe { libc::fstatfs(file.as_raw_fd(), fs.as_mut_ptr()) } != 0 { return None; }
    // SAFETY: The preceding fstatfs call succeeded.
    if unsafe { fs.assume_init() }.f_flags & libc::MNT_LOCAL as u32 == 0 { return None; }
    let limit = meta.len().min(1024 * 1024 * 1024);
    let alive = Arc::new(());
    let active = Arc::downgrade(&alive);
    std::thread::Builder::new().name("catalog-read-ahead".into()).spawn(move || {
        for pos in (0..limit).step_by(CHUNK as usize) {
            if active.strong_count() == 0 { break; }
            let range = libc::radvisory {
                ra_offset: pos as libc::off_t, ra_count: CHUNK.min(limit - pos) as libc::c_int,
            };
            // SAFETY: F_RDADVISE reads a radvisory synchronously from this live
            // pointer and does not take ownership of the file descriptor.
            if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_RDADVISE, &range as *const _) } < 0 { break; }
        }
    }).ok()?;
    Some(alive)
}

pub fn open_immutable(path: &Path) -> Result<Connection> {
    ensure!(path.is_file() && !path.is_symlink(), "서재 DB 사본을 찾을 수 없습니다.");
    let path = path.canonicalize()?;
    let path = path.to_str().context("서재 경로를 읽을 수 없습니다.")?;
    #[cfg(windows)]
    let path = format!("/{}", path.trim_start_matches(r"\\?\").replace('\\', "/"));
    let escaped = path.replace('%', "%25").replace('?', "%3F").replace('#', "%23");
    let conn = Connection::open_with_flags(
        format!("file:{escaped}?mode=ro&immutable=1"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA cache_size=-4096; PRAGMA mmap_size=0;")?;
    Ok(conn)
}

// Keep the stored file spelling. Only deduplicate equivalent folder paths in the index.
pub(crate) fn key(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if is_nfd(&s) { path.to_owned() } else { PathBuf::from(s.nfd().collect::<String>()) }
}

fn display(s: &str) -> String {
    if is_nfc(s) { s.to_owned() } else { s.nfc().collect() }
}

fn pool(map: &mut HashMap<Arc<str>, ()>, text: &str) -> Arc<str> {
    if let Some((item, _)) = map.get_key_value(text) {
        return item.clone();
    }
    let item: Arc<str> = text.into();
    map.insert(item.clone(), ());
    item
}

type Folders = HashMap<PathBuf, usize>;

fn folder(lib: &mut Library, index: &mut Folders, dir: &Path) -> Option<usize> {
    if let Some(&id) = index.get(dir) {
        return Some(id);
    }
    let path = key(dir);
    if let Some(&id) = index.get(&path) {
        return Some(id);
    }
    let mut cursor = dir;
    let mut missing = Vec::new();
    let mut normalized = path;
    while !index.contains_key(&normalized) {
        missing.push((cursor, normalized));
        cursor = cursor.parent()?;
        normalized = key(cursor);
    }
    let mut parent = index[&normalized];
    for (path, normalized) in missing.into_iter().rev() {
        let name = display(path.file_name()?.to_str()?);
        let id = lib.add_folder(name, path.to_path_buf(), String::new(), Some(parent));
        index.insert(normalized, id);
        parent = id;
    }
    Some(parent)
}

fn init_folders(db: &Connection, prefs: &Preferences, lib: &mut Library) -> Result<Folders> {
    let mut index = Folders::new();
    for source in &prefs.libraries {
        let path = key(source);
        if !path.is_absolute() || index.contains_key(&path) {
            continue;
        }
        let entry = prefs.library_entries.iter().find(|entry| key(&entry.path) == path);
        let alias = entry.map_or("", |e| e.alias.trim());
        let group = entry.map_or("", |e| e.group.trim());
        let title = if alias.is_empty() {
            display(path.file_name().unwrap_or_default().to_string_lossy().as_ref())
        } else {
            display(alias)
        };
        let id = lib.add_folder(title, source.clone(), display(group), None);
        index.insert(path, id);
    }
    ensure!(!lib.roots.is_empty(), "등록된 라이브러리가 없습니다.");
    let mut query = db.prepare("SELECT folder_path FROM library_folders")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        folder(lib, &mut index, Path::new(row.get_ref(0)?.as_str()?));
    }
    Ok(index)
}

impl Snapshot {
    pub fn cover(&self, id: usize) -> Option<PathBuf> {
        let name = self.covers.get(id)?;
        if name.is_empty() || !self.thumbnails.is_absolute() {
            return None;
        }
        Some(self.thumbnails.join(name.as_ref()))
    }

    pub fn load(root: PathBuf) -> Result<Library> {
        let prefs = std::fs::read(root.join("preferences.json"))?;
        let db = open(&root)?;
        #[cfg(target_os = "macos")]
        let _read_ahead = read_ahead(&root.join("library.db"));
        Self::decode(root, &prefs, &db)
    }

    pub(crate) fn decode(root: PathBuf, prefs: &[u8], db: &Connection) -> Result<Library> {
        let lease = crate::import::hold(&root)?;
        let prefs: Preferences = serde_json::from_slice(prefs)?;
        let mut lib = Library { local: true, ..Library::default() };
        let mut dirs = init_folders(db, &prefs, &mut lib)?;
        let settings = Display {
            dark: prefs.app_color_mode == "dark",
            accent: ["blue", "indigo", "mint", "rose", "orange", "forest", "plum", "slate"]
                .iter().position(|s| *s == prefs.app_accent).unwrap_or_default(),
            motion: crate::settings::Motion::preference(&prefs.motion_preference),
            sort: prefs.folder_sort_key,
            order: prefs.folder_sort_order,
            view: prefs.folder_view_mode,
            thumbnail: prefs.folder_item_scales.get("thumbnail").copied(),
            scales: ["table", "tile", "thumbnail"].map(|name| prefs.folder_item_scales.get(name).copied()),
            browse: prefs.browse,
        };
        let mut snapshot = Self { root, _lease: lease, display: settings, thumbnails: prefs.thumbnail_directory, ..Self::default() };
        let count = db.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, usize>(0))?;
        lib.books.try_reserve_exact(count.saturating_add(50))?;
        snapshot.covers.try_reserve_exact(count)?;
        let mut strings = HashMap::new();
        let columns = Metadata::columns(db)?;
        let mut labels = HashMap::new();
        snapshot.metadata.reserve(count)?;
        let mut stmt = db.prepare(&format!(
            "SELECT path, coalesce(title, ''), coalesce(writer, ''), coalesce(genre, ''), coalesce(publisher, ''),
                upper(ltrim(ext, '.')), cast(size AS INTEGER), cast(mtime AS INTEGER),
                cast(page_count AS INTEGER), cast(coalesce(nullif(rating_override,''),rating) AS REAL),
                cast(has_metadata AS INTEGER), coalesce(nullif(cover_override_path,''),thumb_path,''), {columns} FROM files"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let text = |i: usize| row.get_ref(i).ok().and_then(|v| v.as_str().ok()).unwrap_or("");
            let path = Path::new(text(0));
            let Some(dir) = path.parent().and_then(|p| folder(&mut lib, &mut dirs, p)) else { continue };
            let Some(filename) = path.file_name() else { continue };
            let title = if text(1).trim().is_empty() {
                display(path.file_stem().and_then(|s| s.to_str()).unwrap_or(""))
            } else {
                display(text(1))
            };
            match text(5) {
                "PDF" => snapshot.counts[0] += 1,
                "EPUB" => snapshot.counts[1] += 1,
                _ => (),
            }
            snapshot.metadata.push(&mut labels, |i| text(12 + i));
            lib.books.push(Book {
                title,
                author: display(text(2)),
                genre: pool(&mut strings, text(3)),
                publisher: pool(&mut strings, text(4)),
                format: pool(&mut strings, text(5)),
                folder: dir,
                size: row.get::<_, i64>(6).unwrap_or(0).max(0) as u64,
                modified: match row.get::<_, i64>(7).unwrap_or_default() {
                    ms if ms >= 100_000_000_000 => ms / 1000,
                    seconds => seconds,
                },
                created: 0,
                pages: row.get(8).unwrap_or_default(),
                rating: (row.get::<_, f64>(9).unwrap_or_default() * 10.).round().clamp(0., 100.) as u8,
                incomplete: row.get::<_, i32>(10).unwrap_or_default() == 0,
                percent: 0,
                marks: 0,
                want: false,
                cover: None,
                file: Some(if path.parent() == Some(&lib.folders[dir].path) { PathBuf::from(filename) } else { path.to_owned() }),
            });
            let name = Path::new(text(11)).file_name().and_then(|f| f.to_str()).unwrap_or_default();
            snapshot.covers.push(name.into());
        }
        drop(labels);
        drop(strings);
        for idx in 0..lib.folders.len() {
            let mut children = std::mem::take(&mut lib.folders[idx].children);
            children.sort_by(|a, b| lib.folders[*a].name.cmp(&lib.folders[*b].name));
            lib.folders[idx].children = children;
        }
        lib.index();
        lib.directory_ids = dirs;
        // Paths outside active roots may be shortcuts and list members. Adding
        // these before decoding files would incorrectly register their children.
        for source in prefs.folder_favorites.iter().chain(&prefs.favorites) {
            if let Some(id) = lib.reference_folder(source) && !lib.favorites.contains(&id) {
                if let Some(name) = prefs.favorite_names.get(source) { lib.favorite_names.insert(id,display(name)); }
                lib.favorites.push(id);
            }
        }
        snapshot.load_activity(db, &mut lib)?;
        lib.snapshot = Some(snapshot);
        Ok(lib)
    }

    pub(crate) fn reload_progress(lib: &mut Library) -> Result<()> {
        let Some(link) = lib.shared.as_ref() else { return Ok(()) };
        let mut db = link.read()?;
        let tx = db.transaction()?;
        Self::read_progress(&tx, lib)?;
        tx.commit()?;
        Ok(())
    }

    fn read_progress(db: &Connection, lib: &mut Library) -> Result<()> {
        let tie = if db.column_exists(None,"reading_states","updated_at")? { ", updated_at DESC" } else { "" };
        let mut query = db.prepare(&format!(
            "SELECT file_path, status, page_index, page_count, scroll_percent,
             position_seconds, duration_seconds, locator_json, last_read_at FROM reading_states
             WHERE deleted_at='' ORDER BY last_read_at DESC{tie}"))?;
        let mut rows = query.query([])?;
        for &id in lib.recent.iter().chain(&lib.reading).chain(&lib.finished) { lib.books[id].percent = 0; }
        lib.activity.dates[0].clear();
        lib.activity.positions.clear();
        lib.recent.clear();
        lib.reading.clear();
        lib.finished.clear();
        while let Some(row) = rows.next()? {
            let path = Path::new(row.get_ref(0)?.as_str()?);
            let file = lib.lookup(path);
            let Some(id) = file.or_else(|| {
                if lib.recent.len() < 50 { lib.outside_book(path) } else { None }
            }) else { continue };
            if lib.recent.len() < 50 {
                lib.recent.push(id);
                if let Ok(date) = chrono::DateTime::parse_from_rfc3339(row.get_ref(8)?.as_str().unwrap_or("")) {
                    lib.activity.dates[0].insert(id,date.timestamp_millis());
                }
            }
            if row.get_ref(1)?.as_str()? == "unread" { continue; }
            let b = &mut lib.books[id];
            let index = row.get::<_, u32>(2).unwrap_or_default();
            let pages = row.get::<_, u32>(3).unwrap_or_default();
            if pages > 0 {
                b.pages = pages;
            }
            let scroll: f64 = row.get(4)?;
            let audio: f64 = row.get(6)?;
            let locator: serde_json::Value = serde_json::from_str(row.get_ref(7)?.as_str()?).unwrap_or_default();
            let percent = if audio > 0. {
                row.get::<_, f64>(5)? * 100. / audio
            } else if let Some(fraction) = locator["normalizedPosition"].as_f64() {
                fraction * 100.
            } else if scroll > 0. {
                scroll
            } else {
                (index as f64 + 1.) * 100. / f64::from(b.pages.max(1))
            };
            b.percent = if row.get_ref(1)?.as_str()? == "completed" { 100 } else { percent.round().clamp(1., 99.) as u8 };
            let position = if audio > 0. {
                let clock = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
                format!("{} / {}", clock(row.get(5)?), clock(audio))
            } else if b.pages > 0 {
                format!("{} / {}p", index.saturating_add(1).min(b.pages), b.pages)
            } else {
                b.format.to_string()
            };
            lib.activity.positions.insert(id, position);
            if file.is_none() { continue; }
            if b.percent == 100 {
                lib.finished.push(id);
            } else {
                lib.reading.push(id);
            }
        }
        Self::calendar(db, lib)
    }

    fn load_activity(&mut self, db: &Connection, lib: &mut Library) -> Result<()> {
        Self::read_progress(db, lib)?;
        let item = |lib: &Library, path: &str| lib.lookup(Path::new(path));
        let cutoff = (Utc::now() - Duration::days(14)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        for (slot,column) in [(1,"added_at"), (2,"updated_at")] {
            let mut query = db.prepare(&format!(
                "SELECT a.path, a.{column} FROM reading_file_activity a JOIN files f ON f.path=a.path
                 WHERE a.{column}>=?1 ORDER BY a.{column} DESC, a.path"))?;
            let mut rows = query.query([&cutoff])?;
            while let Some(row) = rows.next()? {
                if let Some(id) = item(lib, row.get_ref(0)?.as_str()?)
                    && let Ok(time) = chrono::DateTime::parse_from_rfc3339(row.get_ref(1)?.as_str().unwrap_or("")) {
                    lib.activity.dates[slot].insert(id,time.timestamp_millis());
                    let list = if slot == 1 { &mut lib.added } else { &mut lib.updated };
                    list.push(id);
                    if list.len() == 1000 { break; }
                }
            }
        }
        let mut query = db.prepare("SELECT id,name,kind FROM reading_lists ORDER BY created_at")?;
        let mut members = db.prepare(
            "SELECT path,is_directory FROM reading_list_members WHERE list_id=?1 ORDER BY added_at DESC")?;
        let mut lists = query.query([])?;
        while let Some(list) = lists.next()? {
            let wish = list.get_ref(2)?.as_str()? == "wishlist";
            let key = list.get_ref(0)?.as_str()?;
            let mut set = Collection { key: format!("legacy:{key}"), name: list.get(1)?, ..Default::default() };
            let mut rows = members.query([key])?;
            while let Some(member) = rows.next()? {
                let path = member.get_ref(0)?.as_str()?;
                if member.get::<_, bool>(1)? {
                    if let Some(id) = lib.reference_folder(Path::new(path)) {
                        set.folders.push(id);
                    }
                } else if let Some(id) = item(lib,path).or_else(|| lib.outside_book(Path::new(path))) {
                    set.files.push(id);
                }
            }
            if wish {
                for id in set.files {
                    lib.books[id].want = true;
                    lib.wanted.push(id);
                }
                lib.folder_wishes = set.folders;
            } else {
                lib.collections.push(set);
            }
        }
        self.recommend(lib);
        Ok(())
    }

    fn calendar(db: &Connection, lib: &mut Library) -> Result<()> {
        let item = |lib: &Library, path: &str| lib.lookup(Path::new(path));
        let filter = if db.table_exists(None, "local_reading_activity_identity")?
            && db.column_exists(None, "reading_daily_activity", "reading_epoch_id")? {
            " WHERE reading_epoch_id=(SELECT current_epoch_id FROM local_reading_activity_identity LIMIT 1)"
        } else { "" };
        let mut query = db.prepare(&format!("SELECT date,sum(seconds) FROM reading_daily_activity{filter} GROUP BY date"))?;
        lib.activity.days = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        lib.activity.daily.clear();
        let mut query = db.prepare(&format!("SELECT date,path,sum(seconds) FROM reading_daily_activity{filter} GROUP BY date,path"))?;
        let mut days = query.query([])?;
        while let Some(r) = days.next()? {
            if let Some(id) = item(lib, r.get_ref(1)?.as_str()?) {
                lib.activity.daily.entry(r.get(0)?).or_default().push((id, r.get(2)?));
            }
        }
        let mut query = db.prepare(&format!("SELECT date,count(*) FROM reading_completions{filter} GROUP BY date"))?;
        lib.activity.completions = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut query = db.prepare("SELECT month,books,minutes FROM reading_monthly_goals")?;
        lib.activity.goals = query.query_map([], |row| Ok((row.get(0)?, [row.get(1)?, row.get(2)?])))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(())
    }

    fn recommend(&self, lib: &mut Library) {
        let seed = Local::now().date_naive().to_string().bytes().fold(0usize, |n, c| n * 11 + c as usize);
        let mut seen = HashSet::new();
        let n = lib.registered().len();
        for i in 0..n {
            let id = (seed + i * 7919) % n;
            let book = &lib.books[id];
            if book.percent == 0 && matches!(&*book.format, "PDF" | "EPUB")
                && !self.covers[id].is_empty() && seen.insert(book.folder)
            {
                lib.suggestions.push(id);
                if lib.suggestions.len() == 12 {
                    break;
                }
            }
        }
        if lib.suggestions.is_empty() {
            lib.suggestions.extend(lib.added.iter().copied().take(8));
        }
    }
}

impl Activity {
    pub fn minutes(&self, date: &str) -> usize {
        let seconds = self.days.get(date).copied().unwrap_or_default()
            + self.local_days.get(date).copied().unwrap_or_default();
        if seconds > 0. { (seconds / 60.).round().max(1.) as usize } else { 0 }
    }

    pub fn entries_for_day(&self, date: &str) -> Vec<(usize, usize)> {
        let mut items = HashMap::new();
        for &(id, seconds) in self.daily.get(date).into_iter().flatten().chain(self.local_daily.get(date).into_iter().flatten()) {
            *items.entry(id).or_insert(0.) += seconds;
        }
        let mut sorted = items.into_iter().map(|(id, time)| (id, (time / 60.).round().max(1.) as usize)).collect::<Vec<_>>();
        sorted.sort_by_key(|&(id, time)| (std::cmp::Reverse(time), id));
        sorted
    }
}

impl Snapshot {
    pub fn reading_state(root: &Path, path: &Path) -> Result<Option<serde_json::Value>> {
        Self::state_from(&open(root)?, path)
    }

    pub(crate) fn state_from(db: &Connection, path: &Path) -> Result<Option<serde_json::Value>> {
        let path = path.to_string_lossy();
        Ok(db.query_row(
            "SELECT page_index,page_count,scroll_percent,locator_json,last_read_at,position_seconds,duration_seconds,status FROM reading_states
             WHERE file_path IN (?1,?2,?3) AND deleted_at='' AND status!='unread'
             ORDER BY (file_path=?1) DESC, last_read_at DESC LIMIT 1",
            rusqlite::params![path.as_ref(), path.nfd().collect::<String>(), path.nfc().collect::<String>()],
            |r| {
                let locator: serde_json::Value = serde_json::from_str(r.get_ref(3)?.as_str().unwrap_or("")).unwrap_or_default();
                let timestamp = chrono::DateTime::parse_from_rfc3339(r.get_ref(4)?.as_str().unwrap_or("")).ok();
                Ok(serde_json::json!({
                    "pageIndex": r.get::<_, i64>(0).unwrap_or_default(),
                    "pageCount": r.get::<_, i64>(1).unwrap_or_default(),
                    "scrollPercent": r.get::<_, f64>(2).unwrap_or_default(),
                    "positionSeconds": r.get::<_, f64>(5).unwrap_or_default(),
                    "durationSeconds": r.get::<_, f64>(6).unwrap_or_default(),
                    "completed": r.get_ref(7)?.as_str().ok() == Some("completed"),
                    "nativeAnchor": locator["nativeAnchor"],
                    "nativeAddedCover": locator["nativeAddedCover"],
                    "nativeScrollFraction": locator["nativeScrollFraction"],
                    "locator": locator,
                    "updatedAt": timestamp.map(|t| t.timestamp_millis()).unwrap_or(0)
                }))
            }
        ).optional()?)
    }
}

impl Library {
    pub fn position(&self, id: usize) -> String {
        let book = &self.books[id];
        self.activity.positions.get(&id).cloned()
            .unwrap_or_else(|| format!("{} / {}p", book.page(), book.pages))
    }

    pub fn wishes(&self) -> usize {
        self.wanted.len() + self.folder_wishes.len()
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn read_ahead_ignores_small_writable_and_linked_files() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        let file = std::fs::File::create(&db).unwrap();
        file.set_permissions(std::fs::Permissions::from_mode(0o400)).unwrap();
        assert!(read_ahead(&db).is_none());
        file.set_permissions(std::fs::Permissions::from_mode(0o600)).unwrap();
        file.set_len(32 * 1024 * 1024).unwrap();
        assert!(read_ahead(&db).is_none());
        file.set_permissions(std::fs::Permissions::from_mode(0o400)).unwrap();
        let link = dir.path().join("shortcut");
        symlink(db, &link).unwrap();
        assert!(read_ahead(&link).is_none());
    }

    #[test]
    fn folder_matching_keeps_korean_display_form() {
        let original = Path::new("/books/서재");
        assert_eq!(key(original), key(&key(original)));
        assert_eq!(display(key(original).to_str().unwrap()), "/books/서재");
        assert_ne!(key(original), original);
    }

    #[test]
    fn imported_display_settings_control_the_actual_browser() {
        use crate::browser::{Browser, Sort, View};
        let prefs = Display {
            sort: "name".into(),
            order: "desc".into(),
            view: "thumbnail".into(),
            thumbnail: Some(88.),
            ..Display::default()
        };
        let mut lib = Library {
            local: true,
            snapshot: Some(Snapshot { display: prefs, ..Default::default() }),
            ..Default::default()
        };
        let (browser, width) = Browser::for_library(&lib);
        assert_eq!(width, 131.);
        assert!(browser.descending);
        assert_eq!(browser.sort, Sort::Column(8));
        assert_eq!(browser.sort.key(), "name");
        assert_ne!(browser.sort, Sort::from_key("title"));
        assert_eq!(browser.view, View::Grid);
        let display = &mut lib.snapshot.as_mut().unwrap().display;
        display.view = "table".into();
        display.sort = "rating".into();
        display.order = "asc".into();
        let (browser, _) = Browser::for_library(&lib);
        assert_eq!(browser.sort, Sort::Rating);
        assert!(!browser.descending);
        assert_eq!(browser.view, View::Table);
    }

    #[test]
    fn immutable_connection_refuses_writes_even_if_file_is_writable() {
        let dir = std::env::temp_dir().join(format!("bm-gpui-test-{}-?#%설정", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("library.db");
        {
            let writable = Connection::open(&file).unwrap();
            writable.execute_batch("CREATE TABLE records(id INTEGER); INSERT INTO records VALUES(3);").unwrap();
        }
        let original = std::fs::read(&file).unwrap();
        let db = open(&dir).unwrap();
        assert_eq!(db.query_row("SELECT id FROM records", [], |r| r.get::<_, usize>(0)).unwrap(), 3);
        assert!(db.execute("DELETE FROM records", []).is_err());
        db.execute_batch("PRAGMA query_only=OFF;").unwrap();
        assert!(db.execute("DELETE FROM records", []).is_err());
        drop(db);
        assert_eq!(original, std::fs::read(&file).unwrap());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

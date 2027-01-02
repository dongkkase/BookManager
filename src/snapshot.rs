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
use crate::startup::Progress;

mod statistics;
mod cover_sources;
mod position;
pub(crate) use position::Position;
pub use statistics::Entry as DayBook;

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
    motion_preference: String,
    folder_view_mode: String,
    folder_sort_order: String,
    folder_sort_key: String,
    folder_item_scales: HashMap<String, f32>,
    #[serde(flatten)]
    browse: Browse,
    #[serde(flatten)]
    appearance: crate::appearance::Theme,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Browse {
    pub last_tab_id:String,
    pub last_tab_index:Option<usize>,
    pub backup_on: Option<bool>,
    pub archive_actions:crate::work::renamer::Options,
    pub panel_options:Option<crate::preferences::Values>,
    pub folder_left_panel_width: Option<f32>,
    pub folder_detail_panel_width: Option<f32>,
    pub folder_detail_panel_height: Option<f32>,
    pub folder_detail_panel_position: String,
    pub folder_last_source: String,
    pub folder_last_collection_id: String,
    pub last_selected_library: Option<PathBuf>,
    pub last_library_move_target: Option<PathBuf>,
    pub folder_locations: Vec<PathBuf>,
    pub folder_search_history: Vec<String>,
    pub folder_goto_history: Vec<PathBuf>,
    pub folder_column_layout: Vec<crate::columns::Column>,
    pub folder_saved_layouts: crate::columns::NamedLayouts,
    pub folder_group_key: String,
    pub folder_search_scope: String,
}

#[derive(Default)]
pub struct Display {
    pub appearance: crate::appearance::Theme,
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

// Keep file names in one buffer. Each end offset is a UTF-8 boundary,
// including repeated offsets for books without a cover.
#[derive(Default)]
struct Covers {
    names: String,
    ends: Vec<usize>,
}

impl Covers {
    fn push(&mut self, name: &str) {
        self.names.push_str(name);
        self.ends.push(self.names.len());
    }

    fn get(&self, id: usize) -> Option<&str> {
        let end = *self.ends.get(id)?;
        let first = if id == 0 { 0 } else { self.ends[id - 1] };
        Some(&self.names[first..end])
    }
}

#[derive(Default)]
pub struct Snapshot {
    _lease: Option<std::fs::File>,
    pub display: Display,
    pub root: PathBuf,
    thumbnails: PathBuf,
    covers: Covers,
    pub(crate) network_folders: Vec<bool>,
    pub(crate) document_overrides: HashSet<usize>,
    // Keep read-only preview measurements separate from the catalogue identity.
    pub(crate) measured_sizes: HashMap<usize, u64>,
    pub metadata: Metadata,
    pub counts: [usize; 2],
}

#[derive(Default)]
pub struct Activity {
    pub dates: [HashMap<usize, i64>; 3],
    pub added_at: Vec<i64>,
    pub latest: Vec<usize>,
    pub resume: Option<Vec<usize>>,
    pub checking: bool,
    pub days: BTreeMap<String, f64>,
    pub local_days: BTreeMap<String, f64>,
    pub completions: BTreeMap<String, usize>,
    pub goals: HashMap<String, [usize; 2]>,
    pub positions: HashMap<usize, Position>,
    pub stats: statistics::Statistics,
    pub local_daily: HashMap<String, Vec<(usize, f64)>>,
    pub local_completed: HashMap<String, usize>,
}

// Earlier databases use seconds, newer ones milliseconds. Keep SQLite REAL
// precision through ranking, including changes within the same millisecond.
fn file_mtime_ms(value: f64) -> f64 {
    if !value.is_finite() { return 0.; }
    if value > 100_000_000_000. { value } else { value * 1000. }
}

// Keep only the dashboard shelf while reading the catalog.
#[derive(Default)]
pub(crate) struct LatestBooks(Vec<(f64, PathBuf, usize)>);

impl LatestBooks {
    pub(crate) fn consider(&mut self, id: usize, stamp: f64, path: impl FnOnce() -> Option<PathBuf>) {
        const LIMIT: usize = 12;
        let stamp = if (0.0..=8_640_000_000_000_000.).contains(&stamp) { stamp } else { 0. };
        if self.0.len() == LIMIT && self.0[LIMIT - 1].0 > stamp { return; }
        let Some(path) = path() else { return; };
        let at = self.0.partition_point(|(time, name, _)| *time > stamp || (*time == stamp && name < &path));
        if at < LIMIT {
            self.0.insert(at, (stamp, path, id));
            self.0.truncate(LIMIT);
        }
    }

    pub(crate) fn into_ids(self) -> Vec<usize> {
        self.0.into_iter().map(|(_, _, id)| id).collect()
    }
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
    if is_nfc(s) { return s.to_owned(); }
    let mut out = String::with_capacity(s.len());
    out.extend(s.nfc());
    out.shrink_to_fit();
    out
}

fn pool(map: &mut HashMap<Arc<str>, ()>, text: &str) -> Arc<str> {
    if let Some((item, _)) = map.get_key_value(text) {
        return item.clone();
    }
    let item: Arc<str> = text.into();
    map.insert(item.clone(), ());
    item
}

// The current catalog has exactly one activity row per path. Older imports
// may not enforce this, in which case a join could duplicate a book.
fn added_date_query(db: &Connection) -> rusqlite::Result<(&'static str, &'static str)> {
    let unique: bool = db.query_row(
        "SELECT count(*) = 1 AND max(name) = 'path' COLLATE NOCASE
         FROM pragma_table_info('reading_file_activity') WHERE pk > 0",
        [], |row| row.get(0),
    )?;
    if unique {
        Ok(("activity.added_at",
            "LEFT JOIN (SELECT path, added_at FROM reading_file_activity) AS activity ON activity.path = files.path"))
    } else {
        Ok(("(SELECT added_at FROM reading_file_activity WHERE path = files.path)", ""))
    }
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
    ensure!(prefs.libraries.is_empty() || !lib.roots.is_empty(), "등록된 라이브러리 경로를 확인하세요.");
    let mut query = db.prepare("SELECT folder_path FROM library_folders")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        if let Some(id) = folder(lib, &mut index, Path::new(row.get_ref(0)?.as_str()?)) {
            lib.folders[id].in_folder_index = true;
        }
    }
    Ok(index)
}

impl Snapshot {
    pub fn has_cover(&self,id:usize)->bool {
        self.thumbnails.is_absolute() && self.covers.get(id).is_some_and(|s|!s.is_empty())
    }

    pub fn cover(&self, id: usize) -> Option<PathBuf> {
        let name = self.covers.get(id)?;
        if name.is_empty() || !self.thumbnails.is_absolute() {
            return None;
        }
        Some(self.thumbnails.join(name))
    }

    pub fn load(root: PathBuf) -> Result<Library> {
        let prefs = std::fs::read(root.join("preferences.json"))?;
        let db = open(&root)?;
        #[cfg(target_os = "macos")]
        let _read_ahead = read_ahead(&root.join("library.db"));
        Self::decode(root, &prefs, &db)
    }

    pub(crate) fn decode(root: PathBuf, prefs: &[u8], db: &Connection) -> Result<Library> {
        Self::decode_live(root, prefs, db, None)
    }

    pub(crate) fn decode_live(root: PathBuf, prefs: &[u8], db: &Connection, live: Option<&crate::shared::Shared>) -> Result<Library> {
        let lease = crate::import::hold(&root)?;
        let prefs: Preferences = serde_json::from_slice(prefs)?;
        let mut lib = Library { local: true, ..Library::default() };
        let mut dirs = init_folders(db, &prefs, &mut lib)?;
        let hidden = if let Some(shared) = live {shared.missing(db,&prefs.libraries)?} else {Default::default()};
        let settings = Display {
            appearance: prefs.appearance,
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
        let report = |done| Progress::Books { done, total: count, live: live.is_some() }.report();
        report(0);
        lib.books.try_reserve_exact(count.saturating_add(50))?;
        snapshot.covers.ends.try_reserve_exact(count)?;
        lib.activity.added_at.try_reserve_exact(count)?;
        let mut strings = HashMap::new();
        let mut last_dir: Option<usize> = None;
        let columns = Metadata::columns(db)?;
        let has_override = if db.column_exists(None,"files","metadata_override")? { "COALESCE(metadata_override,0)" } else { "0" };
        let mut declared = vec![has_override.to_owned()];
        for field in ["metadata","full_meta"] {
            if db.column_exists(None,"files",field)? {
                declared.push(format!("CASE WHEN has_metadata=0 AND json_valid({field}) THEN coalesce(json_extract({field},'$.Volume'),'')<>'' ELSE 0 END"));
            }
        }
        let declared = declared.join(" OR ");
        let mut labels = HashMap::new();
        let (added_at, activity) = added_date_query(db)?;
        let mut latest = LatestBooks::default();
        snapshot.metadata.reserve(count)?;
        let mut stmt = db.prepare(&format!(
            "SELECT files.path, coalesce(title, ''), coalesce(writer, ''), coalesce(genre, ''), coalesce(publisher, ''),
                upper(ltrim(ext, '.')), cast(size AS INTEGER), cast(mtime AS REAL),
                cast(page_count AS INTEGER), cast(coalesce(nullif(rating_override,''),rating) AS REAL),
                cast(has_metadata AS INTEGER), coalesce(nullif(cover_override_path,''),thumb_path,''),
                {added_at}, ({declared}), COALESCE(cover_override_path,'')<>'', {has_override}, {columns}
            FROM files {activity}"))?;
        let mut rows = stmt.query([])?;
        let mut fetched = 0usize;
        let batch = count.div_ceil(512).clamp(1, 128);
        while let Some(row) = rows.next()? {
            // The SQL count includes hidden files and paths outside the active roots.
            fetched += 1;
            if fetched.is_multiple_of(batch) || fetched == count { report(fetched); }
            let text = |i: usize| row.get_ref(i).ok().and_then(|v| v.as_str().ok()).unwrap_or("");
            if !hidden.is_empty() && hidden.contains(text(0)) {continue;}
            let path = Path::new(text(0));
            let Some(parent) = path.parent() else { continue };
            let rating = (row.get::<_, f64>(9).unwrap_or_default() * 10.).round().clamp(0., 100.) as u8;
            let (dir, relative) = if let Some(id) = last_dir && lib.folders[id].path.as_os_str() == parent.as_os_str() {
                (id, true)
            } else {
                let Some(id) = folder(&mut lib, &mut dirs, parent) else {
                    if rating > 0 { lib.outside_ratings.insert(key(path), rating); }
                    continue;
                };
                last_dir = Some(id);
                (id, parent == lib.folders[id].path)
            };
            let Some(filename) = path.file_name() else { continue };
            let (title, original_tone) = Book::display_title(if text(1).trim().is_empty() {
                path.file_stem().and_then(|s| s.to_str()).unwrap_or("")
            } else {
                text(1)
            });
            match text(5) {
                "PDF" => snapshot.counts[0] += 1,
                "EPUB" => snapshot.counts[1] += 1,
                _ => (),
            }
            if row.get::<_,i64>(13).unwrap_or(0)!=0 && row.get::<_,i32>(10).unwrap_or_default()==0 {
                lib.explicit_volume.insert(lib.books.len());
            }
            if row.get::<_,bool>(14).unwrap_or(false) {lib.overridden_covers.insert(lib.books.len());}
            if matches!(text(5), "EPUB" | "PDF") && row.get::<_, bool>(15).unwrap_or(false) {
                snapshot.document_overrides.insert(lib.books.len());
            }
            snapshot.metadata.push(&mut labels, |i| text(16 + i));
            let added = chrono::DateTime::parse_from_rfc3339(text(12)).ok().map_or(0,|d| d.timestamp_millis());
            lib.activity.added_at.push(added);
            let millis = file_mtime_ms(row.get::<_, f64>(7).unwrap_or_default());
            latest.consider(lib.books.len(), if added > 0 { added as f64 } else { millis }, || Some(path.to_owned()));
            lib.books.push(Book {
                title,
                original_tone,
                author: display(text(2)),
                genre: pool(&mut strings, text(3)),
                publisher: pool(&mut strings, text(4)),
                format: pool(&mut strings, text(5)),
                folder: dir,
                size: row.get::<_, i64>(6).unwrap_or(0).max(0) as u64,
                modified_ms: millis as i64,
                created_ms: 0,
                pages: row.get(8).unwrap_or_default(),
                rating,
                incomplete: row.get::<_, i32>(10).unwrap_or_default() == 0,
                percent: 0,
                marks: 0,
                want: false,
                cover: None,
                file: Some(if relative { PathBuf::from(filename) } else { path.to_owned() }),
            });
            let name = Path::new(text(11)).file_name().and_then(|f| f.to_str()).unwrap_or_default();
            snapshot.covers.push(name);
        }
        Progress::Indexing.report();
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
        lib.activity.latest = latest.into_ids();
        Progress::Activity.report();
        snapshot.load_activity(db, &mut lib)?;
        snapshot.network_folders = cover_sources::network_folders(&lib.folders);
        lib.snapshot = Some(snapshot);
        lib.index_previews();
        Ok(lib)
    }

    pub(crate) fn reload_progress(lib: &mut Library) -> Result<()> {
        let Some(link) = lib.shared.as_ref() else { return Ok(()) };
        let mut db = link.read()?;
        let tx = db.transaction()?;
        Self::read_progress(&tx, lib, None)?;
        tx.commit()?;
        Ok(())
    }

    fn read_progress(db: &Connection, lib: &mut Library, loading: Option<&Metadata>) -> Result<()> {
        let tie = if db.column_exists(None,"reading_states","updated_at")? { ", updated_at DESC" } else { "" };
        let mut query = db.prepare(&format!(
            "SELECT file_path, status, page_index, page_count, scroll_percent,
             position_seconds, duration_seconds, locator_json, last_read_at FROM reading_states
             WHERE deleted_at='' ORDER BY last_read_at DESC{tie}"))?;
        let mut rows = query.query([])?;
        for &id in lib.activity.positions.keys() { lib.books[id].percent = 0; }
        lib.activity.checking = false;
        lib.activity.resume = None;
        lib.activity.dates[0].clear();
        lib.activity.positions.clear();
        lib.recent.clear();
        lib.reading.clear();
        lib.finished.clear();
        while let Some(row) = rows.next()? {
            let path = Path::new(row.get_ref(0)?.as_str()?);
            // A browsed folder also has direct entries, but those books must
            // not inflate shelf counts. The recent limit only applies to the list.
            let outside = if lib.outside.is_empty() { None } else { lib.outside.get(&key(path)).copied() };
            let file = if outside.is_none() { lib.lookup(path) } else { None };
            let Some(id) = file.or(outside).or_else(|| {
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
            let elapsed: f64 = row.get(5)?;
            let duration: f64 = row.get(6)?;
            let locator: serde_json::Value = serde_json::from_str(row.get_ref(7)?.as_str()?).unwrap_or_default();
            let position = if locator["kind"] == "normalized" {
                Position::Normalized(locator["normalizedPosition"].as_f64().map_or(scroll, |f| f * 100.))
            } else if duration > 0. || elapsed > 0. || locator["kind"] == "audio-time" || crate::audio::supports(path) {
                let duration = loading.or_else(|| lib.snapshot.as_ref().map(|s| &s.metadata))
                    .and_then(|m| m.get(id, crate::metadata::Field::Duration))
                    .and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.).unwrap_or(duration);
                Position::Audio { elapsed, duration }
            } else {
                Position::Pages { index, count: b.pages, scroll }
            };
            b.percent = if row.get_ref(1)?.as_str()? == "completed" { 100 } else { position.percent().clamp(1, 99) };
            lib.activity.positions.insert(id, position);
            if file.is_none() { continue; }
            if b.percent == 100 {
                lib.finished.push(id);
            } else {
                lib.reading.push(id);
            }
        }
        statistics::load(db, lib)
    }

    fn load_activity(&mut self, db: &Connection, lib: &mut Library) -> Result<()> {
        Self::read_progress(db, lib, Some(&self.metadata))?;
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
        let mut query = db.prepare("SELECT id,name,kind,created_at FROM reading_lists ORDER BY created_at, name")?;
        // The wish shelf consumes membership order directly. Collections
        // sort their displayed rows independently, while their covers use
        // files first, then folders, each in ascending added_at/path order.
        let mut collection_members = db.prepare(
            "SELECT path,is_directory FROM reading_list_members WHERE list_id=?1 ORDER BY added_at, path")?;
        let mut wishes = db.prepare(
            "SELECT path,is_directory FROM reading_list_members WHERE list_id=?1 ORDER BY added_at DESC, path")?;
        let mut lists = query.query([])?;
        while let Some(list) = lists.next()? {
            let wish = list.get_ref(2)?.as_str()? == "wishlist";
            let key = list.get_ref(0)?.as_str()?;
            let mut set = Collection {
                key: format!("legacy:{key}"), name: list.get(1)?, created_at: list.get(3)?, ..Default::default()
            };
            let members = if wish { &mut wishes } else { &mut collection_members };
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
        Ok(())
    }

}

impl Snapshot {
    pub fn reading_state(root: &Path, path: &Path) -> Result<Option<serde_json::Value>> {
        Self::state_from(&open(root)?, path)
    }

    pub(crate) fn state_from(db: &Connection, path: &Path) -> Result<Option<serde_json::Value>> {
        Self::state_at_revision(db, path, "")
    }

    pub(crate) fn state_at_revision(db: &Connection, path: &Path, removed_at: &str) -> Result<Option<serde_json::Value>> {
        let path = path.to_string_lossy();
        let stamp=if db.column_exists(None,"reading_states","updated_at")? {
            "COALESCE(NULLIF(updated_at,''),last_read_at)"
        } else {"last_read_at"};
        Ok(db.query_row(
            &format!("SELECT page_index,page_count,scroll_percent,locator_json,{stamp},position_seconds,duration_seconds,status,last_read_at FROM reading_states
             WHERE file_path IN (?1,?2,?3) AND deleted_at=?4 AND status!='unread' AND (?4='' OR file_path=?1)
             ORDER BY (file_path=?1) DESC, {stamp} DESC LIMIT 1"),
            rusqlite::params![path.as_ref(), path.nfd().collect::<String>(), path.nfc().collect::<String>(), removed_at],
            |r| {
                let locator: serde_json::Value = serde_json::from_str(r.get_ref(3)?.as_str().unwrap_or("")).unwrap_or_default();
                let timestamp = chrono::DateTime::parse_from_rfc3339(r.get_ref(4)?.as_str().unwrap_or("")).ok();
                // A cover insertion moves the locator without reading the book.
                let last_read = chrono::DateTime::parse_from_rfc3339(r.get_ref(8)?.as_str().unwrap_or("")).ok();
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
                    "lastReadAt": last_read.map(|t| t.timestamp_millis()).unwrap_or(0),
                    "updatedAt": timestamp.map(|t| t.timestamp_millis()).unwrap_or(0)
                }))
            }
        ).optional()?)
    }
}

impl Library {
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
    fn cover_names_preserve_empty_books_and_unicode_boundaries() {
        let mut covers = Covers::default();
        let names = ["", "冬 표지.jpg", "", "", "표지 𠀀.webp", "abc.png", ""];
        for name in names { covers.push(name); }
        for (id, name) in names.into_iter().enumerate() {
            assert_eq!(covers.get(id), Some(name));
        }
        assert_eq!(covers.get(names.len()), None);
        assert_eq!(covers.get(usize::MAX), None);
    }

    #[test]
    fn activity_lookup_preserves_books_with_missing_and_repeated_dates() -> Result<()> {
        for (key, unique) in [
            (", PRIMARY KEY (path)", true),
            (", PRIMARY KEY (path, added_at)", false),
            ("", false),
        ] {
            let db = Connection::open_in_memory()?;
            db.execute_batch(&format!(
                "PRAGMA trusted_schema=OFF;
                 CREATE TABLE files(path TEXT PRIMARY KEY);
                 INSERT INTO files VALUES ('a'), ('b'), ('c');
                 CREATE TABLE reading_file_activity(path TEXT, added_at TEXT{key});
                 INSERT INTO reading_file_activity VALUES ('a','2021'), ('c','2024');"
            ))?;
            if !unique {
                db.execute("INSERT INTO reading_file_activity VALUES ('a','2022')", [])?;
            }
            let (date, join) = added_date_query(&db)?;
            assert_eq!(!join.is_empty(), unique);
            let read = |column: &str, tables: &str| -> rusqlite::Result<Vec<Option<String>>> {
                db.prepare(&format!("SELECT {column} FROM files {tables} ORDER BY files.path"))?
                    .query_map([], |r| r.get(0))?.collect()
            };
            let expected = read("(SELECT added_at FROM reading_file_activity WHERE path = files.path)", "")?;
            assert_eq!(read(date, join)?, expected);
            assert_eq!(expected.len(), 3);
            assert_eq!(expected[1], None);
        }
        Ok(())
    }

    #[test]
    fn folder_matching_keeps_korean_display_form() {
        let original = Path::new("/books/서재");
        assert_eq!(key(original), key(&key(original)));
        assert_eq!(display(key(original).to_str().unwrap()), "/books/서재");
        assert_ne!(key(original), original);
    }

    #[test]
    fn empty_legacy_sort_uses_the_filename_in_ascending_order() {
        use crate::browser::{Browser, Sort};
        let lib = Library { local: true, snapshot: Some(Snapshot::default()), ..Default::default() };
        let (browser, _) = Browser::for_library(&lib);
        assert_eq!(browser.sort, Sort::from_key("name"));
        assert!(!browser.descending);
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

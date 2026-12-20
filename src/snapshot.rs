//! Read a point-in-time BookManager catalog. Never open the Electron profile for writing.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use anyhow::{Context, Result, ensure};
use chrono::{Duration, Local, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use unicode_normalization::{UnicodeNormalization, is_nfc, is_nfd};

use crate::library::{Book, Collection, Library, Folder};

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
    thumbnail_directory: PathBuf,
    app_color_mode: String,
    app_accent: String,
    motion_preference: String,
    folder_view_mode: String,
    folder_sort_order: String,
    folder_sort_key: String,
    folder_item_scales: HashMap<String, f32>,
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
}

impl Display {
    pub fn width(&self) -> f32 {
        // Match the nonlinear scale used by BookManager's useFolderGrid.
        let Some(size) = self.thumbnail.filter(|s| s.is_finite()) else { return 110. };
        let size = size.clamp(1., 100.);
        (72. + size * 0.52 + (size - 75.).max(0.)).round()
    }
}

#[derive(Default)]
pub struct Snapshot {
    pub display: Display,
    pub root: PathBuf,
    thumbnails: PathBuf,
    covers: Vec<Box<str>>,
    pub days: BTreeMap<String, f64>,
    pub local_days: BTreeMap<String, f64>,
    pub completions: BTreeMap<String, usize>,
    pub goals: HashMap<String, [usize; 2]>,
    pub positions: HashMap<usize, String>,
    pub series: HashMap<usize, Arc<str>>,
    pub daily: HashMap<String, Vec<(usize, f64)>>,
    pub local_daily: HashMap<String, Vec<(usize, f64)>>,
    pub local_completed: HashMap<String, usize>,
    pub counts: [usize; 2],
    pub folder_wishes: Vec<usize>,
    pub collection_folders: HashMap<usize, Vec<usize>>,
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
fn key(path: &Path) -> PathBuf {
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
    let mut cursor = path.as_path();
    let mut missing = Vec::new();
    while !index.contains_key(cursor) {
        missing.push(cursor);
        cursor = cursor.parent()?;
    }
    let mut parent = index[cursor];
    for path in missing.into_iter().rev() {
        let name = display(path.file_name()?.to_str()?);
        let id = lib.add_folder(name, path.to_path_buf(), String::new(), Some(parent));
        index.insert(path.to_path_buf(), id);
        parent = id;
    }
    Some(parent)
}

fn init_folders(db: &Connection, prefs: &Preferences, lib: &mut Library) -> Result<Folders> {
    let mut index = Folders::new();
    for path in &prefs.libraries {
        let path = key(path);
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
        let id = lib.add_folder(title, path.clone(), display(group), None);
        index.insert(path, id);
    }
    ensure!(!lib.roots.is_empty(), "등록된 라이브러리가 없습니다.");
    let mut query = db.prepare("SELECT folder_path FROM library_folders")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        folder(lib, &mut index, Path::new(row.get_ref(0)?.as_str()?));
    }
    for path in prefs.folder_favorites.iter().chain(&prefs.favorites) {
        let path = key(path);
        if path.is_absolute() {
            let id = *index.entry(path.clone()).or_insert_with(|| {
                let id = lib.folders.len();
                let name = display(path.file_name().unwrap_or_default().to_string_lossy().as_ref());
                lib.folders.push(Folder { path, name, ..Default::default() });
                id
            });
            if !lib.favorites.contains(&id) {
                lib.favorites.push(id);
            }
        }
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
        let prefs: Preferences = serde_json::from_slice(&std::fs::read(root.join("preferences.json"))?)?;
        let db = open(&root)?;
        let mut lib = Library { local: true, ..Library::default() };
        let mut dirs = init_folders(&db, &prefs, &mut lib)?;
        let settings = Display {
            dark: prefs.app_color_mode == "dark",
            accent: ["blue", "indigo", "mint", "rose", "orange", "forest", "plum", "slate"]
                .iter().position(|s| *s == prefs.app_accent).unwrap_or_default(),
            motion: crate::settings::Motion::preference(&prefs.motion_preference),
            sort: prefs.folder_sort_key,
            order: prefs.folder_sort_order,
            view: prefs.folder_view_mode,
            thumbnail: prefs.folder_item_scales.get("thumbnail").copied(),
        };
        let mut snapshot = Self { root, display: settings, thumbnails: prefs.thumbnail_directory, ..Self::default() };
        let count = db.query_row("SELECT count(*) FROM files", [], |r| r.get::<_, usize>(0))?;
        lib.books.try_reserve_exact(count)?;
        snapshot.covers.try_reserve_exact(count)?;
        let mut strings = HashMap::new();
        let series = if db.column_exists(None, "files", "series")? { "coalesce(series,'')" } else { "''" };
        let mut stmt = db.prepare(&format!(
            "SELECT path, coalesce(title, ''), coalesce(writer, ''), coalesce(genre, ''), coalesce(publisher, ''),
                upper(ltrim(ext, '.')), cast(size AS INTEGER), cast(mtime AS INTEGER),
                cast(page_count AS INTEGER), cast(coalesce(nullif(rating_override,''),rating) AS REAL),
                cast(has_metadata AS INTEGER), coalesce(nullif(cover_override_path,''),thumb_path,''), {series} FROM files"))?;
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
            if !text(12).trim().is_empty() {
                snapshot.series.insert(lib.books.len(), pool(&mut strings, text(12).trim()));
            }
            lib.books.push(Book {
                title,
                author: display(text(2)),
                genre: pool(&mut strings, text(3)),
                publisher: pool(&mut strings, text(4)),
                format: pool(&mut strings, text(5)),
                folder: dir,
                size: row.get::<_, i64>(6).unwrap_or(0).max(0) as u64,
                modified: row.get(7).unwrap_or_default(),
                pages: row.get(8).unwrap_or_default(),
                rating: row.get::<_, f64>(9).unwrap_or_default().round().clamp(0., 10.) as u8,
                incomplete: row.get::<_, i32>(10).unwrap_or_default() == 0,
                percent: 0,
                marks: 0,
                want: false,
                cover: None,
                file: Some(PathBuf::from(filename)),
            });
            let name = Path::new(text(11)).file_name().and_then(|f| f.to_str()).unwrap_or_default();
            snapshot.covers.push(name.into());
        }
        for idx in 0..lib.folders.len() {
            let mut children = std::mem::take(&mut lib.folders[idx].children);
            children.sort_by(|a, b| lib.folders[*a].name.cmp(&lib.folders[*b].name));
            lib.folders[idx].children = children;
        }
        lib.index();
        snapshot.load_activity(&db, &dirs, &mut lib)?;
        lib.snapshot = Some(snapshot);
        Ok(lib)
    }

    fn load_activity(&mut self, db: &Connection, dirs: &Folders, lib: &mut Library) -> Result<()> {
        let item = |lib: &Library, path: &str| -> Option<usize> {
            let path = Path::new(path);
            let parent = path.parent()?;
            let dir = dirs.get(parent).or_else(|| dirs.get(&key(parent)))?;
            let file = Path::new(path.file_name()?);
            lib.folders[*dir].direct.iter().find(|&&id| lib.books[id].file.as_deref() == Some(file)).copied()
        };
        let mut query = db.prepare(
            "SELECT file_path, status, page_index, page_count, scroll_percent,
             position_seconds, duration_seconds, locator_json FROM reading_states
             WHERE deleted_at='' AND status != 'unread' ORDER BY last_read_at DESC")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let Some(id) = item(lib, row.get_ref(0)?.as_str()?) else { continue };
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
                format!("{} / {}p", (index + 1).min(b.pages), b.pages)
            } else {
                b.format.to_string()
            };
            self.positions.insert(id, position);
            lib.recent.push(id);
            if b.percent == 100 {
                lib.finished.push(id);
            } else {
                lib.reading.push(id);
            }
        }
        let cutoff = (Utc::now() - Duration::days(14)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        for column in ["added_at", "updated_at"] {
            let mut query = db.prepare(&format!(
                "SELECT a.path FROM reading_file_activity a JOIN files f ON f.path=a.path
                 WHERE a.{column}>=?1 ORDER BY a.{column} DESC, a.path LIMIT 1000"))?;
            let mut rows = query.query([&cutoff])?;
            while let Some(row) = rows.next()? {
                if let Some(id) = item(lib, row.get_ref(0)?.as_str()?) {
                    if column == "added_at" { lib.added.push(id) } else { lib.updated.push(id) }
                }
            }
        }
        let mut query = db.prepare("SELECT id,name,kind FROM reading_lists ORDER BY created_at")?;
        let mut members = db.prepare(
            "SELECT path,is_directory FROM reading_list_members WHERE list_id=?1 ORDER BY added_at DESC")?;
        let mut lists = query.query([])?;
        while let Some(list) = lists.next()? {
            let wish = list.get_ref(2)?.as_str()? == "wishlist";
            let mut set = Collection { name: list.get(1)?, files: vec![], folders: vec![] };
            let mut folders = vec![];
            let mut rows = members.query([list.get_ref(0)?.as_str()?])?;
            while let Some(member) = rows.next()? {
                let path = member.get_ref(0)?.as_str()?;
                if member.get::<_, bool>(1)? {
                    if let Some(&id) = dirs.get(&key(Path::new(path))) {
                        set.folders.push(lib.folders[id].name.clone());
                        folders.push(id);
                    }
                } else if let Some(id) = item(lib, path) {
                    set.files.push(id);
                }
            }
            if wish {
                for id in set.files {
                    lib.books[id].want = true;
                    lib.wanted.push(id);
                }
                self.folder_wishes = folders;
            } else {
                self.collection_folders.insert(lib.collections.len(), folders);
                lib.collections.push(set);
            }
        }
        let mut query = db.prepare("SELECT date,sum(seconds) FROM reading_daily_activity GROUP BY date")?;
        self.days = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut query = db.prepare("SELECT date,path,sum(seconds) FROM reading_daily_activity GROUP BY date,path")?;
        let mut days = query.query([])?;
        while let Some(r) = days.next()? {
            if let Some(id) = item(lib, r.get_ref(1)?.as_str()?) {
                self.daily.entry(r.get(0)?).or_default().push((id, r.get(2)?));
            }
        }
        let mut query = db.prepare("SELECT date,count(*) FROM reading_completions GROUP BY date")?;
        self.completions = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut query = db.prepare("SELECT month,books,minutes FROM reading_monthly_goals")?;
        self.goals = query.query_map([], |row| Ok((row.get(0)?, [row.get(1)?, row.get(2)?])))?
            .collect::<rusqlite::Result<_>>()?;
        let seed = Local::now().date_naive().to_string().bytes().fold(0usize, |n, c| n * 11 + c as usize);
        let mut seen = HashSet::new();
        let n = lib.books.len();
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
        Ok(())
    }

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

    pub fn reading_state(root: &Path, path: &Path) -> Result<Option<serde_json::Value>> {
        let db = open(root)?;
        Ok(db.query_row(
            "SELECT page_index,page_count,scroll_percent,locator_json,last_read_at,position_seconds,duration_seconds FROM reading_states
             WHERE file_path=?1 AND deleted_at='' AND status!='unread'", [path.to_string_lossy().as_ref()],
            |r| {
                let locator: serde_json::Value = serde_json::from_str(r.get_ref(3)?.as_str().unwrap_or("")).unwrap_or_default();
                let timestamp = chrono::DateTime::parse_from_rfc3339(r.get_ref(4)?.as_str().unwrap_or("")).ok();
                Ok(serde_json::json!({
                    "pageIndex": r.get::<_, i64>(0).unwrap_or_default(),
                    "pageCount": r.get::<_, i64>(1).unwrap_or_default(),
                    "scrollPercent": r.get::<_, f64>(2).unwrap_or_default(),
                    "positionSeconds": r.get::<_, f64>(5).unwrap_or_default(),
                    "durationSeconds": r.get::<_, f64>(6).unwrap_or_default(),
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
        self.snapshot.as_ref().and_then(|s| s.positions.get(&id)).cloned()
            .unwrap_or_else(|| format!("{} / {}p", book.page(), book.pages))
    }

    pub fn wishes(&self) -> usize {
        self.wanted.len() + self.snapshot.as_ref().map_or(0, |s| s.folder_wishes.len())
    }
}


#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(browser.sort, Sort::Title);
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

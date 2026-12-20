//! Read only selected BookManager keys, from an in-memory copy of its Local Storage.
use super::{Mark, storage};
use crate::{import::{identity, Identity}, library::Library, profile};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use rusty_leveldb::{DB, LdbIterator};
use serde::Serialize;
use serde_json::Value;
use std::{collections::{BTreeMap, HashSet}, fs, io::{Read, Write}, path::{Path, PathBuf}};
use unicode_normalization::UnicodeNormalization;

const ORIGINS: [&str; 3] = ["file://", "http://127.0.0.1:5173", "http://localhost:5173"];
const FIELDS: [&str; 2] = ["bookmarks", "highlights"];
const MEMORY_DB: &str = "bookmanager-reader-copy";
const LIMIT: u64 = 128 * 1024 * 1024;

fn inventory(dir: &Path) -> Result<BTreeMap<String, Identity>> {
    let mut names = BTreeMap::new();
    let mut total = 0u64;
    let number = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|x| x.is_ascii_digit());
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name != "CURRENT" && !name.strip_prefix("MANIFEST-").is_some_and(number)
            && ![".log", ".ldb", ".sst"].iter().any(|s| name.strip_suffix(s).is_some_and(number)) {
            continue;
        }
        let file = identity(&entry.path())?.context("기존 앱의 저장소가 변경됐습니다.")?;
        total = total.saturating_add(file.size);
        ensure!(total <= LIMIT && names.len() < 2048, "기존 앱의 로컬 저장소가 너무 큽니다.");
        names.insert(name, file);
    }
    ensure!(names.get("CURRENT").is_some_and(|f| (1..=64).contains(&f.size)),
        "기존 앱의 로컬 저장소를 확인할 수 없습니다.");
    Ok(names)
}

fn copy_in_memory(dir: &Path) -> Result<DB> {
    ensure!(dir.is_absolute() && !dir.is_symlink() && !dir.parent().is_some_and(Path::is_symlink),
        "기존 앱의 로컬 저장소 경로를 확인해 주세요.");
    let files = inventory(dir)?;
    // Filesystem support is disabled for this crate. All recovery, compaction
    // and lock operations are confined to a private, temporary memory store.
    let mut options = rusty_leveldb::in_memory();
    options.create_if_missing = false;
    options.paranoid_checks = true;
    for (name, stamp) in &files {
        let mut data = Vec::new();
        fs::File::open(dir.join(name))?.take(stamp.size + 1).read_to_end(&mut data)?;
        ensure!(data.len() as u64 == stamp.size, "기존 앱이 저장 중입니다. 잠시 후 다시 시도하세요.");
        if name == "CURRENT" {
            let current = std::str::from_utf8(&data)?.trim_end();
            ensure!(current.starts_with("MANIFEST-") && files.contains_key(current), "잘못된 저장소 정보입니다.");
        }
        let target = Path::new(MEMORY_DB).join(name);
        options.env.open_writable_file(&target)?.write_all(&data)?;
    }
    ensure!(files == inventory(dir)?, "기존 앱이 저장 중입니다. 잠시 후 다시 시도하세요.");
    DB::open(MEMORY_DB, options).context("기존 앱의 주석 사본을 읽을 수 없습니다.")
}

fn string(bytes: &[u8]) -> Option<String> {
    match *bytes.first()? {
        1 => Some(bytes[1..].iter().copied().map(char::from).collect()),
        0 if bytes.len() % 2 == 1 => {
            let words = bytes[1..].as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b));
            char::decode_utf16(words).collect::<Result<String, _>>().ok()
        }
        _ => None,
    }
}

fn prefix(origin: &str, field: &str, latin: bool) -> Vec<u8> {
    storage_key(origin, &format!("bookmanager-viewer-{field}:"),latin)
}

fn storage_key(origin: &str, name: &str, latin: bool) -> Vec<u8> {
    let mut key = format!("_{origin}\0").into_bytes();
    key.push(u8::from(latin));
    if latin { key.extend(name.bytes()); }
    else { key.extend(name.encode_utf16().flat_map(u16::to_le_bytes)); }
    key
}

fn preference(db: &mut DB, name: &str) -> Value {
    for origin in ORIGINS {
        for latin in [true,false] {
            if let Some(bytes) = db.get(&storage_key(origin,name,latin))
                && bytes.len() <= 64 * 1024
                && let Some(s) = string(&bytes)
                && let Ok(value) = serde_json::from_str(&s) {
                return value;
            }
        }
    }
    Value::Null
}

#[derive(Default, Serialize)]
pub struct Counts {
    pub books: usize,
    pub bookmarks: usize,
    pub highlights: usize,
    pub skipped: usize,
    pub inserted: usize,
}

#[derive(Default)]
pub struct Batch {
    pub counts: Counts,
    items: BTreeMap<(String, &'static str), Vec<(String, Mark)>>,
}

fn convert(field: &str, item: &Value, index: usize) -> Option<(String, Mark)> {
    let page = item["pageIndex"].as_u64().unwrap_or_default().min(999_999) as usize;
    let mut text = item[if field == "bookmarks" { "label" } else { "text" }]
        .as_str().unwrap_or("").trim().to_owned();
    if text.is_empty() && field == "bookmarks" { text = format!("{}쪽", page + 1); }
    if text.is_empty() || text.len() > 128 * 1024 || !item.is_object() { return None; }
    let date: String = item["createdAt"].as_str().unwrap_or("").chars().take(70).collect();
    let id = item["id"].as_str().filter(|s| !s.is_empty() && s.len() < 512)
        .map(str::to_owned).unwrap_or_else(|| format!("{date}/{page}/{index}"));
    let color = match item["markerColor"].as_str().or_else(|| item["color"].as_str()) {
        Some("green" | "mint") => 1,
        Some("blue" | "sky") => 2,
        Some("red" | "pink" | "orange") => 3,
        Some("purple" | "violet") => 4,
        _ => 0,
    };
    Some((id, Mark {
        page_index: page, loc: None, start: 0, end: 0, text, color, created_at: date,
        imported: Some(super::relocate::Hint::new(&item["epubPosition"], field == "bookmarks")),
    }))
}

#[derive(Default)]
pub struct Records {
    skipped: usize,
    rows: Vec<(PathBuf, &'static str, Vec<Value>)>,
    links: crate::sidebar::Arrangement,
}

fn collect(db: &mut DB) -> Result<Records> {
    let links = crate::sidebar::Arrangement::imported(&preference(db,crate::sidebar::ORDER),
        &preference(db,crate::sidebar::VISIBLE));
    let mut data = Records { links, ..Default::default() };
    let mut iter = db.new_iter()?;
    let mut size = 0usize;
    for origin in ORIGINS {
        for field in FIELDS {
            for latin in [false, true] {
                let header = prefix(origin, field, latin);
                let start = origin.len() + 2;
                iter.seek(&header);
                while let Some((key, value)) = iter.current() {
                    if !key.starts_with(&header) { break; }
                    iter.advance();
                    size = size.saturating_add(value.len()).saturating_add(key.len());
                    ensure!(size <= 32 * 1024 * 1024, "가져올 주석이 너무 많습니다.");
                    let parsed = string(&key[start..]).and_then(|s| s.split_once(':').map(|p| PathBuf::from(p.1)));
                    let Some(path) = parsed.filter(|p| p.is_absolute() && !p.components()
                        .any(|c| c == std::path::Component::ParentDir)) else { continue };
                    let Some(items) = string(&value).and_then(|v| serde_json::from_str::<Vec<Value>>(&v).ok()) else {
                        data.skipped += 1;
                        continue;
                    };
                    if !items.is_empty() { data.rows.push((path, field, items)); }
                }
            }
        }
    }
    Ok(data)
}

impl Records {
    pub fn for_library(self, lib: &Library) -> Batch {
        let mut batch = Batch::default();
        batch.counts.skipped = self.skipped;
        let mut books = HashSet::new();
        let mut seen = HashSet::new();
        for (path, field, items) in self.rows {
            let Some(id) = lib.lookup(&path) else { continue };
            let Some(file) = lib.path(id).filter(|p| super::kind(p).is_some()) else { continue };
            let book: String = file.to_string_lossy().nfd().collect();
            for (index, value) in items.iter().enumerate() {
                let Some((key, mark)) = convert(field, value, index) else {
                    batch.counts.skipped += 1;
                    continue;
                };
                if !seen.insert((id, field, key.clone())) { continue; }
                books.insert(id);
                if field == "bookmarks" { batch.counts.bookmarks += 1; } else { batch.counts.highlights += 1; }
                batch.items.entry((book.clone(), field)).or_default().push((key, mark));
            }
        }
        batch.counts.books = books.len();
        batch
    }
}

pub fn scan() -> Result<Records> {
    let dir = profile::annotation_source().context("기존 앱의 주석 저장소 경로가 필요합니다.")?;
    if !dir.try_exists()? { return Ok(Records::default()); }
    std::panic::catch_unwind(|| collect(&mut copy_in_memory(&dir)?))
        .map_err(|_| anyhow::anyhow!("기존 앱의 주석 저장소를 읽을 수 없습니다."))?
}

pub fn sync(lib: &mut Library) {
    if profile::annotation_source().is_none() || !lib.local { return; }
    if scan().and_then(|mut records| {
        lib.sidebar_links = std::mem::take(&mut records.links);
        records.for_library(lib).save()
    }).is_err() {
        lib.annotations_deferred = true;
    }
}

fn preserve_before_import(db: &Connection, dir: &Path) -> Result<()> {
    let backup = dir.join("Reader.pre-annotations.sqlite");
    if let Some(existing) = identity(&backup)? {
        ensure!(existing.size != 0, "기존 독서 기록 백업이 비어 있습니다.");
        return Ok(());
    }
    let staging = tempfile::tempdir_in(dir)?;
    let copy = staging.path().join("Reader.sqlite");
    db.execute("VACUUM INTO ?1", [copy.to_str().context("백업 경로를 확인해 주세요.")?])?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&copy, fs::Permissions::from_mode(0o600))?;
    }
    fs::File::open(&copy)?.sync_all()?;
    let check = crate::snapshot::open_immutable(&copy)?.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))?;
    ensure!(check == "ok", "기존 독서 기록 백업을 확인할 수 없습니다.");
    fs::hard_link(&copy, &backup)?;
    Ok(())
}

impl Batch {
    fn merge(mut self, db: &mut Connection) -> Result<Counts> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS legacy_annotations (
            book TEXT NOT NULL, field TEXT NOT NULL, source_id TEXT NOT NULL,
            PRIMARY KEY(book,field,source_id))")?;
        let now = chrono::Local::now().timestamp_millis();
        for ((book, field), items) in self.items {
            let previous: Option<String> = tx.query_row("SELECT json FROM storage WHERE book=?1 AND field=?2",
                params![book, field], |row| row.get(0)).optional()?;
            let mut marks: Vec<Value> = serde_json::from_str(previous.as_deref().unwrap_or("[]"))?;
            let mut saved = HashSet::new();
            for item in &marks {
                let mark: Mark = serde_json::from_value(item.clone())?;
                saved.insert((mark.page_index, mark.text, mark.created_at));
            }
            let before = marks.len();
            for (key, mark) in items {
                let new = tx.execute("INSERT OR IGNORE INTO legacy_annotations VALUES (?1,?2,?3)",
                    params![book, field, key])?;
                if new == 1 && saved.insert((mark.page_index, mark.text.clone(), mark.created_at.clone())) {
                    marks.push(serde_json::to_value(mark)?);
                }
            }
            if marks.len() == before { continue; }
            self.counts.inserted += marks.len() - before;
            let data = serde_json::to_string(&marks)?;
            ensure!(data.len() <= 8 * 1024 * 1024, "한 권의 주석 데이터가 너무 큽니다.");
            tx.execute("INSERT INTO storage(book,field,json,updated) VALUES(?1,?2,?3,?4)
                ON CONFLICT(book,field) DO UPDATE SET json=excluded.json,updated=excluded.updated",
                params![book, field, data, now])?;
        }
        tx.commit()?;
        Ok(self.counts)
    }

    pub fn save(self) -> Result<Counts> {
        if self.items.is_empty() { return Ok(self.counts); }
        let lock = storage::annotation_lock()?;
        lock.try_lock().context("뷰어를 닫은 뒤 주석을 가져오세요.")?;
        let mut db = storage::connect()?;
        preserve_before_import(&db, &profile::root()).context("주석을 가져오기 전 독서 기록 백업에 실패했습니다.")?;
        self.merge(&mut db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn strings(text: &str, latin: bool) -> Vec<u8> {
        let mut out = vec![u8::from(latin)];
        if latin { out.extend(text.bytes()); } else { out.extend(text.encode_utf16().flat_map(u16::to_le_bytes)); }
        out
    }

    #[test]
    fn working_copy_filters_keys_and_merges_exactly_once() {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().canonicalize().unwrap();
        let books = dir.join("books");
        let store = dir.join("leveldb");
        fs::create_dir(&books).unwrap();
        fs::create_dir(&store).unwrap();
        let path = books.join("여행.epub");
        fs::write(&path, b"sample").unwrap();
        let lib = Library::local(vec![books.clone()]).unwrap();
        let env = rusty_leveldb::in_memory();
        let mut source = DB::open(MEMORY_DB, env.clone()).unwrap();
        let mut put = |origin: &str, field: &str, path: &Path, value: Value| {
            let mut key = format!("_{origin}\0").into_bytes();
            key.extend(strings(&format!("bookmanager-viewer-{field}:{}", path.display()), false));
            source.put(&key, &strings(&value.to_string(), false)).unwrap();
        };
        let quote = json!([{"id":"1", "text":"다음 장", "color":"blue", "pageIndex":9}]);
        for origin in ORIGINS {
            put(origin, "highlights", &path, quote.clone());
        }
        put("file://", "bookmarks", &path, json!([{"id":"2","label":"앞 장","pageIndex":1}]));
        put("https://example.org", "highlights", &path, json!([{"text":"제외"}]));
        put("file://", "highlights", &books.join("outside.epub"), quote.clone());
        put("file://", "other", &path, quote.clone());
        source.put(&storage_key("file://",crate::sidebar::ORDER,true),&strings(r#"["authors","collections"]"#,true)).unwrap();
        source.put(&storage_key("file://",crate::sidebar::VISIBLE,false),&strings(r#"{"collections":false}"#,false)).unwrap();
        source.flush().unwrap();
        source.close().unwrap();
        drop(source);
        let base = Path::new(MEMORY_DB);
        for name in env.env.children(base).unwrap() {
            let mut file = fs::File::create(store.join(&name)).unwrap();
            std::io::copy(&mut env.env.open_sequential_file(&base.join(&name)).unwrap(), &mut file).unwrap();
        }
        let before = inventory(&store).unwrap();
        let mut copy = copy_in_memory(&store).unwrap();
        let records = collect(&mut copy).unwrap();
        assert_eq!(records.links.visible().count(),8);
        assert_eq!(records.links.visible().next().unwrap().1,crate::Route::Authors);
        let batch = records.for_library(&lib);
        assert_eq!(batch.counts.books, 1);
        assert_eq!(batch.counts.bookmarks, 1);
        assert_eq!(batch.counts.highlights, 1);
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));").unwrap();
        let key: String = lib.path(0).unwrap().to_string_lossy().nfd().collect();
        let native = json!([{"text":"보존","pageIndex":1,"color":2,"loc":null,"start":0,"end":6,"createdAt":"today"}]);
        db.execute("INSERT INTO storage VALUES(?1,'highlights',?2,0)", params![key, native.to_string()]).unwrap();
        assert_eq!(batch.merge(&mut db).unwrap().inserted, 2);
        let saved: String = db.query_row("SELECT json FROM storage WHERE field='highlights'", [], |r| r.get(0)).unwrap();
        let data: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(data[0], native[0]);
        assert_eq!(data[1]["text"], "다음 장");
        assert_eq!(data[1]["color"], 2);
        db.execute("UPDATE storage SET json='[]' WHERE field='bookmarks'", []).unwrap();
        assert_eq!(collect(&mut copy).unwrap().for_library(&lib).merge(&mut db).unwrap().inserted, 0);
        let bookmarks: String = db.query_row("SELECT json FROM storage WHERE field='bookmarks'", [], |r| r.get(0)).unwrap();
        assert_eq!(bookmarks, "[]");
        assert_eq!(inventory(&store).unwrap(), before);
    }

    #[test]
    fn backup_includes_committed_wal_and_is_kept_after_import() {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().canonicalize().unwrap();
        let db = Connection::open(dir.join("reader.sqlite")).unwrap();
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE prior(item); INSERT INTO prior VALUES(10);").unwrap();
        preserve_before_import(&db, &dir).unwrap();
        db.execute("UPDATE prior SET item=20", []).unwrap();
        preserve_before_import(&db, &dir).unwrap();
        let backup = crate::snapshot::open_immutable(&dir.join("Reader.pre-annotations.sqlite")).unwrap();
        assert_eq!(backup.query_row("SELECT item FROM prior", [], |r| r.get::<_, usize>(0)).unwrap(), 10);
    }

    #[test]
    fn only_valid_chromium_strings_are_accepted() {
        assert_eq!(string(&[1, 0xe9]).unwrap(), "é");
        assert_eq!(string(&strings("한글", false)).unwrap(), "한글");
        for b in [&[0, 0][..], &[0, 0, 0xd8], &[2], &[]] { assert!(string(b).is_none()); }
    }
}

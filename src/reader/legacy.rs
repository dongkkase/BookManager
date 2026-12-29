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
const FIELDS: [&str; 5] = ["bookmarks", "highlights", "state", "external-state", "comic-flow"];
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
    let limit=if matches!(name,crate::narration::options::STORE|crate::authors::store::MANUAL|crate::authors::store::AUTO) { 8 * 1024 * 1024 } else {64 * 1024};
    for origin in ORIGINS {
        for latin in [true,false] {
            if let Some(bytes) = db.get(&storage_key(origin,name,latin))
                && bytes.len() <= limit
                && let Some(s) = string(&bytes)
                && let Ok(value) = serde_json::from_str(&s) {
                return value;
            }
        }
    }
    Value::Null
}

pub(crate) fn cleaner_preferences()->Result<[Value;2]> {
    named_preferences(["bookmanager.text-cleaner.settings","bookmanager.text-cleaner.recent-files"])
}

pub(crate) fn named_preferences<const N:usize>(keys:[&str;N])->Result<[Value;N]> where [Value;N]:Default {
    let Some(dir)=profile::annotation_source() else {return Ok(Default::default());};
    if !dir.try_exists()? {return Ok(Default::default());}
    std::panic::catch_unwind(||{
        let mut copy=copy_in_memory(&dir)?;
        Ok(keys.map(|name|preference(&mut copy,name)))
    }).map_err(|_|anyhow::anyhow!("기존 환경 설정을 확인할 수 없습니다."))?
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
    formats:Vec<(&'static str,super::Preferences)>,
    singles:BTreeMap<String,Vec<String>>,
    audio:BTreeMap<String,Vec<f64>>,
    sound:Option<crate::audio::state::Preferences>,
    positions:BTreeMap<String,Value>,
    items: BTreeMap<(String, &'static str), Vec<(String, Mark)>>,
}

fn convert(field: &str, item: &Value, index: usize) -> Option<(String, Mark)> {
    let page = item["pageIndex"].as_u64().unwrap_or_default().min(999_999) as usize;
    let mut text = item[if field == "bookmarks" { "label" } else { "text" }]
        .as_str().unwrap_or("").trim().to_owned();
    if text.is_empty() && field == "bookmarks" { text = format!("{}쪽", page + 1); }
    if text.is_empty() || text.len() > 128 * 1024 || !item.is_object() { return None; }
    let mut date: String = item["createdAt"].as_str().unwrap_or("").chars().take(70).collect();
    if date.is_empty() && let Some(n) = item["createdAt"].as_i64() { date = n.to_string(); }
    let id = item["id"].as_str().filter(|s| !s.is_empty() && s.len() < 512)
        .map(str::to_owned).unwrap_or_else(|| format!("{date}/{page}/{index}"));
    let color = crate::notes::marker(item["color"].as_str().unwrap_or_default());
    let marker_color = item["markerColor"].as_str().map(crate::notes::marker);
    let mut extra=serde_json::Map::new();
    if field == "bookmarks" {
        if let Some(offset) = item["comicScrollPosition"]["offsetRatio"].as_f64() {
            extra.insert("comicScrollPosition".into(), serde_json::json!({"pageIndex":page,"offsetRatio":offset.clamp(0.,1.)}));
        }
        if let Some(mode) = item["flowMode"].as_str().filter(|s| super::Flow::bookmark_mode(s).is_some()) {
            extra.insert("flowMode".into(), mode.into());
        }
        if let Some(percent) = item["scrollPercent"].as_f64() {
            extra.insert("scrollPercent".into(), percent.clamp(0., 100.).into());
        }
    } else if let Some(snippet) = item["snippet"].as_str().filter(|s| !s.is_empty()) {
        extra.insert("snippet".into(), snippet.chars().take(120).collect::<String>().into());
    }
    Some((id.clone(), Mark {
        page_index: page, loc: None, start: 0, end: 0, text, color, created_at: date,
        source_id: Some(id), marker_color, extra,
        imported: Some(super::relocate::Hint::new(&item["epubPosition"], field == "bookmarks")),
    }))
}

#[derive(Default)]
pub struct Records {
    sound:Option<crate::audio::state::Preferences>,
    skipped: usize,
    formats:Vec<(&'static str,super::Preferences)>,
    positions:Vec<(PathBuf,Value)>,
    rows: Vec<(PathBuf, &'static str, Vec<Value>)>,
    links: crate::sidebar::Arrangement,
    library_display:crate::sidebar::libraries::Libraries,
    sections:Option<[bool;3]>,
    daily: crate::daily::Saved,
    profiles: crate::authors::store::Profiles,
}

fn collect(db: &mut DB) -> Result<Records> {
    let links = crate::sidebar::Arrangement::imported(&preference(db,crate::sidebar::ORDER),
        &preference(db,crate::sidebar::VISIBLE));
    let daily = crate::daily::Saved::imported(preference(db,crate::daily::PREFERENCES),preference(db,crate::daily::RECORD));
    let profiles=crate::authors::store::Profiles::imported(preference(db,crate::authors::store::MANUAL),
        preference(db,crate::authors::store::AUTO));
    let preferences=preference(db,"bookmanager-audiobook-preferences");
    let sound=preferences.is_object().then(||crate::audio::state::Preferences::read(&preferences));
    use crate::sidebar::libraries as bar;
    let library_display=bar::Libraries::imported(preference(db,bar::COUNT),preference(db,bar::FIELDS));
    let collapsed=preference(db,bar::COLLAPSED);
    let sections=collapsed.is_object().then(||bar::sections(collapsed));
    let mut data = Records { links, daily, profiles, sound, library_display, sections, ..Default::default() };
    for kind in ["epub","text","pdf","comic"] {
        let value=preference(db,&format!("bookmanager-viewer-prefs:{kind}"));
        if value.is_object() {data.formats.push((kind,super::Preferences::imported(kind,&value)));}
    }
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
                    let navigation=matches!(field,"state"|"external-state");
                    if !navigation {
                        size = size.saturating_add(value.len()).saturating_add(key.len());
                        ensure!(size <= 32 * 1024 * 1024, "가져올 주석이 너무 많습니다.");
                    } else if value.len()>128*1024 || data.positions.len()>=20_000 {continue;}
                    let parsed = string(&key[start..]).and_then(|s| s.split_once(':').map(|p| PathBuf::from(p.1)));
                    let Some(path) = parsed.filter(|p| p.is_absolute() && !p.components()
                        .any(|c| c == std::path::Component::ParentDir)) else { continue };
                    if navigation {
                        if let Some(state)=string(&value).and_then(|v|serde_json::from_str(&v).ok())
                            .and_then(|v|if crate::audio::supports(&path) {crate::audio::state::archive(&v)}
                                else {super::positions::archive(&v)}) {
                            data.positions.push((path,state));
                        }
                        continue;
                    }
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
        let mut batch = Batch{formats:self.formats,sound:self.sound,..Default::default()};
        batch.counts.skipped = self.skipped;
        for (path,position) in self.positions {
            let Some(id)=lib.recent_file(&path) else {continue;};
            let Some(file)=lib.path(id).filter(|p|super::kind(p).is_some() || crate::audio::supports(p)) else {continue;};
            let book=file.to_string_lossy().nfd().collect();
            let slot=batch.positions.entry(book).or_default();
            if position["updatedAt"].as_i64()>slot["updatedAt"].as_i64() {*slot=position;}
        }
        let mut books = HashSet::new();
        let mut seen = HashSet::new();
        for (path, field, items) in self.rows {
            if field=="bookmarks" && crate::audio::supports(&path) {
                let Some(file)=lib.recent_file(&path).and_then(|id|lib.path(id)) else {continue;};
                let times=batch.audio.entry(file.to_string_lossy().nfd().collect()).or_default();
                times.extend(items.iter().filter_map(|v|v["timeSeconds"].as_f64().or_else(||v["time"].as_f64()))
                    .filter(|v|*v>=0.).take(crate::audio::state::MAX_MARKS.saturating_sub(times.len())));
                continue;
            }
            let Some(id) = lib.lookup(&path) else { continue };
            let Some(file) = lib.path(id).filter(|p| super::kind(p).is_some()) else { continue };
            let book: String = file.to_string_lossy().nfd().collect();
            if field=="comic-flow" {
                if super::kind(&file)==Some("comic") && !batch.singles.contains_key(&book) {
                    let names=items.iter().filter_map(Value::as_str)
                        .filter(|v|!v.is_empty() && v.len()<=4096 && !v.contains('\0'))
                        .take(65_536).map(str::to_owned).collect::<Vec<_>>();
                    if !names.is_empty() {batch.singles.insert(book,names);}
                }
                continue;
            }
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
        lib.library_display=records.library_display;
        lib.legacy_sections=records.sections;
        lib.initial_daily = std::mem::take(&mut records.daily);
        lib.profiles = std::mem::take(&mut records.profiles);
        let batch = records.for_library(lib);
        lib.annotation_errors = batch.counts.skipped;
        batch.save()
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
    profile::sync_staged_database(&copy)?;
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
        for (book,names) in self.singles {
            tx.execute("INSERT OR IGNORE INTO storage(book,field,json,updated) VALUES(?1,'comic-flow',?2,?3)",
                params![book,serde_json::to_string(&names)?,now])?;
        }
        for (kind,prefs) in self.formats {
            tx.execute("INSERT OR IGNORE INTO storage(book,field,json,updated) VALUES('',?1,?2,?3)",
                params![format!("prefs:{kind}"),serde_json::to_string(&prefs)?,now])?;
        }
        if let Some(prefs)=self.sound {
            tx.execute("INSERT OR IGNORE INTO storage(book,field,json,updated) VALUES('','prefs:audio',?1,?2)",
                params![prefs.json().to_string(),now])?;
        }
        for (book,mut times) in self.audio {
            let existing:Option<String>=tx.query_row("SELECT json FROM storage WHERE book=?1 AND field='audio-bookmarks'",
                [&book],|r|r.get(0)).optional()?;
            let mut marks:Vec<f64>=match existing {
                Some(raw)=>serde_json::from_str(&raw)?,
                None=>{
                    let old:Option<String>=tx.query_row("SELECT json FROM storage WHERE book=?1 AND field='state'",
                        [&book],|r|r.get(0)).optional()?;
                    old.and_then(|raw|serde_json::from_str::<Value>(&raw).ok()).and_then(|v|v["bookmark"].as_f64())
                        .into_iter().collect()
                }
            };
            times.sort_by(f64::total_cmp);
            let mut changed=false;
            for time in times {
                if tx.execute("INSERT OR IGNORE INTO legacy_annotations VALUES(?1,'audio-bookmarks',?2)",
                    params![book,time.to_string()])?==1 {
                    changed|=crate::audio::state::insert(&mut marks,time);
                }
            }
            if changed {
                tx.execute("INSERT INTO storage(book,field,json,updated) VALUES(?1,'audio-bookmarks',?2,?3)
                    ON CONFLICT(book,field) DO UPDATE SET json=excluded.json,updated=excluded.updated",
                    params![book,serde_json::to_string(&marks)?,now])?;
            }
        }
        for (key,state) in self.positions {
            tx.execute("INSERT INTO storage(book,field,json,updated) VALUES(?1,'legacy-position',?2,?3)
                ON CONFLICT(book,field) DO UPDATE SET json=excluded.json,updated=excluded.updated
                WHERE excluded.updated>storage.updated",
                params![key,state.to_string(),state["updatedAt"].as_i64().unwrap_or_default()])?;
        }
        for ((book, field), items) in self.items {
            let previous: Option<String> = tx.query_row("SELECT json FROM storage WHERE book=?1 AND field=?2",
                params![book, field], |row| row.get(0)).optional()?;
            let mut marks: Vec<Value> = serde_json::from_str(previous.as_deref().unwrap_or("[]"))?;
            let mut saved = HashSet::new();
            for item in &marks {
                let mark: Mark = serde_json::from_value(item.clone())?;
                if let Some(id) = mark.source_id { saved.insert(id); }
            }
            let before = marks.len();
            let mut upgraded = false;
            for (key, mark) in items {
                let new = tx.execute("INSERT OR IGNORE INTO legacy_annotations VALUES (?1,?2,?3)",
                    params![book, field, key])?;
                if new == 1 && saved.insert(key.clone()) {
                    marks.push(serde_json::to_value(mark)?);
                } else if new == 0 {
                    if !mark.extra.is_empty() && let Some(old) = marks.iter_mut().find(|old| old["sourceId"] == key) {
                        for (name, value) in &mark.extra {
                            if old[name].is_null() {
                                old[name] = value.clone();
                                upgraded = true;
                            }
                        }
                    }
                    // Earlier native imports folded all styles into five colors.
                    // Upgrade a single unambiguous match without changing its anchor.
                    let mut matching = marks.iter_mut().filter(|old| old["imported"].is_object()
                        && old["sourceId"].is_null() && old["text"] == mark.text && old["createdAt"] == mark.created_at);
                    if let Some(old) = matching.next() && matching.next().is_none() {
                        old["color"] = mark.color.into();
                        old["sourceId"] = key.into();
                        if let Some(color) = mark.marker_color { old["markerColor"] = color.into(); }
                        upgraded = true;
                    }
                }
            }
            if !upgraded && marks.len() == before { continue; }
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
        if self.items.is_empty() && self.positions.is_empty() && self.formats.is_empty() && self.singles.is_empty()
            && self.audio.is_empty() && self.sound.is_none() { return Ok(self.counts); }
        let lock = storage::annotation_lock()?;
        lock.try_lock().context("뷰어를 닫은 뒤 주석을 가져오세요.")?;
        let mut db = storage::connect()?;
        preserve_before_import(&db, &profile::root()).context("주석을 가져오기 전 독서 기록 백업에 실패했습니다.")?;
        self.merge(&mut db)
    }
}

#[cfg(test)]
pub(super) fn epub_positions_for_audit()->Result<BTreeMap<String,Value>> {
    let root=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").context("BM_AUDIT_SNAPSHOT")?);
    let dir=PathBuf::from(std::env::var_os("BM_LEGACY_ANNOTATIONS").context("BM_LEGACY_ANNOTATIONS")?);
    let stamps=inventory(&dir)?;
    let mut copy=copy_in_memory(&dir)?;
    let records=collect(&mut copy)?;
    let library=crate::snapshot::Snapshot::load(root)?;
    let batch=records.for_library(&library);
    ensure!(inventory(&dir)?==stamps,"원본이 변경되어 검사 중단");
    Ok(batch.positions.into_iter().filter(|(path,state)|{
        super::kind(Path::new(path))==Some("epub") && state["epubPosition"].is_object()
    }).collect())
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
    fn bookmark_import_preserves_valid_view_modes_and_clamps_percentages() {
        let source = json!({"pageIndex":3,"label":"등대","flowMode":"scroll","scrollPercent":21.5,
            "comicScrollPosition":{"offsetRatio":0.45},"url":"unrelated"});
        let (_, mark) = convert("bookmarks", &source, 0).unwrap();
        assert_eq!(mark.extra.len(), 3);
        assert_eq!(mark.extra["flowMode"], "scroll");
        assert_eq!(mark.extra["scrollPercent"], 21.5);
        assert_eq!(mark.extra["comicScrollPosition"]["offsetRatio"], 0.45);
        let (_, invalid) = convert("bookmarks", &json!({"flowMode":"other","scrollPercent":150}), 0).unwrap();
        assert!(!invalid.extra.contains_key("flowMode"));
        assert_eq!(invalid.extra["scrollPercent"], 100.);
    }

    #[test]
    fn bookmark_reimport_fills_missing_position_fields_without_overwriting_or_reviving_deletions() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));").unwrap();
        let source = json!({"id":"original","label":"바다","flowMode":"scroll","scrollPercent":52.});
        let item = convert("bookmarks", &source, 0).unwrap();
        let import = |db: &mut Connection| {
            let mut batch = Batch::default();
            batch.items.insert(("book".into(), "bookmarks"), vec![item.clone()]);
            batch.merge(db).unwrap().inserted
        };
        let read = |db: &Connection| -> Value {
            let raw: String = db.query_row("SELECT json FROM storage", [], |r| r.get(0)).unwrap();
            serde_json::from_str(&raw).unwrap()
        };
        assert_eq!(import(&mut db), 1);
        let mut old = read(&db);
        old[0].as_object_mut().unwrap().remove("scrollPercent");
        old[0]["flowMode"] = json!("spread");
        old[0]["pageIndex"] = json!(7);
        db.execute("UPDATE storage SET json=?1", [old.to_string()]).unwrap();
        assert_eq!(import(&mut db), 0);
        old[0]["scrollPercent"] = json!(52.);
        assert_eq!(read(&db), old);
        db.execute("UPDATE storage SET json='[]'", []).unwrap();
        assert_eq!(import(&mut db), 0);
        assert_eq!(read(&db), json!([]));
    }

    #[test]
    fn keeps_line_style_separate_from_ink_and_upgrades_only_the_matching_import() {
        let source = json!({"pageIndex":4,"text":"책 속 문장","color":"strikethrough","markerColor":"cyan",
            "id":"1735729200000-0","createdAt":"2025. 1. 1. 오후 8:00:00"});
        let (id,mark)=convert("highlights",&source,0).unwrap();
        assert_eq!((mark.color,mark.marker_color),(11,Some(8)));
        let mut old=serde_json::to_value(&mark).unwrap();
        old.as_object_mut().unwrap().remove("sourceId");
        old.as_object_mut().unwrap().remove("markerColor");
        old["color"]=json!(0);
        old["loc"]=json!([3,9]);
        let mut db=Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));
            CREATE TABLE legacy_annotations(book,field,source_id,PRIMARY KEY(book,field,source_id));").unwrap();
        db.execute("INSERT INTO storage VALUES('book','highlights',?1,0)",[json!([old]).to_string()]).unwrap();
        db.execute("INSERT INTO legacy_annotations VALUES('book','highlights',?1)",[&id]).unwrap();
        let mut batch=Batch::default();
        batch.items.insert(("book".into(),"highlights"),vec![(id,mark)]);
        assert_eq!(batch.merge(&mut db).unwrap().inserted,0);
        let after:String=db.query_row("SELECT json FROM storage",[],|r|r.get(0)).unwrap();
        let data:Value=serde_json::from_str(&after).unwrap();
        assert_eq!(data[0]["color"],11);
        assert_eq!(data[0]["markerColor"],8);
        assert_eq!(data[0]["loc"],json!([3,9]));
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
        let audio=books.join("노래.m4b");
        fs::write(&audio,b"sample").unwrap();
        let comic=books.join("다른 책.cbz");
        fs::write(&comic,b"sample").unwrap();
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
        put("file://","comic-flow",&comic,json!(["chapter/10.png",false,""]));
        put("file://","comic-flow",&path,json!(["not a comic"]));
        put("file://","state",&path,json!({"pageIndex":1,"pageCount":4,"updatedAt":120,"extra":"omit"}));
        put(ORIGINS[2],"state",&path,json!({"pageIndex":2,"pageCount":4,"updatedAt":320,"extra":"omit"}));
        put("file://","bookmarks",&audio,json!([{"time":10},{"timeSeconds":3.},{"time":10.5},{"timeSeconds":11}]));
        put("file://","external-state",&audio,json!({"updatedAt":222,"positionSeconds":40,"durationSeconds":60}));
        source.put(&storage_key("file://","bookmanager-audiobook-preferences",true),
            &strings(r#"{"skipForward":60,"playbackRate":1.5,"extra":"omit"}"#,true)).unwrap();
        for kind in ["pdf","epub"] {
            source.put(&storage_key("file://",&format!("bookmanager-viewer-prefs:{kind}"),true),
                &strings(r#"{"flowMode":"auto","zoom":135,"extra":"omit"}"#,true)).unwrap();
        }
        use crate::sidebar::libraries as bar;
        source.put(&storage_key("file://",bar::COUNT,true),&strings("12",true)).unwrap();
        source.put(&storage_key("file://",bar::FIELDS,false),&strings(r#"{"folders":false,"files":true}"#,false)).unwrap();
        source.put(&storage_key("file://",bar::COLLAPSED,true),&strings(r#"{"reading":true,"folders":false}"#,true)).unwrap();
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
        assert_eq!(records.library_display.info,[false,true,true]);
        assert_eq!(records.library_display.count,12);
        assert_eq!(records.sections,Some([false,true,true]));
        assert_eq!(records.links.visible().next().unwrap().1,crate::Route::Authors);
        let batch = records.for_library(&lib);
        assert_eq!(batch.counts.books, 1);
        assert_eq!(batch.counts.bookmarks, 1);
        assert_eq!(batch.counts.highlights, 1);
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));").unwrap();
        let key: String = lib.path(lib.lookup(&path).unwrap()).unwrap().to_string_lossy().nfd().collect();
        let native = json!([{"text":"보존","pageIndex":1,"color":2,"loc":null,"start":0,"end":6,"createdAt":"today"}]);
        db.execute("INSERT INTO storage VALUES(?1,'highlights',?2,0)", params![key, native.to_string()]).unwrap();
        db.execute("INSERT INTO storage VALUES('','prefs:pdf','{}',12)",[]).unwrap();
        assert_eq!(batch.merge(&mut db).unwrap().inserted, 2);
        let pdf:String=db.query_row("SELECT json FROM storage WHERE field='prefs:pdf'",[],|r|r.get(0)).unwrap();
        assert_eq!(pdf,"{}");
        let epub:String=db.query_row("SELECT json FROM storage WHERE field='prefs:epub'",[],|r|r.get(0)).unwrap();
        let prefs:super::super::Preferences=serde_json::from_str(&epub).unwrap();
        assert_eq!((prefs.mode,prefs.zoom),(super::super::Flow::Auto,135.));
        assert!(!epub.contains("omit"));
        let sound=|db:&Connection,field:&str|->Value{
            let raw:String=db.query_row("SELECT json FROM storage WHERE field=?1 AND (book='' OR book LIKE '%.m4b')",
                [field],|r|r.get(0)).unwrap();
            serde_json::from_str(&raw).unwrap()
        };
        assert_eq!(sound(&db,"audio-bookmarks"),json!([3.,10.,11.]));
        assert_eq!(sound(&db,"legacy-position")["positionSeconds"],40.);
        assert_eq!(sound(&db,"prefs:audio")["playbackRate"],1.5);
        assert!(sound(&db,"prefs:audio").get("extra").is_none());
        let position:String=db.query_row("SELECT json FROM storage WHERE field='legacy-position' AND book=?1",[&key],|r|r.get(0)).unwrap();
        let state:Value=serde_json::from_str(&position).unwrap();
        assert!(state.get("extra").is_none() && state["pageIndex"]==2 && state["updatedAt"]==320);
        let saved: String = db.query_row("SELECT json FROM storage WHERE field='highlights'", [], |r| r.get(0)).unwrap();
        let data: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(data[0], native[0]);
        assert_eq!(data[1]["text"], "다음 장");
        assert_eq!(data[1]["color"], 2);
        let singles:String=db.query_row("SELECT json FROM storage WHERE field='comic-flow'",[],|r|r.get(0)).unwrap();
        assert_eq!(singles,r#"["chapter/10.png"]"#);
        db.execute("UPDATE storage SET json='[]' WHERE field IN ('bookmarks','comic-flow','audio-bookmarks')", []).unwrap();
        assert_eq!(collect(&mut copy).unwrap().for_library(&lib).merge(&mut db).unwrap().inserted, 0);
        let bookmarks: String = db.query_row("SELECT json FROM storage WHERE field='bookmarks'", [], |r| r.get(0)).unwrap();
        assert_eq!(bookmarks, "[]");
        assert_eq!(sound(&db,"audio-bookmarks"),json!([]));
        let singles:String=db.query_row("SELECT json FROM storage WHERE field='comic-flow'",[],|r|r.get(0)).unwrap();
        assert_eq!(singles,"[]");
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
    #[ignore = "aggregate checks on a private catalog copy and a read-only settings snapshot"]
    fn preview_imported_positions()->Result<()> {
        let root=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").context("BM_AUDIT_SNAPSHOT")?);
        let dir=PathBuf::from(std::env::var_os("BM_LEGACY_ANNOTATIONS").context("BM_LEGACY_ANNOTATIONS")?);
        let stamps=inventory(&dir)?;
        let mut copy=copy_in_memory(&dir)?;
        let records=collect(&mut copy)?;
        for kind in ["epub","text","pdf","comic"] {
            let item=preference(&mut copy,&format!("bookmanager-viewer-prefs:{kind}"));
            let keys=|v:&Value|v.as_object().map_or(0,|o|o.len());
            println!("{kind}: settings={}, text={}, scroll={}",keys(&item),keys(&item["readerSettings"]),keys(&item["scrollSettings"]));
        }
        let library=crate::snapshot::Snapshot::load(root.clone())?;
        let db=crate::snapshot::open(&root)?;
        let batch=records.for_library(&library);
        println!("format preferences={}",batch.formats.len());
        for (_,prefs) in &batch.formats {
            let encoded=serde_json::to_vec(prefs)?;
            let returned:super::super::Preferences=serde_json::from_slice(&encoded)?;
            ensure!(serde_json::to_vec(&returned)?==encoded,"보기 설정을 복원할 수 없습니다.");
        }
        let mut exact=0;
        let mut newer=0;
        let mut same=0;
        for (name,state) in &batch.positions {
            exact+=usize::from(state["epubPosition"]["textQuote"].is_string());
            let Some(saved)=crate::snapshot::Snapshot::state_from(&db,Path::new(name))? else {continue;};
            same+=usize::from(saved["pageIndex"]==state["pageIndex"]);
            newer+=usize::from(state["updatedAt"].as_i64()>saved["updatedAt"].as_i64());
        }
        println!("file positions={} quote={} newer={} same page={}",batch.positions.len(),exact,newer,same);
        ensure!(inventory(&dir)?==stamps,"원본이 변경되어 검사 중단");
        Ok(())
    }

    #[test]
    fn only_valid_chromium_strings_are_accepted() {
        assert_eq!(string(&[1, 0xe9]).unwrap(), "é");
        assert_eq!(string(&strings("한글", false)).unwrap(), "한글");
        for b in [&[0, 0][..], &[0, 0, 0xd8], &[2], &[]] { assert!(string(b).is_none()); }
    }
}

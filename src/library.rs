//! Read-only catalogs. Display names never serve as filesystem identifiers.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use chrono::{DateTime, Duration, Local, NaiveDate};
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

mod previews;

pub const COUNT: usize = 128_640;
pub const COVER_CANDIDATES: usize = 12;
pub const INITIALS: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
pub const SEED: &str = include_str!("../assets/library.json");
pub const EXTENSIONS: &[&str] = &[
    "epub", "pdf", "txt", "text", "log", "md", "cbz", "zip", "rar", "cbr", "7z", "cb7", "m4b", "m4a", "mp3", "aac",
    "aif", "aiff", "amr", "ape", "caf", "flac", "mka", "oga", "ogg", "opus", "wav", "wave", "webm", "3gp",
];

#[derive(Deserialize)]
pub struct Tile {
    pub index: usize,
    pub image: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
#[derive(Deserialize)]
struct SeedBook {
    id: usize,
    title: String,
    author: String,
    genre: String,
    folder: String,
    format: String,
    publisher: String,
    modified: String,
    pages: u32,
    percent: u8,
    mb: f64,
    cover: usize,
    marks: u32,
    rating: u8,
    want: bool,
    incomplete: bool,
}
#[derive(Deserialize)]
struct SeedFolder {
    name: String,
    count: usize,
    #[serde(default)]
    children: Vec<SeedFolder>,
}
#[derive(Deserialize)]
struct SeedGroup {
    group: String,
}
#[derive(Deserialize)]
struct SeedCollection {
    name: String,
    files: Vec<usize>,
    folders: Vec<String>,
}
#[derive(Default, Clone)]
pub struct Collection {
    pub key: String,
    pub name: String,
    pub created_at: String,
    pub files: Vec<usize>,
    pub folders: Vec<usize>,
    pub original: Option<Box<Collection>>,
    pub(crate) preview: std::sync::OnceLock<Vec<usize>>,
}
#[derive(Deserialize, Clone)]
pub struct Note {
    pub text: String,
    #[serde(default, rename = "snippet")]
    pub excerpt: Option<Box<str>>,
    pub page: u32,
    pub date: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub bookmark: bool,
    #[serde(default,deserialize_with="crate::notes::decode_color")]
    pub color: usize,
    #[serde(default)]
    pub marker_color: Option<usize>,
    #[serde(skip)]
    pub timestamp: Option<i64>,
    #[serde(skip)]
    pub stored: Option<crate::reader::storage::Origin>,
}
impl Note {
    pub fn kind(&self) -> &'static str {
        ["하이라이트","밑줄","취소선","책갈피"][self.style()]
    }
    pub fn label(&self) -> String {
        format!("{} · {}쪽", self.kind(), self.page)
    }
    pub fn snippet(&self) -> String {
        self.text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}
#[derive(Deserialize)]
struct SeedNote {
    #[serde(flatten)]
    note: Note,
    #[serde(rename="type",default)]
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seed {
    featured: Vec<SeedBook>,
    audio: SeedBook,
    folders: Vec<SeedFolder>,
    library_order: Vec<SeedGroup>,
    pub cover_tiles: Vec<Tile>,
    favorites: Vec<String>,
    recent: Vec<usize>,
    suggestions: Vec<usize>,
    summaries: HashMap<usize, String>,
    collections: Vec<SeedCollection>,
    annotations: BTreeMap<usize, Vec<SeedNote>>,
    recent_searches: Vec<String>,
}
#[derive(Default)]
pub struct Book {
    pub title: String,
    /// Only needed when NFC normalization changes the dashboard artwork.
    pub(crate) original_tone: Option<u8>,
    pub author: String,
    pub folder: usize,
    pub genre: Arc<str>,
    pub format: Arc<str>,
    pub publisher: Arc<str>,
    pub size: u64,
    pub modified_ms: i64,
    pub created_ms: i64,
    pub pages: u32,
    pub percent: u8,
    /// Rating in tenths, where 85 is displayed as 8.5 out of 10.
    pub rating: u8,
    pub marks: u32,
    pub want: bool,
    pub incomplete: bool,
    pub cover: Option<usize>,
    pub file: Option<PathBuf>,
}
pub(crate) fn file_millis(time: io::Result<std::time::SystemTime>) -> i64 {
    time.map_or(0, |t| DateTime::<chrono::Utc>::from(t).timestamp_millis())
}

impl Book {
    fn jacket_tone(title: &str) -> u8 {
        title.chars().fold(0, |value, ch| (value * 31 + ch as u32) % 6) as u8
    }

    // DashboardArtwork uses the source title, which can differ from the
    // filename even when both normalize to identical text on macOS.
    pub(crate) fn display_title(raw: &str) -> (String, Option<u8>) {
        if unicode_normalization::is_nfc(raw) { return (raw.to_owned(), None); }
        (raw.nfc().collect(), Some(Self::jacket_tone(raw)))
    }

    pub(crate) fn dashboard_tone(&self) -> usize {
        self.original_tone.unwrap_or_else(|| Self::jacket_tone(&self.title)) as usize
    }

    pub fn rating_label(&self) -> String {
        if self.rating == 0 { "-".into() } else { (f32::from(self.rating) / 10.).to_string() }
    }
    pub fn date(&self) -> String {
        DateTime::from_timestamp_millis(self.modified_ms)
            .unwrap_or_default()
            .with_timezone(&Local)
            .format("%Y.%m.%d")
            .to_string()
    }
    pub fn name(&self) -> String {
        self.file
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().nfc().collect())
            .unwrap_or_else(|| format!("{}.{}", self.title, self.format.to_lowercase()))
    }
    pub fn credit(&self) -> String {
        if self.author.is_empty() { self.format.to_string() } else { format!("{} · {}", self.author, self.format) }
    }
    pub fn page(&self) -> u32 {
        ((u64::from(self.pages) * u64::from(self.percent) + 50) / 100) as u32
    }
    pub fn matches(&self, query: &str) -> bool {
        let text = format!("{}.{} {} {} {}", self.title, self.format, self.author, self.publisher, self.genre)
            .to_lowercase();
        query.split_whitespace().all(|token| {
            if token.chars().all(|c| INITIALS.contains(c)) {
                text.chars().filter_map(initial_char).collect::<String>().contains(token)
            } else {
                text.contains(token) || (self.file.is_some() && self.name().to_lowercase().contains(token))
            }
        })
    }
}

pub(crate) fn reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

#[derive(Default)]
pub struct Folder {
    pub transient: bool,
    pub in_folder_index: bool,
    pub name: String,
    pub group: String,
    pub parent: Option<usize>,
    pub path: PathBuf,
    pub children: Vec<usize>,
    pub direct: Vec<usize>,
    pub count: usize,
    pub bytes: u64,
    pub disk_size: crate::columns::disk::DiskSize,
    pub latest: i64,
    pub created_ms: i64,
    pub modified_ms: i64,
    pub sample: Vec<usize>,
}
// A successful one-level disk read can differ from the saved index. Keep
// display membership separate so opening a folder cannot rewrite the catalog.
#[derive(Default, PartialEq, Eq)]
pub(crate) struct DirectoryListing {
    pub children: Vec<usize>,
    pub files: Vec<usize>,
}

#[derive(Default)]
pub struct Library {
    pub books: Vec<Book>,
    // Directly opened files have stable display IDs but are not part of the
    // registered collection. These records are appended after the catalog.
    pub outside: HashMap<PathBuf,usize>,
    pub(crate) outside_ratings: HashMap<PathBuf,u8>,
    pub(crate) listings: HashMap<usize, DirectoryListing>,
    pub folders: Vec<Folder>,
    pub roots: Vec<usize>,
    pub favorites: Vec<usize>,
    pub favorite_names: HashMap<usize,String>,
    pub sidebar_links: crate::sidebar::Arrangement,
    pub library_display: crate::sidebar::libraries::Libraries,
    pub legacy_sections: Option<[bool;3]>,
    pub recent: Vec<usize>,
    pub added: Vec<usize>,
    pub updated: Vec<usize>,
    pub wanted: Vec<usize>,
    pub folder_wishes: Vec<usize>,
    pub wish_edits: HashSet<usize>,
    pub finished: Vec<usize>,
    pub reading: Vec<usize>,
    pub suggestions: Vec<usize>,
    pub initial_daily: crate::daily::Saved,
    pub explicit_volume: HashSet<usize>,
    pub overridden_covers: HashSet<usize>,
    pub summaries: HashMap<usize, String>,
    pub collections: Vec<Collection>,
    pub catalog_revision: i64,
    pub original_details: HashMap<usize, crate::catalog::Details>,
    pub notes: Vec<(usize, Note)>,
    // The sidebar counts highlights only. The general list can also open bookmarks.
    pub annotation_count: usize,
    pub searches: Vec<String>,
    pub duplicate_counts: HashMap<usize, usize>,
    pub authors: Vec<(String, usize)>,
    pub author_items: Vec<Vec<usize>>,
    pub authored_books: usize,
    pub profiles: crate::authors::store::Profiles,
    pub local: bool,
    pub snapshot: Option<crate::snapshot::Snapshot>,
    pub sync: crate::import::Sync,
    pub registrations: Vec<crate::shared::scan::Registration>,
    pub scan_states: Vec<crate::shared::scan::Status>,
    pub shared: Option<crate::shared::Shared>,
    pub source_version: Option<crate::shared::Revision>,
    pub annotations_deferred: bool,
    pub annotation_errors: usize,
    pub note_read_errors: usize,
    pub note_revision: u64,
    pub activity: crate::snapshot::Activity,
    pub directory_ids: HashMap<PathBuf, usize>,
    pub unavailable: usize,
    pub offline: Vec<PathBuf>,
    pub gaps: Option<std::collections::BTreeMap<usize, crate::volumes::Gap>>,
    pub detecting_gaps: bool,
    pub checked: Option<crate::file_check::Results>,
}

fn initial_char(c: char) -> Option<char> {
    if ('가'..='힣').contains(&c) {
        INITIALS.chars().nth((c as usize - '가' as usize) / 588)
    } else if c.is_ascii_alphanumeric() || INITIALS.contains(c) {
        Some(c.to_ascii_uppercase())
    } else {
        None
    }
}
pub fn initial(text: &str) -> char {
    let Some(first) = text.trim_start().chars().next() else { return '#' };
    if first.is_ascii() {
        return match first { '0'..='9' => '0', 'a'..='z' | 'A'..='Z' => first.to_ascii_uppercase(), _ => '#' };
    }
    const HANGUL: &str = "ㄱㄱㄴㄷㄷㄹㅁㅂㅂㅅㅅㅇㅈㅈㅊㅋㅌㅍㅎ";
    if ('가'..='힣').contains(&first) {
        return HANGUL.chars().nth((first as usize - '가' as usize) / 588).unwrap();
    }
    let normalized = text.trim_start().nfkc().next().unwrap_or(first);
    let head = std::iter::once(normalized).nfd().next().unwrap_or(normalized);
    let code = head as u32;
    match code {
        0x1100..=0x1112 => return HANGUL.chars().nth((code - 0x1100) as usize).unwrap(),
        0x11a8..=0x11c2 => return "ㄱㄱㄱㄴㄴㄴㄷㄹㄹㄹㄹㄹㄹㄹㄹㅁㅂㅂㅅㅅㅇㅈㅊㅋㅌㅍㅎ".chars().nth((code - 0x11a8) as usize).unwrap(),
        0x3041..=0x30ff | 0x31f0..=0x31ff => {
            let kana = match code {
                0x30a1..=0x30f6 => char::from_u32(code - 0x60).unwrap(),
                0x31f0..=0x31ff => "くしすとぬはひふへほむらりるれろ".chars().nth((code - 0x31f0) as usize).unwrap(),
                _ => head,
            };
            for (label, row) in [
                ('あ', "ぁあぃいぅうぇえぉお"), ('か', "かきくけこゕゖ"), ('さ', "さしすせそ"), ('た', "たちっつてと"),
                ('な', "なにぬねの"), ('は', "はひふへほ"), ('ま', "まみむめも"), ('や', "ゃやゅゆょよ"),
                ('ら', "らりるれろ"), ('わ', "ゎわゐゑをん"),
            ] { if row.contains(kana) { return label; } }
        }
        _ => {}
    }
    if normalized.is_numeric() { return '0'; }
    if !normalized.is_alphabetic() { return '#'; }
    let letter = if (0x400..=0x52f).contains(&code) { normalized } else { head };
    letter.to_uppercase().next().unwrap_or(letter)
}

pub fn initial_label(key: char) -> String {
    if key == '0' { "0–9".to_owned() } else { key.to_string() }
}

pub fn number(value: usize) -> String {
    let mut text = value.to_string();
    let mut index = text.len();
    while index > 3 {
        index -= 3;
        text.insert(index, ',');
    }
    text
}
pub fn bytes(value: u64) -> String {
    if value < 1024 {
        return format!("{value} B");
    }
    let mut n = value as f64;
    let mut unit = "B";
    for suffix in ["KB", "MB", "GB", "TB", "PB", "EB"] {
        if n < 1024. {
            break;
        }
        n /= 1024.;
        unit = suffix;
    }
    format!("{n:.1} {unit}")
}

impl Library {
    pub fn registered(&self) -> &[Book] {
        &self.books[..self.books.len()-self.outside.len()]
    }

    pub(crate) fn visible_children(&self, folder: usize) -> &[usize] {
        self.listings.get(&folder).map_or(&self.folders[folder].children, |view| &view.children)
    }

    pub(crate) fn visible_files(&self, folder: usize) -> &[usize] {
        self.listings.get(&folder).map_or(&self.folders[folder].direct, |view| &view.files)
    }

    pub fn recent_file(&self, path: &Path) -> Option<usize> {
        self.lookup(path).or_else(|| self.outside.get(&crate::snapshot::key(path)).copied())
    }

    pub fn reference_folder(&mut self, path: &Path) -> Option<usize> {
        if !path.is_absolute() || path.components().any(|c| c == std::path::Component::ParentDir) { return None; }
        if let Some(id) = self.directory(path) { return Some(id); }
        let id = self.folders.len();
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().nfc().collect();
        self.folders.push(Folder { path: path.to_owned(),name,transient:true,..Default::default() });
        self.directory_ids.insert(crate::snapshot::key(path),id);
        Some(id)
    }

    pub fn outside_book(&mut self, path: &Path) -> Option<usize> {
        self.unregistered_book(path,None)
    }

    pub(crate) fn unregistered_book(&mut self,path:&Path,parent_id:Option<usize>)->Option<usize> {
        if !path.is_absolute() || path.components().any(|c|c == std::path::Component::ParentDir) { return None; }
        let key = crate::snapshot::key(path);
        if let Some(&id) = self.outside.get(&key) {
            if let Some(folder)=parent_id {self.books[id].folder=folder;}
            return Some(id);
        }
        let parent = path.parent()?;
        let (title, original_tone) = Book::display_title(&path.file_stem()?.to_string_lossy());
        let folder = parent_id.unwrap_or_else(|| {
            let id=self.folders.len();
            self.folders.push(Folder {
                name: parent.file_name().unwrap_or_default().to_string_lossy().nfc().collect(),
                path: parent.to_owned(), transient:true, ..Default::default()
            });
            id
        });
        let id = self.books.len();
        self.books.push(Book {
            folder, title, original_tone, file: Some(path.to_owned()), incomplete: true,
            rating: self.outside_ratings.get(&key).copied().unwrap_or_default(),
            format: path.extension().unwrap_or_default().to_string_lossy().to_uppercase().into(),
            ..Default::default()
        });
        self.outside.insert(key,id);
        Some(id)
    }

    pub fn empty() -> Self {
        Self { local: true, ..Default::default() }
    }

    pub(crate) fn add_folder(&mut self, name: String, path: PathBuf, group: String, parent: Option<usize>) -> usize {
        let id = self.folders.len();
        self.folders.push(Folder { name, group, parent, path, ..Default::default() });
        if let Some(p) = parent {
            self.folders[p].children.push(id);
        } else {
            self.roots.push(id);
        }
        id
    }

    pub(crate) fn index(&mut self) {
        for (id, b) in self.books.iter().enumerate() {
            let dir = &mut self.folders[b.folder];
            dir.direct.push(id);
            dir.bytes = dir.bytes.saturating_add(b.size);
            dir.latest = dir.latest.max(b.modified_ms / 1000);
            dir.count += 1;
            if !self.local && dir.sample.len() < COVER_CANDIDATES {
                dir.sample.push(id);
            }
            if b.want {
                self.wanted.push(id);
            }
            if (1..100).contains(&b.percent) {
                self.reading.push(id);
            }
            if b.percent == 100 {
                self.finished.push(id);
            }
        }
        self.index_authors();
        for id in (0..self.folders.len()).rev() {
            if let Some(p) = self.folders[id].parent {
                let (ancestors, descendants) = self.folders.split_at_mut(id);
                let (parent, dir) = (&mut ancestors[p], &descendants[0]);
                parent.bytes = parent.bytes.saturating_add(dir.bytes);
                parent.count += dir.count;
                parent.latest = parent.latest.max(dir.latest);
                if !self.local {
                    parent.sample.extend(dir.sample.iter().take(COVER_CANDIDATES - parent.sample.len()));
                }
            }
        }
    }

    pub fn demo() -> Self {
        let seed: Seed = serde_json::from_str(SEED).expect("validated library fixture");
        let mut lib = Self {
            recent: seed.recent,
            added: (0..186).collect(),
            updated: (0..144).step_by(2).collect(),
            summaries: seed.summaries,
            suggestions: seed.suggestions,
            searches: seed.recent_searches,
            ..Default::default()
        };
        for (id, notes) in seed.annotations {
            lib.notes.extend(notes.into_iter().map(|sample| {
                let mut note = sample.note;
                note.timestamp = note.time();
                if matches!(sample.kind.as_str(),"밑줄"|"취소선") {
                    note.marker_color = Some(note.color);
                    note.color = if sample.kind=="밑줄" { crate::notes::UNDERLINE } else { crate::notes::STRIKE };
                }
                (id,note)
            }));
        }
        lib.annotation_count = lib.notes.iter().filter(|(_, note)| !note.bookmark).count();
        let mut by_name = HashMap::new();
        let mut templates = Vec::new();
        for (folder, meta) in seed.folders.iter().zip(&seed.library_order) {
            let root_path = PathBuf::from("/서재").join(&folder.name);
            let parent = lib.add_folder(folder.name.clone(), root_path.clone(), meta.group.clone(), None);
            for child in &folder.children {
                let id = lib.add_folder(child.name.clone(), root_path.join(&child.name), String::new(), Some(parent));
                by_name.insert(child.name.as_str(), id);
                if child.count > 0 {
                    templates.push(seed.featured.iter().filter(|book| book.folder == child.name).collect::<Vec<_>>());
                }
            }
        }
        lib.favorites = seed.favorites.iter().map(|name| by_name[name.as_str()]).collect();
        lib.collections = seed.collections.into_iter().map(|list| Collection {
            name: list.name,
            files: list.files,
            folders: lib.folders.iter().enumerate()
                .filter_map(|(i, f)| list.folders.contains(&f.name).then_some(i)).collect(),
            ..Default::default()
        }).collect();
        lib.books.reserve_exact(COUNT);
        // Keep the generation order and floating point rounding from web-demo/catalog.js.
        let groups: Vec<Vec<&str>> = [
            "골목 창문 편지 오후 계절 우리 강변 초여름",
            "은하 행성 차원 우주 궤도 시간 별자리 우주선",
            "저택 증인 기차 정원 서재 극장 그림자 미로",
            "도시 여행자 풍경 정거장 자화상 소년 건축가 거리",
            "왕국 마법사 기사 탑 요정 숲 성 용사",
            "학교 친구 방학 이웃 상점 식당 동네 자매",
            "사유 언어 역사 문화 문명 세계 기억 서사",
            "자연 생명 바다 행성계 지구 기계 관측소 빛",
            "회화 음악 연극 무대 조각 미술관 건축 색채",
            "아침 식탁 편지함 주방 하루 다락방 책장 산책",
            "섬 항구 지평선 해안 마을 언덕 호수 계곡",
        ]
        .iter()
        .map(|line| line.split(' ').collect())
        .collect();
        let prefixes: Vec<_> = "가까운 깊은 검은 낮은 낯선 늦은 다른 다섯 달콤한 푸른 마지막 먼 모든 작은 붉은 빛나는 오래된 숨겨진 새로운 하얀 어느 잃어버린 로맨틱한 첫 조용한 차가운 초록빛 커다란 투명한 평행한 흐린 흔들리는".split(' ').collect();
        let endings: Vec<_> = "기록 지도 이야기 비밀 이름 풍경 기억 흔적".split(' ').collect();
        let surnames: Vec<_> = "김이박최정강조윤장임한오서신권황안송전홍유문손심".chars().collect();
        let first: Vec<_> = "서하예지주정시유도승수채은민재현태우연".chars().collect();
        let last: Vec<_> = "윤원아준연훈민영우현재진빈호림경은율".chars().collect();
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let noon =
            |d: NaiveDate| d.and_hms_opt(9, 0, 0).unwrap().and_local_timezone(Local).earliest().unwrap().timestamp();
        let dates: Vec<_> = (0..1500).map(|days| noon(today - Duration::days(days))).collect();
        let fields = seed
            .featured
            .iter()
            .chain([&seed.audio])
            .map(|b| {
                (
                    Arc::<str>::from(b.format.as_str()),
                    Arc::<str>::from(b.genre.as_str()),
                    Arc::<str>::from(b.publisher.as_str()),
                    by_name[b.folder.as_str()],
                )
            })
            .collect::<Vec<_>>();
        for id in 0..COUNT {
            let book = if id < seed.featured.len() || id == seed.audio.id {
                let (sample, ix) = if id == seed.audio.id { (&seed.audio, 24) } else { (&seed.featured[id], id) };
                let (format, genre, publisher, folder) = fields[ix].clone();
                Book {
                    title: sample.title.clone(),
                    original_tone: None,
                    author: sample.author.clone(),
                    folder,
                    genre,
                    format,
                    publisher,
                    created_ms: 0,
                    modified_ms: (noon(NaiveDate::parse_from_str(&sample.modified, "%Y.%m.%d").unwrap())
                        - (id % 90) as i64) * 1000,
                    size: (sample.mb * 1048576.).round() as u64,
                    pages: sample.pages,
                    percent: sample.percent,
                    marks: sample.marks,
                    rating: sample.rating.min(10) * 10,
                    want: sample.want,
                    incomplete: sample.incomplete,
                    cover: Some(sample.cover),
                    file: None,
                }
            } else {
                let i = id - seed.featured.len();
                let series = i / 184 * 23 + i % 23;
                let volume = 8 - (i / 23 + series * 5) % 8;
                let key = series * 7823;
                let pattern = key % templates.len();
                let variant = key / templates.len();
                let group = &templates[pattern];
                let sample = group[series % group.len()];
                let (format, genre, publisher, folder) = fields[sample.id].clone();
                let theme = groups[pattern][variant / prefixes.len() % 8];
                let title = format!(
                    "{} {}의 {} {}권",
                    prefixes[variant % prefixes.len()],
                    theme,
                    endings[variant / prefixes.len() / 8 % 8],
                    volume
                );
                let author = format!(
                    "{}{}{}",
                    surnames[key % surnames.len()],
                    first[key % first.len()],
                    last[key / surnames.len() % last.len()]
                );
                let percent = if i % 4517 == 102 {
                    10 + (i % 80) as u8
                } else if i % 29 == 4 {
                    100
                } else {
                    0
                };
                let day = if id < 186 { id * 14 / 186 } else { 14 + (id - 186) / 90 };
                let mb = (sample.mb * (0.6 + (i * 73 % 120) as f64 / 100.) * 10.).round() / 10.;
                Book {
                    title,
                    original_tone: None,
                    author,
                    folder,
                    genre,
                    format,
                    publisher,
                    size: (mb * 1048576.).round() as u64,
                    modified_ms: (dates[day] - (id % 90) as i64) * 1000,
                    created_ms: 0,
                    pages: 144 + (i * 37 % 145 * 2) as u32,
                    percent,
                    marks: if percent > 0 { 1 + (id % 4) as u32 } else { 0 },
                    rating: 0,
                    want: percent == 0 && id % 773 == 14,
                    incomplete: id % 17 == 0,
                    cover: None,
                    file: None,
                }
            };
            lib.books.push(book);
        }
        lib.index();
        let mut seen = HashSet::new();
        let now = chrono::Utc::now().timestamp_millis();
        for (slot,list) in [&lib.recent,&lib.added,&lib.updated].into_iter().enumerate() {
            for (index,&id) in list.iter().enumerate() {
                lib.activity.dates[slot].insert(id,now-(index as i64 * 13 * crate::recent::DAY / list.len() as i64));
            }
        }
        lib.reading = lib
            .recent
            .iter()
            .chain(&lib.reading)
            .copied()
            .filter(|&i| (1..100).contains(&lib.books[i].percent) && seen.insert(i))
            .collect();
        for &id in &[1, 9, 14, 16] {
            if !lib.suggestions.contains(&id) {
                lib.suggestions.push(id);
            }
        }
        lib
    }

    pub fn export_demo(&self) -> io::Result<()> {
        let mut out = io::BufWriter::new(io::stdout().lock());
        for (id, b) in self.books.iter().enumerate() {
            let fields = serde_json::json!({
                "id":id,"author":b.author,"title":b.title,"format": &*b.format,"genre": &*b.genre,
                "publisher": &*b.publisher,"folder":self.folders[b.folder].name,"pages":b.pages,
                "percent":b.percent,"modified":b.date(),"mb":(b.size as f64/1048576.*10.).round()/10.,
                "rating":b.rating/10,"marks":b.marks,"incomplete":b.incomplete,"want":b.want,"cover":b.cover.unwrap_or(id%24)
            });
            writeln!(out, "{fields}")?;
        }
        out.flush()
    }
    pub fn under(&self, mut node: usize, root: usize) -> bool {
        loop {
            if root == node {
                return true;
            }
            match self.folders[node].parent {
                Some(p) => node = p,
                None => return false,
            }
        }
    }
    pub fn path(&self, id: usize) -> Option<PathBuf> {
        let book = self.books.get(id)?;
        Some(self.folders[book.folder].path.join(book.file.as_ref()?))
    }
    pub fn directory(&self, path: &Path) -> Option<usize> {
        self.directory_ids.get(path).or_else(|| self.directory_ids.get(&crate::snapshot::key(path))).copied()
    }
    pub fn lookup(&self, path: &Path) -> Option<usize> {
        let dir = &self.folders[self.directory(path.parent()?)?];
        let name = path.file_name()?;
        let file = |id: usize| self.books[id].file.as_deref().and_then(Path::file_name);
        dir.direct.iter().copied().find(|&id| file(id) == Some(name)).or_else(|| {
            let key: String = name.to_str()?.nfd().collect();
            dir.direct.iter().copied().find(|&id| file(id).and_then(|n| n.to_str())
                .is_some_and(|f| f.nfd().eq(key.chars())))
        })
    }
    pub fn local(roots: Vec<PathBuf>) -> anyhow::Result<Self> {
        let lib = Self::restore(roots)?;
        anyhow::ensure!(!lib.roots.is_empty(), "읽을 수 있는 폴더를 선택해 주세요.");
        Ok(lib)
    }

    pub fn connections(&self) -> Vec<PathBuf> {
        self.roots.iter().map(|&id| self.folders[id].path.clone()).chain(self.offline.iter().cloned()).collect()
    }

    pub fn restore(roots: Vec<PathBuf>) -> anyhow::Result<Self> {
        let mut lib = Self { local: true, ..Default::default() };
        let mut paths = vec![];
        for path in roots {
            if let Ok(canonical) = path.canonicalize() && canonical.is_dir() {
                paths.push(canonical);
            } else if path.is_absolute() {
                lib.offline.push(path);
            }
        }
        lib.offline.sort();
        lib.offline.dedup();
        paths.sort();
        paths.dedup();
        let mut accepted = Vec::<PathBuf>::new();
        for path in paths {
            if accepted.iter().any(|prev| path.starts_with(prev)) {
                continue;
            }
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().nfc().collect();
            lib.add_folder(name, path.clone(), String::new(), None);
            accepted.push(path);
        }
        let mut dir = 0;
        while dir < lib.folders.len() {
            crate::startup::Progress::Folders(dir).report();
            let folder = lib.folders[dir].path.clone();
            if let Ok(meta) = folder.metadata() {
                lib.folders[dir].created_ms = file_millis(meta.created());
                lib.folders[dir].modified_ms = file_millis(meta.modified());
            }
            let mut entries = match fs::read_dir(&folder) {
                Ok(files) => files.filter_map(|f| f.ok()).collect::<Vec<_>>(),
                Err(_) => {
                    lib.unavailable += 1;
                    dir += 1;
                    continue;
                }
            };
            entries.sort_by_key(|f| f.file_name());
            for entry in entries {
                let name = entry.file_name();
                let Ok(kind) = entry.file_type() else {
                    lib.unavailable += 1;
                    continue;
                };
                let file = entry.path();
                if kind.is_dir() {
                    if name.as_encoded_bytes().starts_with(b".") {
                        continue;
                    }
                    lib.add_folder(name.to_string_lossy().nfc().collect(), file, String::new(), Some(dir));
                    continue;
                }
                if !kind.is_file() {
                    continue;
                }
                let ext = file.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
                if !EXTENSIONS.contains(&ext.as_str()) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    lib.unavailable += 1;
                    continue;
                };
                let (title, original_tone) = Book::display_title(&file.file_stem().unwrap_or_default().to_string_lossy());
                lib.books.push(Book {
                    title,
                    original_tone,
                    folder: dir,
                    author: String::new(),
                    format: ext.to_ascii_uppercase().into(),
                    genre: "".into(),
                    publisher: "".into(),
                    size: meta.len(),
                    modified_ms: file_millis(meta.modified()),
                    created_ms: file_millis(meta.created()),
                    pages: 0,
                    percent: 0,
                    marks: 0,
                    rating: 0,
                    want: false,
                    incomplete: true,
                    cover: None,
                    file: Some(file),
                });
            }
            dir += 1;
        }
        crate::startup::Progress::Indexing.report();
        lib.index();
        lib.index_previews();
        lib.directory_ids = lib.folders.iter().enumerate()
            .map(|(i, f)| (crate::snapshot::key(&f.path), i)).collect();
        lib.local_dates();
        lib.latest_books();
        Ok(lib)
    }
}

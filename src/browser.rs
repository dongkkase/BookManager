use std::collections::{BTreeMap, BTreeSet, HashSet};
use crate::library::{initial, Library};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    Dashboard,
    All,
    Libraries,
    Folder(usize),
    Favorites,
    Collections,
    Collection(usize),
    Recent,
    Added,
    Updated,
    Want,
    Finished,
    Reading,
    Authors,
    Author(usize),
    Notes,
    Missing,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum Entry {
    Folder(usize),
    Book(usize),
    Note(usize),
    Collection(usize),
    Author(usize),
}
impl Entry {
    pub fn book(self, lib: &Library) -> Option<usize> {
        match self {
            Self::Book(i) => Some(i),
            Self::Note(ix) => lib.notes.get(ix).map(|n| n.0),
            _ => None,
        }
    }
    pub fn note(self, lib: &Library) -> Option<&crate::library::Note> {
        let Self::Note(ix) = self else { return None };
        lib.notes.get(ix).map(|n| &n.1)
    }
    fn as_item(self, lib: &Library) -> Self {
        self.book(lib).map(Self::Book).unwrap_or(self)
    }
    pub fn title(self, lib: &Library) -> &str {
        match self {
            Self::Folder(i) => &lib.folders[i].name,
            Self::Book(i) => &lib.books[i].title,
            Self::Note(i) => &lib.books[lib.notes[i].0].title,
            Self::Collection(i) => &lib.collections[i].name,
            Self::Author(i) => &lib.authors[i].0,
        }
    }
    pub fn format(self, lib: &Library) -> &str {
        match self {
            Self::Folder(_) => "폴더",
            Self::Book(i) => &lib.books[i].format,
            Self::Note(i) => &lib.books[lib.notes[i].0].format,
            Self::Collection(_) => "컬렉션",
            Self::Author(_) => "저자",
        }
    }
    pub fn size(self, lib: &Library) -> u64 {
        match self {
            Self::Book(i) => lib.books[i].size,
            Self::Folder(i) => lib.folders[i].bytes,
            _ => 0,
        }
    }
    pub fn date(self, lib: &Library) -> i64 {
        match self {
            Self::Book(i) => lib.books[i].modified,
            Self::Note(i) => lib.books[lib.notes[i].0].modified,
            Self::Folder(i) => lib.folders[i].latest,
            _ => 0,
        }
    }
    pub fn sample(self, lib: &Library) -> Option<usize> {
        match self {
            Self::Book(i) => Some(i),
            Self::Note(i) => lib.notes.get(i).map(|n| n.0),
            Self::Folder(i) => lib.folders[i].sample.first().copied(),
            Self::Collection(i) => lib.collections[i].files.first().copied(),
            Self::Author(_) => None,
        }
    }
    pub fn info(self, lib: &Library) -> String {
        match self {
            Self::Book(i) => lib.books[i].credit(),
            Self::Note(i) => {
                let note = &lib.notes[i].1;
                format!("{} · {}", note.label(), note.snippet())
            }
            Self::Folder(_) => "폴더".into(),
            Self::Collection(i) => {
                format!("도서 {}권 · 폴더 {}개", lib.collections[i].files.len(), lib.collections[i].folders.len())
            }
            Self::Author(i) => format!("저자 · {}권", lib.authors[i].1),
        }
    }
}
impl Route {
    pub fn title(self, lib: &Library) -> &str {
        match self {
            Self::All => "전체 도서",
            Self::Libraries => "서재",
            Self::Dashboard => "대시보드",
            Self::Folder(i) => &lib.folders[i].name,
            Self::Favorites => "즐겨찾기",
            Self::Collections => "컬렉션",
            Self::Collection(i) => &lib.collections[i].name,
            Self::Recent => "최근 읽음",
            Self::Added => "최근 추가됨",
            Self::Updated => "최근 업데이트 됨",
            Self::Want => "읽고 싶은 책",
            Self::Finished => "완독한 책",
            Self::Reading => "읽는 중",
            Self::Authors => "저자",
            Self::Author(i) => &lib.authors[i].0,
            Self::Notes => "주석",
            Self::Missing => "누락 권수 확인",
        }
    }
    pub fn parent(self, lib: &Library) -> Self {
        match self {
            Self::Folder(i) => lib.folders[i].parent.map(Self::Folder).unwrap_or(Self::Libraries),
            Self::Author(_) => Self::Authors,
            Self::Collection(_) => Self::Collections,
            _ => Self::Dashboard,
        }
    }
}

#[derive(Debug, Default, PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum View {
    Table,
    Tile,
    #[default]
    Grid,
}
#[derive(Debug, Default, PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum Sort {
    #[default]
    Date,
    Title,
    Author,
    Size,
    Format,
    Rating,
    Progress,
}
impl Sort {
    pub fn text(self) -> &'static str {
        match self {
            Self::Date => "수정일",
            Self::Title => "제목",
            Self::Author => "작가",
            Self::Size => "용량",
            Self::Format => "형식",
            Self::Rating => "평점",
            Self::Progress => "읽기 진도",
        }
    }
}
#[derive(Debug, Default, PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum Group {
    #[default]
    Off,
    Format,
    Genre,
    Directory,
}
impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "그룹화",
            Self::Format => "형식",
            Self::Genre => "장르",
            Self::Directory => "폴더",
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    #[default]
    Off,
    Unread,
    Reading,
    Done,
    Wish,
    Rated,
    Incomplete,
}
impl Filter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "필터",
            Self::Unread => "읽지 않음",
            Self::Reading => "읽는 중",
            Self::Done => "완독",
            Self::Wish => "읽고 싶은 책",
            Self::Rated => "평점 있음",
            Self::Incomplete => "메타데이터 없음",
        }
    }
}

#[derive(Default)]
pub struct Selection {
    pub indices: BTreeSet<usize>,
    pub active: Option<usize>,
    pub anchor: Option<usize>,
    pub bytes: u64,
}
impl Selection {
    pub fn choose(&mut self, index: usize, extend: bool, toggle: bool, entries: &[Entry], lib: &Library) {
        if index >= entries.len() {
            return;
        }
        let anchor = self.anchor.unwrap_or(index).min(entries.len() - 1);
        if !toggle {
            self.indices.clear();
            self.bytes = 0;
        }
        if extend {
            for (ix, entry) in entries.iter().enumerate().take(anchor.max(index) + 1).skip(anchor.min(index)) {
                if self.indices.insert(ix) {
                    self.bytes = self.bytes.saturating_add(entry.size(lib));
                }
            }
        } else {
            if !self.indices.insert(index) {
                self.indices.remove(&index);
                self.bytes = self.bytes.saturating_sub(entries[index].size(lib));
            } else {
                self.bytes = self.bytes.saturating_add(entries[index].size(lib));
            }
            self.anchor = Some(index);
        }
        self.active = if self.indices.contains(&index) { Some(index) } else { self.indices.last().copied() };
    }
}

pub struct Browser {
    pub route: Route,
    pub entries: Vec<Entry>,
    pub selection: Selection,
    pub expanded: HashSet<usize>,
    pub sort: Sort,
    pub descending: bool,
    pub view: View,
    pub formats: BTreeSet<String>,
    pub filter: Filter,
    pub query: String,
    pub genre: Option<String>,
    pub initial_filter: Option<char>,
    pub global_search: bool,
    pub recursive: bool,
    pub initials: BTreeMap<char, usize>,
    pub group: Group,
    pub groups: Vec<(usize, String, usize)>,
    pub folded: HashSet<String>,
    pub back: Vec<Route>,
    pub forward: Vec<Route>,
    pub total: u64,
    pub files: usize,
    pub folders: usize,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            route: Route::Dashboard,
            entries: Vec::new(),
            selection: Selection::default(),
            expanded: HashSet::new(),
            sort: Sort::Date,
            descending: true,
            view: View::Grid,
            formats: BTreeSet::new(),
            filter: Filter::Off,
            query: String::new(),
            genre: None,
            initial_filter: None,
            global_search: true,
            recursive: false,
            initials: BTreeMap::new(),
            group: Group::Off,
            groups: Vec::new(),
            folded: HashSet::new(),
            back: Vec::new(),
            forward: Vec::new(),
            total: 0,
            files: 0,
            folders: 0,
        }
    }
}
impl Browser {
    pub fn for_library(lib: &Library) -> (Self, f32) {
        let mut browser = Self::default();
        let mut width = 110.;
        if let Some(s) = &lib.snapshot {
            browser.view = match s.display.view.as_str() {
                "tile" => View::Tile,
                "table" => View::Table,
                _ => View::Grid,
            };
            browser.sort = match s.display.sort.as_str() {
                "title" | "name" => Sort::Title,
                "author" | "writer" => Sort::Author,
                "size" => Sort::Size,
                "ext" | "type" => Sort::Format,
                "rating" => Sort::Rating,
                "progress" => Sort::Progress,
                _ => Sort::Date,
            };
            browser.descending = s.display.order != "asc";
            width = s.display.width();
        } else if lib.local {
            browser.sort = Sort::Title;
            browser.descending = false;
        }
        (browser, width)
    }

    pub fn reset_filters(&mut self) {
        self.initial_filter = None;
        self.query.clear();
        self.formats.clear();
        self.filter = Filter::Off;
        self.genre = None;
    }
    pub fn visit(&mut self, target: Route, lib: &Library, push: bool) {
        if push && target != self.route {
            self.back.push(self.route);
            self.forward.clear();
        }
        if let Route::Folder(i) = target {
            let mut node = Some(i);
            while let Some(id) = node {
                self.expanded.insert(id);
                node = lib.folders[id].parent;
            }
        }
        self.route = target;
        self.reset_filters();
        self.folded.clear();
        self.rebuild(lib);
    }
    pub fn all(&mut self, lib: &Library) {
        let n = self.entries.len();
        self.selection = Selection {
            indices: (0..n).collect(),
            active: self.selection.active.or((n > 0).then_some(0)),
            anchor: (n > 0).then_some(0),
            bytes: self.entries.iter().map(|e| e.size(lib)).sum(),
        };
    }
    pub fn filter_on(&self) -> bool {
        self.filter != Filter::Off
            || !self.formats.is_empty()
            || self.initial_filter.is_some()
            || !self.query.is_empty()
            || self.genre.is_some()
    }
    pub fn rebuild(&mut self, lib: &Library) {
        let mut entries = std::mem::take(&mut self.entries);
        entries.clear();
        self.total = 0;
        self.files = 0;
        self.folders = 0;
        self.groups.clear();
        self.initials.clear();
        self.selection = Selection::default();
        if self.route == Route::Dashboard {
            return;
        }
        let query = self.query.nfc().collect::<String>().to_lowercase();
        let whole = !query.is_empty() && self.global_search && !matches!(self.route, Route::Missing | Route::Notes);
        let source = if whole { Route::All } else { self.route };
        let flatten = self.recursive || !query.is_empty();
        let mut books = |list: &[usize]| entries.extend(list.iter().copied().map(Entry::Book));
        match source {
            Route::All => entries.extend((0..lib.books.len()).map(Entry::Book)),
            Route::Libraries => entries.extend(lib.roots.iter().copied().map(Entry::Folder)),
            Route::Folder(i) => {
                if flatten {
                    entries.extend(
                        lib.books
                            .iter()
                            .enumerate()
                            .filter(|(_, b)| lib.under(b.folder, i))
                            .map(|(j, _)| Entry::Book(j)),
                    );
                } else {
                    entries.extend(lib.folders[i].children.iter().copied().map(Entry::Folder));
                    entries.extend(lib.folders[i].direct.iter().copied().map(Entry::Book));
                }
            }
            Route::Favorites => entries.extend(lib.favorites.iter().copied().map(Entry::Folder)),
            Route::Recent => books(&lib.recent),
            Route::Added => books(&lib.added),
            Route::Updated => books(&lib.updated),
            Route::Want => {
                books(&lib.wanted);
                if let Some(s) = &lib.snapshot {
                    entries.extend(s.folder_wishes.iter().copied().map(Entry::Folder));
                }
            }
            Route::Finished => books(&lib.finished),
            Route::Reading => books(&lib.reading),
            Route::Authors => entries.extend((0..lib.authors.len()).map(Entry::Author)),
            Route::Author(i) => entries.extend(
                lib.books
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.author == lib.authors[i].0)
                    .map(|(id, _)| Entry::Book(id)),
            ),
            Route::Collections => entries.extend((0..lib.collections.len()).map(Entry::Collection)),
            Route::Collection(i) => {
                let list = &lib.collections[i];
                books(&list.files);
                if let Some(folders) = lib.snapshot.as_ref().and_then(|s| s.collection_folders.get(&i)) {
                    entries.extend(folders.iter().copied().map(Entry::Folder));
                } else {
                    entries.extend(
                    lib.folders
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| list.folders.contains(&f.name))
                        .map(|(i, _)| Entry::Folder(i)),
                    );
                }
            }
            Route::Notes => entries.extend((0..lib.notes.len()).map(Entry::Note)),
            Route::Missing => {
                if !lib.local {
                    entries.extend([4, 8, 13].map(Entry::Book));
                } else if let Some(gaps) = &lib.gaps {
                    entries.extend(gaps.keys().copied().map(Entry::Book));
                }
            }
            Route::Dashboard => unreachable!(),
        }
        entries.retain(|item| {
            if self.initial_filter.is_some_and(|c| initial(item.title(lib)) != c) {
                return false;
            }
            if let Some(id) = item.book(lib) {
                let b = &lib.books[id];
                let gap = (source == Route::Missing).then(|| lib.gaps.as_ref()?.get(&id)).flatten();
                if !query.is_empty() && !b.matches(&query)
                    && !gap.is_some_and(|g| g.title.to_lowercase().contains(&query) || g.label().contains(&query))
                    && !item.note(lib).is_some_and(|note| note.snippet().nfc().collect::<String>().to_lowercase().contains(&query)
                        || note.label().contains(&query)) {
                    return false;
                }
                if !self.formats.is_empty() && !self.formats.contains(&*b.format) {
                    return false;
                }
                if self.genre.as_ref().is_some_and(|g| g != &*b.genre) {
                    return false;
                }
                match self.filter {
                    Filter::Off => true,
                    Filter::Unread => b.percent == 0,
                    Filter::Reading => (1..100).contains(&b.percent),
                    Filter::Done => b.percent == 100,
                    Filter::Wish => b.want,
                    Filter::Rated => b.rating > 0,
                    Filter::Incomplete => b.incomplete,
                }
            } else {
                self.formats.is_empty()
                    && self.filter == Filter::Off
                    && self.genre.is_none()
                    && (query.is_empty() || item.title(lib).to_lowercase().contains(&query))
            }
        });
        let preserve_order = matches!(
            source,
            Route::Recent
                | Route::Reading
                | Route::Updated
                | Route::Added
                | Route::Finished
                | Route::Authors
                | Route::Collections
                | Route::Collection(_)
                | Route::Notes
                | Route::Favorites
                | Route::Libraries
        );
        if self.sort != Sort::Date || !self.descending || !preserve_order {
            entries.sort_by(|&a, &b| {
                let order = match (a.as_item(lib), b.as_item(lib)) {
                    (Entry::Folder(_), Entry::Book(_)) => return std::cmp::Ordering::Less,
                    (Entry::Book(_), Entry::Folder(_)) => return std::cmp::Ordering::Greater,
                    (Entry::Book(i), Entry::Book(j)) => {
                        let (x, y) = (&lib.books[i], &lib.books[j]);
                        match self.sort {
                            Sort::Title => x.title.cmp(&y.title),
                            Sort::Date => x.modified.cmp(&y.modified),
                            Sort::Author => x.author.cmp(&y.author),
                            Sort::Size => x.size.cmp(&y.size),
                            Sort::Format => x.format.cmp(&y.format),
                            Sort::Rating => x.rating.cmp(&y.rating),
                            Sort::Progress => x.percent.cmp(&y.percent),
                        }
                    }
                    _ => match self.sort {
                        Sort::Size => a.size(lib).cmp(&b.size(lib)),
                        Sort::Date => a.date(lib).cmp(&b.date(lib)),
                        _ => a.title(lib).cmp(b.title(lib)),
                    },
                };
                if self.descending { order.reverse() } else { order }
            });
        }
        if self.group != Group::Off {
            let mut groups = BTreeMap::<&str, Vec<Entry>>::new();
            for item in entries.drain(..) {
                let key = match (self.group, item.as_item(lib)) {
                    (Group::Genre, Entry::Book(i)) => &*lib.books[i].genre,
                    (Group::Directory, Entry::Book(i)) => lib.folders[lib.books[i].folder].name.as_str(),
                    _ => item.format(lib),
                };
                let key = if key.is_empty() { "미분류" } else { key };
                groups.entry(key).or_default().push(item);
            }
            for (label, group) in groups {
                self.groups.push((entries.len(), label.into(), group.len()));
                if !self.folded.contains(label) {
                    entries.extend(group);
                }
            }
        }
        for (i, entry) in entries.iter().enumerate() {
            self.initials.entry(initial(entry.title(lib))).or_insert(i);
            self.total = self.total.saturating_add(entry.size(lib));
            match entry {
                Entry::Folder(j) => {
                    self.folders += 1;
                    self.files += lib.folders[*j].count;
                }
                _ => self.files += 1,
            }
        }
        self.entries = entries;
    }
}

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use crate::library::{initial, Library};
use crate::columns::sort::compare_names;
use crate::columns::disk::TotalState;
use rayon::slice::ParallelSliceMut;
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
    Checked(usize),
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
    fn initial(self, lib: &Library, route: Route) -> char {
        initial(match self {
            Self::Book(i) => crate::columns::sort::file_name(lib, i),
            _ => self.display(lib, route),
        })
    }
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
    pub fn display(self, lib: &Library, route: Route) -> &str {
        if route == Route::Favorites && let Self::Folder(i) = self
            && let Some(alias) = lib.favorite_names.get(&i) { return alias; }
        self.title(lib)
    }
    pub fn format(self, lib: &Library) -> &str {
        match self {
            Self::Folder(_) => crate::interface::folder_item(),
            Self::Book(i) => &lib.books[i].format,
            Self::Note(i) => &lib.books[lib.notes[i].0].format,
            Self::Collection(_) => crate::interface::tr("컬렉션"),
            Self::Author(_) => crate::interface::tr("저자"),
        }
    }
    pub fn size(self, lib: &Library) -> u64 {
        self.known_size(lib).unwrap_or_default()
    }
    pub(crate) fn modified_ms(self, lib: &Library) -> i64 {
        match self {
            Self::Book(i) => lib.books[i].modified_ms,
            Self::Note(i) => lib.books[lib.notes[i].0].modified_ms,
            Self::Folder(i) => {
                let folder = &lib.folders[i];
                if folder.modified_ms != 0 { folder.modified_ms } else { folder.latest.saturating_mul(1000) }
            }
            _ => 0,
        }
    }
    pub fn date(self, lib: &Library) -> i64 {
        self.modified_ms(lib) / 1000
    }
    pub fn sample(self, lib: &Library) -> Option<usize> {
        match self {
            Self::Book(i) => Some(i),
            Self::Note(i) => lib.notes.get(i).map(|n| n.0),
            Self::Folder(i) => lib.folders[i].sample.first().copied(),
            Self::Collection(_) | Self::Author(_) => None,
        }
    }
    pub(crate) fn cover_candidates(self,lib:&Library) -> Vec<usize> {
        match self {
            Self::Folder(i) => lib.folders[i].sample.clone(),
            Self::Collection(i) => lib.collections[i].cover_candidates(lib).to_vec(),
            _ => self.sample(lib).into_iter().collect(),
        }
    }

    pub fn info(self, lib: &Library) -> String {
        match self {
            Self::Book(i) => lib.books[i].credit(),
            Self::Note(i) => {
                let note = &lib.notes[i].1;
                format!("{} · {}", note.label(), note.snippet())
            }
            Self::Folder(_) => crate::interface::folder_item().to_owned(),
            Self::Collection(i) => {
                let list = &lib.collections[i];
                crate::interface::translated!("폴더 {}개 · 파일 {}개", list.folders.len(), list.files.len())
            }
            Self::Author(i) => crate::interface::translated!("저자 · {}권", lib.authors[i].1),
        }
    }
}
impl Route {
    pub(crate) fn reading_list(self)->bool {
        !matches!(self,Self::Folder(_)|Self::All|Self::Libraries|Self::Missing|Self::Checked(_))
    }

    pub(crate) fn browse_filters(self) -> bool {
        !self.reading_list() || matches!(self, Self::Favorites | Self::Collections | Self::Collection(_))
    }

    pub fn title(self, lib: &Library) -> &str {
        match self {
            Self::All => crate::interface::tr("전체 도서"),
            Self::Libraries => crate::interface::tr("서재"),
            Self::Dashboard => crate::interface::tr("대시보드"),
            Self::Folder(i) => &lib.folders[i].name,
            Self::Favorites => crate::interface::tr("즐겨찾기"),
            Self::Collections => crate::interface::tr("컬렉션"),
            Self::Collection(i) => &lib.collections[i].name,
            Self::Recent => crate::interface::tr("최근 읽음"),
            Self::Added => crate::interface::tr("최근 추가됨"),
            Self::Updated => crate::interface::tr("최근 업데이트 됨"),
            Self::Want => crate::interface::tr("읽고 싶은 책"),
            Self::Finished => crate::interface::tr("완독한 책"),
            Self::Reading => crate::interface::tr("읽는 중"),
            Self::Authors => crate::interface::tr("저자"),
            Self::Author(i) => &lib.authors[i].0,
            Self::Notes => crate::interface::tr("주석"),
            Self::Missing => crate::interface::tr("누락 권수 확인"),
            Self::Checked(tab) => crate::interface::tr(crate::file_check::TABS[tab]),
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
    Activity,
    Title,
    Author,
    Size,
    Format,
    Rating,
    Progress,
    Column(usize),
}
impl Sort {
    pub const BROWSE: [Self; 7] = [
        Self::Column(8), Self::Size, Self::Date, Self::Format, Self::Column(7), Self::Title, Self::Author,
    ];

    pub fn text(self) -> &'static str {
        match self {
            Self::Date => "수정일",
            Self::Activity => "최근 활동",
            Self::Title => "제목",
            Self::Author => "작가",
            Self::Size => "용량",
            Self::Format => "확장자",
            Self::Rating => "평점",
            Self::Progress => "읽기 진도",
            Self::Column(i) => crate::columns::table::heading(i),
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
    Author,
    AuthorSeries,
    Series,
    Title,
    Publisher,
}
impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "그룹화",
            Self::Format => "확장자",
            Self::Genre => "장르",
            Self::Directory => "폴더",
            Self::Author => "작가",
            Self::AuthorSeries => "작가 + 시리즈",
            Self::Series => "시리즈",
            Self::Title => "제목",
            Self::Publisher => "출판사",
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
}
impl Filter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "필터",
            Self::Unread => "미독",
            Self::Reading => "읽는 중",
            Self::Done => "완독",
        }
    }
}

#[derive(Default, Clone)]
pub struct Selection {
    pub indices: BTreeSet<usize>,
    pub active: Option<usize>,
    pub anchor: Option<usize>,
    // Keep additions in click order. A re-sort may also leave a range out
    // of row order. An ordinary contiguous range needs no second copy.
    toggled: Vec<usize>,
    pub bytes: u64,
    pub directories: usize,
    pub file_bytes: u64,
    pub unknown_sizes: usize,
    pub unsupported_covers: usize,
}
impl Selection {
    // Keep the mixed-selection footer constant-time, including during a drag
    // or a hover animation after the user selects the entire library.
    fn count(&mut self, entry: Entry, lib: &Library, added: bool) {
        let known = entry.known_size(lib);
        if known.is_none() && matches!(entry, Entry::Folder(_)) {
            if added { self.unknown_sizes += 1; } else { self.unknown_sizes -= 1; }
        }
        let size = known.unwrap_or_default();
        let adjust = |total: &mut u64| {
            *total = if added { total.saturating_add(size) } else { total.saturating_sub(size) };
        };
        adjust(&mut self.bytes);
        if matches!(entry, Entry::Folder(_)) {
            if added { self.directories += 1; } else { self.directories -= 1; }
        } else {
            adjust(&mut self.file_bytes);
            if !crate::work::cover_format(entry.format(lib)) {
                if added { self.unsupported_covers += 1; } else { self.unsupported_covers -= 1; }
            }
        }
    }

    pub fn from_indices(indices: BTreeSet<usize>, active: Option<usize>, entries: &[Entry], lib: &Library) -> Self {
        let active = active.filter(|i| indices.contains(i)).or_else(|| indices.last().copied());
        let mut next = Self { active, anchor: active, ..Self::default() };
        for &i in &indices { next.count(entries[i], lib, true); }
        next.indices = indices;
        next
    }

    // Shift+arrow normally changes only one edge of a contiguous selection.
    // Rebuild for sparse selections and large jumps where less than half
    // the old range survives, or when a saturated size cannot be subtracted.
    fn resize_range(&mut self, range: std::ops::Range<usize>, entries: &[Entry], lib: &Library) {
        let overlap = self.indices.first().zip(self.indices.last()).and_then(|(&first, &last)| {
            let end = last + 1;
            if end > entries.len() || end - first != self.indices.len() || self.bytes == u64::MAX {
                return None;
            }
            let keep = first.max(range.start)..end.min(range.end);
            (keep.len() >= self.indices.len().div_ceil(2)).then_some((first..end, keep))
        });
        if let Some((old, keep)) = overlap {
            self.toggled.clear();
            for i in (old.start..keep.start).chain(keep.end..old.end) {
                self.indices.remove(&i);
                self.count(entries[i], lib, false);
            }
            for i in (range.start..keep.start).chain(keep.end..range.end) {
                self.indices.insert(i);
                self.count(entries[i], lib, true);
            }
        } else {
            *self = Self::from_indices(range.collect(), None, entries, lib);
        }
    }

    pub fn choose(&mut self, index: usize, extend: bool, toggle: bool, entries: &[Entry], lib: &Library) {
        if index >= entries.len() {
            return;
        }
        if extend {
            let anchor = self.anchor.unwrap_or(index).min(entries.len() - 1);
            self.resize_range(anchor.min(index)..anchor.max(index) + 1, entries, lib);
            self.anchor = Some(anchor);
            self.active = Some(index);
            return;
        }
        if !toggle {
            *self = Self::default();
        }
        if !self.indices.insert(index) {
            self.indices.remove(&index);
            self.toggled.retain(|&i| i != index);
            self.count(entries[index], lib, false);
        } else {
            if toggle { self.toggled.push(index); }
            self.count(entries[index], lib, true);
        }
        self.anchor = Some(index);
        self.active = if self.indices.contains(&index) { Some(index) }
            else { self.toggled.last().or_else(|| self.indices.last()).copied() };
    }
}

pub struct Browser {
    pub revision: u64,
    pub route: Route,
    pub entries: Vec<Entry>,
    pub selection: Selection,
    pub expanded: HashSet<usize>,
    pub sort: Sort,
    pub folder_sort: Option<(Sort,bool)>,
    pub period: u8,
    pub(crate) recent_layout: crate::recent::ToolbarLayout,
    pub descending: bool,
    pub view: View,
    pub author_list: bool,
    pub(crate) author_limit: usize,
    pub(crate) author_pending: VecDeque<Entry>,
    pub book_query: String,
    pub formats: BTreeSet<String>,
    pub format_choices: Vec<(String, usize)>,
    pub initial_choices: Vec<(char, usize)>,
    pub missing_metadata: bool,
    pub filter: Filter,
    pub query: String,
    pub target: crate::find::Target,
    pub matches: Option<crate::find::ResultSet>,
    pub tags: crate::find::tags::Filter,
    pub initial_filter: Option<char>,
    pub global_search: bool,
    pub recursive: bool,
    pub files_only: bool,
    // First item and count from the same pass over the current filtered rows.
    pub initials: BTreeMap<char, (usize, usize)>,
    pub letters: Vec<char>,
    pub offsets: Vec<usize>,
    pub group: Group,
    pub groups: Vec<(usize, String, usize)>,
    // The sorted result including collapsed rows. Kept only for grouped views.
    pub(crate) unfolded: Vec<Entry>,
    pub folded: HashSet<String>,
    pub back: Vec<Route>,
    pub forward: Vec<Route>,
    pub total: u64,
    pub total_state: TotalState,
    pub files: usize,
    pub folders: usize,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            revision: 0,
            route: Route::Dashboard,
            entries: Vec::new(),
            selection: Selection::default(),
            expanded: HashSet::new(),
            sort: Sort::Date,
            folder_sort: None,
            period: 0,
            recent_layout: Default::default(),
            descending: true,
            view: View::Grid,
            author_list: false,
            author_limit: Self::AUTHOR_PAGE,
            author_pending: VecDeque::new(),
            book_query: String::new(),
            formats: BTreeSet::new(),
            format_choices: Vec::new(),
            initial_choices: Vec::new(),
            missing_metadata: false,
            filter: Filter::Off,
            query: String::new(),
            target: crate::find::Target::default(),
            matches: None,
            tags: Default::default(),
            initial_filter: None,
            global_search: true,
            recursive: false,
            files_only: false,
            initials: BTreeMap::new(),
            letters: Vec::new(),
            offsets: Vec::new(),
            group: Group::Off,
            groups: Vec::new(),
            unfolded: Vec::new(),
            folded: HashSet::new(),
            back: Vec::new(),
            forward: Vec::new(),
            total: 0,
            total_state: TotalState::Ready,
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
            browser.sort = Sort::from_key(if s.display.sort.is_empty() { "name" } else { &s.display.sort });
            browser.group = Group::from_key(&s.display.browse.folder_group_key);
            browser.global_search = !matches!(s.display.browse.folder_search_scope.as_str(), "folder" | "current");
            browser.target = match s.display.browse.folder_search_scope.as_str() {
                "all" => crate::find::Target::All, "content" => crate::find::Target::Content,
                _ => crate::find::Target::Metadata,
            };
            browser.descending = s.display.order == "desc";
            width = s.display.width();
        } else if lib.local {
            browser.sort = Sort::from_key("name");
            browser.descending = false;
        }
        (browser, width)
    }

    pub fn reset_filters(&mut self) {
        self.list_defaults();
        self.initial_filter = None;
        self.query.clear();
        self.formats.clear();
        self.filter = Filter::Off;
        self.missing_metadata = false;
        self.files_only = false;
        self.tags = Default::default();
    }
    pub(crate) fn push_history(&mut self, from: Route) {
        self.back.push(from);
        if self.back.len() > 100 { self.back.remove(0); }
        self.forward.clear();
    }

    pub fn visit(&mut self, target: Route, lib: &Library, push: bool) {
        if push && target != self.route { self.push_history(self.route); }
        if let Route::Folder(i) = target {
            // Reveal the path without opening the selected folder itself.
            let mut node = lib.folders[i].parent;
            while let Some(id) = node {
                self.expanded.insert(id);
                node = lib.folders[id].parent;
            }
        }
        if target.independent_sort() {
            self.folder_sort.get_or_insert((self.sort,self.descending));
        } else if let Some((sort,descending)) = self.folder_sort.take() {
            self.sort = sort;
            self.descending = descending;
        }
        let directory = matches!(target, Route::Author(_)) && matches!(self.route, Route::Authors | Route::Author(_));
        let query = directory.then(|| std::mem::take(&mut self.query));
        self.route = target;
        self.author_list = false;
        self.author_limit = Self::AUTHOR_PAGE;
        self.book_query.clear();
        self.reset_filters();
        if let Some(query) = query { self.query = query; }
        self.folded.clear();
        self.rebuild(lib);
    }
    pub fn all(&mut self, lib: &Library) {
        let n = self.entries.len();
        self.selection = Selection {
            indices: (0..n).collect(),
            active: n.checked_sub(1),
            anchor: self.selection.anchor.filter(|&i| i < n),
            ..Selection::default()
        };
        for &entry in &self.entries { self.selection.count(entry, lib, true); }
    }
    pub fn invert(&mut self, lib: &Library) {
        let indices = (0..self.entries.len()).filter(|i| !self.selection.indices.contains(i)).collect();
        let anchor = self.selection.anchor.filter(|&i| i < self.entries.len());
        self.selection = Selection::from_indices(indices, None, &self.entries, lib);
        self.selection.anchor = anchor;
    }
    pub fn filter_on(&self) -> bool {
        self.has_filter_badges() || self.tags.active()
    }
    pub fn has_filter_badges(&self) -> bool {
        self.filter != Filter::Off || self.files_only || self.missing_metadata || self.period != self.route.default_period()
            || !self.formats.is_empty()
            || self.initial_filter.is_some()
            || !self.query.is_empty()
    }
    const AUTHOR_PAGE: usize = 100;

    pub(crate) fn filter_author_books(&mut self, query: &str, lib: &Library) {
        self.book_query = query.to_owned();
        self.author_limit = Self::AUTHOR_PAGE;
        self.rebuild(lib);
    }

    pub(crate) fn more_author_books(&mut self) {
        if !matches!(self.route, Route::Author(_)) || self.author_pending.is_empty() { return; }
        self.author_limit += Self::AUTHOR_PAGE;
        let count = Self::AUTHOR_PAGE.min(self.author_pending.len());
        self.entries.extend(self.author_pending.drain(..count));
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn update_stats(&mut self, lib: &Library) {
        self.keep_selection(lib, Self::rebuild);
    }

    // Preserve file identities, including the Shift anchor and click order.
    fn keep_selection(&mut self, lib: &Library, update: fn(&mut Self, &Library)) {
        let mut old = std::mem::take(&mut self.selection);
        if old.indices.is_empty() && old.anchor.is_none() {
            update(self, lib);
            return;
        }
        let at = |i| self.entries.get(i).copied();
        let active = old.active.and_then(at);
        let anchor = old.anchor.and_then(at);
        let mut ranks = HashMap::with_capacity(old.indices.len());
        if old.toggled.len() == old.indices.len() {
            // A reversed select-all already has its full order in the vector.
            old.indices.clear();
        } else {
            for i in &old.toggled { old.indices.remove(i); }
        }
        for item in old.indices.into_iter().chain(old.toggled).filter_map(at) {
            let rank = ranks.len();
            ranks.entry(item).or_insert(rank);
        }
        update(self, lib);
        let mut ordered = vec![usize::MAX; ranks.len()];
        let mut next_active = None;
        let mut next_anchor = None;
        let indices = self.entries.iter().enumerate().filter_map(|(i, entry)| {
            if Some(*entry) == anchor { next_anchor = Some(i); }
            if Some(*entry) == active { next_active = Some(i); }
            let &rank = ranks.get(entry)?;
            ordered[rank] = i;
            Some(i)
        }).collect();
        ordered.retain(|&i| i != usize::MAX);
        self.selection = Selection::from_indices(indices, next_active.or_else(|| ordered.last().copied()), &self.entries, lib);
        // FolderTab calls selectPaths when a collapsed group removes part of
        // the selection. The remaining active file starts the next Shift range.
        if ordered.len() == ranks.len() { self.selection.anchor = next_anchor; }
        if !ordered.is_sorted() { self.selection.toggled = ordered; }
    }

    pub fn rebuild(&mut self, lib: &Library) {
        self.revision = self.revision.wrapping_add(1);
        self.author_pending = VecDeque::new();
        let mut entries = std::mem::take(&mut self.entries);
        entries.clear();
        self.total = 0;
        self.total_state = TotalState::Ready;
        self.files = 0;
        self.folders = 0;
        self.groups.clear();
        self.offsets.clear();
        self.letters.clear();
        self.unfolded = Vec::new();
        self.initials.clear();
        self.format_choices.clear();
        self.initial_choices.clear();
        self.selection = Selection::default();
        if self.route == Route::Dashboard {
            return;
        }
        let profile = matches!(self.route, Route::Author(_));
        let query = if profile { &self.book_query } else { &self.query };
        let query = query.nfc().collect::<String>().to_lowercase();
        let whole = self.full_search();
        let indexed = self.indexed_search(lib);
        if self.needs_results(lib) { return; }
        let all_tags = self.tags.active() && self.can_search_all() && self.global_search;
        let source = if whole || all_tags { Route::All } else { self.route };
        let flatten = self.recursive || !query.is_empty();
        let mut books = |list: &[usize]| entries.extend(list.iter().copied().map(Entry::Book));
        match source {
            Route::All if indexed => books(&self.matches.as_ref().unwrap().ids),
            Route::All => entries.extend((0..lib.registered().len()).map(Entry::Book)),
            Route::Libraries => entries.extend(lib.roots.iter().copied().map(Entry::Folder)),
            Route::Folder(i) => {
                if flatten && !lib.folders[i].transient && lib.listings.keys().any(|&dir| lib.under(dir, i)) {
                    // Use the same rows as the open folders. Never descend into
                    // an unvisited directory or another registered root on disk.
                    let mut stack = vec![i];
                    let mut seen = HashSet::new();
                    while let Some(folder) = stack.pop() {
                        if !seen.insert(folder) { continue; }
                        books(lib.visible_files(folder));
                        stack.extend(lib.visible_children(folder).iter().rev().copied()
                            .filter(|&child| lib.folders[child].parent == Some(folder)));
                    }
                } else if flatten && !lib.folders[i].transient {
                    entries.extend(
                        lib.registered()
                            .iter()
                            .enumerate()
                            .filter(|(_, b)| lib.under(b.folder, i))
                            .map(|(j, _)| Entry::Book(j)),
                    );
                } else {
                    entries.extend(lib.visible_children(i).iter().copied().map(Entry::Folder));
                    entries.extend(lib.visible_files(i).iter().copied().map(Entry::Book));
                }
            }
            Route::Favorites => entries.extend(lib.favorites.iter().copied().map(Entry::Folder)),
            Route::Recent => books(&lib.recent[..lib.recent.len().min(50)]),
            Route::Added => books(&lib.added),
            Route::Updated => books(&lib.updated),
            Route::Want => {
                // The library already keeps wishes in newest-first order. As in
                // FolderTab, directories precede the books and use descending names.
                entries.extend(lib.folder_wishes.iter().copied().map(Entry::Folder));
                entries.sort_by(|a, b| compare_names(b.title(lib), a.title(lib)));
                entries.extend(lib.wanted.iter().copied().map(Entry::Book));
            }
            Route::Finished => books(&lib.finished),
            Route::Reading => books(&lib.reading),
            Route::Authors => entries.extend(lib.author_directory(&self.query).into_iter().map(Entry::Author)),
            Route::Author(i) => {
                if let Some(items)=lib.author_items.get(i) {books(items);}
            }
            Route::Collections => entries.extend((0..lib.collections.len()).map(Entry::Collection)),
            Route::Collection(i) => {
                let list = &lib.collections[i];
                books(&list.files);
                entries.extend(list.folders.iter().copied().map(Entry::Folder));
            }
            Route::Notes => entries.extend((0..lib.notes.len()).map(Entry::Note)),
            Route::Checked(tab) => {
                if let Some(results) = &lib.checked { entries.extend(results.books(tab).map(Entry::Book)); }
            }
            Route::Missing => {
                if !lib.local {
                    entries.extend([4, 8, 13].map(Entry::Book));
                } else if let Some(gaps) = &lib.gaps {
                    entries.extend(gaps.keys().copied().map(Entry::Book));
                }
            }
            Route::Dashboard => unreachable!(),
        }
        let cutoff = self.period_cutoff(chrono::Utc::now().timestamp_millis());
        // Count after matching the location, query and display options, but before
        // applying the quick filters, so a second choice never disappears.
        let mut formats = BTreeMap::<&str, usize>::new();
        let recent = source.recent().is_some();
        let mut initials = BTreeMap::<char, usize>::new();
        let choosing = !self.formats.is_empty() || self.initial_filter.is_some() || self.filter != Filter::Off;
        entries.retain(|item| {
            if self.files_only && matches!(item, Entry::Folder(_) | Entry::Collection(_)) { return false; }
            if let Some(id) = item.book(lib) {
                let b = &lib.books[id];
                if recent && !b.format.is_empty() { *formats.entry(&b.format).or_default() += 1; }
                if cutoff.is_some_and(|t| source.date(lib,id) < t) { return false; }
                let gap = (source == Route::Missing).then(|| lib.gaps.as_ref()?.get(&id)).flatten();
                if profile && !query.is_empty() && !b.title.to_lowercase().contains(&query)
                    && !b.name().to_lowercase().contains(&query) { return false; }
                if !profile && !indexed && !query.is_empty() && !b.matches(&query)
                    && !gap.is_some_and(|g| g.title.to_lowercase().contains(&query) || g.label().contains(&query))
                    && !item.note(lib).is_some_and(|note| note.snippet().nfc().collect::<String>().to_lowercase().contains(&query)
                        || note.label().contains(&query)) {
                    return false;
                }
                if self.missing_metadata && !b.incomplete || !self.tags.matches(lib, id) {
                    return false;
                }
                if !recent && !b.format.is_empty() { *formats.entry(&b.format).or_default() += 1; }
            } else if self.missing_metadata || self.tags.active()
                || !(source == Route::Authors || query.is_empty() || item.title(lib).to_lowercase().contains(&query)
                    || item.display(lib,source).to_lowercase().contains(&query)) {
                return false;
            }
            if !choosing { return true; }
            let key = item.initial(lib, source);
            *initials.entry(key).or_default() += 1;
            if self.initial_filter.is_some_and(|c| key != c) { return false; }
            let Some(id) = item.book(lib) else { return self.filter == Filter::Off && self.formats.is_empty() };
            let b = &lib.books[id];
            if !self.formats.is_empty() && !self.formats.contains(&*b.format) { return false; }
            match self.filter {
                Filter::Off => true,
                Filter::Unread => b.percent == 0,
                Filter::Reading => (1..100).contains(&b.percent),
                Filter::Done => b.percent == 100,
            }
        });
        if recent {
            // A refresh can remove the last book of the chosen file type.
            for format in &self.formats {
                formats.entry(format.as_str()).or_default();
            }
        }
        self.format_choices.extend(formats.into_iter().map(|(name, count)| (name.to_owned(), count)));
        if !recent { self.format_choices.sort_by_key(|(_, count)| std::cmp::Reverse(*count)); }
        if choosing {
            self.initial_choices.extend(initials);
        }
        if whole && !indexed { entries.truncate(crate::find::LIMIT); }
        let preserve_order = matches!(
            source,
            Route::Reading
                | Route::Finished
                | Route::Authors
                | Route::Notes
                | Route::Libraries
        );
        if profile && self.sort == Sort::Title {
            let names = crate::interface::collation::current();
            entries.par_sort_by(|&a, &b| names.numeric.compare(a.title(lib), b.title(lib)));
        } else if self.sort == Sort::Activity {
            self.sort_by_activity(&mut entries,lib);
        } else if source == Route::Favorites && self.sort != Sort::Column(17) {
            entries.sort_by(|&a,&b| {
                let order = compare_names(a.display(lib,source),b.display(lib,source));
                if self.descending { order.reverse() } else { order }
            });
        } else if !matches!(source, Route::Want | Route::Authors) && (self.sort != Sort::Date || !self.descending || !preserve_order) {
            let (sort, descending) = (self.sort, self.descending);
            entries.par_sort_by(|&a, &b| sort.compare(a.as_item(lib), b.as_item(lib), lib, descending));
        }
        if source == Route::Authors && !entries.is_empty() {
            // Keep alphabetical order within each initial, independent of the folder sort.
            let order = crate::interface::collation::current();
            let mut initials = entries.iter().map(|&entry| (entry.initial(lib, source), entry)).collect::<Vec<_>>();
            initials.sort_by(|a, b| order.initials(a.0, b.0));
            entries.clear();
            entries.extend(initials.into_iter().map(|(_, entry)| entry));
            let mut start = 0;
            for group in entries.chunk_by(|a, b| a.initial(lib, source) == b.initial(lib, source)) {
                self.offsets.push(start);
                self.groups.push((start, crate::library::initial_label(group[0].initial(lib, source)), group.len()));
                start += group.len();
            }
            self.folded.clear();
            self.unfolded = entries;
            self.project_groups(lib);
            return;
        }
        if source.browse_filters() && self.group != Group::Off {
            let mut groups = BTreeMap::<std::borrow::Cow<str>, Vec<Entry>>::new();
            let mut directories = Vec::new();
            for item in entries.drain(..) {
                if matches!(item, Entry::Folder(_) | Entry::Collection(_)) {
                    directories.push(item);
                } else {
                    groups.entry(self.group.name(lib, item)).or_default().push(item);
                }
            }
            entries.extend(directories);
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a,b| compare_names(&a.0, &b.0));
            for (label, group) in groups {
                self.offsets.push(entries.len());
                let label = if self.group == Group::Format { format!(".{}", label.to_ascii_lowercase()) }
                    else { label.into_owned() };
                self.groups.push((entries.len(), label, group.len()));
                entries.extend(group);
            }
            if !self.groups.is_empty() {
                self.unfolded = entries;
                self.project_groups(lib);
                return;
            }
        }
        self.entries = entries;
        self.summarize(lib);
        // Keep the full count, but only expose loaded books to selection and keyboard navigation.
        if profile && self.entries.len() > self.author_limit {
            self.author_pending = self.entries.split_off(self.author_limit).into();
        }
    }

    pub(crate) fn shelf_view(&self) -> View {
        match self.route {
            Route::Authors => View::Grid,
            Route::Author(_) if self.author_list => View::Tile,
            Route::Author(_) => View::Grid,
            _ => self.view,
        }
    }

    pub(crate) fn count_hidden_folders(&self) -> bool {
        self.files_only && !self.recursive && self.query.is_empty() && !self.tags.active() && !self.missing_metadata
            && self.initial_filter.is_none() && self.formats.is_empty() && self.filter == Filter::Off
    }

    pub fn can_search_all(&self) -> bool {
        matches!(self.route, Route::All | Route::Libraries | Route::Folder(_))
    }

    pub fn export_rows(&self) -> &[Entry] {
        if self.groups.is_empty() { &self.entries } else { &self.unfolded }
    }

    pub fn reveal_letter(&mut self, key: char, lib: &Library) -> Option<usize> {
        let &(row, _) = self.initials.get(&key)?;
        let n = self.offsets.partition_point(|&v| v <= row);
        if n == 0 { return Some(row); }
        let i = n - 1;
        if self.folded.remove(&self.groups[i].1) { self.project_groups(lib); }
        Some(self.groups[i].0 + (row - self.offsets[i]))
    }

    // Re-group only when a localized fallback could change a heading or its
    // sort position. A real metadata value can be identical to the fallback.
    pub fn translate_groups(&mut self, lib: &Library, previous: usize) -> bool {
        if self.groups.is_empty() || matches!(self.group, Group::Off | Group::Format | Group::Directory) {
            return false;
        }
        let old = crate::interface::with_language(previous, || crate::interface::tr("미분류"));
        let mut changed = false;
        let mut folded = HashSet::new();
        for ((_, label, count), start) in self.groups.iter().zip(&self.offsets) {
            if !label.contains(old) { continue; }
            changed = true;
            if self.folded.remove(label) {
                for &item in &self.unfolded[*start..*start + count] {
                    folded.insert(self.group.name(lib, item).into_owned());
                }
            }
        }
        self.folded.extend(folded);
        changed
    }

    pub fn project_groups(&mut self, lib: &Library) {
        if !self.groups.is_empty() { self.keep_selection(lib, Self::visible_groups); }
    }

    fn visible_groups(&mut self, lib: &Library) {
        let mut offset = self.groups[0].0;
        self.revision = self.revision.wrapping_add(1);
        self.entries.clear();
        self.entries.extend_from_slice(&self.unfolded[..offset]);
        for (start, name, count) in &mut self.groups {
            *start = self.entries.len();
            let end = offset + *count;
            if !self.folded.contains(name) {
                self.entries.extend_from_slice(&self.unfolded[offset..end]);
            }
            offset = end;
        }
        self.summarize(lib);
    }

    pub(crate) fn sort_index(&mut self) {
        let names = crate::interface::collation::current();
        self.initial_choices.sort_unstable_by(|a, b| names.initials(a.0, b.0));
        let rail = match self.route {
            Route::Authors | Route::Notes => names,
            _ => crate::interface::collation::folder_rail(),
        };
        self.letters.sort_unstable_by(|&a, &b| rail.initials(a, b));
    }

    fn summarize(&mut self, lib: &Library) {
        let rows = if self.groups.is_empty() { &self.entries } else { &self.unfolded };
        let new_index = self.initials.is_empty();
        if new_index {
            for (i, entry) in rows.iter().enumerate() {
                self.initials.entry(entry.initial(lib, self.route)).or_insert((i, 0)).1 += 1;
            }
            if self.initial_choices.is_empty() {
                self.initial_choices.extend(self.initials.iter().map(|(&ch, &(_, count))| (ch, count)));
            }
            self.letters = self.initials.keys().copied().collect();
        }
        self.total = 0;
        self.total_state = TotalState::Ready;
        self.files = 0;
        self.folders = 0;
        // Virtual lists count their visible members. A favorite can point at a whole
        // library, but its contents are not additional rows in Favorites.
        let recursive = !self.route.reading_list();
        let hidden = if let Route::Folder(id) = self.route
            && self.count_hidden_folders() && !lib.folders[id].transient {
            lib.visible_children(id)
        } else { &[] };
        for entry in rows.iter().copied().chain(hidden.iter().copied().map(Entry::Folder)) {
            match entry {
                Entry::Folder(j) => {
                    if !self.files_only { self.folders += 1; }
                    if !recursive { continue; }
                    self.files += lib.folders[j].file_count(&mut self.total_state);
                }
                Entry::Collection(_) => self.folders += 1,
                _ => self.files += 1,
            }
            self.total = self.total.saturating_add(entry.size(lib));
        }
        if new_index { self.sort_index(); }
    }
}

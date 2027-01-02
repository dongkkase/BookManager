//! Keep transient selection and scroll state by location, independently of DB row order.
use super::*;
use crate::settings::Location;
use std::{collections::BTreeSet, path::Path};
use unicode_normalization::UnicodeNormalization;

mod input;
mod address;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Arrival {
    Open,
    History,
    ReturnToList,
}

#[derive(Default)]
pub struct Navigation {
    inputs:input::Inputs,
    pub(crate) address: address::Entry,
    places: VecDeque<(Location, Visit)>,
    origin: Option<(Location, PathBuf)>,
    pub(crate) reveal_child: Option<(usize, usize)>,
    pub(crate) restore_disk: Option<(usize, Option<usize>)>,
    pub cursor: Option<usize>,
    pub checking: u64,
    pub outside: Option<(PathBuf, SharedString)>,
}

#[derive(Default, Clone, PartialEq)]
struct Conditions {
    text: String,
    recent: Option<(u8,Sort,bool)>,
    global: bool,
    target: find::Target,
    recursive: bool,
    files_only: bool,
    filter: Filter,
    missing_metadata: bool,
    formats: BTreeSet<String>,
    tags: find::tags::Filter,
    initial: Option<char>,
    folded: HashSet<String>,
}

impl Conditions {
    fn get(b: &Browser) -> Self {
        Self { text: b.query.clone(), recent: b.route.independent_sort().then_some((b.period,b.sort,b.descending)),
            global: b.global_search, target: b.target, recursive: b.recursive, files_only: b.files_only, filter: b.filter,
            missing_metadata: b.missing_metadata, formats: b.formats.clone(), tags: b.tags.clone(), initial: b.initial_filter, folded: b.folded.clone() }
    }

    fn apply(&self, b: &mut Browser) {
        b.query.clone_from(&self.text);
        if let Some((days,sort,desc)) = self.recent {
            b.period = days;
            b.sort = sort;
            b.descending = desc;
        }
        b.global_search = self.global;
        b.target = self.target;
        b.recursive = self.recursive;
        b.files_only = self.files_only;
        b.filter = self.filter;
        b.missing_metadata = self.missing_metadata;
        b.formats.clone_from(&self.formats);
        b.tags.clone_from(&self.tags);
        b.initial_filter = self.initial;
        b.folded.clone_from(&self.folded);
    }
}

#[derive(PartialEq, Eq, Hash, Clone, Debug)]
enum Item {
    Path(PathBuf),
    Note(PathBuf, String, bool),
    Author(String),
    Collection(String),
    Sample(Entry),
}

impl Item {
    fn capture(e: Entry, lib: &Library) -> Option<Self> {
        if !lib.local { return Some(Self::Sample(e)); }
        Some(match e {
            Entry::Book(i) => Self::Path(lib.path(i)?),
            Entry::Folder(i) => Self::Path(lib.folders.get(i)?.path.clone()),
            Entry::Note(i) => {
                let (id, note) = lib.notes.get(i)?;
                Self::Note(lib.path(*id)?, note.created_at.clone(), note.bookmark)
            }
            Entry::Author(i) => Self::Author(lib.authors.get(i)?.0.clone()),
            Entry::Collection(i) => Self::Collection(lib.collections.get(i)?.key.clone()),
        })
    }

    fn resolve(&self, lib: &Library) -> Option<Entry> {
        match self {
            Self::Path(path) => lib.directory(path).map(Entry::Folder).or_else(|| lib.recent_file(path).map(Entry::Book)),
            Self::Note(file, created, bookmark) => {
                let id = lib.lookup(file)?;
                lib.notes.iter().position(|(i,n)| *i == id && n.created_at == *created && n.bookmark == *bookmark)
                    .map(Entry::Note)
            }
            Self::Author(name) => lib.authors.iter().position(|(s,_)| s == name).map(Entry::Author),
            Self::Collection(key) => lib.collections.iter().position(|list| list.key == *key).map(Entry::Collection),
            Self::Sample(entry) => (!lib.local).then_some(*entry),
        }
    }
}

#[derive(Default)]
struct Visit {
    selected: Vec<Item>,
    active: Option<Item>,
    anchor: Option<Item>,
    offsets: [Option<Point<Pixels>>; 3],
    filters: Conditions,
    input: String,
    origin: Option<(Location, PathBuf)>,
}

impl Visit {
    fn snapshot(&mut self, b: &Browser, lib: &Library) {
        let capture = |ix: usize| Item::capture(*b.entries.get(ix)?, lib);
        self.filters = Conditions::get(b);
        self.active = b.selection.active.and_then(capture);
        self.anchor = b.selection.anchor.and_then(capture);
        self.selected = b.selection.indices.iter().filter_map(|&ix| capture(ix)).collect();
    }

    fn restore_selection(&self, b: &mut Browser, lib: &Library) {
        let anchor = self.anchor.as_ref().and_then(|key| key.resolve(lib))
            .and_then(|path| b.entries.iter().position(|&entry| entry == path));
        if self.selected.is_empty() {
            // A modifier click can remove the last item while retaining its range anchor.
            b.selection.anchor = anchor;
            return;
        }
        let active = self.active.as_ref().and_then(|key| key.resolve(lib));
        let mut cursor = None;
        let mut indices = BTreeSet::new();
        if self.selected.len() < 128 {
            let items = self.selected.iter().filter_map(|v| v.resolve(lib)).collect::<HashSet<_>>();
            for (i, &entry) in b.entries.iter().enumerate() {
                if items.contains(&entry) {
                    indices.insert(i);
                    if Some(entry) == active { cursor = Some(i); }
                    if indices.len() == items.len() { break; }
                }
            }
        } else {
            // Resolving each file separately in one huge directory is quadratic.
            let items = self.selected.iter().collect::<HashSet<_>>();
            for (i, &entry) in b.entries.iter().enumerate() {
                if Item::capture(entry, lib).is_some_and(|key| items.contains(&key)) {
                    indices.insert(i);
                    if Some(entry) == active { cursor = Some(i); }
                }
            }
        }
        b.selection = Selection::from_indices(indices, cursor, &b.entries, lib);
        b.selection.anchor = anchor;
    }
}

impl Navigation {
    fn current(&self, b: &Browser, lib: &Library) -> Option<&Visit> {
        let key = Location::capture(b.route, lib)?;
        self.places.iter().rev().find(|(k,_)| *k == key).map(|(_,v)| v)
    }
    fn remember(&mut self, key: Location, b: &Browser, lib: &Library, offset: Point<Pixels>, input: String) {
        let mut visit = self.places.iter().position(|(k,_)| *k == key)
            .and_then(|i| self.places.remove(i)).map(|(_,v)| v).unwrap_or_default();
        visit.snapshot(b, lib);
        visit.origin.clone_from(&self.origin);
        visit.offsets[b.view as usize] = Some(offset);
        visit.input = input;
        self.places.push_back((key, visit));
        let mut count = 0;
        let keep = self.places.iter().rev().take_while(|(_,v)| {
            count += v.selected.len();
            count <= 250_000
        }).count().clamp(1, 100);
        while self.places.len() > keep { self.places.pop_front(); }
    }
}

pub struct Trail {
    here: Option<Location>,
    back: Vec<Location>,
    forward: Vec<Location>,
    pub(crate) disk: Vec<PathBuf>,
    expanded: Vec<PathBuf>,
}

impl Trail {
    pub fn capture(b: &Browser, lib: &Library) -> Self {
        let ids = |items: &[Route]| items.iter().filter_map(|&r| Location::capture(r, lib)).collect();
        Self { here: Location::capture(b.route, lib), back: ids(&b.back), forward: ids(&b.forward),
            disk: std::iter::once(&b.route).chain(&b.back).chain(&b.forward).filter_map(|route| {
                let Route::Folder(id) = *route else { return None; };
                let folder = lib.folders.get(id)?;
                folder.transient.then(|| folder.path.clone())
            }).collect(),
            expanded: b.expanded.iter().filter_map(|&id| Some(lib.folders.get(id)?.path.clone())).collect() }
    }

    pub fn remap(&mut self,paths:&crate::files::engine::Remap,nav:&mut Navigation) {
        let location=|v:&mut Location|if let Location::Folder(p)=v {paths.update(p);};
        let origin=|pair:&mut Option<(Location,PathBuf)>|if let Some((loc,p))=pair {
            location(loc);
            paths.update(p);
        };
        for place in self.here.iter_mut().chain(&mut self.back).chain(&mut self.forward) {location(place);}
        for path in self.expanded.iter_mut().chain(&mut self.disk) {paths.update(path);}
        for (loc,visit) in &mut nav.places {
            location(loc);
            origin(&mut visit.origin);
            for item in visit.active.iter_mut().chain(&mut visit.anchor).chain(&mut visit.selected) {
                if let Item::Path(p)|Item::Note(p,..)=item {paths.update(p);}
            }
        }
        origin(&mut nav.origin);
        if let Some((p,_))=&mut nav.outside {paths.update(p);}
    }

    pub fn apply(self, b: &mut Browser, lib: &Library) -> Option<Route> {
        let routes = |keys: Vec<Location>| keys.iter().filter_map(|k| k.resolve(lib)).collect();
        b.back = routes(self.back);
        b.forward = routes(self.forward);
        b.expanded.extend(self.expanded.iter().filter_map(|p| lib.directory(p)));
        self.here?.resolve(lib)
    }
}

impl Desk {
    pub fn remember_visit(&mut self, cx: &App) {
        let Some(key) = Location::capture(self.browser.route, &self.lib) else { return };
        if self.browser.route == Route::Dashboard { return; }
        let offset = self.grid_scroll.0.borrow().base_handle.offset();
        self.navigation.remember(key, &self.browser, &self.lib, offset, self.search.read(cx).content.to_string());
    }

    pub(crate) fn saved_scroll(&self) -> Option<Point<Pixels>> {
        self.navigation.current(&self.browser, &self.lib).and_then(|v| v.offsets[self.browser.view as usize])
    }

    pub fn restore_scroll(&self) {
        if let Some(offset) = self.saved_scroll() {
            self.grid_scroll.0.borrow().base_handle.set_offset(offset);
        }
    }

    pub fn restore_visit(&mut self, history: bool, w: &mut Window, cx: &mut Context<Self>) {
        let origin = if history {
            self.navigation.current(&self.browser, &self.lib).and_then(|v| v.origin.clone())
        } else {
            self.navigation.origin.take().filter(|(_,path)| {
                matches!(self.browser.route, Route::Folder(id) if self.lib.folders[id].path.starts_with(path))
            })
        };
        self.navigation.origin = origin;
        let Some(visit) = self.navigation.current(&self.browser, &self.lib) else { return };
        if !history && matches!(self.browser.route, Route::Collections | Route::Collection(_) | Route::Want | Route::Favorites) {
            return;
        }
        if !history && self.browser.route.recent().is_some() {
            // A fresh visit keeps the toolbar choices for this list. Only
            // back/forward navigation resumes its search, selection and scroll.
            let filters = &visit.filters;
            if let Some((days, sort, descending)) = filters.recent {
                let b = &mut self.browser;
                if (b.period, b.sort, b.descending) != (days, sort, descending)
                    || b.formats != filters.formats || b.filter != filters.filter {
                    b.period = days;
                    b.sort = sort;
                    b.descending = descending;
                    b.formats.clone_from(&filters.formats);
                    b.filter = filters.filter;
                    b.rebuild(&self.lib);
                }
            }
            return;
        }
        if history || self.browser.route.independent_sort() {
            if visit.filters != Conditions::get(&self.browser) {
                visit.filters.apply(&mut self.browser);
                self.browser.rebuild(&self.lib);
            }
            self.search.update(cx, |t, cx| t.set(&visit.input, w, cx));
        } else if visit.filters != Conditions::get(&self.browser) {
            return;
        }
        if self.browser.needs_results(&self.lib) {
            self.find.restore_selection = true;
            return;
        }
        self.restore_search_selection();
    }

    pub fn restore_search_selection(&mut self) {
        let Some(visit) = self.navigation.current(&self.browser, &self.lib) else { return; };
        if visit.filters != Conditions::get(&self.browser) { return; }
        visit.restore_selection(&mut self.browser, &self.lib);
        self.restore_scroll();
        if visit.offsets[self.browser.view as usize].is_none() && let Some(i) = self.browser.selection.active {
            self.grid = self.measure_grid();
            self.reveal(i, ScrollStrategy::Center);
        }
    }

    pub(crate) fn rebuild_directory(&mut self) {
        let mut saved=Visit::default();
        saved.snapshot(&self.browser,&self.lib);
        self.browser.rebuild(&self.lib);
        saved.restore_selection(&mut self.browser,&self.lib);
    }

    pub fn enter_folder(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        let parent = self.browser.route;
        let origin = if matches!(parent, Route::Collection(_) | Route::Want | Route::Favorites) {
            Location::capture(parent, &self.lib).map(|r| (r, self.lib.folders[id].path.clone()))
        } else { None };
        self.go(Route::Folder(id), w, cx);
        if origin.is_some() { self.navigation.origin = origin; }
    }

    pub(crate) fn can_go_up(&self) -> bool {
        let route = self.browser.route;
        match route {
            Route::Folder(id) if self.lib.local && self.parent_route(route) == Route::Libraries => {
                self.lib.folders[id].path.parent().is_some()
            }
            Route::Folder(_) | Route::Collection(_) | Route::Finished => true,
            _ => false,
        }
    }

    pub(crate) fn browse_history(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending { return; }
        match self.browser.route {
            Route::Author(_) if !forward => self.visit(Route::Authors, Arrival::ReturnToList, w, cx),
            Route::Collection(_) | Route::Finished if !forward => self.go_up(w, cx),
            Route::Author(_) | Route::Authors | Route::Collection(_) | Route::Finished => {}
            _ => self.history(forward, w, cx),
        }
    }

    pub(crate) fn go_up(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_go_up() || self.pending { return; }
        let route = self.browser.route;
        let parent = self.parent_route(route);
        if matches!(parent, Route::Collections | Route::Collection(_) | Route::Want | Route::Favorites) {
            // Returning through the path bar restores the list that opened
            // the folder, including a search that hid its other entries.
            self.visit(parent, Arrival::ReturnToList, w, cx);
            return;
        }
        let Route::Folder(child) = route else {
            self.go(parent, w, cx);
            return;
        };
        if self.lib.local && parent == Route::Libraries {
            // A registered root can still have a real parent. Browse it
            // without adding it to the catalog or changing the active roots.
            if let Some(path) = self.lib.folders[child].path.parent() {
                self.browse_here(path.to_path_buf(), w, cx);
            }
        } else {
            self.go(parent, w, cx);
        }
        if let Route::Folder(folder) = self.browser.route && folder != child {
            self.navigation.reveal_child = Some((folder, child));
            self.reveal_previous_folder(folder);
        }
    }

    // A freshly reloaded catalog can be missing rows until the disk visit finishes.
    // A selection the user already made during the scan takes precedence.
    pub(crate) fn finish_folder_listing(&mut self, folder: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, fallback)) = self.navigation.restore_disk && id == folder {
            self.navigation.restore_disk = None;
            if self.browser.route == Route::Folder(id) && self.browser.selection.active.is_none() {
                self.restore_search_selection();
                if self.browser.selection.active.is_none() && let Some(row) = fallback
                    && let Some(last) = self.browser.entries.len().checked_sub(1) {
                    self.choose(row.min(last), false, false, w, cx);
                    self.reveal(row.min(last), ScrollStrategy::Nearest);
                }
            }
        }
        self.reveal_previous_folder(folder);
    }

    pub(crate) fn reveal_previous_folder(&mut self, folder: usize) {
        let Some((parent, child)) = self.navigation.reveal_child else { return; };
        if parent != folder || self.browser.route != Route::Folder(parent) { return; }
        if let Some(index) = self.browser.entries.iter().position(|item| *item == Entry::Folder(child)) {
            self.browser.selection.choose(index, false, false, &self.browser.entries, &self.lib);
            self.grid = self.measure_grid();
            self.reveal(index, ScrollStrategy::Nearest);
        } else if self.directories.busy(parent) || self.checking_directory(parent) {
            return;
        }
        self.navigation.reveal_child = None;
    }

    pub fn parent_route(&self, route: Route) -> Route {
        if let Route::Folder(id) = route
            && let Some((location, root)) = &self.navigation.origin
            && self.lib.folders[id].path == *root
            && let Some(route) = location.resolve(&self.lib) {
            return route;
        }
        route.parent(&self.lib)
    }

}

pub(crate) fn history_key(path: &Path) -> String {
    let value: String = path.to_string_lossy().nfc().collect();
    if cfg!(windows) {
        let path = value.replace('/', "\\").to_lowercase();
        if path.len() == 3 && path.ends_with(":\\") { path } else { path.trim_end_matches('\\').to_owned() }
    } else if value == "/" { value } else { value.trim_end_matches('/').to_owned() }
}

pub(crate) fn path_list(values: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    values.into_iter().filter(|v| v.is_absolute() && seen.insert(history_key(v))).take(15).collect()
}

fn typed_path(input: &str, current: Option<&Path>) -> Option<PathBuf> {
    let raw = input.trim();
    let raw = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(raw);
    if raw.is_empty() || raw.len() > 32768 || raw.chars().any(char::is_control) { return None; }
    if raw.starts_with("file:") { return file_url(raw); }
    let mut path = PathBuf::from(raw);
    if let Ok(rest) = path.strip_prefix("~") {
        path = std::env::home_dir()?.join(rest);
    }
    if !path.is_absolute() { path = current?.join(path); }
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => if !resolved.pop() { return None; },
            std::path::Component::CurDir => {}
            _ => resolved.push(component),
        }
    }
    resolved.is_absolute().then_some(resolved)
}

impl Desk {
    pub fn path_history(&self) -> Vec<PathBuf> {
        let local=if self.lib.shared.is_some() {None} else {self.workspace.path_history.clone()};
        let source = local.unwrap_or_else(|| self.lib.snapshot.as_ref()
            .map(|s| s.display.browse.folder_goto_history.clone()).unwrap_or_default());
        path_list(source)
    }

    fn remember_path(&mut self, value: &Path,cx:&mut Context<Self>) {
        self.edit_history(crate::shared::recents::Edit::visit(value),cx);
    }

    fn initial_address(&self) -> String {
        match self.browser.route {
            Route::Folder(i) => self.lib.folders[i].path.to_string_lossy().into_owned(),
            // Reading lists change the idle label, but the editable field
            // still points at the last folder opened in this library.
            route if route.reading_list() && self.inline_address() => self.navigation.places.iter().rev()
                .find_map(|(place, _)| match place {
                    Location::Folder(path) => Some(path),
                    _ => None,
                })
                .filter(|path| self.lib.directory(path).is_some())
                .map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
            _ => String::new(),
        }
    }

    pub fn edit_path(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.form_error = None;
        self.navigation.cursor = None;
        self.navigation.outside = None;
        self.navigation.checking += 1;
        let path = self.initial_address();
        self.menu = if self.inline_address() {
            self.navigation.address = address::Entry::new(&path, self.generation, self.browser.route);
            Menu::Address
        } else { Menu::GoTo };
        self.address.update(cx, |t, cx| {
            t.set_read_only(false);
            t.replace_selection(&path, w, cx);
        });
        self.address.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub fn history_path(&mut self, down: bool, w: &mut Window, cx: &mut Context<Self>) {
        let paths = self.path_history();
        if paths.is_empty() { return; }
        let pos = match self.navigation.cursor {
            Some(ix) if down => (ix + 1).min(paths.len() - 1),
            Some(ix) => ix.saturating_sub(1).min(paths.len() - 1),
            None if down => 0,
            None => paths.len() - 1,
        };
        self.navigation.cursor = Some(pos);
        self.address.update(cx, |t,cx| t.replace_selection(&paths[pos].to_string_lossy(), w, cx));
    }

    pub fn goto(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu == Menu::Address { self.navigation.address.draft = path.to_string_lossy().into_owned().into(); }
        self.address.update(cx, |t, cx| t.set(&path.to_string_lossy(), w, cx));
        self.submit_path(w, cx);
    }

    pub fn submit_path(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending { return; }
        self.navigation.outside = None;
        let current = match self.browser.route {
            Route::Folder(i) => Some(self.lib.folders[i].path.as_path()),
            _ => None,
        };
        let Some(path) = typed_path(&self.address.read(cx).content, current) else {
            if self.menu == Menu::Address {
                if !self.address.read(cx).content.trim().is_empty() { self.invalid_address(w, cx); }
                return;
            }
            self.form_error = Some("이동할 폴더 경로를 확인해 주세요.".into());
            cx.notify();
            return;
        };
        self.navigation.checking += 1;
        let request = self.navigation.checking;
        let generation = self.generation;
        if let Some(i) = self.lib.directory(&path) {
            self.remember_path(&path,cx);
            self.go(Route::Folder(i), w, cx);
            return;
        }
        if let Some(i) = self.lib.lookup(&path) {
            self.edit_history(crate::shared::recents::Edit::visit(&self.lib.folders[self.lib.books[i].folder].path),cx);
            self.show_book_folder(i, w, cx);
            return;
        }
        let value = self.address.read(cx).content.clone();
        self.form_error = Some("경로 확인 중…".into());
        let task = cx.background_spawn(async move { leaf::book_file::locate(&path) });
        cx.spawn_in(w, async move |view,cx| {
            let result = task.await;
            let _ = view.update_in(cx, |s,w,cx| {
                if !matches!(s.menu, Menu::GoTo | Menu::Address) || s.generation != generation || s.navigation.checking != request
                    || s.address.read(cx).content != value { return; }
                match result {
                    Ok((file, info)) if info.is_file() && reading::supported(&file) => {
                        s.remember_path(file.parent().unwrap(),cx);
                        s.open_file(file, vec![], w, cx);
                    }
                    Ok((path, info)) if info.is_dir() => {
                        s.form_error = None;
                        if s.menu == Menu::Address && s.lib.local {
                            s.remember_path(&path, cx);
                            s.browse_here(path, w, cx);
                        } else {
                            s.menu = Menu::GoTo;
                            s.navigation.outside = Some((path, value));
                        }
                    }
                    _ if s.menu == Menu::Address => s.invalid_address(w, cx),
                    _ => s.form_error = Some("해당 경로를 열 수 없습니다. 철자와 접근 권한을 확인하세요.".into()),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(crate) fn browse_address(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if let Some((path,value))=self.navigation.outside.take() && self.address.read(cx).content==value {
            self.remember_path(&path,cx);
            self.browse_here(path,w,cx);
        }
    }

    pub fn connect_path(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, value)) = self.navigation.outside.take() && self.address.read(cx).content == value {
            self.remember_path(&path,cx);
            self.load(vec![path], w, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{path_list, typed_path, Library, Browser, Sort, Route, Visit};
    use unicode_normalization::UnicodeNormalization;
    #[test]
    fn history_normalizes_korean_deduplicates_and_preserves_latest_fifteen() {
        let dir = std::env::temp_dir();
        let paths = path_list([dir.join("서재"), dir.join("서재/".nfd().collect::<String>())]
            .into_iter().chain((0..20).map(|n| dir.join(n.to_string()))));
        assert_eq!(paths.len(), 15);
        assert_eq!(paths[0], dir.join("서재"));
        assert_eq!(paths[14], dir.join("13"));
        assert_eq!(typed_path("\"../서재\"", Some(&dir.join("folder"))), Some(dir.join("서재")));
        assert!(typed_path("", None).is_none());
        assert!(typed_path("relative", None).is_none());
    }

    #[test]
    fn locations_follow_files_after_reindex_and_preserve_shift_anchor() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        for file in ["b.txt", "c.txt", "d.txt"] { std::fs::write(dir.join(file), "책").unwrap(); }
        let first = Library::local(vec![dir.clone()]).unwrap();
        let mut browser = Browser { sort: Sort::Title, descending: false, ..Default::default() };
        browser.visit(Route::All, &first, true);
        browser.selection.choose(1, false, false, &browser.entries, &first);
        browser.invert(&first);
        let mut visit = Visit::default();
        visit.snapshot(&browser, &first);
        std::fs::write(dir.join("a.txt"), "새 글").unwrap();
        std::fs::remove_file(dir.join("d.txt")).unwrap();
        let second = Library::local(vec![dir]).unwrap();
        browser.rebuild(&second);
        visit.restore_selection(&mut browser, &second);
        assert_eq!(browser.selection.indices, [1].into_iter().collect());
        // Inversion retains c.txt as the anchor. It moved from index 1 to 2,
        // while b.txt is now the only selected file after d.txt disappeared.
        assert_eq!(browser.selection.active, Some(1));
        assert_eq!(browser.selection.anchor, Some(2));
        assert_eq!(browser.selection.bytes, 3);
        browser.invert(&second);
        assert_eq!(browser.selection.indices, [0,2].into_iter().collect());
        browser.selection.choose(1, true, false, &browser.entries, &second);
        assert_eq!(browser.selection.indices, [1, 2].into_iter().collect());

        browser.selection = Default::default();
        browser.all(&second);
        visit.snapshot(&browser, &second);
        browser.rebuild(&second);
        visit.restore_selection(&mut browser, &second);
        assert_eq!(browser.selection.anchor, None);
        browser.selection.choose(0, true, false, &browser.entries, &second);
        assert_eq!(browser.selection.indices, [0].into_iter().collect());
    }
}

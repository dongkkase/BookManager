//! A user's changes are keyed by paths. Rebuilding a catalog can change every numeric ID.
use super::*;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    #[default]
    Full,
    System,
    Reduced,
}

impl Global for Motion {}

impl Motion {
    pub fn preference(value: &str) -> Self {
        match value {
            "system" => Self::System,
            "reduced" | "reduce" => Self::Reduced,
            _ => Self::Full,
        }
    }

    pub fn reduced(self, cx: &App) -> bool {
        self == Self::Reduced || (self == Self::System && cx.reduce_motion())
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Display {
    dark: bool,
    accent: usize,
    sidebar: f32,
    sidebar_open: bool,
    sections: [bool; 3],
    autoplay: bool,
    detail: bool,
    right_detail: bool,
    detail_size: f32,
    #[serde(default)]
    manual_detail_height: Option<bool>,
    #[serde(default)]
    manual_detail_width: Option<bool>,
    thumb_size: f32,
    #[serde(default)]
    scales: Option<[f32; 3]>,
    #[serde(default)]
    detail_sizes: Option<[f32; 2]>,
    show_pages: bool,
    show_progress: bool,
    view: View,
    sort: Sort,
    descending: bool,
    group: Group,
    global_search: bool,
    #[serde(default)]
    target: find::Target,
    recursive: bool,
}

const PAGES: &[(&str, Route)] = &[
    ("dashboard", Route::Dashboard), ("all", Route::All), ("libraries", Route::Libraries),
    ("favorites", Route::Favorites), ("collections", Route::Collections), ("recent", Route::Recent),
    ("added", Route::Added), ("updated", Route::Updated), ("want", Route::Want),
    ("finished", Route::Finished), ("reading", Route::Reading), ("authors", Route::Authors),
    ("notes", Route::Notes), ("missing", Route::Missing),
];

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Location {
    Page(String),
    Folder(PathBuf),
    Collection(String),
    Author(String),
}

impl Location {
    fn imported(lib: &Library) -> Option<Route> {
        let saved = &lib.snapshot.as_ref()?.display.browse;
        Some(match saved.folder_last_source.as_str() {
            "dashboard" => Route::Dashboard,
            "authors" => Route::Authors,
            "completed" => Route::Finished,
            "favorites" => Route::Favorites,
            "recent-reading" => Route::Recent,
            "recent-added" => Route::Added,
            "recent-updated" => Route::Updated,
            "wishlist" => Route::Want,
            "annotations" => Route::Notes,
            "collections" => Route::Collections,
            "collection" => {
                let id = format!("legacy:{}", saved.folder_last_collection_id.trim());
                Self::Collection(id).resolve(lib)?
            }
            _ => saved.folder_locations.iter()
                .find_map(|p| Self::Folder(p.clone()).resolve(lib))
                .or_else(|| (!saved.folder_locations.is_empty()).then(|| lib.roots.first().copied().map(Route::Folder)).flatten())?,
        })
    }

    pub fn capture(route: Route, lib: &Library) -> Option<Self> {
        Some(match route {
            Route::Folder(i) => Self::Folder(lib.folders.get(i)?.path.clone()),
            Route::Collection(i) => Self::Collection(lib.collections.get(i)?.key.clone()),
            Route::Author(i) => Self::Author(lib.authors.get(i)?.0.clone()),
            _ => Self::Page(PAGES.iter().find(|(_, r)| *r == route)?.0.to_owned()),
        })
    }

    pub fn resolve(&self, lib: &Library) -> Option<Route> {
        match self {
            Self::Page(page) => PAGES.iter().find(|(name, _)| name == page).map(|(_, r)| *r),
            Self::Folder(path) => lib.directory(path)
                .filter(|i| lib.folders[*i].parent.is_some() || lib.roots.contains(i)).map(Route::Folder),
            Self::Collection(key) => Some(lib.collections.iter().position(|list| list.key == *key)
                .map_or(Route::Collections, Route::Collection)),
            Self::Author(name) => Some(lib.authors.binary_search_by(|(author, _)| author.cmp(name))
                .map_or(Route::Authors, Route::Author)),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub windows:crate::placement::Positions,
    display: Option<Display>,
    motion: Option<Motion>,
    pub folders: Vec<PathBuf>,
    pub use_folders: bool,
    pub last_library: [Option<PathBuf>; 2],
    pub last_move_target: [Option<PathBuf>; 2],
    pub tab_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readive_device: Option<String>,
    pub native_preferences:Option<preferences::Values>,
    appearance: Option<crate::appearance::Theme>,
    pub favorites: BTreeMap<PathBuf, bool>,
    pub wishes: BTreeMap<PathBuf, bool>,
    pub goals: BTreeMap<String, [usize; 2]>,
    pub precise_goals: BTreeMap<String, [usize; 2]>,
    searches: Vec<String>,
    searches_saved: bool,
    pub path_history: Option<Vec<PathBuf>>,
    pub layouts: Option<columns::Layouts>,
    pub sidebar_links: Option<sidebar::Arrangement>,
    pub library_display: Option<sidebar::libraries::Libraries>,
    pub daily: [Option<daily::Saved>;2],
    // Keep separate locations for local folders and the imported catalog.
    locations: [Option<Location>; 2],
    #[serde(skip)]
    last_route: Option<Route>,
    #[serde(skip)]
    pub changed: bool,
    #[serde(skip)]
    saving: bool,
    #[serde(skip)]
    target: Option<PathBuf>,
    #[serde(skip)]
    previous: Option<Vec<u8>>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    ensure!(!path.is_symlink(), "잘못된 설정 경로입니다.");
    if !path.try_exists()? { return Ok(None); }
    ensure!(path.metadata()?.len() <= 16 * 1024 * 1024, "설정 파일이 너무 큽니다.");
    Ok(Some(fs::read(path)?))
}

impl Workspace {
    pub(crate) fn bind_motion(&self,values:&mut preferences::Values) {
        values.local_motion=self.motion;
    }

    pub fn remap(&mut self,paths:&crate::files::engine::Remap) {
        for path in self.folders.iter_mut().chain(self.path_history.iter_mut().flatten()) {paths.update(path);}
        for path in self.last_library.iter_mut().chain(&mut self.last_move_target).flatten() { paths.update(path); }
        for map in [&mut self.favorites,&mut self.wishes] {
            *map=std::mem::take(map).into_iter().map(|(mut path,value)|{
                paths.update(&mut path);
                (path,value)
            }).collect();
        }
        for place in self.locations.iter_mut().flatten() {
            if let Location::Folder(p)=place {paths.update(p);}
        }
        for saved in self.daily.iter_mut().flatten() {saved.remap(paths);}
        self.changed=true;
    }

    pub fn resume(&mut self, lib: &Library) -> Route {
        let default = if lib.local && lib.snapshot.is_none() {
            lib.roots.first().copied().map_or(Route::Dashboard, Route::Folder)
        } else {
            Route::Dashboard
        };
        let route = if lib.local && !lib.roots.is_empty() {
            self.locations[usize::from(lib.snapshot.is_some())].as_ref()
                .and_then(|place| place.resolve(lib)).or_else(|| Location::imported(lib)).unwrap_or(default)
        } else {
            default
        };
        // An unplugged volume can make only the current folder unavailable.
        // Showing the fallback must not overwrite the last saved location.
        self.last_route = Some(route);
        route
    }

    fn remember_route(&mut self, route: Route, lib: &Library) {
        if matches!(route, Route::Checked(_)) { return; }
        if self.last_route == Some(route) || !lib.local || lib.roots.is_empty() { return; }
        self.last_route = Some(route);
        let place = Location::capture(route, lib);
        let key = usize::from(lib.snapshot.is_some());
        if self.locations[key] != place {
            self.locations[key] = place;
            self.changed = true;
        }
    }

    pub fn open(root: &Path) -> Result<Self> {
        ensure!(!root.is_symlink() && root.is_absolute(), "잘못된 설정 폴더입니다.");
        let path = root.join("workspace.json");
        let bytes = read(&path)?;
        let mut saved: Self = match &bytes {
            Some(json) => serde_json::from_slice(json)?,
            None => Self::default(),
        };
        saved.folders.retain(|p| p.is_absolute());
        saved.searches.truncate(20);
        if let Some(paths) = &mut saved.path_history {
            paths.retain(|p| p.is_absolute());
            paths.truncate(15);
        }
        saved.previous = bytes;
        saved.target = Some(path);
        Ok(saved)
    }

    pub fn save_daily(&mut self, index:usize, saved:daily::Saved, temporary:bool) -> Result<()> {
        ensure!(temporary || self.target.is_some(),"설정 파일을 확인할 수 없습니다. 저장 폴더와 권한을 확인하세요.");
        let old=self.daily[index].replace(saved);
        let dirty=self.changed;
        self.changed=true;
        if let Err(e)=self.save() {
            self.daily[index]=old;
            self.changed=dirty;
            return Err(e);
        }
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        let Some(file) = &self.target else { return Ok(()) };
        if !self.changed { return Ok(()); }
        let dir = file.parent().unwrap();
        profile::ensure_private(dir)?;
        let lock = profile::open_private(&dir.join(".workspace-lock"))?;
        lock.try_lock()?;
        ensure!(read(file)? == self.previous, "다른 창에서 설정을 변경했습니다.");
        let data = serde_json::to_vec(self)?;
        ensure!(data.len() <= 16 * 1024 * 1024, "설정 파일이 너무 큽니다.");
        if self.previous.as_ref() != Some(&data) {
            profile::publish(file, &data)?;
            self.previous = Some(data);
        }
        self.changed = false;
        Ok(())
    }

    pub fn apply_appearance(&mut self, next: crate::appearance::Theme) -> Result<crate::appearance::Theme> {
        let old = self.appearance.replace(next);
        self.changed = true;
        if let Err(e) = self.save() {
            self.appearance = old;
            return Err(e);
        }
        Ok(next)
    }

    pub(crate) fn temporary(&self) -> bool { self.target.is_none() && self.previous.is_none() }

    pub fn apply_preferences(&mut self,values:&preferences::Values)->Result<()> {
        // A failed background save can disable writes to this workspace.
        // Its last on-disk settings still own their media until a real save.
        if self.target.is_none() && !self.temporary() {
            let old = self.native_preferences.as_ref().cloned().unwrap_or_default();
            ensure!(values.loading_images == old.loading_images && values.completion_sounds == old.completion_sounds,
                "파일을 등록하지 못했습니다. 파일과 데이터 폴더 권한을 확인하세요.");
        }
        let old=self.native_preferences.replace(values.clone());
        let motion=std::mem::replace(&mut self.motion,values.local_motion);
        self.changed=true;
        if let Err(e)=self.save(){
            self.native_preferences=old;
            self.motion=motion;
            return Err(e);
        }
        Ok(())
    }

    pub fn apply(&self, lib: &mut Library) {
        if !lib.local { return; }
        if lib.shared.is_none() {
            for (path, &state) in &self.favorites {
                let id = if state { lib.reference_folder(path) } else { lib.directory(path) };
                let Some(id) = id else { continue };
                lib.favorites.retain(|&i| i != id);
                if state { lib.favorites.push(id); }
            }
        }
        for (path, &state) in &self.wishes {
            if lib.shared.is_some() { break; }
            let Some(id) = lib.lookup(path) else { continue };
            if lib.wish_edits.contains(&id) { continue; }
            lib.books[id].want = state;
            lib.wanted.retain(|&i| i != id);
            if state { lib.wanted.push(id); }
        }
        if (lib.shared.is_some() || !self.searches_saved && self.searches.is_empty()) && let Some(s) = &lib.snapshot {
            lib.searches.clone_from(&s.display.browse.folder_search_history);
        } else {
            lib.searches.clone_from(&self.searches);
        }
        for (month, &[count, hours]) in &self.goals {
            if lib.shared.is_some() { break; }
            lib.activity.goals.insert(month.clone(), [count.min(999), hours.min(999) * 60]);
        }
        if lib.shared.is_none() {
            for (month, &[books, minutes]) in &self.precise_goals {
                lib.activity.goals.insert(month.clone(), [books.min(1000), minutes.min(50000)]);
            }
        }
    }
}

impl Desk {
    pub fn restore_display(&mut self, w: &Window, cx: &mut Context<Self>) {
        let snapshot = self.lib.snapshot.as_ref().map(|s| s.display.appearance);
        let theme = if self.lib.shared.is_some() { snapshot } else { self.workspace.appearance.or(snapshot) }
            .or_else(|| self.workspace.display.map(|ui| crate::appearance::Theme {
                mode: usize::from(ui.dark), accent: ui.accent.min(7), ..Default::default()
            })).unwrap_or_default();
        self.restore_appearance(theme, w);
        self.table = columns::Table::restore(&self.workspace, &self.lib);
        if !self.lib.local { return; }
        self.publish_motion(self.prefs.saved_motion(),cx);
        if let Some(ui) = self.workspace.display {
            self.sidebar = ui.sidebar.clamp(220., 520.);
            self.sidebar_open = ui.sidebar_open;
            self.sections = ui.sections;
            self.autoplay = ui.autoplay;
            self.detail = ui.detail;
            self.right_detail = ui.right_detail;
            self.detail_size = if self.right_detail { ui.detail_size.clamp(0., 640.) }
                else { ui.detail_size.clamp(112., 420.) };
            self.thumb_size = ui.thumb_size.clamp(55., 171.);
            self.scales = ui.scales.unwrap_or_else(|| {
                let s = if self.thumb_size < 111. { (self.thumb_size - 72.) / 0.52 } else { (self.thumb_size + 3.) / 1.52 };
                [s.clamp(10., 100.), s.clamp(10., 150.), s.clamp(10., 150.)]
            });
            self.detail_sizes = ui.detail_sizes.unwrap_or([184., 355.]);
            self.detail_sizes[usize::from(self.right_detail)] = self.detail_size;
            self.manual_detail_height = ui.manual_detail_height.unwrap_or(self.detail_sizes[0] != 184.);
            self.manual_detail_width = ui.manual_detail_width.unwrap_or(self.detail_sizes[1] != 355.);
            self.show_pages = ui.show_pages;
            self.show_progress = ui.show_progress;
            self.browser.view = ui.view;
            self.browser.sort = ui.sort;
            self.browser.descending = ui.descending;
            self.browser.group = ui.group;
            self.browser.global_search = ui.global_search;
            self.browser.target = ui.target;
            self.browser.recursive = ui.recursive;
        } else if let Some(snapshot) = &self.lib.snapshot {
            if let Some(sections)=self.lib.legacy_sections {self.sections=sections;}
            let saved = &snapshot.display.browse;
            self.sidebar = saved.folder_left_panel_width.unwrap_or(224.).clamp(220., 520.);
            self.right_detail = saved.folder_detail_panel_position == "right";
            self.manual_detail_height = saved.folder_detail_panel_height.is_some_and(|h| h > 0.);
            self.manual_detail_width = saved.folder_detail_panel_width.is_some_and(|w| w > 0.);
            self.detail_sizes = [
                saved.folder_detail_panel_height.unwrap_or(184.).clamp(112., 420.),
                saved.folder_detail_panel_width.unwrap_or(355.).clamp(300., 640.),
            ];
            self.detail_size = self.detail_sizes[usize::from(self.right_detail)];
            self.scales = snapshot.display.scales.map(|v| v.unwrap_or(75.));
        }
        for (slot, value) in self.scales.iter_mut().enumerate() {
            *value = value.clamp(10., if slot == 0 { 100. } else { 150. });
        }
    }

    pub(crate) fn publish_motion(&self,mode:Motion,cx:&mut Context<Self>) {
        if cx.try_global::<Motion>()==Some(&mode) {return;}
        cx.set_global(mode);
        reader::update_motion(cx);
        cx.notify();
    }

    pub(crate) fn apply_saved_motion(&mut self,values:&preferences::Values,cx:&mut Context<Self>) {
        if self.lib.shared.is_some() && self.workspace.motion.is_some() && values.local_motion.is_none() {
            self.workspace.motion=None;
            self.workspace.changed=true;
            self.remember_settings(cx);
        }
        self.publish_motion(values.motion(),cx);
    }

    pub fn toggle_favorite(&mut self, id: usize, cx: &mut Context<Self>) {
        let adding = !self.lib.favorites.contains(&id);
        if let Some(link) = &self.lib.shared
            && let Err(error) = link.favorite(&self.lib.folders[id].path, adding) {
            self.message(crate::interface::translated!("즐겨찾기 저장 실패 · {}", error), cx);
            return;
        }
        if adding {
            self.lib.favorites.push(id);
        } else {
            self.lib.favorites.retain(|&i| i != id);
            self.lib.favorite_names.remove(&id);
        }
        if self.lib.local && self.lib.shared.is_none() {
            self.workspace.favorites.insert(self.lib.folders[id].path.clone(), adding);
            self.workspace.changed = true;
        }
        if self.browser.route == Route::Favorites {
            self.browser.rebuild(&self.lib);
        }
        cx.notify();
    }

    pub fn remove_favorites(&mut self, cx: &mut Context<Self>) {
        if self.browser.route != Route::Favorites { return; }
        let ids: HashSet<_> = self.browser.selection.indices.iter().filter_map(|&ix| {
            let Entry::Folder(id) = self.browser.entries.get(ix)? else { return None };
            Some(*id)
        }).collect();
        if ids.is_empty() { return; }
        let paths: Vec<_> = ids.iter().map(|&id| self.lib.folders[id].path.as_path()).collect();
        if let Some(link) = &self.lib.shared {
            if let Err(error) = link.favorites(&paths,false) {
                self.message(crate::interface::translated!("즐겨찾기 저장 실패 · {}", error),cx);
                return;
            }
        } else if self.lib.local {
            for path in paths { self.workspace.favorites.insert(path.to_owned(),false); }
            self.workspace.changed = true;
        }
        self.lib.favorites.retain(|id| !ids.contains(id));
        self.lib.favorite_names.retain(|id,_| !ids.contains(id));
        self.browser.rebuild(&self.lib);
        cx.notify();
    }

    fn capture_settings(&mut self) {
        if self.automated || !self.lib.local || self.pending || self.workspace.target.is_none() { return; }
        self.workspace.remember_route(self.browser.route, &self.lib);
        let (sort,descending) = self.browser.base_sort();
        let display = Display {
            dark: self.c.dark, accent: self.accent, sidebar: self.sidebar, sidebar_open: self.sidebar_open,
            sections: self.sections, autoplay: self.autoplay, detail: self.detail, right_detail: self.right_detail,
            manual_detail_height: Some(self.manual_detail_height),
            manual_detail_width: Some(self.manual_detail_width),
            detail_size: self.detail_size, thumb_size: self.thumb_size,
            scales: Some(self.scales), detail_sizes: Some(self.detail_sizes),
            show_pages: self.show_pages, show_progress: self.show_progress,
            view: self.browser.view, sort, descending,
            group: self.browser.group, global_search: self.browser.global_search, target: self.browser.target, recursive: self.browser.recursive,
        };
        if self.workspace.display != Some(display) && (!self.lib.roots.is_empty() || self.workspace.display.is_some()) {
            self.workspace.display = Some(display);
            self.workspace.changed = true;
        }
        if self.lib.shared.is_none() && self.workspace.searches != self.lib.searches && !self.lib.roots.is_empty() {
            self.workspace.searches.clone_from(&self.lib.searches);
            self.workspace.searches_saved = true;
            self.workspace.changed = true;
        }
    }

    fn flush_settings(&mut self) -> Result<()> {
        self.capture_settings();
        self.workspace.save()
    }

    pub fn remember_settings(&mut self, cx: &mut Context<Self>) {
        self.capture_settings();
        if !self.workspace.changed || self.workspace.saving || self.workspace.target.is_none() { return; }
        self.workspace.saving = true;
        cx.spawn(async move |desk, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            let _ = desk.update(cx, |s, cx| {
                s.workspace.saving = false;
                if s.flush_settings().is_err() {
                    s.workspace.target = None;
                    s.message("설정을 저장하지 못했습니다. 다른 창의 변경과 폴더 권한을 확인하세요.", cx);
                }
            });
        }).detach();
    }

    pub fn watch_settings(cx: &mut Context<Self>) {
        cx.on_release(|s, _| { let _ = s.flush_settings(); }).detach();
        cx.on_app_quit(|s, _| {
            s.audio = None;
            let _ = s.flush_settings();
            async {}
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Library, Location, PAGES, Route, Workspace, fs};

    #[test]
    fn a_disabled_workspace_cannot_acknowledge_removal_of_a_saved_chime() {
        use crate::custom_media::Item;
        let temp = tempfile::tempdir().unwrap();
        assert!(Workspace::default().temporary());
        let profile = temp.path().join("profile");
        let mut workspace = Workspace::open(&profile).unwrap();
        let mut values = crate::preferences::Values::default();
        values.completion_sounds.push(Item { id: format!("{:032x}.wav", 1), name: "test.wav".to_owned() });
        workspace.apply_preferences(&values).unwrap();
        workspace.target = None;
        assert!(!workspace.temporary());
        assert!(workspace.apply_preferences(&Default::default()).is_err());
        assert_eq!(workspace.native_preferences, Some(values.clone()));
        assert_eq!(Workspace::open(&profile).unwrap().native_preferences, Some(values));
    }

    #[test]
    fn a_folder_favorite_reopens_without_registering_the_directory_as_a_library() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let profile = base.join("profile");
        let external = base.join("outside");
        fs::create_dir(&external).unwrap();
        let mut workspace = Workspace::open(&profile).unwrap();
        workspace.favorites.insert(external.clone(), true);
        workspace.favorites.insert(base.join("removed"), false);
        workspace.changed = true;
        workspace.save().unwrap();

        let workspace = Workspace::open(&profile).unwrap();
        let mut lib = Library::empty();
        workspace.apply(&mut lib);
        workspace.apply(&mut lib);
        assert_eq!(lib.favorites, [lib.directory(&external).unwrap()]);
        assert!(lib.folders[lib.favorites[0]].transient);
        assert!(lib.directory(&base.join("removed")).is_none());
        assert!(lib.roots.is_empty() && lib.registered().is_empty());
    }

    #[test]
    fn old_motion_choice_survives_unrelated_saves_and_failed_writes() {
        use super::Motion;
        use crate::preferences::Values;
        let temp=tempfile::tempdir().unwrap();
        let profile=temp.path().canonicalize().unwrap().join("rust");
        let mut old=Workspace::open(&profile).unwrap();
        old.motion=Some(Motion::Reduced);
        old.changed=true;
        old.save().unwrap();
        let mut values=Values::default();
        old.bind_motion(&mut values);
        values.language="ja".into();
        old.apply_preferences(&values).unwrap();
        let mut other=Workspace::open(&profile).unwrap();
        assert_eq!(other.motion,Some(Motion::Reduced));
        assert_eq!(other.native_preferences.as_ref().unwrap().language,"ja");
        values.choose_motion(Motion::System);
        other.apply_preferences(&values).unwrap();
        values.choose_motion(Motion::Full);
        assert!(old.apply_preferences(&values).is_err());
        assert_eq!(old.motion,Some(Motion::Reduced));
        let reopened=Workspace::open(&profile).unwrap();
        assert_eq!(reopened.motion,None);
        assert_eq!(reopened.native_preferences.unwrap().motion(),Motion::System);
    }

    #[test]
    fn saved_recommendations_reopen_and_guard_against_another_writer() {
        let temp=tempfile::tempdir().unwrap();
        let profile=temp.path().canonicalize().unwrap().join("app");
        let mut first=Workspace::open(&profile).unwrap();
        let mut second=Workspace::open(&profile).unwrap();
        let mut saved=crate::daily::Saved::default();
        saved.preferences.formats.push("epub".into());
        saved.custom=true;
        first.save_daily(1,saved.clone(),false).unwrap();
        assert!(second.save_daily(1,crate::daily::Saved::default(),false).is_err());
        assert!(second.daily[1].is_none());
        let next=Workspace::open(&profile).unwrap();
        assert!(next.daily[0].is_none());
        assert_eq!(next.daily[1],Some(saved));
    }

    #[test]
    fn unavailable_roots_and_last_subfolder_survive_save_rescan_and_reconnect() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let profile = base.join("profile");
        let external = base.join("external");
        let unplugged = base.join("unplugged");
        let other = base.join("other");
        let shelf = external.join("기록");
        fs::create_dir_all(&shelf).unwrap();
        fs::create_dir(&other).unwrap();
        fs::write(shelf.join("책.txt"), "book").unwrap();
        let mut state = Workspace::open(&profile).unwrap();
        let lib = Library::local(vec![external.clone(), other]).unwrap();
        state.use_folders = true;
        state.folders = lib.connections();
        state.remember_route(Route::Folder(lib.directory(&shelf).unwrap()), &lib);
        state.save().unwrap();
        fs::rename(&external, &unplugged).unwrap();
        let mut state = Workspace::open(&profile).unwrap();
        let offline = Library::restore(state.folders.clone()).unwrap();
        assert_eq!(offline.offline, std::slice::from_ref(&external));
        assert_eq!(offline.roots.len(), 1);
        let route = state.resume(&offline);
        state.remember_route(route, &offline);
        let mut roots = offline.connections();
        let third = base.join("added");
        fs::create_dir(&third).unwrap();
        roots.push(third);
        state.folders = Library::restore(roots).unwrap().connections();
        state.changed = true;
        state.save().unwrap();
        let only_offline = Library::restore(vec![external.clone()]).unwrap();
        assert_eq!(state.resume(&only_offline), Route::Dashboard);
        fs::rename(&unplugged, &external).unwrap();
        let mut state = Workspace::open(&profile).unwrap();
        let restored = Library::restore(state.folders.clone()).unwrap();
        assert_eq!(restored.roots.len(), 3);
        assert_eq!(restored.books.len(), 1);
        assert_eq!(state.resume(&restored), Route::Folder(restored.directory(&shelf).unwrap()));
    }

    #[test]
    fn page_collection_and_author_locations_use_stable_keys_and_distinct_sources() {
        let mut lib = Library::local(vec![std::env::current_dir().unwrap().join("examples/books")]).unwrap();
        let mut state = Workspace::default();
        for &(_, route) in PAGES {
            let saved = Location::capture(route, &lib).unwrap();
            assert_eq!(saved.resolve(&lib), Some(route));
        }
        lib.collections = ["legacy:1", "local:2"].map(|key| crate::library::Collection {
            name: "중복".into(), key: key.into(), ..Default::default()
        }).to_vec();
        state.remember_route(Route::Collection(1), &lib);
        lib.collections.swap(1, 0);
        assert_eq!(state.resume(&lib), Route::Collection(0));
        lib.snapshot = Some(Default::default());
        assert_eq!(state.resume(&lib), Route::Dashboard);
        lib.authors = vec![("가".into(), 1), ("다".into(), 1)];
        state.remember_route(Route::Author(1), &lib);
        lib.authors.remove(0);
        assert_eq!(state.resume(&lib), Route::Author(0));
        lib.authors.clear();
        assert_eq!(state.resume(&lib), Route::Authors);
        lib.snapshot = None;
        assert_eq!(state.resume(&lib), Route::Collection(0));
        lib.collections.clear();
        assert_eq!(state.resume(&lib), Route::Collections);
    }

    #[test]
    fn local_changes_survive_rescan_and_renumbering_without_editing_books() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path().join("profile");
        let folder = tempfile::tempdir().unwrap();
        let book = folder.path().join("나.txt");
        fs::write(&book, b"unchanged").unwrap();
        let mut workspace = Workspace::open(&profile).unwrap();
        workspace.folders.push(folder.path().canonicalize().unwrap());
        workspace.use_folders = true;
        workspace.wishes.insert(book.canonicalize().unwrap(), true);
        workspace.favorites.insert(workspace.folders[0].clone(), true);
        workspace.searches.push("테스트".into());
        workspace.goals.insert("2026-12".into(), [1, 3]);
        workspace.changed = true;
        workspace.save().unwrap();
        fs::write(folder.path().join("a.txt"), b"other").unwrap();
        let state = Workspace::open(&profile).unwrap();
        let mut lib = Library::local(state.folders.clone()).unwrap();
        state.apply(&mut lib);
        state.apply(&mut lib);
        assert_eq!(lib.favorites, lib.roots);
        assert_eq!(lib.wanted.len(), 1);
        assert_eq!(fs::read(lib.path(lib.wanted[0]).unwrap()).unwrap(), b"unchanged");
        assert_eq!(lib.searches, ["테스트"]);
        assert_eq!(state.goals["2026-12"], [1, 3]);
        assert_eq!(lib.activity.goals["2026-12"], [1, 180]);
        assert!(state.use_folders);
    }

    #[test]
    fn local_lookup_does_not_replace_the_filesystem_spelling() {
        use unicode_normalization::UnicodeNormalization;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("정리");
        fs::create_dir(&root).unwrap();
        let book = root.join("여행.txt");
        fs::write(&book, b"sample").unwrap();
        let lib = Library::local(vec![dir.path().to_owned()]).unwrap();
        let actual = lib.path(0).unwrap();
        let nfd: String = actual.to_string_lossy().nfd().collect();
        let nfc: String = nfd.nfc().collect();
        assert_eq!(lib.lookup(nfd.as_ref()), Some(0));
        assert_eq!(lib.lookup(nfc.as_ref()), Some(0));
        assert_eq!(fs::read(actual).unwrap(), b"sample");
    }

    #[test]
    fn damaged_or_concurrently_edited_settings_are_not_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path().join("profile");
        crate::profile::ensure_private(&profile).unwrap();
        let file = profile.join("workspace.json");
        let mut workspace = Workspace::open(&profile).unwrap();
        fs::write(&file, b"damaged").unwrap();
        workspace.changed = true;
        assert!(workspace.save().is_err());
        assert!(Workspace::open(&profile).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"damaged");
    }
}

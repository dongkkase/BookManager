#![cfg_attr(bookmanager_windows_bundle, windows_subsystem = "windows")]

mod art;
mod instance;
mod startup;
mod placement;
mod shutdown;
mod tray;
mod image_drop;
mod telemetry;
mod recovery;
mod open_files;
mod cleaner;
mod work;
mod files;
mod registry;
mod authors;
mod net;
mod providers;
mod audio;
mod sharing;
mod narration;
mod volumes;
mod duplicates;
mod file_check;
mod find;
mod inspect;
mod metadata;
mod publication;
mod daily;
mod cover;
mod notes;
mod notice;
mod import;
mod profile;
mod settings;
mod preferences;
mod custom_media;
mod interface;
mod launch;
mod snapshot;
mod appearance;
mod shared;
mod reader;
mod reading;
mod recent;
#[cfg(test)]
mod checks;
mod browser;
mod navigation;
mod catalog;
mod dashboard;
mod input;
mod keyboard;
mod manuscript;
mod writer;
mod library;
mod shelves;
mod controls;
mod columns;
mod shell;
mod sidebar;
mod popup;
mod style;
mod titlebar;
mod runcheck;

use gpui::*;
use gpui::prelude::*;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use art::{Art, Icons, Picture};
use browser::{Browser, Entry, Filter, Group, Route, Selection, Sort, View};
use input::{NumberStepper, TextInput};
use library::{Library, bytes, number};
use style::*;
use style::{outline, percentage};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Menu {
    None,
    Libraries,
    Root(usize),
    RootLists(usize),
    RootTools(usize),
    Scan(usize,bool),
    Palette,
    Help,
    Commands,
    MetadataScope,
    Writer,
    TxtConfirm,
    TxtFind,
    TxtSymbols(bool),
    ToolChoice(work::ToolChoice),
    ToolReceive,
    SendTo(Entry, bool),
    AddTo(Entry, bool),
    FolderContext(usize, bool),
    EpubLog,
    OptimizeLog(bool),
    ArtHelp,
    ArtNames(usize),
    ImageEditor,
    ArtRemote,
    ArtDone,
    ArchivePattern,
    ArchiveSource,
    ArchiveName,
    ArchiveConfirm,
    ArchiveDone,
    OrgFolders,
    OrgRules,
    OrgDone,
    MetaPick,
    MetaSearch,
    MetaSources,
    MetaFilters,
    MetaCover,
    MetaPictures,
    MetaReset,
    MetaRemove(usize),
    MetaDone,
    WorkReport,
    DropReport,
    Rename,
    DeleteFiles,
    MoveFiles,
    Sort,
    Group,
    Filter,
    Genres,
    More,
    Initials,
    RecentOptions(recent::Selector),
    Layouts,
    SaveLayout,
    ReplaceLayout,
    RemoveLayout,
    MissingVolumes,
    Scope,
    Target,
    Index,
    Search,
    Book(usize),
    EditBook(usize),
    Rating(usize),
    AuthorEdit(usize),
    AuthorAuto,
    Contributors(usize),
    Context(usize),
    DetailActions(usize),
    PickCollection,
    Collection(usize),
    NewCollection,
    Preferences,
    Language,
    Address,
    GoTo,
    Section,
    LibraryDisplay,
    Columns,
    Recommendations,
    Redraw,
    Cover,
    Note(usize),
    DeleteNote(usize),
    NoteFilter(notes::Kind),
    NoteExport,
    CopyNote,
    ImportNotes,
    Duplicates,
    ClearDuplicates,
    FileCheck,
    ClearHistory,
    Update,
    About,
}
#[derive(Clone, Copy)]
enum Drag {
    Mini(u64, Bounds<Pixels>, f32),
    Sidebar(f32, f32),
    LibraryThumb(f32),
    CommandThumb(f32),
    SidebarThumb(f32),
    Detail { side: bool, anchor: f32, pending: f32 },
    Zoom(f32, f32),
    GridThumb(f32),
    DetailThumb(f32),
    HomeThumb(f32),
    DayThumb(f32),
    PassageThumb(f32),
    TreeThumb(f32),
    Horizontal(shell::Strip, f32, f32),
    ReleaseThumb(f32),
    VersionThumb(f32),
    MetadataThumb(f32, bool),
    ArchiveThumb(f32, usize),
    OmittedThumb(f32, usize),
    ServiceLogThumb(f32),
    CatalogThumb(f32),
    WelcomeThumb(f32),
    CleanerThumb(f32, usize),
    ToolThumb(f32, usize),
    DailyThumb(f32, usize),
    TagThumb(f32, usize),
    NotesThumb(f32),
    AuthorDirectoryThumb(f32),
    HistoryThumb(f32),
    DialogThumb(f32, usize),
    EpubQuality(f32, f32),
    WriterStyle(usize, f32, f32),
    WriterNote(f32, f32),
    WriterVoice(usize, f32, f32),
    SearchResultsThumb(f32, bool),
    SearchResultsSize(f32, f32, f32, f32),
    GuideThumb(f32),
    PreferenceThumb(f32),
    PreferencePagesThumb(f32),
    ResultThumb(f32),
    AppearanceThumb(f32),
    WriterToolbarThumb(f32),
    AppearanceSlider(appearance::Slider, f32, f32),
    PreferenceSlider(preferences::Slider),
    PreferenceRules(f32, f32),
    AuthorBiography(f32, f32),
    MetadataField(&'static str, bool, f32, f32),
    LayoutThumb(f32),
    LayoutColumn {
        from: usize,
        start: Point<Pixels>,
        position: Option<Point<Pixels>>,
        scroll: Option<Instant>,
    },
    ColumnWidth(usize, f32, f32),
    RenameWidth(usize,f32,f32),
    Chapter {
        from: usize,
        start: Point<Pixels>,
        active: bool,
        boundary: Option<usize>,
        scroll: Option<Instant>,
    },
    ToolHeight(f32,f32),
    ColumnOrder {
        slot: usize,
        start: Point<Pixels>,
        position: Point<Pixels>,
        target: Option<usize>,
    },
    TableScroll(f32, f32),
    Shortcut { from: usize, start: Option<Point<Pixels>>, to: Option<usize> },
    Letters,
}
#[derive(Clone, Copy, Default)]
struct Grid {
    cols: usize,
    width: f32,
    height: f32,
    cover: f32,
    tile_width: f32,
    step: f32,
    origin: f32,
}
struct Desk {
    lib: Library,
    workspace: settings::Workspace,
    prefs:preferences::Panel,
    work: work::Work,
    files: files::Dialog,
    registry:registry::Registry,
    audio: Option<audio::Audio>,
    automated: bool,
    frozen_snapshot: bool,
    splash: Option<startup::Splash>,
    exit:shutdown::Exit,
    tray:Option<tray::Handle>,
    recovery:recovery::Screen,
    tracking_reader: bool,
    checking_changes: bool,
    change_warning: bool,
    open_request: reader::OpenRequests,
    preparing_book: bool,
    opening_book: bool,
    notebook: notes::Notebook,
    annotation_batch: Option<reader::legacy::Batch>,
    importing_notes: bool,
    duplicates: Option<duplicates::Dialog>,
    tracking:duplicates::Tracking,
    volumes:volumes::Detection,
    file_check: file_check::Dialog,
    art: Art,
    placeholders: shelves::placeholder::Cache,
    selection_art: shelves::batch::Samples,
    browser: Browser,
    navigation: navigation::Navigation,
    history_saves: shared::recents::Saves,
    table: columns::Table,
    layout_name: Entity<TextInput>,
    letters: ScrollHandle,
    letter_focus: FocusHandle,
    letter_at: Option<usize>,
    tree_focus: FocusHandle,
    home_scroll: ScrollHandle,
    day_scroll: ScrollHandle,
    tree_cursor: Option<Route>,
    directories: sidebar::directories::Tree,
    tree_scroll: UniformListScrollHandle,
    shortcut_height: std::rc::Rc<std::cell::Cell<f32>>,
    libs_scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    grid_scroll: UniformListScrollHandle,
    shelf_effects: shelves::Effects,
    support: shell::support::Support,
    bar_hover: shell::BarHover,
    detail_scroll: ScrollHandle,
    detail_entry: Option<Entry>,
    details_motion: shelves::Disclosure,
    row_cache: shelves::rows::Cache,
    grid: Grid,
    filters: controls::FilterLayout,
    status_wrapped: bool,
    focus: FocusHandle,
    search: Entity<TextInput>,
    tag_text: Entity<TextInput>,
    find: find::Search,
    jump: Entity<TextInput>,
    address: Entity<TextInput>,
    editor: Entity<TextInput>,
    fields: [Entity<TextInput>; 5],
    goal_inputs: [Entity<TextInput>; 2],
    number_repeat: input::NumberRepeat,
    progress_targets: usize,
    history_reset: Option<reading::History>,
    picker: catalog::Picker,
    form_error: Option<String>,
    saving_catalog: bool,
    rating: catalog::rating::Draft,
    inspector: inspect::Inspector,
    width: f32,
    height: f32,
    titlebar: Pixels,
    sidebar: f32,
    sidebar_open: bool,
    sidebar_motion: style::Visibility,
    sidebar_fraction: f32,
    sections: [bool; 3],
    link_cursor: usize,
    link_grip: bool,
    section_motion: [Option<sidebar::SectionMotion>; 3],
    menu_switches: sidebar::Switches,
    detail: bool,
    right_detail: bool,
    detail_size: f32,
    manual_detail_height: bool,
    manual_detail_width: bool,
    detail_sizes: [f32; 2],
    scales: [f32; 3],
    thumb_size: f32,
    grid_offset: usize,
    show_pages: bool,
    show_progress: bool,
    menu: Menu,
    keys: keyboard::Keys,
    popup_transition: popup::Transition,
    popup_origin: Point<Pixels>,
    drag: Option<Drag>,
    color_chooser: Option<style::ColorChooser>,
    passages: Passages,
    c: Colors,
    accent: usize,
    appearance: appearance::State,
    hero: usize,
    journey: dashboard::Journey,
    welcome_art: Option<dashboard::WelcomeArt>,
    checking_recent: usize,
    suggestion: usize,
    daily: daily::Daily,
    preview: cover::Preview,
    autoplay: bool,
    shelves: [usize; 2],
    journal_details: bool,
    editing_goal: bool,
    goal_error: Option<String>,
    journal_focus: FocusHandle,
    calendar_focus: FocusHandle,
    calendar_cells: std::rc::Rc<std::cell::RefCell<[Bounds<Pixels>; 31]>>,
    calendar_highlights: Vec<style::Visibility>,
    #[cfg(feature = "visual-checks")]
    animated_days: u32,
    goal_focus: FocusHandle,
    day: usize,
    year: i32,
    month: usize,
    goals: [usize; 2],
    status: Option<String>,
    notice: notice::Notice,
    pending: bool,
    generation: usize,
    measurement: columns::disk::Measurement,
    pictures: HashMap<usize, Option<Picture>>,
    loads: HashSet<usize>,
    cover_cache: cover::Cache,
    thumbnails: cover::Thumbnails,
    portraits: authors::Portraits,
    author_focus: keyboard::AuthorFocus,
    author_book_search: Entity<TextInput>,
    visible: std::ops::Range<usize>,
    painted: bool,
}
impl Desk {
    fn new(mut lib: Library, art: Art, workspace: settings::Workspace, window: &mut Window, cx: &mut Context<Self>, automated: bool) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let search = cx.new(|cx| TextInput::search("제목, 파일명, 작가, 출판사 검색", cx));
        cx.observe(&search, |_,_,cx| cx.notify()).detach();
        let address = cx.new(|cx| TextInput::folder_field("이동할 폴더 경로 입력", cx).with_list_arrows());
        cx.observe(&address, |s, field, cx| {
            if s.menu == Menu::Address && field.read(cx).marked_range.is_none() {
                s.address_changed(field.read(cx).content.clone(), cx);
            }
        }).detach();
        let layout_name = cx.new(|cx| TextInput::single_line("", cx));
        let mut previous_name = SharedString::default();
        cx.observe(&layout_name, move |s, field, cx| {
            let value = &field.read(cx).content;
            if value != &previous_name {
                previous_name = value.clone();
                if s.menu == Menu::SaveLayout && s.table.name_error.take().is_some() { cx.notify(); }
            }
        }).detach();
        let tag_text = cx.new(|cx| TextInput::menu_search("카테고리 또는 태그 값 검색...", cx));
        cx.observe(&tag_text, |s, field,cx| {
            if s.menu == Menu::Genres && field.read(cx).marked_range.is_none() {
                s.find.tags.update_query(&field.read(cx).content);
                cx.notify();
            }
        }).detach();
        let author_book_search = cx.new(|cx| TextInput::folder_field("소장 도서 검색", cx));
        cx.observe(&author_book_search, |s, field, cx| {
            if !matches!(s.browser.route, Route::Author(_)) || field.read(cx).marked_range.is_some() { return; }
            let query = field.read(cx).content.trim();
            if s.browser.book_query != query {
                s.browser.filter_author_books(query, &s.lib);
                s.grid_scroll = UniformListScrollHandle::new();
                s.grid_offset = 0;
                cx.notify();
            }
        }).detach();
        let jump = cx.new(TextInput::item_number);
        let editor = cx.new(|cx| TextInput::folder_field("새 컬렉션 이름", cx));
        cx.observe(&editor, |s, _, cx| {
            if s.menu.collection_dialog() { cx.notify(); }
        }).detach();
        let fields = ["제목", "저자", "장르", "출판사", "0~10점 · 예시 8.5"]
            .map(|label| cx.new(|cx| TextInput::single_line(label, cx)));
        workspace.apply(&mut lib);
        let (browser, thumb_size) = Browser::for_library(&lib);
        let autoplay = true;
        let mut view = Self {
            lib,
            workspace,
            work: work::Work::new(cx),
            prefs:preferences::Panel::default(),
            files: files::Dialog::new(cx),
            registry:registry::Registry::default(),
            audio: None,
            automated,
            frozen_snapshot: false,
            splash: None,
            exit:shutdown::Exit::default(),
            tray:None,
            recovery:Default::default(),
            tracking_reader: false,
            checking_changes: false,
            change_warning: false,
            open_request: Default::default(),
            preparing_book: false,
            opening_book: false,
            notebook: notes::Notebook::new(cx),
            annotation_batch: None,
            importing_notes: false,
            duplicates: None,
            tracking:duplicates::Tracking::default(),
            volumes:volumes::Detection::default(),
            file_check: file_check::Dialog::default(),
            art,
            placeholders: Default::default(),
            selection_art: Default::default(),
            browser,
            navigation: navigation::Navigation::default(),
            history_saves: shared::recents::Saves::default(),
            table: columns::Table::default(),
            layout_name,
            letters: ScrollHandle::new(),
            letter_focus: cx.focus_handle().tab_stop(true),
            letter_at: None,
            tree_focus: cx.focus_handle().tab_stop(true),
            focus,
            search,
            tag_text,
            find: find::Search::default(),
            jump,
            address,
            editor,
            fields,
            goal_inputs: std::array::from_fn(|_| cx.new(TextInput::decimal)),
            number_repeat: None,
            progress_targets: 0,
            history_reset: None,
            picker: catalog::Picker::default(),
            form_error: None,
            saving_catalog: false,
            rating: Default::default(),
            inspector: Default::default(),
            home_scroll: ScrollHandle::new(),
            day_scroll: ScrollHandle::new(),
            tree_cursor: None,
            directories: sidebar::directories::Tree::default(),
            tree_scroll: UniformListScrollHandle::new(),
            shortcut_height: Default::default(),
            libs_scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            grid_scroll: UniformListScrollHandle::new(),
            shelf_effects: shelves::Effects::default(),
            support: shell::support::Support::default(),
            bar_hover: shell::BarHover::default(),
            detail_scroll: ScrollHandle::new(),
            detail_entry: None,
            details_motion: shelves::Disclosure::default(),
            row_cache: shelves::rows::Cache::default(),
            grid: Grid::default(),
            filters: controls::FilterLayout::default(),
            status_wrapped: false,
            width: 1440.,
            height: 960.,
            titlebar: titlebar::height(window),
            sidebar: 224.,
            sidebar_open: true,
            sidebar_motion: style::Visibility::new(true),
            sidebar_fraction: 1.,
            sections: [true, true, true],
            link_cursor: 0,
            link_grip: false,
            section_motion: [None; 3],
            menu_switches: Default::default(),
            detail: true,
            right_detail: false,
            detail_size: 184.,
            manual_detail_height: false,
            manual_detail_width: false,
            detail_sizes: [184., 355.],
            scales: [75.; 3],
            thumb_size,
            grid_offset: 0,
            show_progress: true,
            show_pages: true,
            menu: Menu::None,
            keys: keyboard::Keys::default(),
            popup_transition: popup::Transition::default(),
            popup_origin: Default::default(),
            drag: None,
            color_chooser: None,
            passages: Passages::default(),
            c: Colors::new(false, 0),
            accent: 0,
            appearance: appearance::State::default(),
            hero: 0,
            journey: dashboard::Journey::default(),
            welcome_art: None,
            checking_recent: 0,
            suggestion: 0,
            daily: daily::Daily::new(cx),
            preview: cover::Preview::default(),
            autoplay,
            shelves: [0, 0],
            journal_details: false,
            editing_goal: false,
            goal_error: None,
            journal_focus: cx.focus_handle(),
            calendar_focus: cx.focus_handle().tab_stop(true),
            calendar_cells: Default::default(),
            calendar_highlights: Vec::new(),
            #[cfg(feature = "visual-checks")]
            animated_days: 0,
            goal_focus: cx.focus_handle().tab_stop(true),
            day: 17,
            year: 2026,
            month: 12,
            goals: [10, 1200],
            status: None,
            notice: notice::Notice::default(),
            pending: false,
            generation: 0,
            measurement: columns::disk::Measurement::default(),
            pictures: HashMap::new(),
            loads: HashSet::new(),
            cover_cache: cover::Cache::default(),
            thumbnails: Default::default(),
            portraits: authors::Portraits::default(),
            author_focus: keyboard::AuthorFocus::new(cx),
            author_book_search,
            visible: 0..0,
            painted: false,
        };
        view.install_places();
        view.restore_archive_options();
        view.restore_preferences(cx);
        view.restore_tab();
        view.schedule_volumes(window,cx);
        view.today();
        view.restore_display(window, cx);
        keyboard::Hints::watch(window, cx, |s| &mut s.keys.hints);
        cx.observe_window_appearance(window, |s, w, cx| s.system_appearance(w, cx)).detach();
        let initial = view.workspace.resume(&view.lib);
        if initial != Route::Dashboard {
            view.browser.visit(initial, &view.lib, false);
            if let Route::Folder(_) = initial {
                view.visit_directory(window, cx);
            }
            if initial == Route::Missing { view.find_volumes(window, cx); }
        }
        if view.lib.catalog_revision < 0 { view.notice(notice::Tone::Error,catalog::READ_ERROR, cx); }
        if let Some(text) = view.lib.sync.message() { view.message(text, cx); }
        cx.on_release(|s,cx|s.close_audio_window(cx)).detach();
        if !view.lib.offline.is_empty() && !view.lib.roots.is_empty() {
            view.notice(notice::Tone::Warning,crate::interface::translated!("연결되지 않은 폴더 {}개 · 연결 후 F5로 다시 읽으세요.", view.lib.offline.len()), cx);
        }
        if automated && cx.try_global::<placement::Positions>().is_some(){Self::watch_settings(cx);}
        if !automated {
            cx.defer_in(window, Self::install_tray);
            #[cfg(windows)]
            view.watch_app_commands(window,cx);
            let weak=cx.weak_entity();
            window.on_window_should_close(cx,move|w,cx|{
                let weak=weak.clone();
                w.defer(cx,move|w,cx|{let _=weak.update(cx,|s,cx|s.request_exit(w,cx));});
                false
            });
            cx.observe_window_activation(window,|s,w,cx|{
                s.play_device_audio(w, cx);
                if !w.is_window_active() {
                    if s.menu == Menu::Palette { s.close_appearance(w, cx); }
                    s.cancel_lift(w,cx);
                    s.stop_number_repeat(cx);
                    if s.cancel_table_drag() { cx.notify(); }
                    s.drag=None;
                }
                else {s.association_return(cx);s.releases_on_focus(cx);}
            }).detach();
            Self::watch_settings(cx);
            Self::watch_library(window,cx);
            Self::watch_daily(window,cx);
        }
        view
    }
    fn left(&self) -> f32 {
        let fraction = if self.sidebar_motion.running() { self.sidebar_fraction } else { u8::from(self.sidebar_open) as f32 };
        (sidebar::visible_width(self.sidebar, self.width) * fraction).round()
    }
    fn pop(&mut self, menu: Menu, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_catalog || self.work_busy() {return;}
        if menu==Menu::Preferences && self.preference_waiting(){return;}
        self.menu = if self.menu == menu { Menu::None } else { menu };
        self.popup_origin = w.mouse_position();
        if self.menu == Menu::Section {
            self.link_cursor = 0;
            self.link_grip = false;
            self.focus.focus(w, cx);
        } else if self.menu == Menu::Palette {
            self.open_appearance(w, cx);
        } else if self.result_open(){
            self.begin_result(w,cx);
        } else if matches!(self.menu,Menu::Help|Menu::About) {
            self.open_guide(w,cx);
        } else if self.menu==Menu::Preferences {
            self.begin_preferences(w,cx);
        } else if self.menu==Menu::Commands {
            self.command_focus(w,cx);
        } else if !matches!(menu, Menu::Search) {
            self.focus.focus(w, cx);
        }
        cx.notify();
    }
    fn go(&mut self, to: Route, w: &mut Window, cx: &mut Context<Self>) {
        self.return_folder(w,cx);
        if self.browser.route!=to {
            self.navigation.address = Default::default();
            match to{
                Route::Dashboard=>telemetry::menu("dashboard"),
                Route::Authors=>telemetry::menu("authors"),
                Route::Notes=>telemetry::menu("annotations"),
                _=>{}
            }
        }
        self.visit(to, navigation::Arrival::Open, w, cx);
    }
    fn visit(&mut self, to: Route, arrival: navigation::Arrival, w: &mut Window, cx: &mut Context<Self>) {
        let push = arrival != navigation::Arrival::History;
        self.cancel_book_drop();
        self.navigation.reveal_child = None;
        self.find.restore_selection = false;
        if let Route::Folder(id) = to && self.lib.snapshot.is_some()
            && !self.lib.folders[id].transient && self.lib.folders[id].parent.is_none() && !self.lib.roots.contains(&id) {
            self.load(vec![self.lib.folders[id].path.clone()], w, cx);
            return;
        }
        self.remember_visit(cx);
        let previous = self.browser.route;
        self.table.wheel.stop();
        self.browser.visit(to, &self.lib, push);
        self.tree_cursor = None;
        self.letter_at = None;
        self.letters.set_offset(Point::default());
        if to == Route::Missing { self.find_volumes(w, cx); }
        if to == Route::Notes { self.notebook.feed = true; }
        self.grid_offset = 0;
        cx.on_next_frame(w, |_, _, cx| cx.notify());
        self.grid_scroll = UniformListScrollHandle::new();
        self.shelf_effects.clear_hover();
        // Reloading the hidden shelf must not dismiss a job's result, move
        // focus out of its search field or clear its completion notice.
        let keep_result = !push && self.result_open();
        let focus_shelf = !keep_result && (push || self.work.folder() || self.menu != Menu::None);
        if focus_shelf {
            self.menu = Menu::None;
            self.status = None;
            self.focus.focus(w, cx);
        }
        self.search.update(cx, |field, cx| field.reset(w, cx));
        self.jump.update(cx, |field, cx| field.reset(w, cx));
        // The dashboard stays mounted across work tabs and repeated Home clicks.
        // A different shelf unmounts it, but the daily pick belongs to the catalog.
        if to == Route::Dashboard && previous != to {
            self.hero = 0;
            self.journey.clear(w, cx);
            self.shelves = [0, 0];
            self.autoplay = true;
            self.notebook.passage = None;
            self.home_scroll.set_offset(Point::default());
        }
        if matches!(to, Route::Author(_)) {
            self.search.update(cx, |field, cx| field.set(&self.browser.query, w, cx));
            self.author_book_search.update(cx, |field, cx| field.reset(w, cx));
        } else {
            self.restore_visit(arrival != navigation::Arrival::Open, w, cx);
            if let Route::Author(id) = previous && to == Route::Authors
                && let Some(i) = self.browser.entries.iter().position(|&entry| entry == Entry::Author(id)) {
                self.browser.selection.choose(i, false, false, &self.browser.entries, &self.lib);
                self.author_focus.index = i;
                if focus_shelf { self.author_focus.shelf.focus(w, cx); }
            }
        }
        self.visit_directory(w,cx);
        self.check_location(w, cx);
        self.navigation.restore_disk = match to {
            Route::Folder(id) if !push && (self.directories.busy(id) || self.checking_directory(id)) => Some((id, None)),
            _ => None,
        };
        cx.notify();
    }
    fn history(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let target = if forward { self.browser.forward.pop() } else { self.browser.back.pop() };
        if let Some(target) = target {
            if forward {
                self.browser.back.push(self.browser.route);
            } else {
                self.browser.forward.push(self.browser.route);
            }
            self.visit(target, navigation::Arrival::History, w, cx);
        }
    }
    fn refresh(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.browser.rebuild(&self.lib);
        self.letter_at = None;
        self.letters.set_offset(Point::default());
        self.grid_offset = 0;
        self.menu = Menu::None;
        self.grid_scroll = UniformListScrollHandle::new();
        self.shelf_effects.clear_hover();
        self.jump.update(cx, |t, cx| t.reset(w, cx));
        self.focus.focus(w, cx);
        cx.notify();
    }
    fn choose(&mut self, i: usize, shift: bool, cmd: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.navigation.reveal_child = None;
        self.browser.selection.choose(i, shift, cmd, &self.browser.entries, &self.lib);
        self.focus.focus(w, cx);
        self.menu = Menu::None;
        cx.notify();
    }
    fn show_entry(&mut self, item: Entry, w: &mut Window, cx: &mut Context<Self>) {
        match item {
            Entry::Folder(i) => self.enter_folder(i, w, cx),
            Entry::Collection(i) => self.go(Route::Collection(i), w, cx),
            Entry::Author(i) => self.go(Route::Author(i), w, cx),
            Entry::Note(ix) => self.read_note(ix, w, cx),
            Entry::Book(i) if self.gap(item).is_some() => {
                let dir=self.lib.books[i].folder;
                if let Some(j)=self.lib.directory(&self.lib.folders[dir].path) {
                    self.go(Route::Folder(j),w,cx);
                } else if !self.automated && let Some(path)=self.lib.path(i) {cx.reveal_path(&path);}
            }
            Entry::Book(i) => self.read(i, w, cx),
        }
    }
    fn set_view(&mut self, view: View, w: &mut Window, cx: &mut Context<Self>) {
        if self.browser.route == Route::Authors { return; }
        if matches!(self.browser.route, Route::Author(_)) {
            self.set_author_layout(view != View::Grid, w, cx);
            return;
        }
        let notes = self.browser.route == Route::Notes && self.notebook.feed;
        if self.browser.view == view && !notes && self.menu == Menu::None { return; }
        self.remember_visit(cx);
        let previous = self.shelf_rows();
        let y = previous.offset(&self.grid_scroll.0.borrow().base_handle);
        let anchor = self.browser.selection.active.or_else(|| previous.first_visible(y, self.grid.height, self.browser.view));
        if notes { self.notebook.feed = false; }
        self.browser.view = view;
        self.table.wheel.stop();
        self.table.offset = 0.;
        self.grid = self.measure_grid();
        self.menu = Menu::None;
        self.grid_scroll = UniformListScrollHandle::new();
        self.shelf_effects.clear_hover();
        // Use the destination's last position when possible, revealing just
        // enough of the new layout to keep the same file in view.
        let rows = self.shelf_rows();
        let height = self.grid.height;
        let saved = self.saved_scroll().map_or(0., |p| rows.restore_offset(p.y, f64::from(height)));
        let current = saved.clamp(0., rows.limit(height));
        let offset = anchor.map_or(current, |ix| rows.initial_offset(ix, height, view, current));
        rows.set_offset(&self.grid_scroll.0.borrow().base_handle, offset, height);
        if notes || !(self.keys.keep_view_focus(w) || self.tree_focus.is_focused(w)) {
            self.focus.focus(w, cx);
        }
        // The new list's bounds are only available after its first layout.
        cx.on_next_frame(w, |_, _, cx| cx.notify());
        cx.notify();
    }
    fn apply_search(&mut self, value: String, w: &mut Window, cx: &mut Context<Self>) {
        let value = value.trim().to_owned();
        self.find.invalidate(&mut self.browser);
        if !value.is_empty() {
            self.edit_history(shared::recents::Edit::search(&value),cx);
        }
        if matches!(self.browser.route, Route::Author(_)) { self.go(Route::Authors, w, cx); }
        // Submitting unchanged text keeps the browser's selection and undo history.
        let field = self.query_field();
        if field.read(cx).content.as_ref() != value {
            field.update(cx, |t, cx| t.set(&value, w, cx));
        }
        if self.browser.route==Route::Notes && self.notebook.feed {
            self.menu=Menu::None;
            self.focus.focus(w,cx);
            cx.notify();
            return;
        }
        self.browser.query = value;
        self.refresh(w, cx);
    }
    fn start_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.browser.route == Route::Dashboard {
            self.go(Route::All, w, cx);
        }
        if self.keys.pointer_context {
            self.keys.context_queries.get_or_insert_default();
        } else {
            self.menu = Menu::Search;
        }
        self.query_field().focus_handle(cx).focus(w, cx);
        cx.notify();
    }
    fn toggle_want(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.lib.local {
            self.save_wishes(Entry::Book(id), !self.lib.books[id].want, w, cx);
            return;
        }
        let b = &mut self.lib.books[id];
        b.want = !b.want;
        if b.want {
            self.lib.wanted.insert(0, id);
        } else {
            self.lib.wanted.retain(|x| *x != id);
        }
        if self.browser.route == Route::Want {
            self.browser.rebuild(&self.lib);
        }
        cx.notify();
    }
    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.menu = Menu::None;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("읽기 전용으로 열기".into()),
        });
        cx.spawn_in(window, async move |view, cx| match chosen.await {
            Ok(Ok(Some(paths))) if !paths.is_empty() => {
                let _ = view.update_in(cx, |s, w, cx| s.load(paths, w, cx));
            }
            Ok(Err(_)) => {
                let _ = view.update(cx, |s, cx| s.message("폴더를 열 수 없습니다.", cx));
            }
            _ => (),
        })
        .detach();
    }
    fn load(&mut self, mut paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if !paths.is_empty() && self.lib.local && self.lib.snapshot.is_none() {
            paths.extend(self.lib.connections());
        }
        self.replace_catalog(paths, false, window, cx);
    }
    fn replace_catalog(&mut self, paths: Vec<PathBuf>, use_copy: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.switch_catalog(paths, use_copy, false, None, window, cx);
    }
    fn import_catalog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switch_catalog(Vec::new(), true, true, None, window, cx);
    }
    fn detach_folder(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || self.lib.snapshot.is_some() || !self.lib.roots.contains(&id) { return; }
        self.detach_path(self.lib.folders[id].path.clone(), w, cx);
    }
    fn detach_path(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || self.lib.snapshot.is_some() { return; }
        let remaining: Vec<_> = self.lib.connections().into_iter().filter(|p| *p != path).collect();
        if remaining.is_empty() {
            let mut lib = Library::empty();
            if let Err(e) = catalog::load(&mut lib, &profile::root(), true) {
                self.message(e.to_string(), cx);
                return;
            }
            self.install_library(lib, false, false, w, cx);
        } else {
            self.replace_catalog(remaining, false, w, cx);
        }
    }
    fn switch_catalog(&mut self, paths: Vec<PathBuf>, use_copy: bool, import: bool,
        completion: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || self.find.index.busy() {
            return;
        }
        self.menu = Menu::None;
        self.pending = true;
        self.status = None;
        cx.notify();
        // Disk-only browsing still has a real working directory after a file operation.
        let local = !paths.is_empty() || (self.lib.local && self.files.file_action_completed());
        let frozen = self.frozen_snapshot;
        let saves=if use_copy {self.wait_history()} else {None};
        let task = cx.background_spawn(async move {
            if let Some(ready)=saves {let _=ready.await;}
            let mut lib = if use_copy && frozen && !import {
                snapshot::Snapshot::load(snapshot::current()?.ok_or_else(|| anyhow::anyhow!("서재 사본을 찾을 수 없습니다."))?)
            } else if use_copy {
                if import { drop(import::refresh()?); }
                shared::open()?.ok_or_else(|| anyhow::anyhow!("서재 사본을 찾을 수 없습니다."))
            } else if local {
                Library::restore(paths)
            } else {
                Ok(Library::demo())
            }?;
            if use_copy { reader::legacy::sync(&mut lib); }
            reader::storage::apply(&mut lib)?;
            catalog::load(&mut lib, &profile::root(), false)?;
            Ok::<_, anyhow::Error>(lib)
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.pending = false;
                match result {
                    Err(err) => {
                        s.files.path_result = None;
                        s.message(err.to_string(), cx);
                    }
                    Ok(lib) => {
                        s.install_library(lib, import, false, w, cx);
                        // Visiting the refreshed shelf clears the old toast. A catalog
                        // warning takes precedence over a successful scan.
                        if s.status.is_none() && let Some(message) = completion {
                            s.message(message, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn install_library(&mut self, mut lib: Library, imported: bool, startup: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.pending = false;
        self.change_warning = false;
        let same = !startup && !imported && lib.local && self.lib.local
            && lib.snapshot.is_some() == self.lib.snapshot.is_some();
        let outcome = self.files.path_result.take().filter(|_| same).unwrap_or_default();
        let mut renamed_cursor = None;
        let trail = if same {
            self.remember_visit(cx);
            let mut trail=navigation::Trail::capture(&self.browser,&self.lib);
            if let Some(paths)=self.files.completed.take() {
                trail.remap(&paths,&mut self.navigation);
                self.workspace.remap(&paths);
                if self.tree_focus.is_focused(w) && let Some(Route::Folder(id)) = self.tree_cursor {
                    renamed_cursor = paths.find(&self.lib.folders[id].path);
                }
            }
            Some(trail)
        } else {
            self.navigation = navigation::Navigation::default();
            None
        };
        if imported || lib.snapshot.is_none() { self.frozen_snapshot = false; }
        self.stop_volumes();
        self.generation += 1;
        self.portraits.reset(w,cx);
        self.find = find::Search::default();
        self.duplicates = None;
        self.tracking.invalidate();
        self.file_check = file_check::Dialog::default();
        self.annotation_batch = None;
        self.importing_notes = false;
        self.open_request.cancel();
        self.preparing_book = false;
        self.opening_book = false;
        self.loads.clear();
        self.shelf_effects = shelves::Effects::default();
        for image in self.pictures.drain().filter_map(|(_, v)| v) {
            cx.drop_image(image, Some(w));
        }
        self.cover_cache.reset(&self.lib,same);
        self.hero = 0;
        self.journey.clear(w, cx);
        self.daily.jacket.clear(w, cx);
        self.suggestion = 0;
        self.clear_shuffle(w, cx);
        self.daily = daily::Daily::new(cx);
        self.shelves = [0, 0];
        self.notebook.reload(&self.lib,&lib);
        let local = lib.local && lib.snapshot.is_none();
        let added = if local && !startup {
            lib.roots.iter().copied().find(|&i| !self.workspace.folders.contains(&lib.folders[i].path))
        } else {
            None
        };
        if !startup && lib.local {
            self.workspace.use_folders = local;
            if local {
                self.workspace.folders = lib.connections();
            }
            self.workspace.changed = true;
        }
        self.workspace.apply(&mut lib);
        let saved = self.workspace.resume(&lib);
        self.lib = lib;
        self.install_places();
        self.schedule_volumes(w,cx);
        self.restore_archive_options();
        self.restore_preferences(cx);
        if startup {self.restore_tab();}
        self.today();
        (self.browser, self.thumb_size) = Browser::for_library(&self.lib);
        self.restore_display(w, cx);
        // A path-only directory has no catalog row to resolve after a file operation.
        // Restore its route and history without registering it or scanning siblings.
        if let Some(trail) = &trail {
            for path in &trail.disk { self.attach_directory(path); }
        }
        let origin = outcome.move_origin.and_then(|path| {
            self.lib.directory(&path).or_else(|| self.attach_directory(&path)).map(Route::Folder)
        });
        let previous = trail.and_then(|v| v.apply(&mut self.browser, &self.lib));
        let destination = outcome.destination.and_then(|path| settings::Location::Folder(path).resolve(&self.lib));
        let from = origin.or(previous);
        if let (Some(from), Some(to)) = (from, destination) && from != to {
            self.browser.push_history(from);
        }
        let to = added.map(Route::Folder).or(destination).or(from).unwrap_or(saved);
        self.tree_scroll = UniformListScrollHandle::new();
        self.tree_cursor = None;
        self.visit(to, navigation::Arrival::History, w, cx);
        if self.sidebar_open && self.sections[2] && self.work.folder()
            && let Some(id) = renamed_cursor.and_then(|path| self.lib.directory(&path))
        {
            self.tree_cursor = Some(Route::Folder(id));
            self.tree_focus.focus(w, cx);
        }
        if self.lib.catalog_revision < 0 {
            self.notice(notice::Tone::Error,catalog::READ_ERROR, cx);
        } else if let Some(text) = self.lib.sync.message() {
            self.message(text, cx);
        } else if imported {
            self.message(crate::interface::translated!("서재 사본을 갱신하고 {}권을 연결했습니다.", number(self.lib.registered().len())), cx);
        } else if !self.lib.offline.is_empty() {
            self.notice(notice::Tone::Warning,crate::interface::translated!("연결되지 않은 폴더 {}개 · 연결 후 F5로 다시 읽으세요.", self.lib.offline.len()), cx);
        } else if self.lib.unavailable > 0 {
            self.message(crate::interface::translated!("접근할 수 없는 항목 {}개를 건너뛰었습니다.", self.lib.unavailable), cx);
        } else if let Some(text) = outcome.notice {
            self.message(text, cx);
        }
        self.after_file_deletion(w,cx);
    }
    fn rescan(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.rescan_with_notice(None, w, cx);
    }
    fn rescan_with_notice(&mut self, completion: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending {return;}
        if let Route::Folder(id)=self.browser.route && self.lib.folders[id].transient {
            self.refresh_directory(id,w,cx);
            if let Some(message) = completion { self.message(message, cx); }
            return;
        }
        if self.lib.snapshot.is_some() {
            self.switch_catalog(vec![], true, false, completion, w, cx);
        } else if self.lib.local {
            if self.lib.roots.is_empty() && self.lib.offline.is_empty() {
                self.pop(Menu::Libraries, w, cx);
            } else {
                self.switch_catalog(self.lib.connections(), false, false, completion, w, cx);
            }
        } else {
            self.refresh(w, cx);
            self.message("가상 서재를 새로 고쳤습니다.", cx);
        }
    }
    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.passage_key(event,w,cx) {return;}
        let previous=self.menu;
        self.handle_key(event,w,cx);
        if event.keystroke.key=="escape" && previous.common_dialog() && self.menu==Menu::None
            && !matches!(previous, Menu::MetaSearch | Menu::MetaRemove(_) | Menu::TxtSymbols(_) | Menu::Rename | Menu::ArchiveName)
            && !self.keys.focused(w) {
            self.restore_control(true,w,cx);
        }
    }

    fn handle_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let cmd = mods.platform || mods.control;
        if self.work_busy(){self.job_keys(event,w,cx);return;}
        if self.saving_catalog || self.table.confirming || self.files.confirming {
            cx.stop_propagation();
            return;
        }
        if matches!(self.menu, Menu::Cover | Menu::MetaCover) {
            self.cover_key(event, w, cx);
            return;
        }
        if self.goal_key(event, w, cx) { return; }
        if (self.menu == Menu::None || self.keys.pointer_context) && self.letter_focus.is_focused(w)
            && !cmd && !mods.alt && key != "tab" {
            self.letter_key(key, mods.shift, w, cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.cancel_table_drag() {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if matches!(self.drag, Some(Drag::LayoutColumn { position: Some(_), .. })) {
            cx.stop_propagation();
            return;
        }
        if self.library_shortcut(event,w,cx) || self.control_key(event,w,cx) {return;}
        if self.menu==Menu::Update {self.update_key(event,w,cx);return;}
        if self.result_open(){self.result_keys(event,w,cx);return;}
        if self.guide_keys(event,w,cx){return;}
        if self.menu==Menu::DropReport {
            if !event.is_held && !event.prefer_character_input && matches!(key,"enter"|"escape") {
                self.finish_drop_report(key=="enter",w,cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.menu == Menu::Palette { self.appearance_key(event, w, cx); return; }
        if self.menu==Menu::Preferences {self.preference_key(event,w,cx);return;}
        if event.prefer_character_input {return;}
        if cmd && key=="," && self.shell_shortcut(event,w) {self.pop(Menu::Preferences,w,cx);cx.stop_propagation();return;}
        if key=="escape" && self.cancel_book_drop() {cx.notify();cx.stop_propagation();return;}
        if key=="escape" && self.cancel_lift(w,cx) {cx.stop_propagation();return;}
        if self.history_key(event,w,cx){return;}
        if self.image_key(event,w,cx) {return;}
        if self.tool_key(event,w,cx) {return;}
        if self.metadata_key(event,w,cx) {return;}
        if self.organizer_key(key,mods,w,cx) {return;}
        if self.archive_key(event,w,cx) {return;}
        if self.menu==Menu::Rename {self.rename_key(key,w,cx);return;}
        if self.menu==Menu::Commands {
            if !event.is_held || key != "enter" {self.command_key(key,w,cx);}
            return;
        }
        if key=="k" && cmd && self.shell_shortcut(event,w) {
            self.pop(Menu::Commands,w,cx);
            cx.stop_propagation();
            return;
        }
        if self.menu==Menu::None && !self.work.folder() {
            if self.work.tab==work::Tab::Sharing {self.service_key(key,mods.shift,w,cx);}
            else if self.work.tab==work::Tab::Releases {self.release_key(event,w,cx);}
            else if self.focus.is_focused(w) && let Some(slot)=self.work.tab.slot() {self.work_keys(slot,key,cmd,w,cx);}
            return;
        }
        if self.daily_key(key,w,cx) {return;}
        if self.note_key(key,mods,w,cx) { return; }
        if self.menu == Menu::Section && self.link_key(key, mods.shift, w, cx) { return; }
        if self.menu == Menu::Genres {
            if key == "escape" && self.tag_text.read(cx).marked_range.is_none() {
                self.close_folder_dialog(w, cx);
                cx.notify();
            }
            return;
        }
        if matches!(self.menu, Menu::SaveLayout | Menu::ReplaceLayout | Menu::RemoveLayout) {
            if self.layout_name.read(cx).marked_range.is_some() { return; }
            if key == "escape" {
                self.close_folder_dialog(w, cx);
                cx.notify();
            }
            return;
        }
        if self.menu == Menu::Columns {
            if key == "escape" {
                self.drag = None;
                self.menu = Menu::None;
                self.focus.focus(w, cx);
                cx.notify();
            }
            return;
        }
        if self.menu == Menu::Address {
            self.folder_address_key(key, cmd, w, cx);
            return;
        }
        if self.menu == Menu::GoTo {
            if self.address.read(cx).marked_range.is_some() { return; }
            match key {
                "enter" => self.submit_path(w, cx),
                "escape" => { self.menu = Menu::None; self.focus.focus(w, cx); }
                "up" | "down" => self.history_path(key == "down", w, cx),
                _ => return,
            }
            cx.notify();
            return;
        }
        if matches!(self.menu, Menu::AuthorEdit(_)) {
            self.author_key(key,mods.shift,cmd,w,cx);
            return;
        }
        if let Menu::Rating(id) = self.menu {
            self.rating_key(id,key,w,cx);
            cx.stop_propagation();
            return;
        }
        if let Menu::EditBook(id) = self.menu {
            if self.fields.iter().any(|input| input.read(cx).marked_range.is_some()) { return; }
            match key {
                "tab" => {
                    let active = self.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)).unwrap_or(0);
                    let count = self.fields.len();
                    let next = (active + if mods.shift { count - 1 } else { 1 }) % count;
                    self.fields[next].focus_handle(cx).focus(w, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
                "enter" => self.save_details(id, w, cx),
                "escape" => {
                    self.menu = Menu::None;
                    self.focus.focus(w, cx);
                    cx.notify();
                }
                _ => (),
            }
            return;
        }
        if self.menu.collection_dialog() {
            if self.editor.read(cx).marked_range.is_none() {
                if key == "enter" && !event.is_held && self.editor.focus_handle(cx).is_focused(w) && !self.editor.read(cx).content.trim().is_empty() {
                    self.save_collection_name(w, cx);
                } else if key == "escape" && !self.saving_catalog {
                    self.menu = Menu::None;
                    self.focus.focus(w, cx);
                    cx.notify();
                }
            }
            return;
        }
        if key == "escape" && self.opening_book {
            self.open_request.cancel();
            self.preparing_book = false;
            self.opening_book = false;
            cx.notify();
            return;
        }
        if matches!(self.browser.route, Route::Author(_)) && self.author_book_search.focus_handle(cx).is_focused(w) {
            if self.author_book_search.read(cx).marked_range.is_none() && matches!(key, "escape" | "enter") {
                if key == "escape" { self.author_book_search.update(cx, |t, cx| t.reset(w, cx)); }
                cx.stop_propagation();
                w.prevent_default();
            }
            return;
        }
        let search = self.search.focus_handle(cx).is_focused(w);
        let jump = self.jump.focus_handle(cx).is_focused(w);
        if search || jump {
            let field = if search { &self.search } else { &self.jump };
            if field.read(cx).marked_range.is_some() {
                return;
            }
            if search && matches!(key, "up" | "down") && !cmd && !mods.alt {
                self.query_arrow(key == "down", mods.shift, w, cx);
                return;
            }
            if key == "enter" {
                let value = field.read(cx).content.to_string();
                if search {
                    // GPUI also delivers Return as text unless the key is consumed.
                    cx.stop_propagation();
                    self.submit_query(value, w, cx);
                } else if let Ok(n) = value.parse::<usize>() && (1..=self.browser.entries.len()).contains(&n) {
                    self.jump_to(n - 1, w, cx);
                }
            } else if jump && !cmd && !mods.alt && matches!(key, "up" | "down") {
                let count = self.browser.entries.len();
                let n = self.jump.read(cx).content.parse::<usize>().unwrap_or(0);
                let n = if key == "down" { n.saturating_sub(1) } else { n.saturating_add(1) };
                self.jump.update(cx, |t, cx| t.set(&n.clamp(1, count.max(1)).to_string(), w, cx));
                w.prevent_default();
            } else if key == "escape" && jump {
                self.menu = Menu::None;
                self.focus.focus(w, cx);
            }
            cx.notify();
            return;
        }
        if key == "escape" {
            if self.menu != Menu::None {
                self.menu = Menu::None;
            } else if self.work.folder() && matches!(self.browser.route, Route::Authors | Route::Author(_)) {
                // The author browser keeps its selection. Back returns to the author card.
                return;
            } else if !self.browser.selection.indices.is_empty() {
                self.browser.selection = Selection::default();
            } else if self.shelf_tab_stop() {
                // FolderTab's Escape clears a selection without leaving its list or resetting the query.
                return;
            } else if self.browser.filter_on() {
                self.browser.reset_filters();
                self.search.update(cx, |t, cx| t.reset(w, cx));
                self.refresh(w, cx);
            } else if self.browser.route != Route::Dashboard {
                self.go(Route::Dashboard, w, cx);
            }
            cx.notify();
            return;
        }
        if self.menu != Menu::None {
            return;
        }
        if self.tree_focus.is_focused(w) {
            if cmd && key == "a" { return; }
            if !cmd && !mods.alt && self.tree_key(key, w, cx) { return; }
        }
        if self.browser.route == Route::Dashboard && self.calendar_focus.is_focused(w)
            && !cmd && !mods.alt && self.calendar_key(key,w,cx) { return; }
        match key {
            "r" if mods.shift && !cmd && !mods.alt=>self.rename_selection(w,cx),
            "z" if cmd && !mods.shift && !mods.alt=>self.undo_files(w,cx),
            "f" if cmd => self.start_search(w, cx),
            "g" if cmd && mods.shift => self.edit_path(w, cx),
            "o" if cmd => if mods.shift { self.pick_book(w, cx) } else { self.pick(w, cx) },
            "f5" => self.refresh_listing(w,cx),
            "f1"|"f2"|"f3" if !cmd && !mods.shift && !mods.alt=>{
                self.send_work_key(match key {"f1"=>0,"f2"=>1,_=>2},w,cx);
            }
            "up" if mods.alt || cmd => self.go_up(w, cx),
            "1" | "2" | "3" if !cmd && !mods.shift && !mods.alt => {
                if self.browser.route == Route::Dashboard {
                    self.go(Route::All, w, cx);
                }
                self.set_view(
                    match key {
                        "1" => View::Table,
                        "2" => View::Tile,
                        _ => View::Grid,
                    },
                    w,
                    cx,
                );
            }
            _ if self.browser.route == Route::Dashboard => {
                if matches!(key, "home" | "end") { Self::scroll_area_key(&self.home_scroll, key, w, cx); }
            }
            "a" if cmd => self.select_shelf(false, w, cx),
            "i" if cmd => self.select_shelf(true, w, cx),
            "enter" if !event.is_held && (!cmd && !mods.alt || self.shelf_tab_stop() && self.focus.is_focused(w)) => {
                if let Some(i) = self.browser.selection.active {
                    self.enter_result(self.browser.entries[i], w, cx);
                } else if self.browser.selection.indices.is_empty() && self.focus.is_focused(w) {
                    self.reveal_current_folder(w, cx);
                }
            }
            "space" if !event.is_held && !cmd && !mods.alt && !self.shelf_tab_stop() => {
                if let Some(i) = self.browser.selection.active {
                    self.show_entry(self.browser.entries[i], w, cx);
                }
            }
            "delete" | "backspace" if !cmd && !mods.alt=>self.delete_key(w,cx),
            // FolderTab moves the active item only on unmodified arrows or Shift+arrow.
            // In particular, End followed by Enter must still open the selected item.
            "up" | "down" | "left" | "right" if !cmd && !mods.alt && self.focus.is_focused(w) => {
                let Some(next) = self.shelf_rows().target(self.browser.selection.active, key, self.browser.shelf_view(), self.grid.height)
                    else { return; };
                let handle = self.grid_scroll.0.borrow().base_handle.clone();
                let before = handle.offset();
                self.choose(next, mods.shift, false, w, cx);
                self.reveal(next, ScrollStrategy::Nearest);
                style::scroll::reveal(&handle, before, w, cx);
            }
            _ => return,
        }
        cx.notify();
    }
}

impl Render for Desk {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.render_content(w, cx);
        if self.splash.is_some() && !self.startup_failed() { return view; }
        sync_chrome(self.c, self.accent, cx);
        // Keep drag tracking and hover-menu dismissal active over the caption.
        titlebar::frame(w, view)
            .when(self.splash.is_none() && !self.recovery.failed, |root| {
                root.on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                    if e.position.y < s.titlebar { s.leave_flyout(e, w, cx); }
                    s.dragging(e, w, cx);
                }))
            })
            .into_any_element()
    }
}

impl Desk {
    fn render_content(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.recovery.failed{
            if let Some(view)=recovery::attempt(||{
                #[cfg(feature="visual-checks")]
                self.recovery.check();
                self.render_body(w,cx).into_any_element()
            }){return view;}
            self.recovery.fail(telemetry::Area::Main,None);
            self.focus.focus(w,cx);
        }
        self.failure_view(w,cx)
    }

    fn render_body(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        if let Some(splash)=&self.splash {
            let size = if self.startup_failed() { titlebar::viewport(w) } else { w.viewport_size() };
            return self.startup_view(splash,size,cx);
        }
        if self.color_chooser.as_ref().is_some_and(|p| !p.active(self)) { self.color_chooser = None; }
        self.measure_children(cx);
        self.passages.begin_frame(self.menu);
        self.animate_menu_switches(w, cx);
        self.inspect_selection(cx);
        self.listing_matches(cx);
        self.drive_search(cx);
        self.remember_settings(cx);
        self.work_tick(w,cx);
        self.animate_sharing(w, cx);
        if self.editing_goal && (!self.work.folder() || self.browser.route != Route::Dashboard) {
            self.editing_goal = false;
            self.goal_error = None;
        }
        self.release_tick(w,cx);
        if !self.menu.collection_dialog() {
            self.picker = catalog::Picker::default();
        }
        if self.menu!=Menu::Rename {self.files.dismiss();}
        if self.menu!=Menu::DeleteFiles {self.files.deletion=None;}
        if self.menu != Menu::MoveFiles && let Some(mut movement) = self.files.movement.take() {
            movement.release_previews(w, cx);
        }
        if self.menu != Menu::ImportNotes { self.annotation_batch = None; }
        if self.menu != Menu::ClearHistory { self.history_reset = None; }
        if !matches!(self.menu,Menu::DeleteNote(_)) { self.notebook.clear_deletion(); }
        if self.menu != Menu::Duplicates { self.duplicates = None; }
        if self.menu != Menu::FileCheck { self.file_check.cancel(); }
        self.preference_tick(w,cx);
        self.cover_cache.begin();
        self.begin_folder_cards();
        self.thumbnails.begin(w, cx);
        self.placeholders.begin(w, cx);
        self.portraits.begin(self.menu);
        self.update_portraits(w,cx);
        self.author_queue_tick(cx);
        if let Menu::AuthorEdit(id)=self.menu {self.request_author(id,w,cx);}
        self.reset_closed_daily(w, cx);
        self.advance_cover(w,cx);
        let c = self.c;
        let skip_slide = !self.painted || !self.work.folder() || cx.global::<settings::Motion>().reduced(cx);
        self.sidebar_fraction = self.sidebar_motion.sidebar(self.sidebar_open, skip_slide, w);
        self.painted = true;
        let size_before = (self.width, self.height);
        self.titlebar = titlebar::height(w);
        let viewport = titlebar::viewport(w);
        self.width = f32::from(viewport.width);
        self.height = f32::from(viewport.height);
        if size_before != (self.width, self.height) {
            if self.menu.toolbar_dropdown() || self.menu.dismiss_on_scroll() {
                self.close_displaced_menu(w, cx);
            }
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        self.control_frame(w,cx);
        self.advance_popup(w, cx);
        self.advance_support(w, cx);
        self.advance_bar_hover(w, cx);
        self.shelf_effects.frame(w, cx);
        self.advance_details(w, cx);
        let wallpaper = self.wallpaper(w, cx);
        let mut root = col()
            .id("bookmanager")
            .size_full()
            .bg(rgb(if c.backdrop { c.paper } else { c.bg }))
            .text_color(rgb(c.ink))
            .font(interface::ui_font(500.))
            .text_size(px(interface::size(13.)))
            .line_height(px(interface::size(18.)))
            .relative()
            .overflow_hidden()
            .track_focus(if self.shelf_tab_stop() { &self.work.command_return } else { &self.focus })
            .capture_any_mouse_up(cx.listener(|s, event: &MouseUpEvent, _, cx| {
                if event.button == MouseButton::Left {
                    s.release_inline_input(event.position);
                    s.stop_number_repeat(cx);
                }
            }))
            .capture_any_mouse_down(cx.listener(|s, _, _, cx| {
                s.stop_number_repeat(cx);
                s.keys.cleared_detail = false;
                if s.keys.keyboard_focus.take().is_some() { cx.notify(); }
            }))
            .on_modifiers_changed(cx.listener(|s, _, _, cx| {
                if s.work.folder() && s.browser.route != Route::Dashboard && s.menu == Menu::None { cx.notify(); }
            }))
            .capture_key_down(cx.listener(|s, event: &KeyDownEvent, w, cx| {
                if event.keystroke.key != "tab" { s.keys.cleared_detail = false; }
                s.keys.hints.dismiss(w, cx);
            }))
            .on_scroll(cx.listener(|s, _, w, cx| s.keys.hints.dismiss(w, cx)))
            .capture_key_down(cx.listener(Self::exit_key))
            .capture_key_down(cx.listener(Self::job_keys))
            .capture_key_down(cx.listener(Self::direct_capture))
            .capture_key_down(cx.listener(Self::writer_capture))
            .capture_key_down(cx.listener(Self::web_picture_key))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|s,_,w,cx| s.navigate_mouse(false, w, cx)))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|s,_,w,cx| s.navigate_mouse(true, w, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_outside))
            .map(|root| self.file_drop_events(root, cx))
            .when_some(wallpaper, |root, pic| root.child(img(pic).absolute().left_0().top_0().size_full().object_fit(ObjectFit::Fill)))
            .child(self.controls(keyboard::Area::Header,|s|s.header(w,cx)));
        let mut content = row().relative().w_full().flex_1().min_h_0().items_stretch();
        if self.work.folder() && (self.sidebar_open || self.sidebar_motion.running()) {
            let panel = self.controls(keyboard::Area::Sidebar, |s| {
                if s.sidebar_open { s.sidebar_view(w, cx) } else { keyboard::passive(|| s.sidebar_view(w, cx)) }
            });
            content = content.child(panel);
        }
        if !self.work.folder() {
            content=content.child(self.work_screen(w, cx));
        } else if self.browser.route == Route::Dashboard {
            let focused = self.keys.dashboard_focus(w);
            content = content.child(self.controls(keyboard::Area::Toolbar, |s| s.home(focused, w, cx)));
        } else if self.browser.route == Route::Notes && self.notebook.feed {
            content = content.child(self.controls(keyboard::Area::Toolbar, |s| s.note_feed(w, cx)));
        } else {
            content = content.child(self.library_view(w, cx));
        }
        if self.work.folder() && self.sidebar_open && !self.sidebar_motion.running() {
            content = content.child(self.sidebar_resizer(cx));
        }
        root = root.child(content);
        if let Some(position) = &self.keys.context_position && position.is_focused(w) {
            root = root.child(div().absolute().size(px(0.)).track_focus(position));
        }
        root = root.child(self.controls(keyboard::Area::Footer, |s| s.footer(w, cx)));
        if let Some(guide) = self.resize_guide() { root = root.child(guide); }
        if let Some(column) = self.column_preview() { root = root.child(column); }
        if let Some(hint) = self.index_hint(w) { root = root.child(hint); }
        self.guard_book_drops();
        if let Some(layer)=self.transfer_layer(w, cx) {root=root.child(layer);}
        if self.keys.context_queries.is_some() {
            root = root.child(self.query_history(w, cx));
        }
        let mut status = self.status_view(w, cx);
        if matches!(self.menu, Menu::MetaDone | Menu::OrgDone | Menu::ArchiveDone) {
            root = root.children(status.take());
        }
        if self.menu==Menu::ImageEditor {
            if let Some(id) = self.portraits.image_parent() {
                root = root.child(self.author_dialog(id, w, cx));
            }
            root=root.child(self.image_dialog(w, cx));
        } else if matches!(self.menu,Menu::Cover | Menu::MetaCover) {
            if self.menu == Menu::MetaCover { root = root.child(self.metadata_results_window(w,cx)); }
            if let Some(dialog) = self.preview.book_dialog() {
                root = root.child(self.popup_layer(dialog, w, cx));
            }
            root=root.child(self.cover_view(w,cx));
        } else if self.menu==Menu::Redraw {
            root=root.child(self.controls(keyboard::Area::Options, |s| s.shuffle_view(w, cx)));
        } else if self.menu==Menu::Recommendations {
            root=root.child(self.controls(keyboard::Area::Options, |s| s.recommendation_preferences(w, cx)));
        } else if self.menu != Menu::None {
            root = root.child(self.popup(w, cx));
        } else if let Some(layer) = self.closing_popup(w, cx).or_else(|| self.metadata_dropdown_view(w, cx)) {
            root = root.child(layer);
        }
        if let Some(menu) = self.file_select_view(w, cx) { root = root.child(menu); }
        if let Some(menu) = self.author_source_view(w, cx) { root = root.child(menu); }
        if let Some(menu) = self.layout_select_view(w, cx) { root = root.child(menu); }
        if let Some(menu) = self.web_picture_menu(cx) { root = root.child(menu); }
        root = root.children(status);
        if let Some(hint)=self.control_hint(w) {root=root.child(hint);}
        if self.saving_catalog {
            root = root.child(div().absolute().size_full().occlude());
        }
        if self.service_overlay_visible() {
            root = root.children(self.sharing_overlay(w, cx));
        }
        if let Some(panel)=self.job_overlay(){root=root.child(panel);}
        if self.exit.active(){root=root.child(self.exit_overlay(cx));}
        self.resize_thumbnails(cx);
        let root = self.scroll_thumb_events(root, cx);
        self.passage_events(root,cx)
    }
}

fn file_url(value: &str) -> Option<PathBuf> {
    let raw = value.strip_prefix("file://")?;
    if !raw.starts_with('/') || raw.starts_with("//") || raw.contains(['?', '#'])
        || raw.split('%').skip(1).any(|s| s.len() < 2 || !s.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit)) {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(raw).decode_utf8().ok()?;
    if decoded.contains(['\0', '\\']) || decoded.starts_with("//") { return None; }
    #[cfg(windows)]
    let path = PathBuf::from(decoded.strip_prefix('/')?);
    #[cfg(not(windows))]
    let path = PathBuf::from(decoded.as_ref());
    path.is_absolute().then_some(path)
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--bookmanager-update-worker"] {return work::update::worker();}
    if args == ["--content-worker"] { return find::serve(); }
    #[cfg(feature="visual-checks")]
    if args == ["--startup-fixture"] {return profile::migration::verify_fixture();}
    if args == ["--speech-service"] {return narration::cloud::serve();}
    if args == ["--supertonic-worker"] {return leaf::neural::serve(&narration::model_dir());}
    if args == ["--writer-search-worker"] {return writer::search::serve();}
    if args == ["--text-search-worker"] {return cleaner::search::serve();}
    if args.iter().any(|a| a == "--version" || a == "-V") {
        if args==["--version","--update-format"]{
            if let Some(identity)=work::update::release_identity(){print!("{identity}");}
            return Ok(());
        }
        println!("BookManager {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("BookManager [--open FILE] [--folder DIR] [--demo | --snapshot]\nBookManager --shared-check | --sync-library | --import-library | --catalog-check [--check-volumes] [--check-files] | --version\nBookManager --check-annotations | --import-annotations");
        return Ok(());
    }
    for (i, flag) in args.iter().enumerate() {
        if matches!(flag.as_str(), "--open" | "--folder" | "--reader-check" | "--real-benchmark" | "--snapshots") {
            anyhow::ensure!(args.get(i + 1).is_some_and(|s| !s.is_empty() && !s.starts_with("--")),
                "{flag} 다음에 경로를 지정하세요.");
        }
    }
    if args.iter().any(|a| a == "--export-demo") {
        Library::demo().export_demo()?;
        return Ok(());
    }
    let automated = args.iter().any(|a| {
        a == "--benchmark"
            || a == "--snapshots"
            || a == "--smoke"
            || a == "--interaction-check"
            || a == "--disk-check"
            || a == "--reader-check"
            || a == "--real-benchmark"
    });
    let folders = args.windows(2).filter(|p| p[0] == "--folder").map(|p| PathBuf::from(&p[1])).collect::<Vec<_>>();
    let do_import = args.iter().any(|a| a == "--import-library");
    let sync = args.iter().any(|a| a == "--sync-library");
    let shared = args.iter().any(|a| a == "--shared-check");
    let check_volumes = args.iter().any(|a| a == "--check-volumes");
    let check_files = args.iter().any(|a| a == "--check-files");
    let import_annotations = args.iter().any(|a| a == "--import-annotations");
    let check_annotations = args.iter().any(|a| a == "--check-annotations");
    anyhow::ensure!(!(import_annotations && check_annotations)
        && !(do_import && (check_annotations || import_annotations)), "주석 검사와 가져오기는 따로 실행하세요.");
    anyhow::ensure!(!sync || !(do_import || check_annotations || import_annotations), "서재 갱신과 강제 가져오기는 따로 실행하세요.");
    anyhow::ensure!(!shared || !(do_import || sync || check_annotations || import_annotations), "공유 DB 검사는 따로 실행하세요.");
    let catalog_check = shared || sync || check_volumes || check_files || import_annotations || check_annotations || args.iter().any(|a| a == "--catalog-check");
    let use_copy = catalog_check || args.iter().any(|a| a == "--snapshot" || a == "--real-benchmark");
    let fixture = runcheck::shared_fixture(&args)?;
    let boot_check=runcheck::startup_case(&args);
    let window_check=placement::test_window(&args)?;
    let frozen = use_copy || (automated && !fixture);
    let update_restored=args==["--update-restored"];
    let demo = args.iter().any(|a| a == "--demo");
    let handoff_check=cfg!(feature="visual-checks") && args.iter().any(|a|a=="--handoff-check");
    if handoff_check {
        anyhow::ensure!(automated && !fixture && std::env::var_os("BM_NATIVE_PROFILE").is_some()
            && profile::source().is_none() && args.iter().any(|s|s=="--reader-check") && !folders.is_empty(),
            "임시 프로필의 실행 검사 전용입니다.");
    }
    let (files,paths)=if automated {
        let files=args.windows(2).filter(|p|p[0]=="--open").map(|p|PathBuf::from(&p[1])).collect::<Vec<_>>();
        (files,folders)
    }else{
        open_files::arguments(&args,&std::env::current_dir()?)
    };
    let (requests,incoming)=async_channel::unbounded();
    let all=paths.iter().chain(&files).cloned().collect::<Vec<_>>();
    if !files.is_empty(){requests.try_send(files).ok();}
    let mut session=None;
    let mut launch_error=None;
    if handoff_check || !(automated || demo || do_import || use_copy) {
        match instance::register(&profile::root(),requests.clone(),&all) {
            Ok(Some(owner))=>session=Some(owner),
            Ok(None)=>return Ok(()),
            Err(error) if handoff_check=>return Err(error),
            Err(error)=>launch_error=Some(error.context("기존 BookManager 창과 실행 폴더를 확인하세요.")),
        }
        if handoff_check {
            println!("BM_HANDOFF listening");
            let mut command=String::new();
            std::io::stdin().read_line(&mut command)?;
            anyhow::ensure!(command.trim()=="begin","실행 검사를 중단했습니다.");
        }
    }
    let open_home = !automated && !demo && paths.is_empty() && !use_copy;
    let (workspace, invalid_settings) = if (automated && !window_check) || demo {
        (settings::Workspace::default(), false)
    } else {
        match settings::Workspace::open(&profile::root()) {
            Ok(workspace) => (workspace, false),
            Err(_) => (settings::Workspace::default(), true),
        }
    };
    let saved = (open_home && workspace.use_folders).then(|| workspace.folders.clone());
    let started = Instant::now();
    let (loader, startup) = startup::load(move || {
        if let Some(error)=launch_error{return Err(error);}
        if open_home && saved.is_none() && !do_import {
            profile::migration::prepare().map_err(|e|e.context("기존 서재 데이터와 이전 기록을 확인하세요."))?;
        }
        startup::Progress::Opening.report();
        let mut lib = if do_import {
            import::refresh()?
        } else if sync {
            import::open_or_import()?.ok_or_else(|| anyhow::anyhow!("연결된 기존 서재가 없습니다."))?
        } else if shared || fixture {
            shared::open()?.ok_or_else(|| anyhow::anyhow!("연결된 기존 서재가 없습니다."))?
        } else if use_copy {
            snapshot::Snapshot::load(snapshot::current()?.ok_or_else(|| anyhow::anyhow!("가져온 서재가 없습니다. 먼저 --import-library를 실행하세요."))?)?
        } else if let Some(roots) = saved {
            Library::restore(roots)?
        } else if open_home {
            shared::open()?.unwrap_or_else(Library::empty)
        } else if paths.is_empty() {
            Library::demo()
        } else {
            Library::local(paths)?
        };
        if fixture { anyhow::ensure!(lib.shared.is_some(), "임시 공유 DB에 연결하지 못했습니다."); }
        if (open_home || sync) && lib.snapshot.is_some() {
            startup::Progress::Annotations.report();
            reader::legacy::sync(&mut lib);
        }
        startup::Progress::Activity.report();
        reader::storage::apply(&mut lib).map_err(|e| e.context("독서 기록을 반영할 수 없습니다."))?;
        startup::Progress::Catalog.report();
        catalog::load(&mut lib, &profile::root(), catalog_check || do_import || automated)?;
        Ok::<_, anyhow::Error>(lib)
    });
    if catalog_check || do_import {
        let mut lib = loader.join().expect("library")?;
        workspace.apply(&mut lib);
        anyhow::ensure!(lib.snapshot.is_some(), "서재 사본이 없습니다.");
        let mut report = serde_json::json!({
            "elapsed_ms": started.elapsed().as_millis(),
            "roots": lib.roots.len(), "folders": lib.folders.len() - lib.outside.len(), "files": lib.registered().len(),
            "indexed": lib.roots.iter().map(|&id| lib.folders[id].count).sum::<usize>(),
            "metadata_strings": lib.snapshot.as_ref().map(|s| s.metadata.shared_strings()),
            "edited_books": lib.original_details.len(),
            "pdf": lib.registered().iter().filter(|b| &*b.format=="PDF").count(),
            "epub": lib.registered().iter().filter(|b| &*b.format=="EPUB").count(),
            "readable_extensions": lib.registered().iter().filter(|b| b.file.as_deref().is_some_and(reading::supported)).count(),
            "favorites":lib.favorites.len(), "recent":lib.recent.len(), "finished":lib.finished.len(),
            "reading":lib.reading.len(), "collections":lib.collections.len(), "wanted":lib.wishes(),
            "added":lib.added.len(), "updated":lib.updated.len()
        });
        if shared || sync {
            report["sync"] = serde_json::to_value(lib.sync)?;
            report["linked"] = serde_json::json!(lib.shared.is_some());
            report["notes"] = serde_json::json!(lib.notes.len());
        }
        if check_volumes {
            report["missing_volumes"] = volumes::check(&lib);
        }
        if check_files {
            let start = Instant::now();
            report["availability"] = file_check::verify(&lib)?;
            report["availability_ms"] = serde_json::json!(start.elapsed().as_millis());
        }
        if check_annotations || import_annotations {
            let batch = reader::legacy::scan()?.for_library(&lib);
            let counts = if import_annotations { batch.save()? } else { batch.counts };
            report["annotations"] = serde_json::to_value(counts)?;
        }
        println!("{report}");
        return Ok(());
    }
    let art = std::thread::spawn(Art::load);
    let restore_windows=window_check || (!automated && !demo && !use_copy && !invalid_settings
        && std::env::var_os("BM_WIDTH").is_none() && std::env::var_os("BM_HEIGHT").is_none());
    let shared_settings=open_home && !workspace.use_folders;
    let older=if shared_settings || fixture {placement::previous().unwrap_or_default()}
        else if boot_check {serde_json::json!({
            "language":match args[1].as_str() {"--boot-reduced"=>"ko","--boot-failure"=>"ja",_=>"en"},
            "font_scale":120,
            "hardware_acceleration":args[1]!="--boot-reduced",
            "motion_preference":if args[1]=="--boot-motion" {"full"}else{"reduced"}})}
        else {serde_json::Value::Null};
    let launch=startup::Launch::read(&workspace,&older);
    let locale=launch.locale;
    if !automated && !demo && !use_copy && !invalid_settings {telemetry::install();}
    launch.select_renderer(automated);
    let app = gpui_platform::application().with_assets(Icons::load());
    if !automated {
        let reopen=requests.clone();
        app.on_reopen(move |_|{let _=reopen.try_send(Vec::new());});
    }
    app.on_open_urls(move |urls| {
        let paths: Vec<_> = urls.iter().filter_map(|s| file_url(s)).collect();
        if !paths.is_empty() { requests.try_send(paths).ok(); }
    });
    app.run(move |cx: &mut App| {
        #[cfg(target_os = "macos")]
        art::set_unbundled_dock_icon();
        cx.on_app_quit(move |_|{telemetry::finish();drop(session.take());async {}}).detach();
        TextInput::bind(cx);
        if cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/Reader500.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/Reader600.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/Reader700.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../backup/legacy2/src/fonts/NotoSansKR-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/reader-fonts/Jua-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/reader-fonts/NanumGothic-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/reader-fonts/NanumGothic-Bold.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/reader-fonts/NanumGothic-ExtraBold.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/reader-fonts/NanumGothicCoding-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/reader-fonts/NanumGothicCoding-Bold.ttf").as_slice()),
            ])
            .is_err() {
            return startup::Failure::Artwork.stop(locale,automated,cx);
        }
        launch.apply(cx);
        let (lib, error, loading) = if boot_check || (!automated && !loader.is_finished()) {
            (Library::empty(), None, Some(loader))
        } else {
            match loader.join().unwrap_or_else(|_|Err(anyhow::anyhow!("서재를 불러오지 못했습니다."))) {
                Ok(lib) => (lib, None, None),
                Err(err) if !automated => (Library::empty(), Some(format!("{err:#}")), None),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1)
                }
            }
        };
        let pending = loading.is_some();
        let Ok(art)=art.join() else {return startup::Failure::Artwork.stop(locale,automated,cx);};
        let Some(display)=cx.primary_display() else {return startup::Failure::Display.stop(locale,automated,cx);};
        let screen = display.visible_bounds().size;
        if screen.width<=px(0.) || screen.height<=px(0.) {
            return startup::Failure::Display.stop(locale,automated,cx);
        }
        let dims = |name: &str, max: f32, limit: Pixels, extra: f32| {
            std::env::var(name)
                .ok()
                .and_then(|n| n.parse::<f32>().ok())
                .filter(|n|n.is_finite() && *n>0.)
                .unwrap_or_else(|| if automated { max } else { (f32::from(limit) - extra).clamp(1.,max) })
        };
        let [min_width, min_height] = placement::MAIN_MINIMUM.map(|n| n as f32);
        let minimum = size(px(min_width), px(min_height));
        let width = dims("BM_WIDTH", 1440., screen.width, 52.);
        let height = dims("BM_HEIGHT", 960., screen.height, 64.);
        // Only the isolated UI fixture renders deliberately undersized layouts.
        // Window restoration tests exercise the same minimum as the desktop app.
        #[cfg(feature = "visual-checks")]
        let minimum = if automated && !window_check && args.iter().any(|s| s == "--reader-check") {
            size(px(width.min(min_width)), px(height.min(min_height)))
        } else { minimum };
        let width = width.max(f32::from(minimum.width));
        let height = height.max(f32::from(minimum.height));
        let mut bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        bounds.origin.x = px(f32::from(bounds.origin.x).floor());
        bounds.origin.y = px(f32::from(bounds.origin.y).floor());
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                reader::close(cx);
                cx.quit()
            }
        })
        .detach();
        if restore_windows {
            let positions=if open_home {&older}else{&serde_json::Value::Null};
            workspace.windows.install(positions,cx);
        }
        let focus_main=!automated && (incoming.is_empty() || error.is_some());
        drop(older);
        if boot_check && args[1]=="--boot-window" {
            return startup::Failure::Window.stop(locale,true,cx);
        }
        let options = placement::apply(placement::Role::Main,WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(minimum),
            focus: focus_main,
            inactive_frame_interval: if automated {
                None
            } else {
                WindowOptions::default().inactive_frame_interval
            },
            ..Default::default()
        },cx);
        let options = titlebar::options(options);
        #[cfg(any(target_os = "macos", windows))]
        let (options, maximize) = startup::prepare(options, pending);
        let win = cx.open_window(
            options,
            move |w, cx| {
                #[cfg(windows)]
                if pending { startup::MainFrame::cloak(w); }
                titlebar::init(w, titlebar::NAME);
                cx.new(move |cx| {
                    let mut desk = Desk::new(lib, art, workspace, w, cx, automated);
                    if !cfg!(any(target_os = "macos", windows)) || !pending { desk.track_windows(w,cx); }
                    desk.frozen_snapshot = frozen;
                    desk.start_releases(!demo && !use_copy && !invalid_settings,cx);
                    if update_restored {desk.message("새 버전을 시작하지 못해 이전 앱으로 돌아왔습니다.",cx);}
                    if pending || error.is_some() {
                        launch.apply(cx);
                        if let Some(theme)=launch.theme {desk.restore_appearance(theme,w);}
                        desk.begin_startup(startup,error,cx);
                    }
                    if invalid_settings { desk.message("저장한 설정을 읽지 못했습니다. 설정 파일을 보존합니다.", cx); }
                    desk
                })
            },
        );
        cx.spawn(async move |cx| {
            let win = match win.await {
                Ok(win)=>win,
                Err(error)=>{
                    eprintln!("BookManager · {error}");
                    cx.update(|cx|startup::Failure::Window.stop(locale,automated,cx));
                    return;
                }
            };
            #[cfg(any(target_os = "macos", windows))]
            let main_frame = if pending {
                startup::MainFrame::show_splash(win, focus_main, cx)
            } else {
                None
            };
            cx.update(|cx| {
                if !automated || window_check {shutdown::bind(win,cx);}
                if !automated{telemetry::watch(win,cx);}
                if automated {
                    runcheck::start(win, &args, cx);
                } else if focus_main {
                    cx.activate(true);
                }
            });
            if (!automated || boot_check) && let Some(worker)=loading {
                #[cfg(feature="visual-checks")]
                if boot_check {startup::probe::wait_for_splash(win,cx).await;}
                let result = cx.background_executor().spawn(async move {
                    worker.join().unwrap_or_else(|_| Err(anyhow::anyhow!("서재를 불러오지 못했습니다.")))
                }).await;
                #[cfg(feature="visual-checks")]
                let result=if boot_check && args[1]=="--boot-failure" {Err(anyhow::anyhow!("Test library unavailable"))}else{result};
                if win.update(cx, |desk, w, cx| desk.startup_result(result,w,cx)).is_err() { return; }
                #[cfg(any(target_os = "macos", windows))]
                {
                    if let Some(frame) = main_frame { frame.restore(); }
                    let _ = win.update(cx, |desk, w, cx| {
                        w.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        if maximize { w.zoom_window(); }
                        desk.track_windows(w,cx);
                    });
                }
                #[cfg(feature="visual-checks")]
                if boot_check {startup::probe::finish(win,bounds.size,cx).await;}
            }
            if !automated || handoff_check {
                open_files::receive(win,incoming,automated,cx).await;
            }
        })
        .detach();
    });
    Ok(())
}

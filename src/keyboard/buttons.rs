//! Attach keyboard activation to the same closure that serves the mouse.
//! Collect only while the owning window is building its active controls.
use super::*;
use crate::style::paint_focus;
use std::cell::RefCell;
use std::collections::{HashMap,VecDeque};

pub(super) type Action = dyn Fn(&mut Desk, &mut Window, &mut Context<Desk>);

#[derive(Clone)]
pub(super) struct Button {
    pub id: ElementId,
    pub focus: FocusHandle,
    pub bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub hint: Option<SharedString>,
    pub checked: bool,
}

impl Button {
    pub fn name(&self) -> &str {
        match &self.id {
            ElementId::Name(id) | ElementId::NamedInteger(id, _) => id,
            _ => "",
        }
    }

    pub(super) fn cleaner_search_row(&self, dialog: bool) -> Option<(usize, usize)> {
        let index = match &self.id {
            ElementId::NamedInteger(_, index) => *index as usize,
            _ => 0,
        };
        match self.name() {
            "txt-query" => Some((index / 3, 0)),
            "txt-clear" => Some((index, 0)),
            "txt-scan" => Some((index / 2, 0)),
            "txt-expand" => Some((1, 0)),
            "txt-ab" => Some((1, 1)),
            "txt-replace" | "txt-all" if !dialog => Some((1, 1)),
            _ => None,
        }
    }

    pub fn journey(&self) -> bool {
        match &self.id {
            ElementId::NamedInteger(name, index) => match name.as_ref() {
                "prev" | "next" => *index == 0,
                "page-dot" => *index < 100,
                _ => false,
            },
            _ => matches!(self.name(), "reading" | "continue-info" | "resume"),
        }
    }

    pub(super) fn recommendation_checkbox(&self) -> bool {
        matches!(self.name(), "daily-library" | "daily-genre" | "daily-format")
    }

    pub(super) fn writer_checkbox(&self) -> bool {
        matches!(self.name(), "write-toc" | "merge-head" | "image-decor" | "element-controls" | "element-loop")
            || matches!(&self.id, ElementId::NamedInteger(name, 6 | 7) if name == "chapter-search")
    }

    fn leading_checkbox(&self) -> bool {
        matches!(self.name(), "name-case" | "name-regex" | "name-parent" | "name-pad" | "name-sequence" | "rename-keep" | "archive-all" | "archive-confirm-bak" | "archive-confirm-cbr"
            | "txt-option" | "txt-backup" | "name-options" | "opt-check" | "art-switch"
            | "tag-path" | "tag-auto" | "tag-backup" | "send-large") || self.writer_checkbox()
    }

    fn epub_checkbox(&self) -> bool {
        matches!(self.name(), "compact-all" | "compact-backup" | "epub-set-option" | "epub-item-remove" | "epub-item-convert")
    }

    pub(super) fn metadata_checkbox(&self) -> bool {
        matches!(self.name(), "meta-choice" | "meta-empty")
    }

    fn move_checkbox(&self) -> bool {
        matches!(self.name(), "move-parent" | "move-all")
    }

    pub fn recommendation(&self) -> bool {
        !self.journey() && matches!(self.name(), "rec-book" | "read-rec" | "shuffle" | "rec-settings"
            | "prev" | "next" | "page-dot" | "play")
    }

    pub fn explanation(&self) -> Option<SharedString> {
        // The optimizer's checkbox and radio hints belong to the surrounding label.
        if self.epub_checkbox() || self.name() == "epub-set-mode" { return None; }
        if let Some(text)=&self.hint {return Some(text.clone());}
        let index=match &self.id { ElementId::NamedInteger(_,i)=>*i, _=>0 };
        let name=match self.name() {
            "refresh-recent"=>"새로고침",
            "shortcut-f"=>"검색",
            "sort"=>"정렬",
            "initial"=>"초성 필터",
            "view-options"=>"레이아웃 관리",
            "view"=>["표 보기","격자 보기","타일 보기"].get(index as usize).copied()?,
            "more"=>interface::more_actions(),
            "info-context"=>"도서 작업",
            "detail"=>"상세 패널",
            "close"=>"닫기",
            _=>return None,
        };
        Some(interface::tr(name).to_owned().into())
    }

    pub fn opens_list(&self) -> bool {
        matches!(&self.id,ElementId::NamedInteger(name,4) if name=="toolbar") ||
            matches!(&self.id,ElementId::NamedInteger(name,1 | 2) if name=="org-action") ||
            matches!(self.name(), "notes-filter"|"txt-choice"|"tool-choice"|"write-picker"|"write-zoom"|"chapter-indent"|"proof-sizes"|"proof-zoom"|"writer-asset-filter"|"book-font"|"book-cover-mode"|"book-cover-image"|"image-unit"|"rename-pattern"|"org-folder"|"org-batch"|"meta-pick"|"meta-sources"|"api-source"|"filters"|"groups"|"sort"|"more"|"initial"|"view-options"|"search-scope"|
            "info-context"|"detail-more"|"root-actions"|"section-more"|"author-sort"|"recent-filter")
    }

    pub fn present(&self) -> bool {
        self.bounds.get().is_some_and(|r| r.size.width>px(0.) && r.size.height>px(0.))
    }
}

#[derive(Default)]
pub(super) struct Group {
    pub entries: Vec<Button>,
}

struct Drawing {
    buttons: Group,
    previous: HashMap<ElementId,VecDeque<Button>>,
    accent: u32,
    pointer_hints: bool,
    menu: Menu,
    keyboard_focus: Option<WeakFocusHandle>,
}

thread_local! {
    static DRAWING: RefCell<Option<Drawing>> = const { RefCell::new(None) };
    static PASSIVE: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn is_passive() -> bool { PASSIVE.get() }

pub(crate) fn passive<T>(draw: impl FnOnce() -> T) -> T {
    struct RestoreFlag(bool);
    impl Drop for RestoreFlag {
        fn drop(&mut self) { PASSIVE.set(self.0); }
    }
    let _restore = RestoreFlag(PASSIVE.replace(true));
    draw()
}

// Restore the parent scope on unwind as well as on normal return. GPUI
// renders the main window and document windows on the same UI thread.
struct Restore(Option<Drawing>);
impl Drop for Restore {
    fn drop(&mut self) { DRAWING.replace(self.0.take()); }
}

impl Group {
    pub fn render<T>(&mut self, accent:u32, pointer_hints:bool, keyboard_focus:Option<WeakFocusHandle>, menu:Menu, draw:impl FnOnce()->T) -> T {
        let mut previous=HashMap::<_,VecDeque<Button>>::new();
        for button in self.entries.drain(..) {
            previous.entry(button.id.clone()).or_default().push_back(button);
        }
        let _restore=Restore(DRAWING.replace(Some(Drawing {buttons:Group::default(),previous,accent,pointer_hints,menu,keyboard_focus})));
        let content=draw();
        *self=DRAWING.take().expect("keyboard scope").buttons;
        content
    }

    pub fn active(&self, w:&Window) -> Option<&Button> {
        self.entries.iter().find(|b| b.focus.is_focused(w))
    }

    pub fn focus(&self, edge:Edge, w:&mut Window, cx:&mut App) {
        let buttons=self.entries.iter().filter(|b|b.present()).collect::<Vec<_>>();
        let Some(current)=buttons.iter().position(|b| b.focus.is_focused(w)).or_else(|| {
            buttons.iter().position(|b|b.checked).or_else(||(!buttons.is_empty()).then_some(0))
        }) else {return;};
        let index=edge.index(current,buttons.len());
        buttons[index].focus.focus(w,cx);
    }
}

pub(crate) fn checked(yes:bool) {
    if yes {
        DRAWING.with_borrow_mut(|current| {
            if let Some(button)=current.as_mut().and_then(|d|d.buttons.entries.last_mut()) {
                button.checked=true;
            }
        });
    }
}

// During a group's render the previous controls are held here until their
// replacement is drawn. Query before click() consumes the matching handle.
pub(crate) fn was_focus_visible(id: impl Into<ElementId>, w: &Window) -> bool {
    DRAWING.with_borrow(|current| {
        let Some(frame) = current.as_ref() else { return false; };
        frame.previous.get(&id.into()).and_then(VecDeque::front).is_some_and(|b| {
            b.focus.is_focused(w) && (w.last_input_was_keyboard()
                || frame.keyboard_focus.as_ref().is_some_and(|saved| saved == &b.focus))
        })
    })
}

pub(crate) fn was_focused(id: impl Into<ElementId>, w: &Window) -> bool {
    DRAWING.with_borrow(|current| {
        current.as_ref().and_then(|d| d.previous.get(&id.into())).and_then(VecDeque::front)
            .is_some_and(|b| b.focus.is_focused(w))
    })
}

pub(crate) fn pointer_hints_enabled() -> bool {
    DRAWING.with_borrow(|current| current.as_ref().is_none_or(|d| d.pointer_hints))
}

pub(crate) fn describe(id:&ElementId,text:&SharedString)->Option<Rc<Cell<Option<Bounds<Pixels>>>>> {
    DRAWING.with_borrow_mut(|current| {
        let entries=&mut current.as_mut()?.buttons.entries;
        let button=entries.iter_mut().rev().find(|b|b.id==*id)?;
        button.hint=Some(text.clone());
        Some(button.bounds.clone())
    })
}

fn register(id: &ElementId, handle: Option<&FocusHandle>, cx: &App) -> Option<(Button, u32, bool)> {
    DRAWING.with_borrow_mut(|current| {
        let drawing=current.as_mut()?;
        let old=drawing.previous.get_mut(id).and_then(VecDeque::pop_front);
        let mut button=old.unwrap_or_else(|| Button {
            id:id.clone(),focus:handle.cloned().unwrap_or_else(||cx.focus_handle().tab_stop(true)),
            bounds:Rc::default(),hint:None,checked:false,
        });
        if let Some(handle) = handle { button.focus = handle.clone(); }
        button.checked=false;
        button.hint=None;
        drawing.buttons.entries.push(button.clone());
        let outline = drawing.keyboard_focus.as_ref().is_some_and(|f| f == &button.focus);
        Some((button,drawing.accent,outline))
    })
}

// CSS limits equal corner radii to half the shorter side. The low-level
// outline quad needs that limit explicitly, notably for pill buttons.
fn focus_target(node: Div, id: ElementId, handle: Option<&FocusHandle>, cx: &Context<Desk>) -> (Stateful<Div>, Option<Button>) {
    let button = register(&id, handle, cx);
    let node = node.id(id);
    let Some((button, accent, outline)) = button else { return (node, None); };
    let bounds=button.bounds.clone();
    let target=button.focus.clone();
    let metadata_select = matches!(button.name(), "meta-art-images" | "meta-pick" | "meta-filter-type" | "meta-sources" | "api-source");
    let writer_option = matches!(button.name(), "tool-select" | "writer-menu" | "writer-manage-format" | "proof-theme" | "book-day" | "book-adjacent" | "book-period"
        | "book-month" | "book-period-month" | "book-clear-date" | "book-today");
    let writer_focus = matches!(button.name(), "merge-range" | "blank-scope"
        | "import-select" | "range-audio" | "link-select" | "css-options" | "preset-options" | "image-width-unit")
        || handle.is_some() && matches!(button.name(), "write-dismiss" | "write-accept");
    let tab = matches!(button.name(), "tabs" | "meta-tab");
    let hit = matches!(button.name(), "api-hit" | "command-close");
    let metadata = button.name().starts_with("meta-art-") || matches!(button.name(), "meta-action" | "meta-select-all" | "meta-fold-all" | "meta-summary-cover" | "meta-settings" | "meta-exact" | "meta-result-exact" | "meta-query" | "meta-search" | "meta-prev"
        | "meta-copy" | "meta-save" | "meta-number" | "meta-auto" | "meta-all" | "meta-sources" | "api-source"
        | "query-close-top" | "query-image" | "identify-local" | "query-close" | "query-apply" | "meta-preferences"
        | "translate-selection" | "api-view" | "api-page" | "cover-candidate" | "meta-filter-apply"
        | "meta-filter-cancel" | "meta-filter-type" | "meta-purge");
    let journey = button.journey();
    let stat = button.name() == "count";
    let shelf = button.name() == "shelf";
    let dashboard = journey || shelf || button.recommendation() || matches!(button.name(), "shelf-link" | "shelf-move"
        | "weekly-link" | "quote-link" | "weekday" | "open-library" | "empty-library-settings");
    let tag = matches!(button.name(),"meta-chip"|"meta-unset-term");
    let epub_checkbox = button.epub_checkbox();
    let epub_button = (button.name().starts_with("epub-") && !matches!(button.name(), "epub-info-warnings" | "epub-set-mode"))
        || matches!(button.name(), "compact-save" | "compact-compare" | "compact-report" | "compact-copy");
    let opt_checkbox = button.name() == "opt-check";
    let batch_chip = matches!(button.name(), "tag-remove-value" | "tag-existing" | "tag-example");
    // GPUI positions the outline canvas inside the control's 1px border.
    let batch_border = batch_chip || matches!(button.name(), "tag-apply" | "tag-clear" | "tag-history" | "tag-journal"
        | "tag-journal-page" | "tag-preview" | "tag-recover" | "tag-result-page" | "tag-show-backup"
        | "tag-scope-add" | "tag-scope-all" | "tag-scope-scan" | "tag-scope-recover" | "tag-scope-switch");
    let tag_token = button.name() == "tag-token";
    let tag_summary = matches!(button.name(), "tag-scope-help" | "tag-issues");
    let batch_tag = batch_border || button.name().starts_with("tag-scope-")
        || matches!(button.name(), "tag-issues" | "tag-remove" | "tag-token");
    let column_sort = button.name() == "column-sort";
    let path_icon = matches!(button.name(), "nav" | "rescan" | "fav");
    let detail_toggle = matches!(button.name(), "side-clear" | "side-actions");
    let scale = button.name() == "item-scale";
    let profile_tab = button.name() == "author-tab";
    let preference_option = button.recommendation_checkbox();
    let preference_radius = if button.name() == "daily-all" { 25. } else {
        let radius = f32::from(style::frame_colors().round(6.)).min(14.);
        if radius > 0. { radius + 5. } else { 0. }
    };
    let preference = matches!(button.name(), "close-daily" | "daily-all" | "daily-reset" | "cancel-daily" | "apply-daily"
        | "exclude-book" | "exclude-series" | "restore-book" | "restore-series");
    let pointer_select = matches!(button.name(), "move-destination" | "author-source" | "send-devices"
        | "layout-target" | "layout-group" | "layout-sort" | "layout-order");
    let button_is_radio = button.name() == "pick-list";
    let move_check = button.move_checkbox();
    let metadata_check = button.metadata_checkbox();
    let choice = button.name() == "meta-choice";
    let leading_check = button.leading_checkbox();
    let transfer_check = button.name() == "send-large";
    let focus_rect = move |r: Bounds<Pixels>| {
        if !transfer_check { return r; }
        // The label may wrap. Only its top-aligned checkbox receives focus.
        let side = px(interface::size(15.));
        Bounds::new(point(r.left(), r.top() + px(2.)), size(side, side))
    };
    let rename_position = button.name() == "name-position";
    let missing_summary = button.name() == "gap-expand";
    let parent_folder = button.name() == "move-parent";
    let cover = button.name() == "detail-pic";
    let accent = if missing_summary { style::frame_colors().danger } else if button.name() == "rating-value" { 0xf6bf43 } else { accent };
    let focus_from = match button.name() {
        "reading" => Some(0xf2f5ff),
        "resume" => Some(0x111a32),
        _ if journey => Some(0xffffff),
        "open-folder" | "rec-settings" | "play" | "prev" | "next" | "page-dot" => Some(style::frame_colors().muted),
        "open-library" | "empty-library-settings" => Some(style::frame_colors().ink),
        "welcome-action" | "shuffle" | "read-rec" => Some(accent),
        _ => None,
    };
    let address_picker = matches!(button.name(), "network-list" | "readive-address");
    let catalog = button.name() == "tool-entry";
    let find_dialog = DRAWING.with_borrow(|frame| frame.as_ref().is_some_and(|f| f.menu == Menu::TxtFind));
    let cleaner_search = button.cleaner_search_row(find_dialog).is_some();
    let mini = matches!(button.name(), "mini-play" | "mini-restore" | "mini-close");
    let seek = button.name() == "mini-seek";
    let support = button.name() == "support";
    // ReleaseTab.css draws its focus outline inside each button. The two
    // workspace bars leave a 2px gap between the control and the outline.
    let library_main = button.name() == "root";
    let list_item = match button.name() {
        "note-style" | "note-ink" | "note-book" | "note-group" => true,
        "option" | "toggle-sort" | "more-item" | "edit-layout" | "save-layout" | "apply-preset" =>
            DRAWING.with_borrow(|frame| frame.as_ref().is_some_and(|f| matches!(f.menu,
                Menu::Sort | Menu::Group | Menu::More | Menu::Layouts))),
        _ => false,
    };
    let dashboard_ring = |normal, distance| {
        let r = f32::from(style::frame_colors().round(normal));
        Some((distance, if r > 0. { r + 4. } else { 0. }))
    };
    let workspace = match button.name() {
        _ if cleaner_search => Some((0., if find_dialog { 5. } else { 0. })),
        _ if list_item || button.name() == "notes-more-books" => Some((0., 7.)),
        "tag-path" | "tag-auto" | "tag-backup" => Some((3., 0.)),
        "cover-report" => Some((4., 0.)),
        "cover-reset" => Some((4., 12.)),
        "art-tabs" => Some((-1., 2.)),
        "art-source-clear" => Some((4., 16.)),
        "art-gallery-item" | "art-source-card" => Some((4., 13.)),
        "art-archive-page" | "art-source-page" => Some((4., 11.)),
        "art-source-pick" | "art-source-search" | "art-collapse-all" | "tool-check-all" => Some((4., 12.)),
        "tool-choice" if matches!(&button.id, ElementId::NamedInteger(_, 2..=9)) => Some((4., 12.)),
        "opt-name" | "opt-undo" | "opt-check-all" | "opt-report" | "name-rescan" | "name-errors" => Some((4., 11.)),
        "opt-save" => Some((4., 12.)),
        "opt-folder" | "opt-folder-drop" => Some((0., 3.)),
        "opt-drop" => Some((4., 8.)),
        "opt-page" => Some((4., 9.)),
        "symbol-pair" => Some((4., 11.)),
        "character-quote" => Some((5., 11.)),
        "chapter-quote-help" => Some((1., 2.)),
        "symbol-done" => Some((4., 13.)),
        "txt-open" => Some((4., 14.)),
        "txt-recent" => Some((4., 9.)),
        "txt-forget" => Some((4., 10.)),
        "txt-pick" | "txt-quote" | "txt-newline" |
        "txt-preset" | "txt-choice" | "txt-summary" => Some((4., 4. + f32::from(style::frame_colors().round(4.).min(px(10.))))),
        "edit-preset" | "remove-preset" => Some((0., 7.)),
        "filter-format" | "all-formats" | "filter-status" | "filter-display" | "filter-results" | "filter-reset" |
        "pick-initial" => Some((0., 7.)),
        "rec-settings" | "shuffle" | "prev" | "next" | "page-dot" | "play" => Some((4., 11.)),
        "read-rec" => Some((4., 0.)),
        "rec-book" => Some((4., 10.)),
        "open-folder" => dashboard_ring(7., 4.),
        "open-library" | "empty-library-settings" => dashboard_ring(9., 5.),
        "reading" => Some((4., 0.)),
        "resume" => dashboard_ring(9., 4.),
        "continue-info" => Some((5., 13.)),
        "welcome-action" => dashboard_ring(11., 5.),
        "today" => dashboard_ring(8., 5.),
        "shelf-link" | "weekly-link" | "quote-link" => dashboard_ring(7., 4.),
        "shelf-move" => Some((4., 11.)),
        "prev-month" | "next-month" => Some((4., 12.)),
        "goal" | "goal-cancel" => dashboard_ring(7., 4.),
        "goal-save" | "retry-activity" => dashboard_ring(9., 4.),
        "weekday" => Some((4., 9.)),
        "day-book" => Some((0., 0.)),
        "voice-mode" | "voice-listen" | "voice-add" | "voice-remove" => Some((4., 11.)),
        "voice-view" | "voice-cancel" | "voice-apply" => Some((4., 13.)),
        "shuffle-close" => Some((7., 28.)),
        "shuffle-dismiss" => Some((7., 12.)),
        "tracking" => Some((5., 0.)),
        "notes-filter" => Some((4., 13.)),
        "note-title" | "note-month" | "note-all-months" | "back-notes" | "sort-notes" | "compact-notes" | "reset-notes"
            | "note-copy" | "note-trash" | "note-read" | "note-expand" => Some((4., 11.)),
        "passage-open" => Some((4., 10.)),
        "passage-copy" | "passage-next" | "passage-expand" => Some((4., 11.)),
        "shortcut" => Some((0., f32::from(style::frame_colors().round(6.)))),
        "section" | "section-more" | "library-add" | "scan-root" | "root-menu" | "folders-tools" => Some((4., 9.)),
        "manage" | "recent-filter" | "clear-list" => Some((4., 10.)),
        "author-avatar" | "author-more" => Some((5., 13.)),
        "author-search" | "author-source" | "author-web" | "author-use" | "cancel-author" |
        "author-current" | "author-edit-photo" | "author-edit-result" | "author-result" | "author-pick" |
        "author-choice-cancel" | "author-keep-photo" | "author-new-photo" | "profile-more" => Some((5., 11.)),
        "author-source-link" | "profile-credit" | "profile-link" => Some((4., 0.)),
        "edit-author" | "author-clear" | "author-restore" => Some((5., 11.)),
        "author-reference" | "photo-reference" => Some((5., 5.)),
        "author-grid" | "author-list" => Some((5., 9.)),
        "clear-history" | "new-list" => Some((4., 11.)),
        "root" => Some((1., 0.)),
        "option" => DRAWING.with_borrow(|frame| {
            let menu = frame.as_ref()?.menu;
            if matches!(menu, Menu::Root(_)) { Some((4., 10.)) }
            else if matches!(menu, Menu::Scope | Menu::Target | Menu::RecentOptions(_)) { Some((0., 6.)) }
            else { menu.shelf_popup().then_some((4., 0.)) }
        }),
        "search-scope" | "search-go" | "search-clear" | "search-db" | "search-history" |
        "remove-search" | "clear-searches" => Some((0., 6.)),
        "column-sort" => Some((3., 6.)),
        "detail-more" | "detail-open" => Some((4., 8.)),
        "detail-rating" => Some((5., 8.)),
        "detail-byline" | "detail-writer" => Some((1., 4.)),
        "detail-web" => Some((4., 0.)),
        "batch" | "reset-search" | "empty-parent" | "retry-search" | "directory-retry" => Some((4., 11.)),
        "directory-stop" => Some((4., 12.)),
        "library-option" => Some((4., 0.)),
        "preview-control" => Some((6., 33.)),
        "move-preview" => Some((4., 8.)),
        "name-preview" => Some((4., 9.)),
        _ if leading_check => Some((4., 0.)),
        "chapter-search" => Some((4., if matches!(button.id, ElementId::NamedInteger(_, 5)) { 9. } else { 11. })),
        "name-preset" | "name-cancel" | "name-apply" => Some((4., 11.)),
        "api-tag" => Some((4., 34.)),
        "move-parent" | "move-all" | "meta-choice" | "meta-empty" | "metadata-search-errors" => Some((4., 0.)),
        "org-expand" | "org-group" => Some((4., 0.)),
        "org-action" | "org-open" | "org-folder" | "org-batch" | "org-dir-op" | "org-remove" |
        "work-add-dir" | "work-add-file" | "work-btn" | "archive-run" =>
            Some((4., f32::from(style::frame_colors().round(8.)) + 3.)),
        "org-conflicts" => Some((4., 9.)),
        "archive-confirm-bak" | "archive-confirm-cbr" => Some((3., 0.)),
        "archive-confirm-run" => Some((4., 11.)),
        "archive-name-close" | "archive-source-go" => Some((4., 8.)),
        "archive-cancel" => DRAWING.with_borrow(|frame| {
            Some((4., if frame.as_ref()?.menu == Menu::ArchiveName { 8. } else { 11. }))
        }),
        "rename-step" => Some((0., 6.)),
        "rename-pattern" | "archive-batch" => Some((4., 10.)),
        "pick-list" => Some((4., 0.)),
        "close" => DRAWING.with_borrow(|frame| {
            let menu = frame.as_ref()?.menu;
            if matches!(menu, Menu::Columns | Menu::SaveLayout | Menu::MoveFiles | Menu::Genres | Menu::Index) { Some((4., 8.)) }
            else if matches!(menu, Menu::AuthorEdit(_)) { Some((5., 11.)) }
            else if menu == Menu::Rename { Some((4., 11.)) }
            else { (menu.collection_dialog() || menu == Menu::MissingVolumes).then_some((4., 8.)) }
        }),
        "rename-list" | "delete-list" | "confirm-delete-list" | "cancel-delete-list" | "list-save" | "list-cancel" =>
            Some((4., 8.)),
        "close-list" | "add-members" => Some((4., 11.)),
        "move-destination" | "move-rename" | "move-skip" | "move-overwrite" => Some((4., 8.)),
        "rating-close" => Some((4., 0.)),
        "rating-save" => Some((4., 13.)),
        "rating-value" => Some((6., 10.)),
        "gap-expand" => Some((0., 2.)),
        "gap-folder" => Some((4., 8.)),
        "tag-mode" => Some((4., 7.)),
        "tag-category" => Some((4., 4. + f32::from(style::frame_colors().round(8.)))),
        "tag-sort" => Some((4., 10.)),
        "nav" | "rescan" => Some((2., 8.)),
        "fav" => Some((0., 3.)),
        "filters" | "groups" | "sort" | "initial" => Some((4., 10.)),
        "format" | "clear-formats" | "first-item" | "last-item" => Some((0., 4.)),
        "view-options" | "view" | "genres" => {
            let base = match button.name() { "view-options" => 7., "view" => 5., _ => 8. };
            let radius = f32::from(style::frame_colors().round(base));
            Some((4., if radius > 0. { radius + 4. } else { 0. }))
        }
        "more" | "actions" => Some((4., 11.)),
        "detail" | "toggle-side" => Some((3., 10.)),
        "select-all" => Some((4., 8.)),
        "layout-target" | "layout-group" | "layout-sort" | "layout-order" => Some((4., 7.)),
        "column-move" => Some((4., 8.)),
        "toggle-column" => Some((4., 24.)),
        "cancel-layout" | "apply-layout" | "add-preset" | "delete-preset" | "entry-cancel" | "entry-confirm" => Some((4., 11.)),
        "detail-handle" => Some((3., 11.)),
        "section-toggle" => Some((4., 0.)),
        "choose-tag" | "tag-more" => Some((4., 8.)),
        "unpick-tag" => Some((4., 17.)),
        "clear-picks" => Some((4., 0.)),
        "index-refresh" | "stop-index" | "update-index" | "rebuild-index" | "clear-index" | "index-close"
            | "move-cancel" | "move-now" | "apply-tags" | "cancel-tags" => Some((4., 11.)),
        "copy-index-path" => Some((4., 4. + f32::from(style::frame_colors().round(8.)))),
        "toolbar" | "menu" | "panel" | "help" | "command-close" => {
            let radius = f32::from(style::frame_colors().round(8.));
            Some((4., if radius > 0. { radius + 4. } else { 0. }))
        }
        "brand-home" | "status-manual" | "status-support" | "build-version" => Some((4., 10.)),
        "https" => Some((4., 24.)),
        "service-log" | "send-history" => Some((4., 0.)),
        "sharing-switch" | "toggle-service" | "toggle-readive" | "send-picker" => Some((4., 13.)),
        "send-files" | "send-roots" => Some((4., 0.)),
        "send-devices" => Some((5., f32::from(style::frame_colors().round(8.)) + 4.)),
        "send-close" | "send-start" | "send-done" | "send-rescan" | "send-include" | "cancel-delivery" |
        "dest-up" | "dest-refresh" | "dest-more" => Some((5., f32::from(style::frame_colors().round(8.)) + 5.)),
        "network-help" | "show-password" | "copy-link" | "direct-tip" | "unpair" | "unpair-cancel" | "unpair-ok" =>
            Some((4., f32::from(style::frame_colors().round(8.)) + 4.)),
        "writer-new" => Some((5., 14.)),
        "writer-recovery" => Some((4., 9.)),
        "writer-continue" => Some((4., 11.)),
        "writer-duplicate" | "writer-remove" | "welcome-open" | "welcome-back" => Some((5., 11.)),
        "writer-epub-home" | "writer-open" => Some((5., 13.)),
        "write-home" | "write-zoom" => Some((4., 10.)),
        "writer-toggle" | "writer-checks-close" | "writer-export-close" | "writer-notice-close" => Some((4., 9.)),
        "writer-mode" => Some((4., 8.)),
        "proof-sizes" | "proof-zoom" => Some((5., 9.)),
        "proof-turn" => Some((5., 10.)),
        "table-grid" => Some((3., 6.)),
        "separator" | "link-apply" | "link-remove" | "link-select" => Some((4., 11.)),
        "merge-range" | "blank-scope" | "import-select" | "range-audio" | "preset-options" => Some((5., 11.)),
        "insert-matrix" | "inline-x" | "inline-apply" => Some((4., 13.)),
        "writer-head" if matches!(button.id, ElementId::NamedInteger(_, 3)) => Some((4., 9.)),
        "writer-head" | "write-focus" | "write-chapter-action" | "writer-export-open" => Some((5., 10.)),
        "writer-source" | "css-browse" | "css-seed" => Some((4., 11.)),
        "write-command" | "write-picker" => Some((4., 8.)),
        "css-pick" => Some((0., 5.)),
        "css-options" | "css-new-item" | "css-reload" => Some((4., 11.)),
        "css-copy" | "css-apply" | "css-delete" | "css-store" | "css-no" | "css-confirm" => Some((4., 13.)),
        "css-hint" => Some((0., 0.)),
        "writer-panel" | "book-preset" => Some((4., 0.)),
        "book-range" | "image-attribute-decor" => Some((4., 8.)),
        "image-width-unit" => Some((5., 11.)),
        "book-published" | "book-font" | "book-cover-mode" | "book-cover-image" | "inspector-color" | "image-unit"
        | "proof-rotate"
        | "writer-asset-filter" | "asset-title" | "asset-preview" => Some((4., 9.)),
        "book-import-font" | "book-import-image" | "book-common" | "write-local" | "write-to-format" | "writer-import-assets" => Some((4., 11.)),
        "chapter-context" => Some((4., 8.)),
        "chapter-indent" => Some((4., 11.)),
        "chapter-quick-insert" | "write-structure" | "write-add" => Some((4., 9.)),
        "write-book-info" => Some((4., 10.)),
        "write-dismiss" | "write-accept" => Some((4., 13.)),
        "release-build" => Some((0., 8.)),
        "release-destination" | "refresh-releases" => Some((0., f32::from(style::frame_colors().round(8.)))),
        "guide" | "version" => Some((0., 7.)),
        "release-image" => Some((0., 6.)),
        "retry-releases" => Some((0., 4.)),
        "release-source" => Some((0., 0.)),
        _ => None,
    };
    let node = node.track_focus(&button.focus)
        .when(list_item && outline, |n| n.bg(rgb(style::frame_colors().tint)))
        .child(canvas(move |r,_,_|bounds.set(Some(focus_rect(r))),move |r,_,w,cx|{
            if !catalog && !cover && !rename_position && !address_picker && !writer_option && !metadata_select && target.is_focused(w) && (pointer_select || writer_focus || outline || w.last_input_was_keyboard()) {
                if let Some((distance, radius)) = workspace {
                    // Only the incoming outline transitions. Losing focus removes the
                    // solid outline immediately, even if its color was still changing.
                    if let Some(ink) = focus_from {
                        let reduced = cx.global::<settings::Motion>().reduced(cx);
                        let t = w.with_global_id("dashboard-focus".into(), |id, w| {
                            w.with_element_state(id, |last: Option<style::Visibility>, w| {
                                let mut effect = last.unwrap_or_default();
                                (effect.ease_out(true, 300., reduced, w), effect)
                            })
                        });
                        let stroke = (2. * t).floor().max(1.);
                        let inset = 4. - stroke - 2. * t;
                        paint_focus(w, r.inset(px(inset - distance)), style::mix(ink, accent, t), stroke, (radius - inset).max(0.));
                        return;
                    }
                    // The library marker and padding are clickable, outside the focused button.
                    let rect = if transfer_check { focus_rect(r) }
                    else if leading_check {
                        let side = px(interface::size(15.).max(15.));
                        let x = r.left() + if opt_checkbox { px(15.) } else { px(0.) };
                        Bounds::new(point(x, r.center().y - side * 0.5), size(side, side))
                    } else if move_check || metadata_check {
                        let side = px(interface::size(15.));
                        let left = r.left() + px(if parent_folder { 13. } else if choice { 4. } else { 0. });
                        Bounds::new(point(left, r.center().y - side * 0.5), size(side, side))
                    } else if button_is_radio {
                        Bounds::new(point(r.left(), r.center().y - px(6.5)), size(px(13.), px(13.)))
                    } else if library_main {
                        Bounds::new(point(r.left() + px(14.), r.top() + px(3.)),
                            size((r.size.width - px(14.)).max(px(0.)), (r.size.height - px(6.)).max(px(0.))))
                    } else if column_sort {
                        Bounds::new(point(r.left() + px(18.), r.top()),
                            size((r.size.width - px(28.)).max(px(0.)), r.size.height))
                    } else { r };
                    let border = if path_icon || missing_summary || cleaner_search { 1. } else { 2. };
                    paint_focus(w, rect.inset(px(-distance)), accent, border, radius);
                    return;
                }
                let frame = if epub_checkbox {
                    let side = px(interface::size(15.) + 6.);
                    Bounds::new(point(r.left() - px(3.), r.center().y - side * 0.5), size(side, side))
                } else if batch_border || tag_summary { r.inset(px(-4.)) }
                else if batch_tag || epub_button { r.inset(px(-3.)) } else if scale {
                    Bounds::new(point(r.left() - px(4.), r.center().y - px(6.)), size(r.size.width + px(8.), px(12.)))
                } else if mini { r.inset(px(-5.)) } else if seek { r.inset(px(-4.)) }
                else if detail_toggle { r.inset(px(-3.)) } else if preference_option {
                    let side = px(interface::size(15.) + 10.);
                    Bounds::new(point(r.left() + px(6.), r.center().y - side * 0.5), size(side, side))
                } else if preference { r.inset(px(-5.)) } else if tab || stat || support {r.inset(px(1.))} else if profile_tab || pointer_select || metadata || hit || tag || dashboard {r.inset(px(-4.))} else {r};
                let radius = if tab || profile_tab || preference_option || stat || seek || epub_checkbox || tag_summary { 0. }
                    else if support { 4. } else if mini { 17. } else if shelf || detail_toggle { 10. }
                    else if preference { preference_radius } else if hit { 14. }
                    else if metadata || tag { 12. } else if batch_chip || tag_token { 11. }
                    else if batch_tag { 10. }
                    else { 6. };
                paint_focus(w, frame, accent, 2., radius);
            }
        }).absolute().size_full().left_0().top_0());
    (node, Some(button))
}

// Keep mouse selection on the paragraph. A zero-sized keyboard target follows
// each link and its outline uses the shaped text bounds, including wrapping.
pub(crate) fn inline_link(layout: TextLayout, range: std::ops::Range<usize>, id: ElementId, cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Div {
    let node = div().absolute().size_full().left_0().top_0();
    if is_passive() { return node; }
    let Some((button, accent, outline)) = register(&id, None, cx) else { return node; };
    let focus = button.focus.clone();
    let bounds = button.bounds.clone();
    let target = div().id(id).absolute().w_0().h_0().track_focus(&focus)
        .on_key_down(cx.listener(move |desk, event: &KeyDownEvent, w, cx| {
            if !button.focus.is_focused(w) || event.prefer_character_input || event.keystroke.modifiers.modified()
                || !matches!(event.keystroke.key.as_str(), "enter" | "space") { return; }
            w.prevent_default();
            cx.stop_propagation();
            if !event.is_held { desk.invoke_control(&button, Some(Edge::Selected), &action, w, cx); }
        }));
    node.child(target).child(canvas(move |_, _, _| {
        let start = layout.position_for_index(range.start)?;
        let end = layout.position_for_index(range.end)?;
        let row = layout.bounds();
        let (left, width) = if start.y == end.y {
            (start.x.min(end.x), (end.x - start.x).abs())
        } else { (row.left(), row.size.width) };
        let span = Bounds::new(point(left, start.y), size(width, end.y - start.y + layout.line_height()));
        bounds.set(Some(span));
        Some(span)
    }, move |_, span, w, _| {
        if let Some(span) = span && focus.is_focused(w) && (outline || w.last_input_was_keyboard()) {
            w.paint_quad(gpui::outline(span, rgb(accent), BorderStyle::default()).border_widths(px(2.)));
        }
    }).size_full())
}

pub(crate) fn focusable_with_handle(node: Div, id: impl Into<ElementId>, handle: &FocusHandle, cx: &Context<Desk>) -> Stateful<Div> {
    focus_target(node, id.into(), Some(handle), cx).0
}

pub(crate) fn focusable(node: Div, id: impl Into<ElementId>, cx: &Context<Desk>) -> Stateful<Div> {
    if is_passive() { return node.id(id); }
    focus_target(node, id.into(), None, cx).0
}

pub(crate) fn click(
    node:Div,
    id:ElementId,
    cx:&Context<Desk>,
    action:impl Fn(&mut Desk,&mut Window,&mut Context<Desk>)+'static,
) -> Stateful<Div> {
    click_with_focus(node, id, None, cx, action)
}

pub(crate) fn click_with_focus(
    node: Div,
    id: ElementId,
    handle: Option<&FocusHandle>,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    bind_control(node, id, handle, None, cx, action)
}

pub(crate) fn inline_input(
    node: Div,
    id: impl Into<ElementId>,
    input: &Entity<TextInput>,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    bind_control(node, id.into(), None, Some(input.clone()), cx, action).cursor_text()
}

fn bind_control(
    node: Div,
    id: ElementId,
    handle: Option<&FocusHandle>,
    input: Option<Entity<TextInput>>,
    cx: &Context<Desk>,
    action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static,
) -> Stateful<Div> {
    if is_passive() { return node.id(id); }
    let (node, button) = focus_target(node, id, handle, cx);
    let node = node.cursor_pointer();
    let Some(button) = button else {
        // Virtual rows handle their own Tab order and have no toolbar button.
        if let Some(input) = input {
            return node.on_mouse_down(MouseButton::Left, cx.listener(move |desk, event: &MouseDownEvent, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                action(desk,w,cx);
                desk.press_inline_input(input.clone(),event.clone(),w,cx);
                cx.notify();
            }));
        }
        return node.on_click(cx.listener(move |desk,_,w,cx| {
            cx.stop_propagation();
            action(desk,w,cx);
            cx.notify();
        }));
    };
    let action:Rc<Action>=Rc::new(action);
    let invoke=action.clone();
    let keyboard=button.clone();
    let node = if button.branch() {
        let hovered = button.clone();
        let action = action.clone();
        node.on_mouse_move(cx.listener(move |desk, _, w, cx| {
            if !w.last_input_was_keyboard() && desk.open_on_hover(&hovered) {
                desk.invoke_control(&hovered, None, &*action, w, cx);
            }
        }))
    } else { node };
    let picker = matches!(button.name(), "tool-choice" | "txt-choice" | "write-picker" | "write-zoom" | "chapter-indent"
        | "writer-asset-filter" | "book-font" | "book-cover-mode" | "book-cover-image" | "image-unit"
        | "proof-sizes" | "proof-zoom")
        || matches!(&button.id, ElementId::NamedInteger(name, 5) if name == "chapter-search");
    let node = node.on_key_down(cx.listener(move |desk,e:&KeyDownEvent,w,cx| {
            if !keyboard.focus.is_focused(w) || e.prefer_character_input {return;}
            let modifiers = e.keystroke.modifiers;
            let heading = matches!(keyboard.name(), "column-sort" | "section-toggle")
                && modifiers.shift && !modifiers.alt && matches!(e.keystroke.key.as_str(), "enter" | "space");
            if modifiers.modified() && (modifiers.control || modifiers.platform
                || !(heading || picker && matches!(e.keystroke.key.as_str(), "up" | "down" | "f4"))) { return; }
            if desk.menu.organizer_dropdown() && matches!(keyboard.name(), "org-folder" | "org-batch" | "org-action") {
                return;
            }
            if matches!(keyboard.name(), "org-folder" | "org-batch") && matches!(e.keystroke.key.as_str(), "up" | "down")
                && desk.archive_scroll(19).max_offset().y > px(0.) {
                return;
            }
            let edge=match e.keystroke.key.as_str() {
                "f4" | "up" | "down" if picker => Edge::Selected,
                "up" if keyboard.opens_list()=>Edge::Last,
                "down" if keyboard.opens_list()=>Edge::First,
                "right" if !desk.keys.pointer_context && keyboard.branch() && desk.menu.context_parent() => Edge::First,
                // Native checkboxes toggle on Space. Let the dialog handle Enter.
                "enter" if keyboard.recommendation_checkbox() || keyboard.leading_checkbox() || keyboard.move_checkbox()
                    || keyboard.metadata_checkbox() || keyboard.epub_checkbox() || keyboard.name() == "org-group" => return,
                "enter"|"space"=>Edge::Selected,
                _=>return,
            };
            w.prevent_default();
            cx.stop_propagation();
            if !e.is_held {desk.invoke_control(&keyboard,Some(edge),&*invoke,w,cx);}
        }));
    if picker || input.is_some() {
        return node.on_mouse_down(MouseButton::Left, cx.listener(move |desk, event: &MouseDownEvent, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
            desk.invoke_control(&button, None, &*action, w, cx);
            if let Some(field) = &input {
                desk.press_inline_input(field.clone(),event.clone(),w,cx);
            }
        }));
    }
    node.on_click(cx.listener(move |desk,e:&ClickEvent,w,cx| {
        cx.stop_propagation();
        if !matches!(e,ClickEvent::Keyboard(_)) {
            desk.invoke_control(&button,None,&*action,w,cx);
        }
    }))
}

/// Buttons outside the library window use native Tab order and keyboard clicks.
/// Retain their focus handles across frames and expose bounds for scrollable lists.
#[derive(Default)]
pub(crate) struct Controls(Group, Hints, Option<WeakFocusHandle>);

impl Controls {
    pub(crate) fn remember_focus(&mut self, w: &Window, cx: &App) -> bool {
        super::remember_focus(&mut self.2, w, cx);
        self.2.is_some()
    }

    pub(crate) fn clear_keyboard_focus(&mut self) -> bool { self.2.take().is_some() }

    pub(crate) fn focus_visible(focus: &FocusHandle, w: &Window) -> bool {
        focus.is_focused(w) && (w.last_input_was_keyboard() || DRAWING.with_borrow(|current|
            current.as_ref().and_then(|frame| frame.keyboard_focus.as_ref()).is_some_and(|saved| saved == focus)))
    }

    pub(crate) fn render<T>(&mut self, accent: u32, draw: impl FnOnce() -> T) -> T {
        self.0.render(accent, true, self.2.clone(), Menu::None, draw)
    }

    pub(crate) fn current(&self, w: &Window) -> Option<(&str, Bounds<Pixels>)> {
        let button = self.0.active(w)?;
        Some((button.name(), button.bounds.get()?))
    }

    pub(crate) fn hints(&mut self) -> &mut Hints { &mut self.1 }

    pub(crate) fn hint(&self, w: &Window) -> Option<(Bounds<Pixels>, SharedString)> {
        let button = self.0.active(w)?;
        if !self.1.allows(&button.focus) { return None; }
        Some((button.bounds.get()?, button.hint.clone()?))
    }

    pub(crate) fn bounds(&self, name: &str) -> Option<Bounds<Pixels>> {
        self.0.entries.iter().find(|b| b.name() == name)?.bounds.get()
    }

    pub(crate) fn index(&self, w: &Window) -> Option<usize> {
        match &self.0.active(w)?.id {
            ElementId::NamedInteger(_, index) => Some(*index as usize),
            _ => None,
        }
    }

    pub(crate) fn focus(&self, name: &str, w: &mut Window, cx: &mut App) {
        if let Some(button) = self.0.entries.iter().find(|b| b.name() == name && b.present()) {
            button.focus.focus(w, cx);
        }
    }

    pub(crate) fn indexed_bounds(&self, name: &'static str, index: usize) -> Option<Bounds<Pixels>> {
        let id: ElementId = (name, index).into();
        self.0.entries.iter().find(|b| b.id == id)?.bounds.get()
    }

    pub(crate) fn focus_index(&self, name: &'static str, index: usize, w: &mut Window, cx: &mut App) {
        let id: ElementId = (name, index).into();
        if let Some(button) = self.0.entries.iter().find(|b| b.id == id && b.present()) {
            button.focus.focus(w, cx);
        }
    }

    // A floating list renders outside the toolbar. Connect both ends of its
    // tab order even when a row contains a second button (e.g. voice preview).
    pub(crate) fn step_list_edge(&self, (before, after): (&str, &str), items: &[&str],
        reverse: bool, w: &mut Window, cx: &mut App) -> bool {
        let Some(active) = self.0.active(w) else { return false; };
        let mut list = self.0.entries.iter().filter(|b| items.contains(&b.name()) && b.present());
        let (entry, exit) = if reverse { (after, before) } else { (before, after) };
        if active.name() == entry {
            let edge = if reverse { list.next_back() } else { list.next() };
            let Some(button) = edge else { return false; };
            button.focus.focus(w, cx);
        } else {
            let last = if reverse { list.next() } else { list.next_back() };
            if last.is_none_or(|b| !b.focus.is_focused(w)) { return false; }
            self.focus(exit, w, cx);
        }
        true
    }

    // Deferred menus paint after their siblings. Keep their tab stops next to the trigger.
    pub(crate) fn step_menu(&self, trigger: &str, option: &str, reverse: bool, w: &mut Window, cx: &mut App) -> bool {
        let entries = &self.0.entries;
        let Some(index) = entries.iter().position(|b| b.focus.is_focused(w)) else { return false; };
        let Some(next) = index.checked_add_signed(if reverse { -1 } else { 1 })
            .and_then(|i| entries.get(i)) else { return false; };
        if entries[index].name() != option && next.name() != option { return false; }
        if next.name() != option && !reverse {
            self.focus(trigger, w, cx);
            w.focus_next(cx);
        } else {
            next.focus.focus(w, cx);
        }
        true
    }

    pub(crate) fn target(node: Div, id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
        Self::focus_target(node, id, true, cx)
    }

    pub(crate) fn focus_target(node: Div, id: impl Into<ElementId>, ring: bool, cx: &App) -> Stateful<Div> {
        Self::outlined_target(node, id, ring.then_some((3., 8.)), cx)
    }

    // Paint above both neighbours so their backgrounds cannot cover the
    // focus outline. The group's clipping still applies at its outer edges.
    pub(crate) fn segment_outline(group: Div, name: &'static str, outset: f32, radius: f32, divider: f32) -> Div {
        Self::group_outline(group, name, outset, radius, divider, None)
    }

    // Format menus keep keyboard focus visible while the mouse highlights a sibling.
    pub(crate) fn format_outline(group: Div, management: bool, w: &Window) -> Div {
        let (name, outset, radius) = if management { ("writer-manage-format", 5., 8.) } else { ("writer-menu", 4., 10.) };
        Self::group_outline(group, name, outset, radius, 0., Some(w))
    }

    fn group_outline(group: Div, name: &'static str, outset: f32, radius: f32, divider: f32, window: Option<&Window>) -> Div {
        if is_passive() { return group; }
        let selected = DRAWING.with_borrow(|current| {
            let frame = current.as_ref()?;
            let mut buttons = frame.buttons.entries.iter().rev();
            let button = if let Some(w) = window {
                buttons.find(|b| b.name() == name && b.focus.is_focused(w))?
            } else {
                let focus = frame.keyboard_focus.as_ref()?;
                buttons.take_while(|b| b.name() == name).find(|b| focus == &b.focus)?
            };
            Some((button.bounds.clone(), frame.accent))
        });
        let Some((bounds, accent)) = selected else { return group; };
        group.relative().child(canvas(|_, _, _| (), move |_, _, w, _| {
            if let Some(mut rect) = bounds.get() {
                // CSS includes the divider in the preceding button's box.
                rect.size.width += px(divider);
                paint_focus(w, rect.inset(px(-outset)), accent, 2., radius);
            }
        }).absolute().inset_0())
    }

    pub(crate) fn inset_target(node: Div, id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
        // A 2px outline at offset -3px is entirely inside the button.
        Self::outlined_target(node, id, Some((-1., 0.)), cx)
    }

    // The absolute canvas starts inside the 1px border of these controls.
    pub(crate) fn bordered_target(node: Div, id: impl Into<ElementId>, radius: f32, cx: &App) -> Stateful<Div> {
        Self::outlined_target(node, id, Some((4., radius + 3.)), cx)
    }

    pub(crate) fn select_target(node: Div, id: impl Into<ElementId>, radius: f32, cx: &App) -> Stateful<Div> {
        Self::control_target(node, id, Some((4., radius + 3.)), true, cx)
    }

    pub(crate) fn rounded_target(node: Div, id: impl Into<ElementId>, radius: f32, cx: &App) -> Stateful<Div> {
        Self::outlined_target(node, id, Some((3., radius)), cx)
    }

    fn outlined_target(node: Div, id: impl Into<ElementId>, ring: Option<(f32, f32)>, cx: &App) -> Stateful<Div> {
        Self::control_target(node, id, ring, false, cx)
    }

    // These fields have a 1px border and a 2px outline at a 2px offset.
    // In Chromium the select also shows its focus outline after a pointer click.
    pub(crate) fn spaced_target(node: Div, id: impl Into<ElementId>, radius: f32, select: bool, cx: &App) -> Stateful<Div> {
        Self::control_target(node, id, Some((5., radius + 4.)), select, cx)
    }

    fn control_target(node: Div, id: impl Into<ElementId>, ring: Option<(f32, f32)>, pointer: bool, cx: &App) -> Stateful<Div> {
        let id = id.into();
        if is_passive() { return node.id(id); }
        let Some((button, accent, outline)) = register(&id, None, cx) else { return node.id(id); };
        let focus = button.focus;
        node.id(id).track_focus(&focus).child(canvas(
            move |rect, _, _| button.bounds.set(Some(rect)),
            move |rect, _, w, _| {
                if let Some((outset, radius)) = ring && focus.is_focused(w) && (pointer || outline || w.last_input_was_keyboard()) {
                    paint_focus(w, rect.inset(px(-outset)), accent, 2., radius);
                }
            },
        ).absolute().size_full().left_0().top_0())
    }
}

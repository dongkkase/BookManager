//! Attach keyboard activation to the same closure that serves the mouse.
//! Collect only while the owning window is building its active controls.
use super::*;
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

    pub fn recommendation(&self) -> bool {
        !self.journey() && matches!(self.name(), "rec-book" | "read-rec" | "shuffle" | "rec-settings"
            | "prev" | "next" | "page-dot" | "play")
    }

    pub fn explanation(&self) -> Option<SharedString> {
        if let Some(text)=&self.hint {return Some(text.clone());}
        let index=match &self.id { ElementId::NamedInteger(_,i)=>*i, _=>0 };
        let name=match self.name() {
            "nav"=>["뒤로","앞으로","상위 폴더"].get(index as usize).copied()?,
            "choose-path"=>"경로 이동",
            "fav"=>"즐겨찾기",
            "rescan"|"refresh-recent"=>"새로고침",
            "search-go"|"shortcut-f"=>"검색",
            "search-clear"=>"검색어 지우기",
            "search-history"=>"최근 검색어",
            "remove-search"=>"검색 기록 삭제",
            "clear-searches"=>interface::clear_searches(),
            "search-db"=>"내용 검색 인덱스 관리",
            "search-scope" if index==0=>"검색 위치",
            "search-scope"=>"검색 범위",
            "genres"=>"메타데이터 태그 검색",
            "unpick-tag"=>"조건 제거",
            "filters"=>"필터",
            "groups"=>"그룹화",
            "sort"=>"정렬",
            "initial"=>"초성 필터",
            "view-options"=>"레이아웃 관리",
            "view"=>["표 보기","격자 보기","타일 보기"].get(index as usize).copied()?,
            "more"=>"더보기",
            "actions"|"detail-more"|"info-context"=>"도서 작업",
            "detail"=>"상세 패널",
            "detail-info"=>"도서 정보",
            "close"=>"닫기",
            "column-move"=>"끌어서 순서 변경",
            _=>return None,
        };
        Some(interface::tr(name).to_owned().into())
    }

    pub fn opens_list(&self) -> bool {
        matches!(&self.id,ElementId::NamedInteger(name,4) if name=="toolbar") ||
            matches!(&self.id,ElementId::NamedInteger(name,1 | 2) if name=="org-action") ||
            matches!(self.name(), "notes-filter"|"txt-choice"|"tool-choice"|"rename-pattern"|"org-folder"|"org-batch"|"meta-art-images"|"meta-pick"|"meta-sources"|"api-source"|"filters"|"groups"|"sort"|"more"|"initial"|"view-options"|"actions"|"search-scope"|
            "info-context"|"detail-more"|"root-actions"|"root-menu"|"section-more"|"author-sort"|"recent-filter"|"layout-target"|"layout-group"|"layout-sort"|"layout-order")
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
    pub fn render<T>(&mut self, accent:u32, pointer_hints:bool, draw:impl FnOnce()->T) -> T {
        let mut previous=HashMap::<_,VecDeque<Button>>::new();
        for button in self.entries.drain(..) {
            previous.entry(button.id.clone()).or_default().push_back(button);
        }
        let _restore=Restore(DRAWING.replace(Some(Drawing {buttons:Group::default(),previous,accent,pointer_hints})));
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

fn register(id: &ElementId, handle: Option<&FocusHandle>, cx: &App) -> Option<(Button, u32)> {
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
        Some((button,drawing.accent))
    })
}

fn focus_target(node: Div, id: ElementId, handle: Option<&FocusHandle>, cx: &Context<Desk>) -> (Stateful<Div>, Option<Button>) {
    let button = register(&id, handle, cx);
    let node = node.id(id);
    let Some((button, accent)) = button else { return (node, None); };
    let bounds=button.bounds.clone();
    let target=button.focus.clone();
    let tab = matches!(button.name(), "tabs" | "meta-tab");
    let hit = matches!(button.name(), "api-hit" | "command-close");
    let metadata = button.name().starts_with("meta-art-") || matches!(button.name(), "meta-action" | "meta-settings" | "meta-query" | "meta-search" | "meta-prev"
        | "meta-copy" | "meta-save" | "meta-number" | "meta-auto" | "meta-all" | "meta-sources" | "api-source"
        | "query-close-top" | "query-image" | "identify-local" | "query-close" | "query-apply" | "meta-preferences"
        | "api-tag" | "translate-selection" | "api-view" | "api-page" | "cover-candidate" | "meta-filter-apply"
        | "meta-filter-cancel" | "meta-filter-type" | "meta-purge");
    let setup = button.name() == "welcome-action";
    let journey = button.journey();
    let stat = button.name() == "count";
    let shelf = button.name() == "shelf";
    let dashboard = journey || shelf || button.recommendation() || matches!(button.name(), "shelf-link" | "shelf-move"
        | "weekly-link" | "quote-link" | "weekday" | "open-library" | "empty-library-settings");
    let tag = matches!(button.name(),"meta-chip"|"meta-unset-term");
    let epub_checkbox = matches!(button.name(), "compact-all" | "compact-backup" | "epub-set-option"
        | "epub-item-remove" | "epub-item-convert");
    let epub_button = (button.name().starts_with("epub-") && !matches!(button.name(), "epub-info-warnings" | "epub-set-mode"))
        || matches!(button.name(), "compact-save" | "compact-compare" | "compact-report" | "compact-copy");
    let tag_checkbox = matches!(button.name(), "tag-path" | "tag-auto" | "tag-backup" | "name-options");
    let filename = matches!(button.name(), "opt-name" | "opt-drop" | "opt-folder" | "opt-folder-drop"
        | "opt-undo" | "opt-page" | "opt-check-all" | "opt-save" | "opt-report" | "name-rescan" | "name-errors");
    let opt_checkbox = button.name() == "opt-check";
    let batch_tag = button.name().starts_with("tag-scope-") || matches!(button.name(), "tag-apply" | "tag-clear" | "tag-existing"
        | "tag-example" | "tag-history" | "tag-issues" | "tag-journal" | "tag-journal-page" | "tag-preview" | "tag-recover"
        | "tag-remove" | "tag-remove-value" | "tag-result-page" | "tag-show-backup" | "tag-token");
    let detail_toggle = matches!(button.name(), "detail" | "detail-handle" | "side-clear" | "side-actions" | "toggle-side");
    let scale = button.name() == "item-scale";
    let profile_tab = button.name() == "author-tab";
    let journal_outline = matches!(button.name(), "today" | "prev-month" | "next-month" | "goal" | "goal-cancel"
        | "goal-save" | "tracking" | "retry-activity");
    let preference_option = matches!(button.name(), "daily-library" | "daily-genre" | "daily-format");
    let preference = matches!(button.name(), "close-daily" | "daily-all" | "daily-reset" | "cancel-daily" | "apply-daily"
        | "exclude-book" | "exclude-series" | "restore-book" | "restore-series");
    let radio = button.name() == "rating-value";
    let destination = button.name() == "move-destination";
    let list_option = button.name() == "pick-list";
    let annotation = matches!(button.name(), "note-title" | "note-month" | "note-all-months" | "back-notes" | "notes-filter"
        | "sort-notes" | "compact-notes" | "reset-notes" | "note-copy" | "note-trash" | "note-read" | "note-expand");
    let shuffle = matches!(button.name(), "shuffle-close" | "shuffle-dismiss");
    let cover = button.name() == "detail-pic";
    let accent = if journey { 0xffffff } else if cover { 0x4db8ff } else if shuffle { 0xead7b0 } else { accent };
    let catalog = button.name() == "tool-entry";
    let mini = matches!(button.name(), "mini-play" | "mini-restore" | "mini-close");
    let seek = button.name() == "mini-seek";
    let support = button.name() == "support";
    // ReleaseTab.css draws its focus outline inside each button. The two
    // workspace bars leave a 2px gap between the control and the outline.
    let library_main = button.name() == "root";
    let workspace = match button.name() {
        "shortcut" => Some((0., 5.)),
        "section" | "section-more" | "library-add" | "scan-root" | "root-menu" | "folders-tools" => Some((4., 9.)),
        "manage" => Some((4., 10.)),
        "root" => Some((1., 0.)),
        "library-option" => Some((4., 0.)),
        "toolbar" | "menu" | "panel" | "help" | "command-close" => {
            let radius = f32::from(style::frame_colors().round(8.));
            Some((4., if radius > 0. { radius + 4. } else { 0. }))
        }
        "brand-home" | "status-manual" | "status-support" | "build-version" => Some((4., 10.)),
        "release-build" => Some((0., 8.)),
        "release-destination" | "refresh-releases" => Some((0., f32::from(style::frame_colors().round(8.)))),
        "guide" | "version" => Some((0., 7.)),
        "release-image" => Some((0., 6.)),
        "retry-releases" => Some((0., 4.)),
        "release-source" => Some((0., 0.)),
        _ => None,
    };
    let node = node.track_focus(&button.focus)
        .child(canvas(move |r,_,_|bounds.set(Some(r)),move |r,_,w,_|{
            if !catalog && target.is_focused(w) && (destination || w.last_input_was_keyboard()) {
                if let Some((distance, radius)) = workspace {
                    // The library marker and padding are clickable, outside the focused button.
                    let rect = if library_main {
                        Bounds::new(point(r.left() + px(14.), r.top() + px(3.)),
                            size((r.size.width - px(14.)).max(px(0.)), (r.size.height - px(6.)).max(px(0.))))
                    } else { r };
                    w.paint_quad(gpui::outline(rect.inset(px(-distance)), rgb(accent), BorderStyle::default())
                        .border_widths(px(2.)).corner_radii(px(radius)));
                    return;
                }
                let frame = if opt_checkbox {
                    let side = px(interface::size(15.) + 6.);
                    Bounds::new(point(r.left() + px(12.), r.center().y - side * 0.5), size(side, side))
                } else if epub_checkbox {
                    let side = px(interface::size(15.) + 6.);
                    Bounds::new(point(r.left() - px(3.), r.center().y - side * 0.5), size(side, side))
                } else if tag_checkbox {
                    Bounds::new(point(r.left() - px(3.), r.center().y - px(10.5)), size(px(21.), px(21.)))
                } else if batch_tag || filename || epub_button { r.inset(px(-3.)) } else if list_option {
                    Bounds::new(point(r.left() - px(3.), r.center().y - px(9.5)), size(px(19.), px(19.)))
                } else if scale {
                    Bounds::new(point(r.left() - px(4.), r.center().y - px(6.)), size(r.size.width + px(8.), px(12.)))
                } else if mini { r.inset(px(-3.)) } else if seek { r.inset(px(-2.)) }
                else if detail_toggle { r.inset(px(-3.)) } else if shuffle { r.inset(px(-7.)) } else if preference_option {
                    Bounds::new(point(r.left() + px(6.), r.center().y - px(12.5)), size(px(25.), px(25.)))
                } else if journal_outline || preference || cover { r.inset(px(-5.)) } else if tab || stat || support {r.inset(px(1.))} else if radio {r.inset(px(-6.))} else if profile_tab || annotation || destination || metadata || hit || tag || setup || dashboard {r.inset(px(-4.))} else {r};
                w.paint_quad(gpui::outline(frame,rgb(accent),BorderStyle::default())
                    .border_widths(px(2.)).corner_radii(px(if tab || profile_tab || preference_option || stat || seek { 0. } else if support { 4. } else if mini { 16. } else if shelf { 10. } else if preference || hit { 14. } else if metadata || tag { 12. } else if batch_tag || filename { 10. } else if shuffle { 28. } else if setup { 26. } else { 6. })));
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
    let Some((button, accent)) = register(&id, None, cx) else { return node; };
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
        if let Some(span) = span && focus.is_focused(w) && w.last_input_was_keyboard() {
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
    if is_passive() { return node.id(id); }
    let (node, button) = focus_target(node, id, handle, cx);
    let node = node.cursor_pointer();
    let Some(button) = button else {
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
    node.on_key_down(cx.listener(move |desk,e:&KeyDownEvent,w,cx| {
            if !keyboard.focus.is_focused(w) || e.prefer_character_input || e.keystroke.modifiers.modified() {return;}
            let edge=match e.keystroke.key.as_str() {
                "up" if keyboard.opens_list()=>Edge::Last,
                "down" if keyboard.opens_list()=>Edge::First,
                "right" if keyboard.branch() && desk.menu.context_parent() => Edge::First,
                "enter"|"space"=>Edge::Selected,
                _=>return,
            };
            w.prevent_default();
            cx.stop_propagation();
            if !e.is_held {desk.invoke_control(&keyboard,Some(edge),&*invoke,w,cx);}
        }))
        .on_click(cx.listener(move |desk,e:&ClickEvent,w,cx| {
            cx.stop_propagation();
            if !matches!(e,ClickEvent::Keyboard(_)) {
                desk.invoke_control(&button,None,&*action,w,cx);
            }
        }))
}

/// Buttons outside the library window use native Tab order and keyboard clicks.
/// Retain their focus handles across frames and expose bounds for scrollable lists.
#[derive(Default)]
pub(crate) struct Controls(Group, Hints);

impl Controls {
    pub(crate) fn render<T>(&mut self, accent: u32, draw: impl FnOnce() -> T) -> T {
        self.0.render(accent, true, draw)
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

    pub(crate) fn inset_target(node: Div, id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
        // A 2px outline at offset -3px is entirely inside the button.
        Self::outlined_target(node, id, Some((-1., 0.)), cx)
    }

    pub(crate) fn rounded_target(node: Div, id: impl Into<ElementId>, radius: f32, cx: &App) -> Stateful<Div> {
        Self::outlined_target(node, id, Some((3., radius)), cx)
    }

    fn outlined_target(node: Div, id: impl Into<ElementId>, ring: Option<(f32, f32)>, cx: &App) -> Stateful<Div> {
        let id = id.into();
        if is_passive() { return node.id(id); }
        let Some((button, accent)) = register(&id, None, cx) else { return node.id(id); };
        let focus = button.focus;
        node.id(id).track_focus(&focus).child(canvas(
            move |rect, _, _| button.bounds.set(Some(rect)),
            move |rect, _, w, _| {
                if let Some((outset, radius)) = ring && focus.is_focused(w) && w.last_input_was_keyboard() {
                    w.paint_quad(gpui::outline(rect.inset(px(-outset)), rgb(accent), BorderStyle::default())
                        .border_widths(px(2.)).corner_radii(px(radius)));
                }
            },
        ).absolute().size_full().left_0().top_0())
    }
}

//! Escape returns to a dropdown's trigger. Tab continues along the toolbar.
//! Dialogs retain their field order and the reading window has its own keys.
mod buttons;
mod archive;
mod authors;
pub(crate) use authors::AuthorFocus;
mod catalog;
mod dialog;
mod details;
mod library;
mod history;
mod flyout;
#[cfg(feature="visual-checks")]
mod probe;
pub(crate) use buttons::{Controls, checked, click, click_with_focus, describe, focusable, focusable_with_handle, inline_input, inline_link, is_passive, passive, pointer_hints_enabled, was_focus_visible, was_focused};
pub(crate) use dialog::{Dialog as FocusLoop, reveal, reveal_column, reveal_in_padded_view, reveal_nearest, reveal_navigation, reveal_navigation_above, reveal_navigation_in};

use super::*;
use buttons::{Button,Group};
use std::{cell::Cell,rc::Rc};

// GPUI switches to pointer mode on hover. The browser keeps a keyboard
// outline until a press or a change of focus.
fn remember_focus(saved: &mut Option<WeakFocusHandle>, w: &Window, cx: &App) {
    if w.last_input_was_keyboard() {
        *saved = w.focused(cx).map(|f| f.downgrade());
    } else if let Some(previous) = saved.as_ref() && w.focused(cx).is_none_or(|f| previous != &f) {
        *saved = None;
    }
}

// Match the overlap of a browser scroll region for both short and tall panes.
pub(crate) fn page_step(height: Pixels) -> Pixels {
    (height * 0.875).max(height - px(40.)).max(px(1.)).floor()
}

#[derive(Clone,Copy,Default)]
enum Edge {
    First,
    Last,
    #[default]
    Selected,
    Next,
    Previous,
    Step(isize),
    InitialRow { down: bool },
}

impl Edge {
    fn index(self, current:usize, count:usize) -> usize {
        match self {
            Self::First=>0,
            Self::Last=>count-1,
            Self::Selected=>current,
            Self::Next=>(current+1)%count,
            Self::Previous=>(current+count-1)%count,
            Self::Step(delta) => current.saturating_add_signed(delta).min(count - 1),
            Self::InitialRow{down}=>{
                let column=current%5;
                let last=column+(count-1-column)/5*5;
                if down {
                    if current==last {column}else{current+5}
                }else{current.checked_sub(5).unwrap_or(last)}
            }
        }
    }
}

impl Menu {
    pub(crate) fn dismiss_on_scroll(self) -> bool {
        matches!(self, Self::LibraryDisplay | Self::Section | Self::DetailActions(_) |
            Self::RecentOptions(_) | Self::Scope | Self::Target | Self::ArchivePattern)
    }

    pub(crate) fn dropdown(self) -> bool {
        matches!(self,Self::Language|Self::NoteFilter(_)|Self::ToolChoice(_)|Self::OrgFolders|Self::OrgRules|Self::ArchivePattern|Self::ArchiveSource|Self::Scope|Self::Target|Self::Filter|Self::Group|Self::Sort|Self::More|
            Self::Collection(_)|Self::Context(_)|Self::SendTo(..)|Self::AddTo(..)|Self::FolderContext(..)|Self::Initials|Self::RecentOptions(_)|Self::Layouts|Self::LibraryDisplay|
            Self::Root(_)|Self::RootLists(_)|Self::RootTools(_)|Self::DetailActions(_))
    }
}

#[derive(Clone,Copy)]
pub(crate) enum Area { Header, Sidebar, Toolbar, Sections, ShelfStatus, Details, Catalog, Footer, Options, Parent, ChapterTools, SharingDialog, ContextQueries }

struct Back {
    id:ElementId,
    bounds:Option<Bounds<Pixels>>,
    previous:Menu,
    pointer_flyout: bool,
    origin:Point<Pixels>,
    scroll:ScrollHandle,
}

// Like TooltipLayer, dismiss a hint before a key is processed. A key
// which moves focus may immediately show the newly focused control's hint.
#[derive(Default)]
pub(crate) struct Hints(Option<WeakFocusHandle>);

impl Hints {
    pub(crate) fn watch<T: 'static>(w: &mut Window, cx: &Context<T>, hints: fn(&mut T) -> &mut Self) {
        let mut viewport = w.viewport_size();
        cx.observe_window_bounds(w, move |s, w, cx| {
            if viewport != w.viewport_size() {
                viewport = w.viewport_size();
                hints(s).dismiss(w, cx);
            }
        }).detach();
        cx.observe_window_activation(w, move |s, w, cx| {
            if !w.is_window_active() { hints(s).dismiss(w, cx); }
        }).detach();
    }

    pub(crate) fn dismiss<T: 'static>(&mut self, w: &Window, cx: &mut Context<T>) {
        let current = w.focused(cx).map(|f| f.downgrade());
        if self.0 != current {
            self.0 = current;
            cx.notify();
        }
    }

    fn allows(&self, target: &FocusHandle) -> bool {
        self.0.as_ref().is_none_or(|focus| focus != target)
    }
}

#[derive(Default)]
pub(crate) struct Keys {
    input_press: Option<std::rc::Rc<crate::input::InputPress>>,
    pub(crate) hints: Hints,
    pub(crate) keyboard_focus: Option<WeakFocusHandle>,
    pub(crate) cleared_detail: bool,
    groups:[Group;13],
    pub(crate) context_bounds:Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) pointer_context: bool,
    pub(crate) context_queries: Option<ScrollHandle>,
    pub(crate) context_position: Option<FocusHandle>,
    pub(crate) shelf_return: Option<FocusHandle>,
    pub(crate) favorite_return: Option<(FocusHandle, bool)>,
    pub(crate) rename_step_return: Option<FocusHandle>,
    close_flyout:Option<Instant>,
    closed_trigger: Option<Bounds<Pixels>>,
    select_prefix: Option<(Instant, String)>,
    pub(crate) select_highlights: std::cell::RefCell<Vec<style::SelectionHighlight>>,
    pub(crate) select_search: style::SelectSearch,
    display_offsets: Option<[Point<Pixels>; 8]>,
    resume_scroll:Option<ScrollHandle>,
    pub(crate) return_card: Option<(ElementId, Pixels)>,
    pub catalog_scroll:ScrollHandle,
    pub catalog_hover: Option<usize>,
    pub catalog_focus: Option<usize>,
    history:Vec<Back>,
    shown:Option<Menu>,
    edge:Edge,
    #[cfg(feature="visual-checks")]
    pub(crate) reveal_requested:Option<usize>,
    #[cfg(feature="visual-checks")]
    pub(crate) folder_requested: Option<usize>,
    #[cfg(feature = "visual-checks")]
    pub(crate) revealed_folder: Option<usize>,
    pub scroll:ScrollHandle,
    pub inner:ScrollHandle,
    pub select_scroll: ScrollHandle,
    dialog:Option<dialog::Dialog>,
}

impl Keys {
    fn options(&self) -> &Group {
        &self.groups[Area::Options as usize]
    }

    pub(crate) fn restore_parent_controls(&mut self) {
        self.groups[Area::Options as usize] = std::mem::take(&mut self.groups[Area::Parent as usize]);
    }

    pub(crate) fn toolbar_field(&self, id: impl Into<ElementId>) -> Option<(FocusHandle, Bounds<Pixels>)> {
        let id = id.into();
        let button = self.groups[Area::Toolbar as usize].entries.iter().find(|b| b.id == id)?;
        Some((button.focus.clone(), button.bounds.get()?))
    }

    pub(crate) fn option_target(&self, name: &str) -> Option<(FocusHandle, Bounds<Pixels>)> {
        let button = self.options().entries.iter().find(|b| b.name() == name)?;
        Some((button.focus.clone(), button.bounds.get()?))
    }

    fn trigger(&self, id: &ElementId) -> Option<&Button> {
        self.groups[..Area::Options as usize].iter().chain([&self.groups[Area::ChapterTools as usize]])
            .flat_map(|group| &group.entries).find(|button| &button.id == id)
    }

    pub(crate) fn chapter_indent_open(&self) -> bool {
        self.history.last().is_some_and(|back| back.id == ElementId::from("chapter-indent"))
    }

    pub(crate) fn chapter_indent_focused(&self, w: &Window) -> bool {
        self.groups[Area::ChapterTools as usize].active(w).is_some_and(|b| b.name() == "chapter-indent")
    }

    pub(crate) fn anchor(&self)->Option<Bounds<Pixels>> {
        let last=self.history.last()?;
        // Shelf menus keep the opening coordinates while the list scrolls.
        if last.previous==Menu::None && !self.pointer_context {
            self.trigger(&last.id).and_then(|b| b.bounds.get())
        } else {last.bounds}
    }

    pub(crate) fn opened_by_layout_editor(&self) -> bool {
        self.history.last().is_some_and(|back| back.previous == Menu::Columns)
    }

    pub(crate) fn focused(&self, w: &Window) -> bool {
        // A dismissed dialog can still own focus until the next frame.
        self.groups[..Area::Options as usize].iter().any(|group| group.active(w).is_some())
    }

    // A new view replaces its group toggles and column headers. Only
    // controls outside the list can keep their original position in Tab order.
    pub(crate) fn keep_view_focus(&self, w: &Window) -> bool {
        [Area::Header, Area::Sidebar, Area::Toolbar, Area::ShelfStatus, Area::Details, Area::Footer]
            .iter().any(|&area| self.groups[area as usize].active(w).is_some_and(|button| button.name() != "column-sort"))
    }

    pub(crate) fn sidebar_row_focus(&self, w: &Window) -> Option<shell::BarButton> {
        let button = self.groups[Area::Sidebar as usize].active(w)?;
        let ElementId::NamedInteger(_, i) = &button.id else { return None; };
        match button.name() {
            "shortcut" => Some(shell::BarButton::Reading(*i as usize)),
            "root" | "scan-root" | "root-menu" => Some(shell::BarButton::Library(*i as usize)),
            _ => None,
        }
    }

    pub(crate) fn preview_turn_focus(&self, w: &Window) -> Option<shell::BarButton> {
        let button = self.groups[Area::Toolbar as usize].active(w)?;
        match &button.id {
            ElementId::NamedInteger(name, i) if name == "proof-turn" && self.focus_visible(&button.focus, w) =>
                Some(shell::BarButton::ToolAction("proof-turn", *i as usize)),
            _ => None,
        }
    }

    pub(crate) fn list_toolbar_focus(&self, w: &Window) -> Option<shell::BarButton> {
        let button = self.groups[Area::Toolbar as usize].active(w)?;
        if !self.focus_visible(&button.focus, w) { return None; }
        match &button.id {
            ElementId::NamedInteger(name, i) if name == "recent-filter" => Some(shell::BarButton::Browse("recent-filter", *i as usize)),
            ElementId::Name(name) if name == "clear-list" => Some(shell::BarButton::Browse("clear-list", 0)),
            _ => None,
        }
    }

    pub(crate) fn library_pointer_focus(&self, id: usize, w: &Window) -> Option<FocusHandle> {
        let group = &self.groups[Area::Sidebar as usize];
        let target = group.entries.iter().find(|b| {
            matches!(&b.id, ElementId::NamedInteger(name, index) if *index as usize == id
                && matches!(name.as_ref(), "root" | "root-menu" | "scan-root"))
                && b.bounds.get().is_some_and(|r| r.contains(&w.mouse_position()))
        });
        target.or_else(|| self.trigger(&("root", id).into())).map(|b| b.focus.clone())
    }

    pub(crate) fn root_menu_source(&self) -> Option<shell::BarButton> {
        match &self.history.first()?.id {
            ElementId::NamedInteger(name, i) if name == "root-menu" => Some(shell::BarButton::Library(*i as usize)),
            _ => None,
        }
    }

    pub(crate) fn focused_option_index(&self, w: &Window) -> Option<usize> {
        let button = self.options().active(w)?;
        match &button.id {
            ElementId::NamedInteger(name, i) if name == "option" => Some(*i as usize),
            _ => None,
        }
    }

    pub(crate) fn visible_option_index(&self, w: &Window) -> Option<usize> {
        let button = self.options().active(w)?;
        if !self.focus_visible(&button.focus, w) { return None; }
        self.focused_option_index(w)
    }

    pub(crate) fn focused_quote_pair(&self, w: &Window) -> Option<usize> {
        let button = self.options().active(w)?;
        match &button.id {
            ElementId::NamedInteger(name, i) if name == "symbol-pair" && self.focus_visible(&button.focus, w) => Some(*i as usize),
            _ => None,
        }
    }

    pub(crate) fn support_focus(&self, w: &Window) -> Option<usize> {
        let button = self.groups[Area::Footer as usize].active(w)?;
        match &button.id {
            ElementId::NamedInteger(name, i) if name == "support" => Some(*i as usize),
            _ => None,
        }
    }

    pub(crate) fn focus_visible(&self, focus: &FocusHandle, w: &Window) -> bool {
        focus.is_focused(w) && (w.last_input_was_keyboard()
            || self.keyboard_focus.as_ref().is_some_and(|saved| saved == focus))
    }

    pub(crate) fn goal_button(&self, w: &Window) -> bool {
        self.active(w).is_some_and(|b| matches!(b.name(), "goal-cancel" | "goal-save"))
    }

    pub(crate) fn dashboard_focus(&self, w: &Window) -> Option<ElementId> {
        let active = self.groups[Area::Toolbar as usize].active(w)?;
        // ReadingDashboard engages the jacket on focus, even when a
        // pointer opened the preview. The other effects use :focus-visible.
        (active.name() == "rec-book" || w.last_input_was_keyboard()
            || self.keyboard_focus.as_ref().is_some_and(|f| f == &active.focus)).then(|| active.id.clone())
    }

    pub(crate) fn page_focus(&self, w: &Window) -> Option<ElementId> {
        self.groups[Area::Toolbar as usize].active(w).map(|b| b.id.clone())
    }

    pub(crate) fn image_item(&self, w: &Window) -> Option<(bool, usize, Point<Pixels>)> {
        let b = self.active(w)?;
        let ElementId::NamedInteger(name, slot) = &b.id else { return None; };
        let author = match name.as_ref() {
            "author-result" => true,
            "art-card" => false,
            _ => return None,
        };
        Some((author, *slot as usize, b.bounds.get()?.center()))
    }

    pub(crate) fn metadata_header_focused(&self, w: &Window) -> bool {
        self.active(w).is_some_and(|button| matches!(button.name(), "meta-select-all" | "meta-fold-all"))
    }

    pub(crate) fn metadata_input_focused(&self, w: &Window) -> bool {
        self.active(w).is_some_and(|button| button.metadata_checkbox()
            || matches!(button.name(), "meta-pick" | "meta-sources" | "meta-art-images"))
    }

    pub(crate) fn metadata_settings_focused(&self, w: &Window) -> bool {
        self.active(w).is_some_and(|button| button.name() == "meta-settings")
    }

    pub(crate) fn profile_focused(&self, w: &Window) -> bool {
        self.active(w).is_some_and(|button| matches!(button.name(),
            "author-avatar" | "edit-author" | "author-clear" | "author-restore" | "author-reference" | "photo-reference"))
    }

    pub(crate) fn recommendation_checkbox(&self, w: &Window) -> bool {
        self.options().active(w).is_some_and(Button::recommendation_checkbox)
    }

    fn active(&self,w:&Window) -> Option<&Button> {
        self.groups.iter().find_map(|g|g.active(w))
    }

    fn show_option(&self, edge:Edge, w:&mut Window, cx:&mut Context<Desk>) {
        let options=self.options();
        options.focus(edge,w,cx);
        self.reveal_focus(w, cx);
        cx.notify();
    }
}

impl Desk {
    pub(crate) fn palette_anchor(&self) -> Option<Bounds<Pixels>> {
        self.keys.groups[Area::Header as usize].entries.iter()
            .find(|b| b.id == ElementId::from(("toolbar", 1usize)))?.bounds.get()
    }

    // The embedded guide has its own ordered actions, between the two bars.
    // Only the modal guide wraps at the first and last action.
    fn guide_neighbor(&self, before: bool) -> Option<&Button> {
        if before {
            self.keys.groups[Area::Header as usize].entries.iter().rev().find(|b| b.present())
        } else {
            self.keys.groups[Area::Footer as usize].entries.iter().find(|b| b.present())
        }
    }

    pub(crate) fn focus_beside_guide(&self, before: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.guide_neighbor(before).map_or(&self.focus, |b| &b.focus).focus(w, cx);
    }

    pub(crate) fn focus_header_tab(&self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let header = &self.keys.groups[Area::Header as usize];
        let tab = header.entries.iter().find(|b| b.id == ElementId::from(("tabs", index)));
        tab.map_or(&self.focus, |b| &b.focus).focus(w, cx);
    }

    pub(crate) fn focus_palette_button(&self, w: &mut Window, cx: &mut Context<Self>) {
        let toolbar = &self.keys.groups[Area::Header as usize];
        let button = toolbar.entries.iter().find(|b| b.id == ElementId::from(("toolbar", 1usize)));
        button.map_or(&self.focus, |b| &b.focus).focus(w, cx);
    }

    pub(crate) fn close_commands(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // Cmd/Ctrl+K opens the dialog without invoking the toolbar button.
        // All dismissal paths return to the same trigger as a pointer click.
        self.menu = Menu::None;
        self.keys.history.clear();
        let toolbar = &self.keys.groups[Area::Header as usize];
        let button = toolbar.entries.iter().find(|b| b.name() == "menu");
        button.map_or(&self.focus, |b| &b.focus).focus(w, cx);
        cx.notify();
    }

    pub(crate) fn focus_item_scale(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let slider = self.keys.groups[Area::ShelfStatus as usize].entries.iter().find(|b| b.name() == "item-scale")?;
        slider.focus.focus(w, cx);
        slider.bounds.get()
    }

    pub(crate) fn item_scale_focused(&self, w: &Window) -> bool {
        self.keys.groups[Area::ShelfStatus as usize].active(w).is_some_and(|b| b.name() == "item-scale")
    }

    pub(crate) fn control_center(&self, area: Area, id: impl Into<ElementId>) -> Point<Pixels> {
        let id = id.into();
        self.keys.groups[area as usize].entries.iter().find(|b| b.id == id)
            .and_then(|b| b.bounds.get()).expect("visible control").center()
    }

    pub(crate) fn open_toolbar_menu(&mut self, id: impl Into<ElementId>, menu: Menu, scroll: &ScrollHandle,
        w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::None { return; }
        let id = id.into();
        let Some(button) = self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.id == id).cloned() else { return; };
        if let Some(mut rect) = button.bounds.get() {
            rect.origin.y += reveal(scroll, rect);
            button.bounds.set(Some(rect));
        }
        self.invoke_control(&button, Some(Edge::Selected), &move |s, w, cx| s.pop(menu, w, cx), w, cx);
    }

    pub(crate) fn sharing_target(&self, w: &Window) -> Option<(&str, Bounds<Pixels>)> {
        let item = self.keys.groups[Area::SharingDialog as usize].active(w)?;
        Some((item.name(), item.bounds.get()?))
    }

    pub(crate) fn option_target(&self, w: &Window) -> Option<(&str, Bounds<Pixels>)> {
        let item = self.keys.options().active(w)?;
        Some((item.name(), item.bounds.get()?))
    }

    pub(crate) fn focused_cleaner_row(&self, w: &Window) -> Option<(usize, usize)> {
        let dialog = self.menu == Menu::TxtFind;
        let area = if dialog { Area::Options } else { Area::Toolbar };
        self.keys.groups[area as usize].active(w)?.cleaner_search_row(dialog)
    }

    pub(crate) fn toolbar_target(&self, w: &Window) -> Option<(&str, Bounds<Pixels>)> {
        let item = self.keys.groups[Area::Toolbar as usize].active(w)?;
        Some((item.name(), item.bounds.get()?))
    }

    pub(crate) fn focus_metadata_select(&mut self, index: usize, advance: Option<bool>, w: &mut Window, cx: &mut Context<Self>) {
        let controls = &self.keys.groups[Area::Toolbar as usize];
        let Some(item) = controls.entries.iter().find(|b| b.id == ElementId::from(("meta-pick", index))) else { return; };
        item.focus.focus(w,cx);
        if let Some(reverse) = advance {
            if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
            let target = controls.active(w).map(|b| (b.id.clone(), b.bounds.get()));
            self.metadata_tab(target, w, cx);
        }
        cx.notify();
    }

    pub(crate) fn controls<T>(&mut self, area:Area, draw:impl FnOnce(&mut Self)->T) -> T {
        let mut group=std::mem::take(&mut self.keys.groups[area as usize]);
        // GPUI retains the pointer tooltip while the cursor stays inside its
        // original bounds, even when a popup has covered the trigger.
        let pointer_hints = if self.lifting() {
            false
        } else if self.service_overlay_visible() {
            matches!(area, Area::SharingDialog)
        } else {
            self.menu == Menu::None || self.keys.pointer_context || matches!(area, Area::Options | Area::Parent)
        };
        let owner = match area {
            Area::ContextQueries => Menu::Search,
            Area::Parent => self.parent_menu().map_or(self.menu, |p| p.menu),
            _ => self.menu,
        };
        let view=group.render(self.c.accent,pointer_hints,self.keys.keyboard_focus.clone(),owner,||draw(self));
        self.keys.groups[area as usize]=group;
        view
    }

    pub(crate) fn control_hint(&self,w:&Window)->Option<Anchored> {
        let shelf_hint = self.keys.pointer_context && self.keys.active(w).is_some_and(|b| self.keys.focus_visible(&b.focus, w));
        if !(w.last_input_was_keyboard() || shelf_hint) || self.work_busy() || self.exit.active() || self.saving_catalog || self.lifting() {return None;}
        if matches!(self.menu, Menu::Recommendations | Menu::Redraw | Menu::Search | Menu::Address) { return None; }
        if self.menu == Menu::Palette && self.focus.is_focused(w) && self.keys.hints.allows(&self.focus) {
            return self.appearance_hint(w);
        }
        if self.support_in_guide() && self.focus.is_focused(w) && self.keys.hints.allows(&self.focus) {
            return self.guide_support_hint(w);
        }
        if self.menu == Menu::None && let Some((focus, bounds)) = self.epub_remove_hint(w)
            && self.keys.hints.allows(focus) {
            return Some(placed_tooltip(bounds, interface::tr("목록에서 제거").into(), self.c, w));
        }
        if self.menu.tool_select() {
            let trigger = &self.keys.history.last()?.id;
            let button = self.keys.trigger(trigger)
                .filter(|b| matches!(b.name(), "write-picker" | "chapter-indent"))?;
            return Some(placed_tooltip(button.bounds.get()?, button.explanation()?, self.c, w));
        }
        let button=if self.menu==Menu::None || shelf_hint {self.keys.active(w)} else {self.keys.options().active(w)}?;
        if !self.keys.hints.allows(&button.focus) || (button.name() == "close"
            && (self.menu.collection_dialog() || matches!(self.menu, Menu::Columns | Menu::SaveLayout | Menu::Index | Menu::Genres | Menu::MoveFiles | Menu::Rename | Menu::MissingVolumes))) {
            return None;
        }
        if matches!(button.name(), "tag-remove-value" | "tag-existing" | "tag-example" | "tag-token") { return None; }
        let bounds=button.bounds.get()?;
        let hint=button.explanation()?;
        Some(placed_tooltip(bounds,hint,self.c,w))
    }

    pub(crate) fn press_inline_input(&mut self, field: Entity<TextInput>, down: MouseDownEvent,
        w: &mut Window, cx: &mut Context<Self>) {
        if !field.focus_handle(cx).is_focused(w) { return; }
        // A searchable picker selects its caption for immediate replacement.
        // Its first drag still needs the anchor under the mouse.
        self.keys.input_press = Some(field.update(cx, |input, cx| {
            if self.menu != Menu::MetaPick { input.move_to(0, w, cx); }
            input.defer_selection(down)
        }));
    }

    pub(crate) fn release_inline_input(&mut self, position: Point<Pixels>) {
        if let Some(press) = self.keys.input_press.take() {
            press.released.set(Some(position));
        }
    }

    fn invoke_control(&mut self,button:&Button,edge:Option<Edge>,action:&buttons::Action,w:&mut Window,cx:&mut Context<Self>) {
        if self.exit.active() || self.work_busy() || self.saving_catalog {return;}
        if (edge.is_none() || self.keys.pointer_context && matches!(edge, Some(Edge::Selected)))
            && self.toggle_flyout(button, w, cx) { return; }
        if self.keys.pointer_context && edge.is_some() && self.keys.focused(w) {
            self.close_pointer_context();
        }
        self.activate_parent(button);
        let menu=self.menu;
        let mut bounds = button.bounds.get();
        let origin = if menu.context_parent() && let Some(frame) = self.keys.context_bounds.get() {
            let target = self.popup_transition.parent_frame(menu, frame, px(self.width - 8.));
            if let Some(row) = &mut bounds {
                row.origin += target.origin - frame.origin;
                row.size.width += target.size.width - frame.size.width;
            }
            target.origin
        } else { self.popup_origin };
        let route=self.browser.route;
        let tab=self.work.tab;
        let editor_tab = matches!(&button.id,
            ElementId::NamedInteger(name, 0 | 1 | 5) if name == "writer-mode")
            || matches!(button.name(), "writer-source" | "writer-panel" | "write-focus");
        if editor_tab { button.focus.focus(w, cx); }
        action(self,w,cx);
        if menu == Menu::None && matches!(button.name(), "actions" | "side-actions" | "root-menu")
            && matches!(self.menu, Menu::Context(_) | Menu::FolderContext(_, false) | Menu::Collection(_) | Menu::Root(_)) {
            // A shelf or library command menu leaves Tab on its opening button.
            self.keys.pointer_context = true;
            button.focus.focus(w, cx);
        }
        let mouse=edge.is_none();
        // Navigating rebuilds the shelf but leaves these controls mounted.
        // Continue Tab from the originating button, including after a click.
        let list_navigation = button.name() == "nav" && self.work.folder() && self.menu == Menu::None
            && matches!(route, Route::Collection(_) | Route::Folder(_));
        let file_action = self.queue_tool_open() && matches!(button.name(), "work-btn" | "work-add-dir" | "work-add-file");
        let navigation = editor_tab || file_action || button.writer_checkbox() || list_navigation && matches!(self.browser.route, Route::Collection(_))
            || matches!(button.name(), "brand-home" | "tabs" | "panel" | "section" | "shortcut" | "root" | "folders-tools" | "view" | "column-sort" | "archive-skipped"
            | "first-item" | "last-item" | "select-all" | "toggle-side" | "detail"
            | "author-grid" | "author-list" | "rename-step" | "archive-batch" | "archive-all" | "detail-handle" | "section-toggle" | "clear-list" | "sharing-switch"
            | "network-list" | "readive-address" | "network-help" | "show-password" | "https" | "copy-link" | "direct-tip" | "send-history" | "send-devices"
            | "send-files" | "send-include" | "send-roots" | "send-large"
            | "tag-scope-help" | "tag-issues" | "tag-auto" | "tag-backup" | "tag-path" | "tag-existing" | "tag-example" | "tag-remove-value"
            | "meta-select-all" | "meta-fold-all" | "meta-exact" | "meta-tab" | "meta-action" | "meta-number" | "meta-copy" | "meta-empty" | "meta-choice" | "meta-all" | "meta-auto"
            | "meta-art-select" | "meta-art-save"
            | "write-add" | "writer-import-assets" | "book-import-image" | "book-import-font" | "book-preset"
            | "proof-theme" | "proof-rotate" | "proof-turn");
        let dashboard = self.work.folder() && self.browser.route == Route::Dashboard
            && (button.recommendation() || matches!(button.name(), "shelf-move"));
        let news = matches!(button.name(), "guide" | "version") && self.release_news_visible();
        if button.name() == "rename-step" {
            self.keys.rename_step_return = Some(button.focus.clone());
        }
        if let ElementId::NamedInteger(name, index) = &button.id && name == "meta-prev" {
            self.focus_metadata_volume(*index != 0, &button.focus, w, cx);
        } else if button.name() == "fav" && self.menu == Menu::None {
            // Saving temporarily disables the star in FolderPathBar. It loses
            // focus, so a second Enter must not toggle the registration again.
            let position = cx.focus_handle().tab_stop(true);
            position.focus(w, cx);
            self.keys.favorite_return = Some((position, !mouse));
        } else if list_navigation && matches!(self.browser.route, Route::Collections | Route::Favorites) {
            // Once the navigation button disappears, Tab continues just after the list.
            let position = cx.focus_handle().tab_stop(true);
            position.focus(w, cx);
            self.keys.shelf_return = Some(position);
        } else if (navigation || news || dashboard && self.menu == menu && self.browser.route == route) && self.menu == Menu::None
            || self.menu == Menu::Columns && menu == self.menu && button.name() == "toggle-column" {
            button.focus.focus(w,cx);
        } else if mouse && self.menu==Menu::None && button.focus.is_focused(w) && !button.journey() && !matches!(button.name(), "rename-keep" | "writer-toggle") {
            self.focus.focus(w,cx);
        }
        if self.menu!=menu {
            let unpinned = matches!(menu, Menu::FolderContext(_, false)) && route == Route::Favorites
                && button.id == ElementId::from(("option", 1usize));
            if mouse && self.keys.pointer_context && (matches!(menu, Menu::Collection(_)) || unpinned)
                && self.keys.options().entries.iter().any(|item| item.focus == button.focus) {
                self.keys.context_position = Some(button.focus.clone());
            }
            if self.menu==Menu::None {
                if (!mouse || menu.toolbar_dropdown() || menu.tool_select() || menu == Menu::LibraryDisplay || button.name()=="close") && self.work.tab==tab && route==self.browser.route && (self.focus.is_focused(w) || button.focus.is_focused(w)) {
                    self.restore_control(matches!(button.name(),"close"|"cancel-details"|"cancel-layout"),w,cx);
                }
                if self.menu==Menu::None {self.keys.history.clear();}
            } else {
                // The two selectors and the index button share the search
                // field's bounds. They replace its history, not a submenu.
                let menu = if menu == Menu::Search && matches!(button.name(), "search-scope" | "search-db") {
                    Menu::None
                } else { menu };
                if menu==Menu::None {self.keys.history.clear();}
                if self.menu.dropdown() {
                    self.keys.edge = if self.menu.tool_select() {
                        self.keys.select_prefix = None;
                        self.keys.select_highlights.get_mut().clear();
                        self.keys.select_search = Default::default();
                        Edge::Selected
                    } else { edge.unwrap_or_default() };
                    if let Some(bounds)=button.bounds.get() {
                        self.popup_origin=point(bounds.left()+px(10.),bounds.bottom()-px(10.));
                    }
                }
                if menu.shelf_popup() && self.menu.common_dialog() {
                    // A command consumes the context menu and its flyouts. Keep the
                    // originating shelf control so closing the dialog can restore focus.
                    self.keys.history.retain(|back| !back.previous.shelf_popup());
                } else if self.keys.history.last().is_some_and(|back|back.previous==self.menu) {
                    self.keys.history.pop();
                } else if menu==Menu::None || menu==Menu::Columns || menu==Menu::MetaSearch || (menu.dropdown() && self.menu != Menu::MetaSearch && (self.menu.dropdown() ||
                    self.menu.common_dialog() && !menu.browse_dropdown())) ||
                    (matches!(menu,Menu::Book(_)) && matches!(self.menu,Menu::Context(_)|Menu::DetailActions(_)|Menu::EditBook(_))) {
                    self.keys.history.push(Back {id:button.id.clone(),bounds,previous:menu,origin,
                        pointer_flyout: mouse && self.menu.flyout(), scroll:self.keys.scroll.clone()});
                }
            }
        }
        cx.notify();
    }

    // Tabs are measured before the brand, but the home button is first in the window.
    fn header_home(&self) -> Option<&Button> {
        self.keys.groups[Area::Header as usize].entries.iter()
            .find(|b| b.name() == "brand-home" && b.present())
    }

    /// The sidebar display menus follow the footer in the tab order.
    pub(crate) fn leave_display_menu(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        self.drag = None;
        self.keys.history.clear();
        if reverse {
            self.keys.groups[Area::Footer as usize].focus(Edge::Last, w, cx);
        } else {
            self.header_home().map_or(&self.focus, |b| &b.focus).focus(w, cx);
        }
        cx.notify();
    }

    fn focused_results(&self, w: &Window) -> Option<(ScrollHandle, Bounds<Pixels>)> {
        let button = self.keys.options().active(w)?;
        let preview = match button.name() {
            "api-hit" => false,
            "api-tag" | "api-view" | "translate-selection" | "preview-api-image" => true,
            _ => return None,
        };
        Some((self.metadata_results_scroll(preview), button.bounds.get()?))
    }

    pub(crate) fn result_option_index(&self, name: &str, w: &Window) -> Option<usize> {
        let button = self.keys.options().active(w)?;
        if let ElementId::NamedInteger(key, index) = &button.id && key.as_ref() == name {
            Some(*index as usize)
        } else { None }
    }

    pub(crate) fn result_button_focused(&self, name:&str, w:&Window)->bool {
        self.keys.options().active(w).is_some_and(|v|v.name()==name)
    }

    pub(crate) fn restore_result_focus(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.keys.history.last().is_some_and(|last| last.previous == Menu::MetaSearch) {
            self.restore_control(true,w,cx);
        }
    }

    pub(crate) fn restore_control(&mut self,one:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(back)=(if one {self.keys.history.pop()} else {self.keys.history.drain(..).next()}) else {
            self.focus.focus(w,cx);
            return;
        };
        self.popup_origin=back.origin;
        self.menu=back.previous;
        if back.previous.dropdown() { self.keys.resume_scroll = Some(back.scroll); }
        if self.keys.pointer_context && self.menu.context_parent() { return; }
        if self.menu==Menu::None {
            let target = self.keys.trigger(&back.id);
            target.map_or(&self.focus,|b|&b.focus).focus(w,cx);
        } else {
            self.focus.focus(w,cx);
            let menu=self.menu;
            cx.on_next_frame(w,move|s,w,cx| {
                if s.menu==menu && let Some(button)=s.keys.options().entries.iter().find(|b| b.id==back.id) {
                    button.focus.focus(w,cx);
                    if menu != Menu::MetaSearch { s.keys.show_option(Edge::Selected,w,cx); }
                }
            });
        }
    }

    // Dialogs and panes that share the workspace focus handle keep their
    // own active item. Pointer movement alone must not clear its outline.
    pub(crate) fn workspace_focus_visible(&self) -> bool {
        self.keys.keyboard_focus.as_ref().is_some_and(|saved| saved == &self.focus)
    }

    pub(crate) fn close_displaced_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let restore = (self.menu.toolbar_dropdown() || self.menu == Menu::ArchivePattern)
            && self.keys.options().active(w).is_some();
        self.menu = Menu::None;
        self.drag = None;
        if restore { self.restore_control(false, w, cx); } else { self.focus.focus(w, cx); }
    }

    pub(crate) fn control_frame(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        // A pointer click on the already outlined edit button leaves the
        // keyboard ring on the radio button that receives focus on open.
        let rating_outline = matches!(self.menu, Menu::Rating(_)) && self.keys.shown != Some(self.menu)
            && self.keys.trigger(&"detail-rating".into()).is_some_and(|button|
                self.keys.keyboard_focus.as_ref().is_some_and(|last| last == &button.focus));
        remember_focus(&mut self.keys.keyboard_focus, w, cx);
        if !self.work.folder() || self.browser.groups.is_empty() || !self.browser.route.browse_filters() {
            self.keys.groups[Area::Sections as usize] = Group::default();
        }
        if !self.in_studio() { self.keys.groups[Area::ChapterTools as usize] = Group::default(); }
        if !self.service_overlay_visible() { self.keys.groups[Area::SharingDialog as usize] = Group::default(); }
        if !self.work.folder() || self.browser.route==Route::Dashboard ||
            (self.browser.route==Route::Notes && self.notebook.feed) {
            let page = self.work.folder() && matches!(self.browser.route, Route::Dashboard | Route::Notes);
            if !page && !self.release_news_visible() && !self.catalog_open() && !self.tool_welcome_open() && !self.cleaning_text() && !self.queue_tool_open() && !self.in_studio() && !matches!(self.work.tab, work::Tab::Organizer | work::Tab::Renamer | work::Tab::Metadata | work::Tab::Sharing) {
                self.keys.groups[Area::Toolbar as usize]=Group::default();
            }
            self.keys.groups[Area::Details as usize]=Group::default();
            self.keys.groups[Area::ShelfStatus as usize]=Group::default();
        }
        if !self.work.folder() || !self.sidebar_open {
            self.keys.groups[Area::Sidebar as usize] = Group::default();
        }
        if self.menu == Menu::None && self.work.tab == work::Tab::Releases && self.keys.focused(w) {
            self.clear_guide_highlight();
        }
        self.catalog_frame(w,cx);
        // Plain toolbar selects close on outside scrolling. Titled list menus
        // stay open when applying a filter scrolls the results underneath.
        if self.menu.dismiss_on_scroll() {
            // GPUI applies the raw wheel delta first and clamps it in prepaint.
            // Compare only the movement that will actually reach the viewport.
            let bounded = |scroll: &ScrollHandle| {
                let offset = scroll.offset();
                let max = scroll.max_offset();
                point(offset.x.clamp(-max.x.max(px(0.)), px(0.)), offset.y.clamp(-max.y.max(px(0.)), px(0.)))
            };
            let offsets = if self.menu == Menu::ArchivePattern {
                let mut archive = [Point::default(); 8];
                for (slot, index) in [79, 20, 21].into_iter().enumerate() {
                    archive[slot] = bounded(&self.archive_scroll(index));
                }
                archive
            } else {
                [
                    bounded(&self.sidebar_scroll), bounded(&self.libs_scroll),
                    bounded(&self.tree_scroll.0.borrow().base_handle), bounded(&self.home_scroll),
                    bounded(&self.grid_scroll.0.borrow().base_handle), bounded(&self.detail_scroll),
                    bounded(&self.author_directory_scroll()), point(px(self.table.offset), px(0.)),
                ]
            };
            let previous = self.keys.display_offsets.replace(offsets);
            if self.keys.shown == Some(self.menu) && previous.is_some_and(|last| last != offsets) {
                self.close_displaced_menu(w, cx);
            }
        } else {
            self.keys.display_offsets = None;
        }
        // The provider list stays in the results dialog's focus scope.
        if self.menu == Menu::MetaSources && self.keys.shown == Some(Menu::MetaSearch) { return; }
        // The book dialog stays mounted under its zoomed cover. Keep its
        // scroll position and focus handles so the return target is stable.
        if self.menu == Menu::Cover && self.preview.book_dialog().is_some() { return; }
        if self.keys.shown==Some(self.menu) {
            // Move focus before GPUI drops a disabled or replaced index action.
            // With no rendered focus handle even Escape would miss the dialog.
            if self.menu == Menu::Index && !self.exit.active()
                && self.keys.options().active(w).is_some_and(|button| match button.name() {
                    "stop-index" => !self.find.index.busy(),
                    "index-refresh" | "update-index" | "rebuild-index" | "clear-index" => self.find.index.waiting(),
                    _ => false,
                }) {
                self.focus_popup_option("close", w, cx);
            }
            // Excluding an item or fetching a portrait can disable the focused control.
            if self.menu == Menu::Recommendations && !self.exit.active() && !self.keys.dialog_focused(w)
                && self.keys.dialog.as_ref().is_some_and(|dialog| !dialog.contains(w, cx)) {
                self.focus_popup_option("close-daily", w, cx);
            }
            if (matches!(self.menu, Menu::AuthorEdit(_)) || self.menu.collection_dialog() && !self.keys.dialog_focused(w))
                && !self.exit.active() && !self.saving_catalog
                && self.keys.dialog.as_ref().is_some_and(|dialog| !dialog.contains(w, cx)) {
                self.focus_popup_option("close", w, cx);
            }
            return;
        }
        let menu=self.menu;
        if menu==Menu::None && (self.keys.options().active(w).is_some() || self.keys.dialog_focused(w) ||
            self.keys.dialog.as_ref().is_some_and(|d|d.contains(w,cx))) {
            self.focus.focus(w,cx);
        }
        // The main context menu precedes the footer in the document.
        // Keep that position after the focused command has disappeared.
        if menu == Menu::None {
            if let Some(position) = &self.keys.context_position { position.focus(w, cx); }
        } else if menu != Menu::NewCollection || !matches!(self.keys.shown, Some(Menu::Collection(_))) {
            self.keys.context_position = None;
        }
        let nested_layout = matches!(menu, Menu::SaveLayout | Menu::RemoveLayout) && self.keys.opened_by_layout_editor()
            || menu == Menu::Columns && matches!(self.keys.shown, Some(Menu::SaveLayout | Menu::RemoveLayout));
        if self.keys.pointer_context && self.keys.shown.is_some_and(|last|
            last.context_parent() && menu.flyout() || last.flyout() && menu.context_parent()) {
            // The parent is redrawn in the other layer while a flyout is open.
            self.keys.groups.swap(Area::Parent as usize, Area::Options as usize);
        }
        if self.keys.pointer_context && menu.context_parent() && !self.keys.shown.is_some_and(Menu::flyout) {
            // A tall menu can be clamped under the pointer without a mouse move.
            cx.on_next_frame(w, move |s, w, cx| {
                if s.menu == menu && s.keys.pointer_context && !w.last_input_was_keyboard() {
                    s.open_pointed_branch(w, cx);
                }
            });
        }
        self.keys.shown=Some(menu);
        if !menu.shelf_popup() && menu != Menu::ArchiveSource || matches!(menu, Menu::DetailActions(_)) {
            self.keys.pointer_context = false;
            self.keys.context_queries = None;
        }
        self.keys.scroll=self.keys.resume_scroll.take().unwrap_or_default();
        self.keys.close_flyout = None;
        if !menu.context_parent() { self.keys.closed_trigger = None; }
        if !menu.flyout() { self.keys.groups[Area::Parent as usize] = Group::default(); }
        if !nested_layout {
            self.keys.inner=ScrollHandle::new();
        }
        self.keys.dialog=(menu.common_dialog() || menu == Menu::Writer).then(||dialog::Dialog::new(cx));
        if menu==Menu::None {self.keys.history.clear();}
        if !menu.common_dialog() && !menu.dropdown() && menu!=Menu::Search {
            self.keys.groups[Area::Options as usize]=Group::default();
        }
        let edge=std::mem::take(&mut self.keys.edge);
        if menu.common_dialog() {
            cx.on_next_frame(w,move|s,w,cx| {
                if s.menu==menu && !s.work_busy() && !s.saving_catalog && !s.exit.active()
                    && let Some(dialog)=&s.keys.dialog && !dialog.contains(w,cx) {
                    if menu == Menu::MetaSearch {
                        s.keys.focus_dialog_root(w,cx);
                    } else if menu == Menu::MoveFiles && s.move_destination_visible() {
                        s.focus_popup_option("move-destination", w, cx);
                    } else if matches!(menu, Menu::Rating(_)) {
                        s.focus_popup_option("rating-value", w, cx);
                        if rating_outline {
                            s.keys.keyboard_focus = w.focused(cx).map(|f| f.downgrade());
                        }
                    } else if matches!(menu, Menu::Scan(..)) {
                        s.focus_popup_option(("choose-index", 1usize), w, cx);
                    } else if menu == Menu::ToolReceive {
                        s.focus_popup_option("tool-append", w, cx);
                    } else if menu == Menu::WorkReport {
                        s.focus_popup_option("work-report-ok", w, cx);
                    } else if menu == Menu::ArchiveConfirm {
                        let valid = s.keys.options().entries.iter().any(|b| b.name() == "archive-confirm-run");
                        s.focus_popup_option(if valid { "archive-confirm-run" } else { "archive-cancel" }, w, cx);
                    } else if menu == Menu::ClearHistory {
                        s.focus_popup_option("history-no", w, cx);
                    } else if menu == Menu::DeleteFiles {
                        s.focus_popup_option("delete-cancel", w, cx);
                    } else if matches!(menu, Menu::ReplaceLayout | Menu::RemoveLayout) {
                        s.focus_popup_option("cancel-layout", w, cx);
                    } else if matches!(menu,Menu::MetaReset | Menu::MetaRemove(_) | Menu::TxtConfirm | Menu::DeleteNote(_))
                        && let Some(cancel) = s.keys.options().entries.iter().find(|b| matches!(b.name(), "meta-close" | "txt-cancel" | "note-cancel")) {
                        cancel.focus.focus(w,cx);
                    } else {
                        dialog.step(false,w,cx);
                    }
                    cx.notify();
                }
            });
        } else if menu.dropdown() && !self.keys.pointer_context {
            cx.on_next_frame(w,move |s,w,cx| {
                if s.menu==menu && menu == Menu::NoteFilter(notes::Kind::Book) {
                    s.focus_note_query(w, cx);
                } else if s.menu == menu && menu.organizer_dropdown() && let Some(trigger) = s.keys.organizer_trigger() {
                    trigger.focus.focus(w, cx);
                    cx.notify();
                } else if s.menu==menu && s.keys.options().active(w).is_none() {
                    s.keys.show_option(edge,w,cx);
                }
            });
        }
    }

    pub(crate) fn focus_book_day(&self, day: u32, w: &mut Window, cx: &mut Context<Self>) {
        self.focus_popup_option(("book-day", day as usize), w, cx);
    }

    pub(crate) fn focus_popup_option(&self, id: impl Into<ElementId>, w: &mut Window, cx: &mut Context<Self>) {
        let id = id.into();
        if let Some(entry) = self.keys.options().entries.iter().find(|b| b.id == id) {
            entry.focus.focus(w, cx);
            self.keys.reveal_focus(w, cx);
            cx.notify();
        }
    }

    fn focused_tag_list(&self, w: &Window) -> Option<(&ScrollHandle, Bounds<Pixels>)> {
        let button = self.keys.options().active(w)?;
        let list = match button.name() {
            "tag-category" => 0,
            "choose-tag" | "tag-more" => 1,
            "unpick-tag" => 2,
            _ => return None,
        };
        Some((&self.find.tags.scroll[list], button.bounds.get()?))
    }

    pub(crate) fn control_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if e.prefer_character_input || self.exit.active() {return false;}
        let key=e.keystroke.key.as_str();
        let mods=e.keystroke.modifiers;
        let plain=!mods.control && !mods.platform && !mods.alt;
        if plain && !mods.shift && self.organizer_scroll_key(key, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if matches!(self.menu, Menu::MoveFiles | Menu::Rename) && self.file_select_key(e, w, cx)
            || self.menu == Menu::Columns && self.layout_select_key(e, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if plain && !mods.shift && self.author_cursor_key(key, e.is_held, w, cx) {
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.menu == Menu::None && plain && self.skipped_key(key, w, cx) {
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.menu == Menu::None && plain {
            let handled = match self.keys.groups[Area::Footer as usize].active(w).map(Button::name) {
                Some("mini-seek") => self.mini_key(key),
                // This status is focusable for its tooltip. Enter must not submit the current tab.
                Some("active-servers") => matches!(key, "enter" | "space"),
                _ => false,
            };
            if handled {
                cx.stop_propagation();
                return true;
            }
        }
        if matches!(self.menu, Menu::AuthorEdit(_)) && !mods.control && !mods.platform {
            let active = self.keys.options().active(w).map(Button::name);
            if self.author_navigation(e, active == Some("author-tab"), active == Some("author-source"), w, cx) {
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
                return true;
            }
        }
        if matches!(self.menu, Menu::Rating(_)) && !matches!(key, "tab" | "escape") {
            let stars = self.keys.options().active(w).is_some_and(|b| b.name() == "rating-value");
            // Radio arrows change the rating. On either button they scroll the form.
            if plain && !mods.shift && !self.saving_catalog && (!stars || !matches!(key, "up" | "down"))
                && Self::scroll_area_key(&self.keys.scroll, key, w, cx) {
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if !plain || !stars {
                cx.stop_propagation();
                return true;
            }
        }
        if self.menu == Menu::MetaSearch && plain && !mods.shift
            && matches!(key, "home" | "end" | "pageup" | "pagedown")
            && let Some((scroll, _)) = self.focused_results(w) {
            Self::scroll_area_key(&scroll, key, w, cx);
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.menu.common_dialog() || self.writer_tab_dialog() {
            if self.menu == Menu::Recommendations && plain && !mods.shift && !self.daily.loading()
                && self.daily_scroll_key(self.keys.options().active(w).map(Button::name), key, w, cx) {
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if self.menu == Menu::WorkReport && plain && Self::scroll_area_key(&self.keys.inner, key, w, cx) {
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if self.menu == Menu::PickCollection && plain && matches!(key, "up" | "down" | "left" | "right")
                && let Some(index) = self.result_option_index("pick-list", w)
                && index < self.lib.collections.len() {
                let count = self.lib.collections.len();
                let next = if matches!(key, "up" | "left") { index + count - 1 } else { index + 1 };
                self.select_collection(next % count, w, cx);
                cx.stop_propagation();
                return true;
            }
            if self.menu == Menu::Genres && plain && !mods.shift
                && let Some((scroll, _)) = self.focused_tag_list(w)
                && Self::scroll_area_key(scroll, key, w, cx) {
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if self.menu == Menu::MissingVolumes && plain && !mods.shift
                && self.keys.options().active(w).is_some_and(|b| matches!(b.name(), "gap-expand" | "gap-folder"))
                && Self::scroll_area_key(&self.keys.scroll, key, w, cx) {
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if self.menu == Menu::MoveFiles && plain {
                let control = self.keys.options().active(w).map(|b| b.name());
                let select = control == Some("move-destination");
                let preview = control == Some("move-preview");
                let scroll_key = match key {
                    "space" if preview => Some(if mods.shift { "pageup" } else { "pagedown" }),
                    "up" | "down" if preview && !mods.shift => Some(key),
                    "pageup" | "pagedown" | "home" | "end" if !select && !mods.shift => Some(key),
                    _ => None,
                };
                if self.move_control_key(key, e.is_held, w, cx)
                    || scroll_key.is_some_and(|key| self.move_preview_scroll()
                        .is_some_and(|scroll| Self::scroll_area_key(&scroll, key, w, cx))) {
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
            }
            if self.menu == Menu::Rename && plain {
                let control = self.keys.options().active(w).map(|button| button.name());
                if control == Some("name-preview") && !mods.shift && matches!(key, "left" | "right") {
                    self.files.scroll_rename_columns(key == "right");
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
                let scroll_key = match key {
                    "space" if control == Some("name-preview") => Some(if mods.shift { "pageup" } else { "pagedown" }),
                    "up" | "down" | "pageup" | "pagedown" | "home" | "end"
                        if control == Some("name-preview") && !mods.shift => Some(key),
                    _ => None,
                };
                if self.rename_control_key(key, w, cx)
                    || scroll_key.is_some_and(|key| Self::scroll_area_key(&self.files.rename_scroll(), key, w, cx)) {
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
            }
            if self.menu == Menu::Columns && plain && matches!(key, "up" | "down")
                && let Some(button) = self.keys.options().active(w)
                && let ElementId::NamedInteger(ref name, id) = button.id
                && name == "column-move"
                && let Some(from) = self.table.editor.active().columns.iter().position(|col| col.index() == id as usize) {
                self.reorder_layout_column(from, from.saturating_add_signed(if key == "up" { -1 } else { 1 }));
                cx.on_next_frame(w, |s, w, cx| {
                    if s.menu == Menu::Columns && let Some(button) = s.keys.options().active(w)
                        && button.name() == "column-move" && let Some(bounds) = button.bounds.get() {
                        let before = s.keys.inner.offset();
                        dialog::reveal_nearest(&s.keys.inner, bounds, px(0.));
                        crate::style::scroll::reveal(&s.keys.inner, before, w, cx);
                        cx.notify();
                    }
                });
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if plain && key=="tab" {
                let symbols = matches!(self.menu, Menu::TxtSymbols(_));
                if symbols && self.symbol_tab(mods.shift, false, w, cx) {
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
                if self.menu == Menu::Writer && self.step_removed_voice_word(mods.shift, w, cx)
                    || self.menu == Menu::MetaSearch && self.step_title_option(mods.shift, w, cx) {
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
                if self.menu == Menu::Genres && self.keys.dialog_focused(w)
                    && let Some(target) = self.tag_tab_target(mods.shift) {
                    self.focus_popup_option(target, w, cx);
                } else {
                    let Some(dialog) = &self.keys.dialog else { return true; };
                    // The modal's tab order omits <summary> and unselected
                    // results, even if an arrow key left focus on one of them.
                    if (self.menu == Menu::MissingVolumes
                        && self.keys.options().active(w).is_some_and(|button| button.name() == "gap-expand"))
                        || (self.menu == Menu::MetaSearch && self.unselected_result_focused(w)) {
                        self.keys.focus_dialog_root(w, cx);
                    }
                    let include_root = self.menu.collection_dialog() || matches!(self.menu, Menu::Recommendations | Menu::Redraw | Menu::MetaFilters);
                    dialog.advance(mods.shift, include_root, w, cx);
                }
                if symbols { self.symbol_tab(mods.shift, true, w, cx); }
                if self.menu.collection_dialog() && self.editor.focus_handle(cx).is_focused(w) {
                    self.editor.update(cx, |field, cx| field.highlight_all(w, cx));
                }
                if self.menu == Menu::Writer {
                    let inner = self.keys.inner.clone();
                    let scroll = self.keys.scroll.clone();
                    let animate = crate::style::scroll::capture([&inner, &scroll]);
                    self.reveal_writer_input(w, cx);
                    animate(w, cx);
                }
                if self.menu == Menu::Rename {
                    self.files.select_tabbed_name(w, cx);
                    if let Some(bounds) = self.files.focused_name_input(w, cx) {
                        let before = self.keys.scroll.offset();
                        dialog::reveal_navigation(&self.keys.scroll, bounds);
                        crate::style::scroll::reveal(&self.keys.scroll, before, w, cx);
                    }
                }
                if self.menu == Menu::MetaSearch {
                    self.select_tabbed_query(w, cx);
                    if let Some((scroll, bounds)) = self.focused_results(w) {
                        let before = scroll.offset();
                        if dialog::reveal_navigation(&scroll, bounds) != px(0.) {
                            self.keys.hints.dismiss(w, cx);
                        }
                        crate::style::scroll::reveal(&scroll, before, w, cx);
                    }
                } else if self.menu == Menu::MetaFilters {
                    if let Some(button) = self.keys.options().active(w) && button.name() == "meta-filter-type"
                        && let Some(bounds) = button.bounds.get() {
                        let before = self.keys.scroll.offset();
                        reveal(&self.keys.scroll, bounds);
                        crate::style::scroll::reveal(&self.keys.scroll, before, w, cx);
                    }
                } else if self.menu == Menu::Recommendations {
                    let button = self.keys.options().active(w).and_then(|b| Some((b.name(), b.bounds.get()?)));
                    self.reveal_daily_focus(button, w, cx);
                } else if self.menu == Menu::Genres {
                    if let Some((scroll, bounds)) = self.focused_tag_list(w) {
                        let before = scroll.offset();
                        // Consecutive categories touch at the viewport edge.
                        let delta = dialog::reveal_navigation_in(scroll, bounds, scroll.bounds(), px(1.));
                        crate::style::scroll::reveal(scroll, before, w, cx);
                        if delta != px(0.) { self.keys.hints.dismiss(w, cx); }
                    }
                } else {
                    self.keys.reveal_focus(w, cx);
                }
                if matches!(self.menu, Menu::AuthorEdit(_)) {
                    let button = self.keys.options().active(w).and_then(|b| Some((b.name(), b.bounds.get()?)));
                    self.reveal_author_focus(button, w, cx);
                }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if key=="escape" && e.is_held {
                cx.stop_propagation();
                return true;
            }
        }
        if self.menu == Menu::Address && plain && key=="tab" {
            if self.floating_address() {
                let field = self.address.focus_handle(cx);
                if field.is_focused(w) && !mods.shift {
                    self.focus_popup_option("rescan", w, cx);
                } else if !field.is_focused(w) && mods.shift {
                    field.focus(w, cx);
                } else {
                    self.menu = Menu::None;
                    self.keys.history.clear();
                    let (area, edge) = if mods.shift { (Area::Sidebar, Edge::Last) } else { (Area::Toolbar, Edge::First) };
                    self.keys.groups[area as usize].focus(edge, w, cx);
                }
            } else {
                self.menu=Menu::None;
                if mods.shift {w.focus_prev(cx);} else {w.focus_next(cx);}
            }
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.menu == Menu::NoteFilter(notes::Kind::Book) {
            if self.note_book_input(key, w, cx) {
                cx.stop_propagation();
                return true;
            }
            let items = self.keys.options();
            if matches!(key, "up" | "down") && items.active(w).is_none() {
                // The search input precedes the buttons. ToolbarDropdown starts
                // from index -1 here, even when a different book is checked.
                let index = if key == "up" { items.entries.len().saturating_sub(2) } else { 0 };
                if let Some(entry) = items.entries.get(index) {
                    self.focus_popup_option(entry.id.clone(), w, cx);
                }
                cx.stop_propagation();
                return true;
            }
        }
        if self.menu == Menu::ArchiveSource {
            // RenamerTab keeps the popup open until a click. The underlying
            // archive table retains focus, including for arrows and Tab.
            if plain && key == "tab" {
                self.archive_tab(mods.shift, w, cx);
                cx.stop_propagation();
            } else {
                self.archive_key(e, w, cx);
            }
            return true;
        }
        if self.menu.dropdown() {
            cx.stop_propagation();
            // Selection menus opened from a shelf item or action button
            // keep focus in the workspace. Explicit menu navigation uses the options.
            if self.keys.pointer_context {
                if self.keys.context_queries.is_some() && self.query_history_key(e, w, cx) { return true; }
                if self.query_field().focus_handle(cx).is_focused(w) && matches!(key, "down" | "enter") {
                    return false;
                }
                if !plain { return true; }
                if self.tree_focus.is_focused(w) && self.tree_key(key, w, cx) { return true; }
                if !mods.shift && (self.scale_key(key, w, cx) || self.scroll_sidebar_key(key, w, cx) || self.scroll_detail_key(key, w, cx)) {
                    cx.notify();
                } else if !e.is_held {
                    match key {
                        "tab" => self.workspace_tab(mods.shift, w, cx),
                        "escape" => {
                            self.keys.context_position = self.context_commands().active(w).map(|b| b.focus.clone());
                            self.close_pointer_context();
                        }
                        _ => return true,
                    }
                    cx.notify();
                }
                w.prevent_default();
                return true;
            }
            let select = self.menu.tool_select();
            if select && ((!mods.control && !mods.platform && mods.alt && key == "up") || key == "f4") {
                if !e.is_held {
                    self.menu = Menu::None;
                    self.restore_control(true, w, cx);
                    cx.notify();
                }
                return true;
            }
            if !plain {return true;}
            if matches!(self.menu, Menu::ToolChoice(kind) if kind.writer_calendar()) {
                let active = self.keys.options().active(w).map(|b| b.id.clone());
                if self.book_calendar_key(e, active, w, cx) { return true; }
            }
            if select && key.chars().count() == 1 && let Menu::ToolChoice(kind) = self.menu {
                let mut prefix = self.keys.select_prefix.take()
                    .filter(|(at, _)| at.elapsed() < Duration::from_millis(800))
                    .map(|(_, text)| text).unwrap_or_default();
                prefix.push_str(&key.to_lowercase());
                if let Some(i) = (0..self.tool_option_count(kind))
                    .find(|&i| self.tool_option(kind, i).to_lowercase().starts_with(&prefix)) {
                    self.focus_popup_option(("tool-select", i), w, cx);
                }
                self.keys.select_prefix = Some((Instant::now(), prefix));
                return true;
            }
            if matches!(key, "up" | "down") && self.keys.options().active(w).is_some_and(|b| b.name() == "book-ink") {
                self.keys.show_option(Edge::InitialRow { down: key == "down" }, w, cx);
                return true;
            }
            let edge=match key {
                "left" if self.menu.flyout() => {
                    if !e.is_held { self.restore_control(true, w, cx); cx.notify(); }
                    return true;
                }
                "tab" if self.menu.organizer_dropdown() && (e.is_held || self.organizer_menu_tab(mods.shift, w, cx)) => {
                    return true;
                }
                "tab" if matches!(self.menu, Menu::DetailActions(_)) => {
                    if !e.is_held {
                        self.menu = Menu::None;
                        self.restore_control(true, w, cx);
                        if self.menu == Menu::None { self.workspace_tab(mods.shift, w, cx); }
                        cx.notify();
                    }
                    return true;
                }
                "tab" if self.menu == Menu::LibraryDisplay => {
                    if !e.is_held { self.leave_display_menu(mods.shift, w, cx); }
                    return true;
                }
                "tab"|"escape"=>{
                    if !e.is_held {
                        // Escape dismisses the whole context menu after hovering a branch.
                        // Keyboard navigation and Left still return to the triggering row.
                        if key == "escape" && self.menu.flyout()
                            && self.keys.history.last().is_some_and(|back| back.pointer_flyout) {
                            self.keys.history.pop();
                        }
                        let detail = matches!(self.menu, Menu::DetailActions(_));
                        let advance=key=="tab" && (self.menu.toolbar_dropdown() || self.menu.archive_dropdown() || matches!(self.menu, Menu::ToolChoice(_))) && self.keys.anchor().is_some();
                        self.menu=Menu::None;
                        self.restore_control(true,w,cx);
                        if detail || self.keys.active(w).is_some_and(|b| b.name() == "side-actions") {
                            self.keys.hints.dismiss(w, cx);
                        }
                        if advance && !self.archive_tab(mods.shift,w,cx) {
                            if mods.shift {w.focus_prev(cx);} else {w.focus_next(cx);}
                        }
                        cx.notify();
                    }
                    return true;
                }
                "home"=>Edge::First,
                "end"=>Edge::Last,
                "up" if select => Edge::Step(-1),
                "down" if select => Edge::Step(1),
                "pageup" if select => Edge::Step(-8),
                "pagedown" if select => Edge::Step(8),
                "left" | "right" if select => return true,
                "up"|"down" if self.menu==Menu::Initials=>Edge::InitialRow{down:key=="down"},
                "left"|"right" if self.menu == Menu::LibraryDisplay || self.menu.toolbar_dropdown() && self.menu != Menu::Initials => return true,
                "down" | "right" if self.menu.organizer_dropdown() && self.keys.options().active(w).is_none() => Edge::First,
                "down"|"right"=>Edge::Next,
                "up"|"left"=>Edge::Previous,
                _=>return true,
            };
            self.keys.show_option(edge,w,cx);
            return true;
        }
        if self.menu==Menu::None && self.catalog_open() && plain {return self.catalog_key(key,mods.shift,w,cx);}
        if self.menu == Menu::None && plain && key == "tab" && self.archive_tab(mods.shift,w,cx) {
            cx.stop_propagation();
            return true;
        }
        if self.menu == Menu::None && self.work.tab == work::Tab::Releases && !self.release_news_visible()
            && plain && key == "tab" && self.guide_neighbor(!mods.shift).is_some_and(|b| b.focus.is_focused(w)) {
            self.enter_embedded_guide(mods.shift, w, cx);
            cx.stop_propagation();
            return true;
        }
        if self.menu==Menu::None && self.release_news_visible() && plain && key=="tab" {
            if mods.shift {w.focus_prev(cx);} else {w.focus_next(cx);}
            if let Some(target)=self.keys.groups[Area::Toolbar as usize].active(w)
                && let Some(bounds)=target.bounds.get() {
                if target.name()=="version" {
                    if let ElementId::NamedInteger(_,i)=target.id {
                        crate::style::scroll::reveal_item(&self.version_scroll(), i as usize, w, cx);
                    }
                } else if target.name()!="guide" {
                    self.interrupt_release_scroll();
                    let scroll = self.release_scroll();
                    let before = scroll.offset();
                    dialog::reveal_navigation(&scroll, bounds);
                    crate::style::scroll::reveal(&scroll, before, w, cx);
                }
            }
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.menu!=Menu::None {return false;}
        if self.queue_tool_open() && plain && key == "tab" {
            if !self.tool_can_tab(cx) { return true; }
            if !self.epub_queue_tab(mods.shift, false, w, cx) && !self.art_queue_tab(mods.shift, false, w) {
                if mods.shift { w.focus_prev(cx); } else { w.focus_next(cx); }
                self.skip_inactive_epub_mode(mods.shift, w, cx);
                self.epub_queue_tab(mods.shift, true, w, cx);
                self.art_queue_tab(mods.shift, true, w);
                self.select_tabbed_cover_query(w, cx);
                self.select_tabbed_epub_field(w, cx);
            }
            let button = self.keys.groups[Area::Toolbar as usize].active(w);
            self.reveal_tool_control(button.and_then(|b| Some((b.id.clone(), b.bounds.get()?))), w, cx);
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.cleaning_text() && plain && key == "tab" {
            if self.txt_input_composing(cx) { return true; }
            if mods.shift { w.focus_prev(cx); } else { w.focus_next(cx); }
            if let Some(button) = self.keys.groups[Area::Toolbar as usize].active(w)
                && let Some(bounds) = button.bounds.get() {
                self.reveal_txt_control(button.name(), bounds, w, cx);
            } else {
                self.reveal_txt_input(w, cx);
            }
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.tool_welcome_open() && plain && key != "tab"
            && self.toolbar_target(w).is_some_and(|(name, _)| name.starts_with("writer-") || name.starts_with("txt-"))
            && Self::scroll_area_key(self.welcome_scroll(), key, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.tool_welcome_open() && plain && key == "tab" {
            if mods.shift { w.focus_prev(cx); } else { w.focus_next(cx); }
            if let Some((name, bounds)) = self.toolbar_target(w)
                && (name.starts_with("writer-") || name.starts_with("txt-")) {
                let scroll = self.welcome_scroll();
                let before = scroll.offset();
                dialog::reveal_navigation(scroll, bounds);
                crate::style::scroll::reveal(scroll, before, w, cx);
            }
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.work.tab == work::Tab::Sharing && plain && key == "tab" {
            self.service_key(key, mods.shift, w, cx);
            return true;
        }
        if self.work.tab == work::Tab::Metadata && plain && key == "tab" {
            if !self.metadata_can_tab(cx) { return true; }
            self.metadata_tree_tab(mods.shift, w, cx);
            let target = self.keys.groups[Area::Toolbar as usize].active(w)
                .map(|button| (button.id.clone(), button.bounds.get()));
            self.metadata_tab(target, w, cx);
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if !self.work.folder() {
            if key!="tab" || !plain || ![Area::Header,Area::Footer].iter().any(|a|self.keys.groups[*a as usize].active(w).is_some()) {
                return false;
            }
            if mods.shift {w.focus_prev(cx);} else {w.focus_next(cx);}
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if self.shelf_heading_key(key, mods, w, cx)
            || plain && !mods.shift && (self.scale_key(key, w, cx) || self.scroll_sidebar_key(key, w, cx)
                || self.scroll_detail_key(key, w, cx) || self.scroll_dashboard_key(key, w, cx)) {
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        let button=self.keys.active(w);
        if self.work.folder() && self.browser.route == Route::Dashboard && plain && !mods.shift && matches!(key, "left" | "right")
            && let Some(control) = button {
            if control.journey() {
                self.cycle_journey(key == "left");
            } else if control.recommendation() && !self.daily.loading() {
                let count = self.lib.suggestions.len();
                if count > 1 {
                    let backwards = key == "left";
                    let index = (self.suggestion + if backwards { count - 1 } else { 1 }) % count;
                    self.change_daily(index, backwards, cx);
                }
            } else { return false; }
        } else if key=="tab" && plain {
            self.workspace_tab(mods.shift, w, cx);
            if self.keys.active(w).is_some_and(|b| b.name() == "choose-path") {
                self.focus_folder_address(w, cx);
                self.address.update(cx, |field, cx| field.select_from_end(w, cx));
            }
            if self.browser.route == Route::Notes && self.notebook.feed {
                let before = self.notebook.scroll.offset();
                if let Some((_, rect)) = self.toolbar_target(w) {
                    dialog::reveal_navigation(&self.notebook.scroll, rect);
                } else if self.notebook.search.focus_handle(cx).is_focused(w) {
                    self.notebook.scroll.set_offset(Point::default());
                }
                crate::style::scroll::reveal(&self.notebook.scroll, before, w, cx);
            } else if self.browser.route == Route::Dashboard {
                let animate = crate::style::scroll::capture([&self.day_scroll, &self.home_scroll]);
                if let Some(button) = self.keys.groups[Area::Toolbar as usize].active(w)
                    && let Some(mut bounds) = button.bounds.get() {
                    if button.name() == "day-book" { bounds.origin.y += dialog::reveal_navigation(&self.day_scroll, bounds); }
                    dialog::reveal_navigation(&self.home_scroll, bounds);
                } else if self.calendar_focus.is_focused(w) {
                    self.reveal_calendar_focus();
                } else if self.editing_goal && self.show_goal_input(true, w, cx) {
                    cx.notify();
                } else if self.daily.focus.is_focused(w) {
                    self.home_scroll.set_offset(point(px(0.), px(0.)));
                }
                animate(w, cx);
            }
        } else if plain && key == "down" && button.is_some_and(|b| b.name() == "search-history") {
            self.begin_query_history(w, cx);
        } else if key=="escape" && button.is_some() {
            if self.work.folder() && self.menu == Menu::None && matches!(self.browser.route, Route::Authors | Route::Author(_))
                && self.keys.groups[Area::Toolbar as usize].active(w).is_some() {
                return true;
            }
            if self.shelf_tab_stop() && [Area::ShelfStatus, Area::Toolbar].into_iter()
                .any(|area| self.keys.groups[area as usize].active(w).is_some()) {
                // The slider consumes Escape like a range input. On a button
                // the shelf clears its selection and leaves that button focused.
                if self.item_scale_focused(w) || e.is_held { return true; }
                if !button.is_some_and(|b| b.name() == "actions") { return false; }
                self.browser.selection = Selection::default();
            } else if self.status.is_none() && self.keys.groups[Area::Details as usize].active(w).is_some() {
                self.browser.selection = Selection::default();
            }
            self.focus.focus(w,cx);
        } else if button.is_none() || !plain || matches!(key, "f1" | "f2" | "f3" | "f5")
            || (!mods.shift && matches!(key, "1" | "2" | "3"))
            || (self.browser.route == Route::Notes && self.notebook.feed
                && matches!(key, "pageup" | "pagedown" | "up" | "down" | "home" | "end")) {
            return false;
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Edge;

    #[test]
    fn initial_grid_arrows_keep_the_column_even_when_the_last_row_is_short() {
        let up=Edge::InitialRow{down:false};
        let down=Edge::InitialRow{down:true};
        assert_eq!(down.index(0,8),5);
        assert_eq!(up.index(2,8),7);
        assert_eq!(down.index(7,8),2);
        assert_eq!(up.index(4,8),4);
        for count in 1..=45 {
            for i in 0..count {
                let next=down.index(i,count);
                assert!(next<count);
                assert_eq!(i%5,next%5);
                assert_eq!(up.index(next,count),i);
            }
        }
    }

    #[test]
    fn select_keeps_the_current_end_when_stepping_past_it() {
        for count in [1, 4, 9, 18] {
            assert_eq!(Edge::Step(-1).index(0, count), 0);
            assert_eq!(Edge::Step(1).index(count - 1, count), count - 1);
            assert_eq!(Edge::Step(8).index(0, count), 8.min(count - 1));
            assert_eq!(Edge::Step(-8).index(count - 1, count), count.saturating_sub(9));
        }
    }

    #[test]
    fn option_keys_wrap_at_both_edges_and_work_with_one_item() {
        for count in [1,2,5,17] {
            assert_eq!(Edge::Next.index(count-1,count),0);
            assert_eq!(Edge::Previous.index(0,count),count-1);
            assert_eq!(Edge::First.index(count-1,count),0);
            assert_eq!(Edge::Last.index(0,count),count-1);
            assert_eq!(Edge::Selected.index(count-1,count),count-1);
        }
    }
}

use super::*;
use crate::style::Visibility;

/// Workspace.css uses separate durations for tabs, utility buttons and the
/// three status links. Keep only the buttons entering or leaving hover.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum BarButton {
    Tab(usize),
    Panel,
    DetailEdge,
    SidebarEdge,
    Reading(usize),
    Library(usize),
    Folder(usize),
    SidebarTool(&'static str, usize),
    SidebarHelp,
    Guide(bool, usize),
    GuideClose,
    Commands,
    CommandRow(usize),
    CommandSelected(usize),
    Setup,
    Dashboard(&'static str, usize),
    Release(&'static str, usize),
    Update(usize),
    Queue(usize),
    Archive(&'static str, usize),
    ToolAction(&'static str, usize),
    ToolButton(&'static str, usize),
    Result(Menu, usize),
    Utility(usize),
    Palette(&'static str, usize),
    Preference(&'static str, usize),
    Version,
    Support,
    Manual,
    Mini(usize),
    Browse(&'static str, usize),
    Metadata(&'static str, usize),
    Context(Menu, &'static str, usize),
    CleanText,
    Template(usize),
    CoverSource(usize),
    ImageTab(usize),
}

#[derive(Default)]
pub(crate) struct BarHover {
    target: Option<BarButton>,
    row: Option<BarButton>,
    command: Option<BarButton>,
    changes: Vec<(BarButton, Visibility, f32)>,
}

impl BarHover {
    #[cfg(feature="visual-checks")]
    pub(crate) fn running(&self) -> bool {
        self.changes.iter().any(|(_, effect, _)| effect.running())
    }

    fn track(&mut self, button: BarButton) {
        if !self.changes.iter().any(|v| v.0 == button) {
            self.changes.push((button, Visibility::default(), 0.));
        }
    }

    pub(crate) fn reset_command(&mut self) {
        self.command = None;
        self.changes.retain(|(button, _, _)| !matches!(button, BarButton::CommandSelected(_)));
    }

    pub(crate) fn select_command(&mut self, from: usize, to: usize) {
        if from == to { return; }
        let previous = BarButton::CommandSelected(from);
        if self.command.is_none() { self.changes.push((previous, Visibility::new(true), 1.)); }
        let next = BarButton::CommandSelected(to);
        self.command = Some(next);
        self.track(next);
    }

    pub(crate) fn command_amount(&self, index: usize, active: bool) -> f32 {
        if self.command.is_none() { return u8::from(active) as f32; }
        self.amount(BarButton::CommandSelected(index))
    }

    fn advance(&mut self, menu: Menu, layers: [Option<Menu>; 2], tab: work::Tab, focus: [Option<BarButton>; 2], w: &mut Window, cx: &App) {
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        // A popup can disappear without receiving a mouse leave. Keep its parent live for flyouts.
        let visible = |button| match button {
            BarButton::Palette(..) => menu == Menu::Palette,
            BarButton::Update(_) => menu == Menu::Update,
            BarButton::ToolButton("txt-close", _) => matches!(menu, Menu::TxtFind | Menu::TxtSymbols(_)),
            BarButton::ToolAction("symbol-cell" | "symbol-pair", _) => matches!(menu, Menu::TxtSymbols(_)),
            BarButton::ToolAction(..) => tab == work::Tab::Tools && menu == Menu::None,
            BarButton::ToolButton(..) => tab == work::Tab::Tools && matches!(menu, Menu::None | Menu::TxtFind | Menu::TxtSymbols(_)),
            BarButton::Queue(_) => matches!(tab, work::Tab::Organizer | work::Tab::Renamer | work::Tab::Metadata | work::Tab::Tools) && menu == Menu::None,
            BarButton::Archive("run", 0) | BarButton::Archive("root-row" | "volume-row", _) => tab == work::Tab::Organizer && menu == Menu::None,
            BarButton::Archive("run", 1) | BarButton::Archive("file-row" | "page-row", _) => tab == work::Tab::Renamer && menu == Menu::None,
            BarButton::Archive(..) => matches!(tab, work::Tab::Organizer | work::Tab::Renamer) && menu == Menu::None,
            BarButton::Preference(..) => menu == Menu::Preferences,
            BarButton::Metadata(..) => tab == work::Tab::Metadata && menu == Menu::None,
            BarButton::Context(owner, ..) => owner == menu || layers.contains(&Some(owner)),
            BarButton::Result(owner, _) => owner == menu,
            BarButton::CommandRow(_) | BarButton::CommandSelected(_) => menu == Menu::Commands,
            BarButton::GuideClose if menu == Menu::Commands => true,
            BarButton::GuideClose | BarButton::Guide(true, _) => matches!(menu, Menu::Help | Menu::About),
            BarButton::Guide(false, _) | BarButton::Release(..) => tab == work::Tab::Releases && menu == Menu::None,
            _ => true,
        };
        self.command = self.command.filter(|b| visible(*b));
        self.target = self.target.filter(|b| visible(*b));
        self.row = self.row.filter(|b| visible(*b));
        for button in focus.into_iter().flatten() { self.track(button); }
        self.changes.retain_mut(|(button, effect, amount)| {
            if !visible(*button) { return false; }
            let hovered = self.command == Some(*button) || self.target == Some(*button) || self.row == Some(*button) || focus.contains(&Some(*button));
            if matches!(button, BarButton::Archive("run", _) | BarButton::Metadata("save", _)) {
                *amount = effect.frame(hovered, if hovered { 180. } else { 140. }, reduced, w);
                return hovered || effect.running();
            }
            // The annotation feed and its dropdowns change colour immediately.
            if matches!(button, BarButton::Browse("back-notes" | "sort-notes" | "notes-filter"
                | "note-title" | "note-month" | "note-read" | "note-copy" | "note-trash"
                | "note-style" | "note-ink" | "note-book" | "note-group", _)) {
                *amount = if hovered { 1. } else { 0. };
                return hovered;
            }
            if matches!(button, BarButton::ToolAction("art-grip", _)) {
                *amount = effect.frame(hovered, 120., reduced, w);
                return hovered || effect.running();
            }
            if matches!(button, BarButton::Context(Menu::Rename, "name-cancel" | "name-apply" | "close", _)
                | BarButton::Browse("directory-stop", _)) {
                *amount = effect.frame(hovered, 130., reduced, w);
                return hovered || effect.running();
            }
            if matches!(button, BarButton::CommandRow(_) | BarButton::CommandSelected(_) | BarButton::Setup | BarButton::Dashboard(..) | BarButton::Archive(..) | BarButton::ToolAction(..) | BarButton::ToolButton("txt-close", _) | BarButton::Update(1 | 2) | BarButton::Release("destination" | "build" | "retry", _) | BarButton::Browse(..) | BarButton::Metadata(..) | BarButton::Context(..) | BarButton::Guide(..) | BarButton::SidebarTool("tree-toggle" | "manage" | "scan-root", _) | BarButton::Palette(..) | BarButton::Preference(..)) {
                *amount = effect.ease_out(hovered, 300., reduced, w);
                return hovered || effect.running();
            }
            let ms = match button {
                BarButton::Release("version", _) => 140.,
                BarButton::Tab(_) | BarButton::DetailEdge | BarButton::SidebarEdge | BarButton::Mini(_) => 120.,
                BarButton::Reading(_) | BarButton::Library(_) | BarButton::Folder(_) | BarButton::SidebarTool("root-menu", _) => 160.,
                BarButton::CoverSource(_) | BarButton::ImageTab(_) => 300.,
                BarButton::Template(_) | BarButton::CleanText => 150.,
                BarButton::Version | BarButton::Support | BarButton::Manual => 200.,
                _ => 130.,
            };
            *amount = effect.frame(hovered, ms, reduced, w);
            hovered || effect.running()
        });
    }

    pub(crate) fn letter_hover(&self) -> f32 {
        self.changes.iter().filter(|(button, _, _)| matches!(button, BarButton::Browse("index", _)))
            .map(|(_, _, t)| *t).fold(0., f32::max)
    }

    pub(crate) fn amount(&self, button: BarButton) -> f32 {
        self.changes.iter().find(|(id, _, _)| *id == button).map_or(0., |v| v.2)
    }
}

impl Desk {
    pub(crate) fn advance_bar_hover(&mut self, w: &mut Window, cx: &App) {
        self.advance_comic_button(w, cx);
        let parent = self.parent_menu().map(|p| p.menu);
        if !(self.work.folder() && self.browser.route == Route::Dashboard)
            && matches!(self.bar_hover.target, Some(BarButton::Setup | BarButton::Dashboard(..))) {
            self.bar_hover.target = None;
        }
        if !self.mini_visible() && matches!(self.bar_hover.target, Some(BarButton::Mini(_))) {
            self.bar_hover.target = None;
        }
        if !self.catalog_open() && matches!(self.bar_hover.target, Some(BarButton::ToolAction("tool-entry", _))) {
            self.bar_hover.target = None;
        }
        let sidebar = self.work.folder() && self.sidebar_open;
        if !sidebar {
            if matches!(self.bar_hover.row, Some(BarButton::Reading(_) | BarButton::Library(_) | BarButton::Folder(_))) {
                self.bar_hover.row = None;
            }
            if matches!(self.bar_hover.target, Some(BarButton::SidebarTool(..) | BarButton::SidebarHelp | BarButton::SidebarEdge)) {
                self.bar_hover.target = None;
            }
        }
        let focused = if self.menu == Menu::Address && self.navigation.address.showing {
            self.navigation.cursor.map(|i| BarButton::Context(Menu::Address, "path-active", i))
        } else if self.query_history_open() {
            self.query_button_focus(w)
        } else if self.keys.pointer_context {
            self.context_highlight(parent.unwrap_or(self.menu), true, w)
                .or_else(|| self.keys.sidebar_row_focus(w).filter(|_| sidebar))
        } else if self.menu == Menu::Preferences && w.last_input_was_keyboard() {
            self.preference_pointer_button(w)
        } else if matches!(self.menu, Menu::Root(_) | Menu::Scope | Menu::Target) && w.last_input_was_keyboard() {
            self.keys.focused_option_index(w).map(|id| BarButton::Context(self.menu, "option", id))
        } else if matches!(self.menu, Menu::RecentOptions(_)) {
            self.keys.visible_option_index(w).map(|id| BarButton::Context(self.menu, "recent-focus", id))
        } else if matches!(self.menu, Menu::TxtSymbols(_)) {
            self.focused_character(w)
        } else if self.menu == Menu::None && self.catalog_open() {
            self.keys.catalog_focus.map(|i| BarButton::ToolAction("tool-entry", i))
        } else if self.menu == Menu::None && self.work.tab == work::Tab::Tools {
            self.keys.preview_turn_focus(w)
        } else if self.menu == Menu::None && self.work.folder() {
            self.keys.sidebar_row_focus(w).filter(|_| sidebar)
                .or_else(|| self.keys.list_toolbar_focus(w))
        } else { None };
        let trigger = match self.menu {
            Menu::None if self.work.tab == work::Tab::Renamer && w.last_input_was_keyboard() && self.keys.over_rename_pattern(w) =>
                Some(BarButton::Archive("rename-pattern", 0)),
            Menu::Root(_) | Menu::RootLists(_) | Menu::RootTools(_) if sidebar && !self.keys.pointer_context => self.keys.root_menu_source(),
            Menu::Scope | Menu::Target => Some(BarButton::Browse("search-scope", usize::from(self.menu == Menu::Target))),
            // Tab can open the history beneath a stationary pointer.
            _ if self.query_history_open() && (self.menu == Menu::Search
                || !self.keys.context_bounds.get().is_some_and(|r| r.contains(&w.mouse_position()))) =>
                self.query_button_at(w.mouse_position()),
            _ if self.pointer_on_detail_actions(w) => Some(BarButton::Browse("side-actions", 0)),
            _ if self.keys.pointer_context => self.context_highlight(parent.unwrap_or(self.menu), false, w),
            _ => None,
        };
        let history = self.keys.context_queries.is_some().then_some(Menu::Search);
        let menu = if self.menu == Menu::Address && !self.navigation.address.showing { Menu::None } else { self.menu };
        self.bar_hover.advance(menu, [parent, history], self.work.tab, [focused, trigger], w, cx);
    }

    pub(crate) fn track_bar_hover(&mut self, button: BarButton, over: bool) {
        let hover = &mut self.bar_hover;
        // Nested buttons tint the entire row, even when moving between its controls.
        let slot = match button {
            BarButton::Reading(_) | BarButton::Library(_) | BarButton::Folder(_)
            | BarButton::Archive("root-row" | "volume-row" | "file-row" | "page-row", _)
            | BarButton::ToolAction("art-file-row" | "opt-row", _)
            | BarButton::Context(Menu::Rename, "name-columns", _)
            | BarButton::Preference("folder-entry", _) => &mut hover.row,
            _ => &mut hover.target,
        };
        if over {
            *slot = Some(button);
            hover.track(button);
        } else if *slot == Some(button) {
            *slot = None;
        }
    }

    pub(crate) fn bar_button(&self, node: Stateful<Div>, button: BarButton, cx: &Context<Self>) -> Stateful<Div> {
        if keyboard::is_passive() { return node; }
        // The pointer and keyboard can highlight different controls at once.
        node.hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent).on_hover(cx.listener(move |s, over: &bool, _, cx| {
            s.track_bar_hover(button, *over);
            cx.notify();
        }))
    }

    pub(crate) fn bar_colors(&self, button: BarButton, highlighted: bool) -> (u32, Rgba) {
        let c = self.c;
        let t = self.bar_hover.amount(button);
        if highlighted {
            (mix(c.accent, c.ink, t), rgb(mix(c.tint, c.hover, t)))
        } else {
            (mix(c.muted, c.ink, t), rgba((c.hover << 8) | (255. * t).round() as u32))
        }
    }

    pub(crate) fn bar_icon(&self, symbol: &'static str, button: BarButton, active: bool) -> Div {
        let (ink, bg) = self.bar_colors(button, active);
        center().size(px(header_hit())).flex_none().rounded(self.c.round(8.)).bg(bg)
            .child(icon(symbol, interface::size(16.).clamp(15., 22.), ink))
    }
}

//! Document shortcuts must not leak through a settings or navigation panel.
use super::*;
use super::input::Action;
use gpui::{Focusable, KeyDownEvent};

// Keep only hovered, highlighted and fading controls, even for long books.
// A panel can disappear without delivering mouse leave to its last button.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Button {
    Tool(&'static str),
    Speech(&'static str),
    Tray(&'static str, usize),
    Panel(&'static str, usize),
    HelpClose,
    ScrollThumb,
}

struct SelectionColor {
    transition: Visibility,
    mounted: bool,
}

#[derive(Default)]
pub(super) struct ButtonMotion {
    panel: Panel,
    over: Option<Button>,
    selected_thumb: Option<usize>,
    pub(super) selection_focus: Option<Button>,
    #[cfg(feature = "visual-checks")]
    pub(super) thumbnail_frames: usize,
    changes: Vec<(Button, Visibility, f32)>,
    selections: std::cell::RefCell<HashMap<(&'static str, usize), SelectionColor>>,
    animate_selections: bool,
    #[cfg(feature = "visual-checks")]
    pub(super) setting_frames: usize,
    #[cfg(feature = "visual-checks")]
    pub(super) navigation_frames: usize,
}

impl ButtonMotion {
    // Tabs and settings can disappear when the reading mode changes. A newly
    // mounted control starts at its selected color, just like a new CSS box.
    pub(super) fn selection(&self, id: &'static str, index: usize, selected: bool, w: &Window) -> f32 {
        if !self.animate_selections || crate::keyboard::is_passive() {
            return u8::from(selected) as f32;
        }
        let mut entries = self.selections.borrow_mut();
        let state = entries.entry((id, index)).or_insert_with(|| SelectionColor {
            transition: Visibility::new(selected), mounted: true,
        });
        state.mounted = true;
        state.transition.ease_out(selected, 300., false, w)
    }

    fn track(&mut self, button: Button, initial: bool) {
        if !self.changes.iter().any(|v| v.0 == button) {
            self.changes.push((button, Visibility::new(initial), u8::from(initial) as f32));
        }
    }
}

impl Reader {
    pub(super) fn advance_buttons(&mut self, toolbar: bool, tray: bool, focused_thumb: Option<usize>, reduced: bool, w: &mut Window) {
        let selected = (tray && self.count() > 0).then(|| self.first_of(self.page));
        let scrolling = self.scrolling() && self.scroll_limit() > 0.;
        let buttons = &mut self.chrome_motion.buttons;
        let navigation = self.sides.navigation != Panel::None;
        buttons.animate_selections = (self.sides.settings || navigation) && !reduced;
        #[cfg(feature = "visual-checks")]
        if buttons.animate_selections && buttons.selections_moving() {
            if self.sides.settings { buttons.setting_frames += 1; }
            if navigation { buttons.navigation_frames += 1; }
        }
        buttons.selections.get_mut().retain(|&(name, _), state| {
            let visible = if matches!(name, "nav-tab" | "nav-search" | "chapter") { navigation } else { self.sides.settings };
            visible && !reduced && std::mem::take(&mut state.mounted)
        });
        if let Some(index) = selected {
            // The active thumbnail is already lit when the strip first appears.
            buttons.track(Button::Tray("tray", index), buttons.selected_thumb.is_none());
        }
        buttons.selected_thumb = selected;
        if let Some(index) = focused_thumb && tray {
            buttons.track(Button::Tray("tray", index), false);
        }
        let panel = self.panel;
        let speech = self.voice.open;
        let photo = self.interaction.photo.as_ref().map(|p| p.zoom);
        let visible = |button| match button {
            Button::Tool(id) => toolbar && (!speech || id == "pin") && panel != Panel::Help,
            Button::Speech(_) => toolbar && speech,
            Button::Tray("collapse", _) => toolbar,
            Button::Tray("scroll-tray", _) => true,
            Button::ScrollThumb => scrolling,
            Button::Tray(..) => tray,
            Button::Panel("nav-tab", _) | Button::Panel("list-thumb", 2) => navigation,
            Button::Panel("list-thumb", 3) => self.sides.settings,
            Button::Panel("reader-refresh", _) => self.initial_render.as_ref().is_some_and(|s| s.refresh) && !self.adjacent.loading,
            Button::Panel("epub-photo-close", _) => photo.is_some(),
            Button::Panel("epub-photo-minus" | "epub-photo-plus", _) => photo.is_some_and(|zoom| zoom > 1.),
            Button::Panel(..) | Button::HelpClose => panel == buttons.panel,
        };
        buttons.over = buttons.over.filter(|&button| visible(button));
        buttons.changes.retain_mut(|(button, effect, amount)| {
            if !visible(*button) { return false; }
            // Hover, keyboard focus and the current page share one CSS state.
            // Moving between them should never restart the same transition.
            let lit = buttons.over == Some(*button) || matches!(*button, Button::Tray("tray", i)
                if Some(i) == selected || Some(i) == focused_thumb);
            *amount = if *button == Button::HelpClose {
                effect.frame(lit, 140., reduced, w)
            } else {
                effect.ease_out(lit, 300., reduced, w)
            };
            #[cfg(feature = "visual-checks")]
            if matches!(button, Button::Tray("tray", _)) && effect.running() {
                buttons.thumbnail_frames += 1;
            }
            lit || effect.running()
        });
        buttons.panel = panel;
    }
}

#[cfg(feature = "visual-checks")]
impl ButtonMotion {
    fn selections_moving(&self) -> bool {
        self.selections.borrow().values().any(|state| state.mounted && state.transition.running())
    }

    pub(super) fn running(&self) -> bool {
        self.selections_moving() || self.changes.iter().any(|(_, effect, _)| effect.running())
    }
}

impl Button {
    pub(super) fn hovered(self, reader: &Reader) -> bool {
        reader.chrome_motion.buttons.over == Some(self)
    }

    fn selection_tool(self) -> bool {
        matches!(self, Self::Panel("mark" | "selection-action" | "lookup-choice", _))
    }

    pub(super) fn amount(self, reader: &Reader) -> f32 {
        if self.selection_tool() {
            let buttons = &reader.chrome_motion.buttons;
            return u8::from(buttons.over == Some(self) || buttons.selection_focus == Some(self)) as f32;
        }
        reader.chrome_motion.buttons.changes.iter()
            .find_map(|(button, _, amount)| (*button == self).then_some(*amount)).unwrap_or(0.)
    }

    pub(super) fn watch(self, node: gpui::Stateful<gpui::Div>, cx: &Context<Reader>) -> gpui::Stateful<gpui::Div> {
        if crate::keyboard::is_passive() { return node; }
        node.on_hover(cx.listener(move |reader, over: &bool, w, cx| {
            if reader.voice.open && !w.last_input_was_keyboard() {
                reader.controls.hints().dismiss(w, cx);
            }
            let state = &mut reader.chrome_motion.buttons;
            if *over {
                state.over = Some(self);
                if !self.selection_tool() { state.track(self, false); }
            } else if state.over == Some(self) {
                state.over = None;
            } else {
                return;
            }
            cx.notify();
        }))
    }
}

impl Reader {
    pub(super) fn reveal_control(&self, w: &Window, cx: &App) {
        let Some((name, rect)) = self.controls.current(w) else { return; };
        if name == "paper" || name == "typeface" {
            let list = if name == "paper" { &self.paper_scroll } else { &self.typefaces.scroll };
            let dy = crate::keyboard::reveal_navigation(list, rect);
            // A tall popup has its own scrollport inside the settings panel.
            // Bring its newly focused option into view in both scrollports.
            let mut moved = rect;
            moved.origin.y += dy;
            let scroll = &self.sides.right;
            let mut panel = scroll.bounds();
            panel.origin.y = px(self.page_top_in_window());
            panel.size.height = scroll.bounds().bottom() - panel.top();
            crate::keyboard::reveal_navigation_in(scroll, moved, panel, px(0.));
            return;
        }
        if self.panel == Panel::Speech && self.voice.sheet == voice::Sheet::Voices {
            if matches!(name, "voice-select" | "voice-preview" | "voice-manage") {
                crate::keyboard::reveal_navigation(&self.panel_scroll, rect);
            }
            return;
        }
        if self.panel == Panel::Speech && self.voice.sheet == voice::Sheet::Style {
            if !matches!(name, "dismiss" | "style-reset") && !name.starts_with("tts-")
                && !(name == "role-try" && self.controls.index(w) == Some(3)) {
                crate::keyboard::reveal_navigation(&self.panel_scroll, rect);
                let offset = self.panel_scroll.offset();
                self.panel_scroll.set_offset(point(offset.x, offset.y.round()));
            }
            return;
        }
        let scrollable = match self.panel {
            Panel::Settings => name != "dismiss" && self.settings_focus.contains_focused(w, cx),
            Panel::Contents | Panel::Highlights | Panel::Bookmarks | Panel::Find => matches!(name, "nav-entry" | "remove"),
            Panel::Selection(Lookup::Preview(_)) => name == "lookup-copy",
            Panel::Speech => !name.starts_with("tts-"),
            Panel::BookmarkMenu => name == "bookmark-menu" && self.controls.index(w).is_some_and(|i| i >= 3),
            Panel::BookmarkEditor => name == "remove-bookmark",
            _ => false,
        };
        let scroll = self.scroll_for(self.panel);
        let viewport = scroll.bounds();
        if scrollable && rect.center().x >= viewport.left() && rect.center().x <= viewport.right() {
            if self.panel == Panel::Settings {
                // The sticky heading occupies space in the browser's scrollport.
                // Center a new item in the whole panel, keeping visible items clear of the heading.
                let mut panel = viewport;
                if rect.top() >= viewport.bottom() || rect.bottom() <= viewport.top() {
                    panel.origin.y = px(self.page_top_in_window());
                    panel.size.height = viewport.bottom() - panel.top();
                }
                crate::keyboard::reveal_navigation_in(scroll, rect, panel, px(0.));
            } else if self.panel.navigation() || matches!(self.panel, Panel::BookmarkMenu | Panel::BookmarkEditor) {
                crate::keyboard::reveal_navigation(scroll, rect);
            } else {
                crate::keyboard::reveal(scroll, rect);
            }
        }
    }

    fn range_key(&mut self, scrubber: bool, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        match scrubber {
            true if self.can_seek() => {
                let last = self.count().saturating_sub(1);
                let page = (last / 10).max(1);
                let current = self.selected_page();
                let next = match key {
                    "home" => 0,
                    "end" => last,
                    "left" | "right" => {
                        let forward = (key == "right") != self.tray_rtl();
                        if forward { current + 1 } else { current.saturating_sub(1) }
                    }
                    "up" => current + 1,
                    "down" => current.saturating_sub(1),
                    "pageup" => current + page,
                    "pagedown" => current.saturating_sub(page),
                    _ => return,
                };
                self.jump(next.min(last), w, cx);
            }
            false => match key {
                "home" => self.change_zoom(10, None, w, cx),
                "end" => self.change_zoom(500, None, w, cx),
                "left" | "down" => self.step_zoom(-10, None, w, cx),
                "right" | "up" => self.step_zoom(10, None, w, cx),
                // Page keys move a tenth of the full range, also on comics
                // where individual arrow presses are five percentage points.
                "pageup" | "pagedown" => {
                    let delta = if key == "pageup" { 50. } else { -50. };
                    self.change_zoom((self.current_zoom() + delta).clamp(10., 500.), None, w, cx);
                }
                _ => {}
            },
            _ => {}
        }
    }

    pub(super) fn set_speech_rate(&mut self, rate: i32, w: &mut Window, cx: &mut Context<Self>) {
        let rate = rate.clamp(50, 200);
        if (self.voice.settings.rate * 100.).round() as i32 != rate {
            self.voice_cmd(voice::Cmd::Value(rate), w, cx);
        }
    }

    fn bookmark_tab(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let current = self.controls.current(w).map(|b| b.0);
        let count = self.session.marks.len();
        if self.panel == Panel::BookmarkEditor {
            if !self.focus.is_focused(w) { return false; }
            // The editor is last in document order. When its menu item or
            // a saved row disappears, resume from the preceding tab stop.
            match self.removed_bookmark.take().map(|i| i.min(count)) {
                Some(0) => self.controls.focus("close-editor", w, cx),
                Some(i) => self.controls.focus_index("remove-bookmark", i - 1, w, cx),
                None => self.controls.focus("bookmark", w, cx),
            };
            if !reverse { w.focus_next(cx); }
        } else {
            let last = count + 2;
            let next = match (current, reverse) {
                (Some("fullscreen"), true) => last,
                (Some("bookmark-menu"), true) => {
                    let index = self.controls.index(w).unwrap_or(0);
                    if index == 0 {
                        self.controls.focus("bookmark", w, cx);
                        return true;
                    }
                    index - 1
                }
                (Some("bookmark-menu"), false) => {
                    let index = self.controls.index(w).unwrap_or(0);
                    if index >= last {
                        self.controls.focus("bookmark", w, cx);
                        w.focus_next(cx);
                        return true;
                    }
                    index + 1
                }
                (None | Some("bookmark"), false) => 0,
                _ => return false,
            };
            self.controls.focus_index("bookmark-menu", next, w, cx);
        }
        self.reveal_control(w, cx);
        cx.notify();
        true
    }

    pub(super) fn control_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let cmd = mods.platform || mods.control;
        let field = [&self.search, &self.page_input, &self.scroll_input].into_iter()
            .find(|field| field.focus_handle(cx).is_focused(w));
        if field.is_some_and(|f| f.read(cx).marked_range.is_some()) { return true; }
        // The comic menu is last in the document's tab order. Suppress
        // page shortcuts while it is open, preserving the native form keys.
        if self.facing.menu.is_some() && key != "tab" {
            if field.is_some() { return false; }
            if self.controls.current(w).is_some_and(|(id, _)| id == "scrubber") {
                self.range_key(true, key, w, cx);
            }
            return key != "escape";
        }
        if self.voice.open && self.panel == Panel::None && field.is_none()
            && !matches!(key, "tab" | "escape" | "space" | "enter") {
            return true;
        }
        if key == "f" && cmd && !mods.alt && !self.voice.open && self.session.kind != "comic"
            && self.panel != Panel::Help {
            if self.panel != Panel::Find {
                self.action(Action::Panel(Panel::Find), w, cx);
            }
            // Switching tabs preserves tab focus. A search shortcut always targets the field.
            w.focus(&self.search.focus_handle(cx), cx);
            self.search.update(cx, |input, cx| input.highlight_all(w, cx));
            return true;
        }
        let typing = field.is_some();
        if !typing && self.soundtrack.enabled && self.sound_key(e, w, cx) { return true; }
        if !typing && !cmd && !mods.alt && matches!(self.panel, Panel::BookmarkEditor | Panel::BookmarkMenu)
            && key == "tab" && self.bookmark_tab(mods.shift, w, cx) {
            return true;
        }
        if !cmd && self.style_key(e, w, cx) { return true; }
        if !cmd && self.scrolling() && self.scroll_control_key(e, w, cx) { return true; }
        let current = self.controls.current(w).map(|(name, _)| name);
        if current == Some("tray") && !cmd && !mods.alt && matches!(key, "left" | "right") {
            self.move_strip(if key == "left" { 40. } else { -40. }, 0.);
            cx.notify();
            return true;
        }
        let in_bar = current.is_some_and(|name| matches!(name, "scrubber" | "collapse" | "tray"
            | "tray-first" | "tray-prev" | "tray-next" | "tray-last"));
        let scroll_tool = current.is_some_and(|name| matches!(name, "scroll-field" | "scroll-method"
            | "scroll-amount-range" | "toolbar-amount" | "settings-amount" | "settings-auto" | "toolbar-auto" | "scroll-tray"));
        if current == Some("tts-rate-range") {
            let rate = (self.voice.settings.rate * 100.).round() as i32;
            let value = match key {
                "left" | "up" => Some(rate + 10),
                "right" | "down" => Some(rate - 10),
                // A tenth of the range is 0.15. Blink snaps ties to the higher step.
                "pageup" => Some(rate + 20),
                "pagedown" => Some(rate - 10),
                "home" => Some(50),
                "end" => Some(200),
                _ => None,
            };
            if let Some(next) = value {
                self.set_speech_rate(next, w, cx);
                return true;
            }
        }
        if key == "tab" {
            if cmd || mods.alt { return true; }
            if self.panel == Panel::Help { return false; }
            if let Some(index) = self.lookup.dismissed_choices.take()
                && self.panel == Panel::Selection(Lookup::Menu) && self.focus.is_focused(w) {
                // An escaped submenu leaves the tab position after its trigger.
                self.controls.focus_index("selection-action", index, w, cx);
                if !mods.shift { w.focus_next(cx); }
                cx.notify();
                return true;
            }
            if let Some(index) = self.sides.removed_row.take()
                && matches!(self.panel, Panel::Highlights | Panel::Bookmarks) && self.focus.is_focused(w) {
                // The removed row no longer has a tab stop. Start at its
                // predecessor so forward Tab can also leave the list.
                if index == 0 {
                    self.controls.focus_index("nav-tab", 2, w, cx);
                } else {
                    self.controls.focus_index("remove", index - 1, w, cx);
                }
                if !mods.shift { w.focus_next(cx); }
                self.focus_target_side(w, cx);
                self.reveal_control(w, cx);
                cx.notify();
                return true;
            }
            if self.panel == Panel::Zoom {
                let next = match (current, mods.shift) {
                    (Some("zoom-menu") | None, false) => Some("zoom-range"),
                    (Some("zoom-range"), true) => Some("zoom-menu"),
                    (Some("zoom-range"), false) => Some("reset-zoom"),
                    (Some("reset-zoom"), true) => Some("zoom-range"),
                    (Some("reset-zoom"), false) => Some("read_mode_auto_page"),
                    (Some("read_mode_auto_page"), true) => Some("reset-zoom"),
                    _ => None,
                };
                if let Some(name) = next {
                    self.controls.focus(name, w, cx);
                    return true;
                }
            }
            if self.panel == Panel::Speech {
                if let Some(i) = self.voice.cleared_role.take()
                    && self.voice.sheet == voice::Sheet::Style && self.focus.is_focused(w) {
                    // The file input precedes the removed action in document order.
                    self.controls.focus_index("role-import", i, w, cx);
                    if mods.shift { w.focus_prev(cx); }
                    self.reveal_control(w, cx);
                    cx.notify();
                    return true;
                }
                if self.voice.sheet == voice::Sheet::Voices
                    && self.controls.step_list_edge(("tts-voices", "tts-auto"),
                        &["voice-select", "voice-preview", "voice-manage"], mods.shift, w, cx) {
                    self.reveal_control(w, cx);
                    cx.notify();
                    return true;
                }
                let target = match (self.voice.sheet, current, mods.shift) {
                    (voice::Sheet::Rate, Some("tts-rate"), false) | (voice::Sheet::Rate, Some("tts-voices"), true) => Some("tts-rate-range"),
                    (voice::Sheet::Rate, Some("tts-rate-range"), true) => Some("tts-rate"),
                    (voice::Sheet::Rate, Some("tts-rate-range"), false) => Some("tts-voices"),
                    _ => None,
                };
                if let Some(name) = target {
                    self.controls.focus(name, w, cx);
                    return true;
                }
            }
            if self.voice.open && self.panel == Panel::None && current.is_none() && !typing {
                if mods.shift && self.controls.bounds("pin").is_some() {
                    self.controls.focus("pin", w, cx);
                    return true;
                }
                for name in ["tts-prev", "tts-play", "tts-stop", "tts-next", "tts-rate"] {
                    if self.controls.bounds(name).is_some() {
                        self.controls.focus(name, w, cx);
                        return true;
                    }
                }
            }
            if self.panel == Panel::None && !self.voice.open && !typing && !in_bar && !scroll_tool && self.scroller.active_menu().is_none()
                && !self.soundtrack.menu && self.facing.menu.is_none() {
                if !e.is_held { self.action(Action::Toolbar, w, cx); }
            } else {
                if self.scroller.editing.is_some() && self.scroll_input.focus_handle(cx).is_focused(w) {
                    self.commit_amount(cx);
                }
                let menu = self.paper_open && self.controls.step_menu("paper-select", "paper", mods.shift, w, cx)
                    || self.typefaces.open && self.controls.step_menu("font-select", "typeface", mods.shift, w, cx);
                if !menu {
                    if mods.shift { w.focus_prev(cx); } else { w.focus_next(cx); }
                    if self.search.focus_handle(cx).is_focused(w) {
                        self.search.update(cx, |input, cx| input.highlight_all(w, cx));
                    }
                }
                self.reveal_chapter_link(w);
                self.focus_target_side(w, cx);
                self.reveal_thumbnail(w);
                self.reveal_control(w, cx);
                if let Some((name @ ("settings-amount" | "toolbar-amount"), _)) = self.controls.current(w) {
                    self.edit_amount(name == "settings-amount", w, cx);
                }
                cx.notify();
            }
            return true;
        }
        // Escape stops scrolling from the page. The floating controls and
        // slide navigation keep their own focus while the page moves.
        if key == "escape" && self.panel == Panel::None && self.scrolling()
            && self.scroller.active_menu().is_none() && (scroll_tool || in_bar) {
            return true;
        }
        if typing || key == "escape" { return false; }
        if let Some(name) = current {
            // GPUI activates the focused button on key-up. Do not change page on key-down.
            if matches!(key, "enter" | "space") { return true; }
            if matches!(name, "scrubber" | "zoom-range") {
                self.range_key(name == "scrubber", key, w, cx);
                return true;
            }
        }
        (in_bar || scroll_tool) && !cmd
    }
}

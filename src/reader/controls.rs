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
}

impl ButtonMotion {
    fn track(&mut self, button: Button, initial: bool) {
        if !self.changes.iter().any(|v| v.0 == button) {
            self.changes.push((button, Visibility::new(initial), u8::from(initial) as f32));
        }
    }
}

impl Reader {
    pub(super) fn advance_buttons(&mut self, toolbar: bool, tray: bool, focused_thumb: Option<usize>, reduced: bool, w: &mut Window) {
        let selected = (tray && self.count() > 0).then(|| self.first_of(self.page));
        let buttons = &mut self.chrome_motion.buttons;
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
            Button::Tray(..) => tray,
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
    pub(super) fn running(&self) -> bool {
        self.changes.iter().any(|(_, effect, _)| effect.running())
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
        node.on_hover(cx.listener(move |reader, over: &bool, _, cx| {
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
            crate::keyboard::reveal(list, rect);
            return;
        }
        if self.panel == Panel::Speech && self.voice.sheet == voice::Sheet::Style {
            if !matches!(name, "dismiss" | "style-reset") && !name.starts_with("tts-")
                && !(name == "role-try" && self.controls.index(w) == Some(3)) {
                crate::keyboard::reveal_navigation(&self.panel_scroll, rect);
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
            } else if self.panel.navigation() {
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
                let next = match key {
                    "home" => 0,
                    "end" => last,
                    "left" | "right" => {
                        let forward = (key == "right") != self.tray_rtl();
                        if forward { self.page + 1 } else { self.page.saturating_sub(1) }
                    }
                    "up" => self.page + 1,
                    "down" => self.page.saturating_sub(1),
                    "pageup" => self.page + page,
                    "pagedown" => self.page.saturating_sub(page),
                    _ => return,
                };
                self.jump(next.min(last), w, cx);
            }
            false => match key {
                "home" => self.change_zoom(10, None, w, cx),
                "end" => self.change_zoom(500, None, w, cx),
                "left" | "down" => self.step_zoom(-10, None, w, cx),
                "right" | "up" => self.step_zoom(10, None, w, cx),
                "pageup" => self.step_zoom(50, None, w, cx),
                "pagedown" => self.step_zoom(-50, None, w, cx),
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

    fn bookmark_key(&self, key: &str, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let current = self.controls.current(w).map(|b| b.0);
        let count = self.session.marks.len();
        let editor = self.panel == Panel::BookmarkEditor;
        let last = if editor { count } else { count + 2 };
        let slot = match current {
            Some("remove-bookmark") if editor => self.controls.index(w).map(|i| i + 1),
            Some("dismiss") if editor => Some(0),
            Some("bookmark-menu") if !editor => self.controls.index(w),
            _ => None,
        };
        let next = match key {
            "tab" if reverse => match slot {
                Some(i) if i > 0 => i - 1,
                _ if editor => last,
                Some(0) => {
                    self.controls.focus("bookmark", w, cx);
                    return true;
                }
                _ => return false,
            },
            "tab" => match slot {
                Some(i) if i < last => i + 1,
                Some(_) if !editor => {
                    self.controls.focus("bookmark", w, cx);
                    w.focus_next(cx);
                    return true;
                }
                _ => 0,
            },
            "home" => 0,
            "end" => last,
            "up" => slot.filter(|i| *i > 0).map_or(last, |i| i - 1),
            "down" => slot.filter(|i| *i < last).map_or(0, |i| i + 1),
            _ => return false,
        };
        if editor && next == 0 {
            self.controls.focus("dismiss", w, cx);
        } else if editor {
            self.controls.focus_index("remove-bookmark", next - 1, w, cx);
        } else {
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
        if self.facing.menu.is_some() {
            if !cmd && !mods.alt && matches!(key, "tab" | "up" | "down") {
                self.controls.focus("comic-single", w, cx);
            }
            return key != "escape";
        }
        if self.voice.open && self.panel == Panel::None && field.is_none()
            && !matches!(key, "tab" | "escape" | "space" | "enter") {
            return true;
        }
        if key == "f" && cmd && !mods.alt && !self.voice.open && self.session.kind != "comic"
            && !matches!(self.panel, Panel::BookmarkEditor | Panel::Help) {
            if self.panel != Panel::Find {
                self.action(Action::Panel(Panel::Find), w, cx);
            }
            // Switching tabs preserves tab focus. A search shortcut always targets the field.
            w.focus(&self.search.focus_handle(cx), cx);
            self.search.update(cx, |input, cx| input.highlight_all(w, cx));
            return true;
        }
        let typing = field.is_some();
        if !typing && !cmd && !mods.alt && matches!(self.panel, Panel::BookmarkEditor | Panel::BookmarkMenu)
            && self.bookmark_key(key, mods.shift, w, cx) {
            return true;
        }
        if !typing && !cmd && !mods.alt && self.panel == Panel::Contents && self.chapter_key(key, mods.shift, w, cx) {
            return true;
        }
        if !cmd && !mods.alt && self.style_key(key, w, cx) { return true; }
        if !cmd && !mods.alt && self.scrolling() && self.scroll_control_key(key, w, cx) { return true; }
        if !typing && !cmd && !mods.alt && self.panel == Panel::None
            && self.controls.current(w).is_some_and(|(id, _)| id == "tray")
            && self.thumbnail_key(key, mods.shift, w, cx) {
            return true;
        }
        let current = self.controls.current(w).map(|(name, _)| name);
        let in_bar = current.is_some_and(|name| matches!(name, "scrubber" | "collapse" | "tray"
            | "tray-first" | "tray-prev" | "tray-next" | "tray-last"));
        let scroll_tool = current.is_some_and(|name| matches!(name, "scroll-field" | "scroll-method"
            | "scroll-amount-range" | "toolbar-amount" | "settings-amount" | "settings-auto" | "toolbar-auto" | "scroll-tray"));
        if current == Some("tts-rate-range") {
            let rate = (self.voice.settings.rate * 100.).round() as i32;
            let value = match key {
                "left" | "up" => Some(rate + 10),
                "right" | "down" => Some(rate - 10),
                "pageup" => Some(rate + 20),
                "pagedown" => Some(rate - 20),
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
                let target = match (self.voice.sheet, current, mods.shift) {
                    (voice::Sheet::Rate, Some("tts-rate"), false) | (voice::Sheet::Rate, Some("tts-voices"), true) => Some("tts-rate-range"),
                    (voice::Sheet::Rate, Some("tts-rate-range"), true) => Some("tts-rate"),
                    (voice::Sheet::Rate, Some("tts-rate-range"), false) => Some("tts-voices"),
                    (voice::Sheet::Voices, Some("voice-preview"), false) if self.controls.index(w) == Some(0) => Some("tts-auto"),
                    _ => None,
                };
                if let Some(name) = target {
                    self.controls.focus(name, w, cx);
                    return true;
                }
            }
            if self.voice.open && self.panel == Panel::None && current.is_none() && !mods.shift && !typing {
                for name in ["tts-prev", "tts-play", "tts-stop", "tts-next", "tts-rate"] {
                    if self.controls.bounds(name).is_some() {
                        self.controls.focus(name, w, cx);
                        return true;
                    }
                }
            }
            if self.panel == Panel::None && !self.voice.open && !typing && !in_bar && !scroll_tool && self.scroller.menu.is_none()
                && !self.soundtrack.menu && self.facing.menu.is_none() {
                if !e.is_held { self.action(Action::Toolbar, w, cx); }
            } else {
                let leaving_bar = current == Some("toolbar-auto") && !mods.shift;
                if self.scroller.editing.is_some() && self.scroll_input.focus_handle(cx).is_focused(w) {
                    self.commit_amount(cx);
                }
                self.typefaces.keyboard = false;
                if let Some((option, _)) = self.scroller.menu.take() {
                    option.change(self.scroller.cursor, &mut self.prefs);
                    self.save();
                }
                if leaving_bar {
                    w.focus(&self.focus, cx);
                    return true;
                }
                let menu = self.paper_open && self.controls.step_menu("paper-select", "paper", mods.shift, w, cx)
                    || self.typefaces.open && self.controls.step_menu("font-select", "typeface", mods.shift, w, cx);
                if !menu {
                    if mods.shift { w.focus_prev(cx); } else { w.focus_next(cx); }
                }
                self.focus_target_side(w, cx);
                self.reveal_control(w, cx);
                if let Some((name @ ("settings-amount" | "toolbar-amount"), _)) = self.controls.current(w) {
                    self.edit_amount(name == "settings-amount", w, cx);
                }
                cx.notify();
            }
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

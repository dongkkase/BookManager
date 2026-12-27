//! Document shortcuts must not leak through a settings or navigation panel.
use super::*;
use super::input::Action;
use gpui::{Focusable, KeyDownEvent};

impl Reader {
    pub(super) fn reveal_control(&self, w: &Window) {
        let Some((name, rect)) = self.controls.current(w) else { return; };
        if name == "paper" || name == "typeface" {
            let list = if name == "paper" { &self.paper_scroll } else { &self.typefaces.scroll };
            crate::keyboard::reveal(list, rect);
            return;
        }
        let scrollable = match self.panel {
            Panel::Settings => !matches!(name, "dismiss" | "typeface"),
            Panel::Contents | Panel::Highlights | Panel::Bookmarks | Panel::Find => matches!(name, "nav-entry" | "remove"),
            Panel::Speech => !name.starts_with("tts-"),
            Panel::BookmarkMenu => name == "bookmark-menu",
            Panel::BookmarkEditor => name == "remove-bookmark",
            _ => false,
        };
        let viewport = self.panel_scroll.bounds();
        if scrollable && rect.center().x >= viewport.left() && rect.center().x <= viewport.right() {
            crate::keyboard::reveal(&self.panel_scroll, rect);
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

    pub(super) fn control_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let cmd = mods.platform || mods.control;
        let field = [&self.search, &self.page_input, &self.scroll_input].into_iter()
            .find(|field| field.focus_handle(cx).is_focused(w));
        if field.is_some_and(|f| f.read(cx).marked_range.is_some()) { return true; }
        if key == "f" && cmd && !mods.alt && !matches!(self.panel, Panel::BookmarkEditor | Panel::Help) {
            if self.panel != Panel::Find {
                self.action(Action::Panel(Panel::Find), w, cx);
            } else {
                w.focus(&self.search.focus_handle(cx), cx);
            }
            self.search.update(cx, |input, cx| input.highlight_all(w, cx));
            return true;
        }
        let typing = field.is_some();
        if !cmd && !mods.alt && self.style_key(key, w, cx) { return true; }
        if !cmd && !mods.alt && self.scrolling() && self.scroll_control_key(key, w, cx) { return true; }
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
            if self.panel == Panel::None && !typing && !in_bar && !scroll_tool && self.scroller.menu.is_none()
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
                self.reveal_control(w);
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

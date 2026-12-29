//! Navigation and display settings remain open independently. A temporary
//! menu or a text selection owns the keyboard until it is dismissed.
use super::*;
use gpui::Focusable;

#[derive(Default)]
pub(super) struct Sides {
    pub(super) navigation: Panel,
    pub(super) settings: bool,
    pub(super) left: ScrollHandle,
    pub(super) snippets: std::cell::RefCell<snippets::Snippets>,
    pub(super) right: ScrollHandle,
    pub(super) dropdown_bottom: Option<f32>,
    last: Panel,
    nav_trigger: Option<&'static str>,
    settings_trigger: Option<&'static str>,
}

impl Panel {
    pub(super) fn side(self) -> bool {
        self.navigation() || self == Self::Settings
    }
}

impl Sides {
    pub(super) fn has(&self, panel: Panel) -> bool {
        if panel == Panel::Settings { self.settings }
        else { panel.navigation() && self.navigation == panel }
    }

    pub(super) fn active(&self) -> Panel {
        if self.has(self.last) { self.last }
        else if self.settings { Panel::Settings }
        else { self.navigation }
    }

    pub(super) fn close(&mut self, target: Panel) {
        if target == Panel::Settings || target == Panel::None {
            self.settings = false;
            self.settings_trigger = None;
        }
        if target.navigation() || target == Panel::None {
            self.navigation = Panel::None;
            self.nav_trigger = None;
        }
    }

    fn trigger(&self, panel: Panel) -> Option<&'static str> {
        if panel == Panel::Settings { self.settings_trigger } else { self.nav_trigger }
    }
}

impl Reader {
    pub(super) fn scroll_for(&self, panel: Panel) -> &ScrollHandle {
        if panel.navigation() { &self.sides.left }
        else if panel == Panel::Settings { &self.sides.right }
        else { &self.panel_scroll }
    }

    pub(super) fn open_side(&mut self, target: Panel, trigger: Option<&'static str>) {
        if target.navigation() {
            if self.chrome_motion.last_side != target { self.sides.left = ScrollHandle::new(); }
            if self.sides.navigation == Panel::None { self.sides.nav_trigger = trigger; }
            self.sides.navigation = target;
        } else {
            if !self.sides.settings { self.sides.settings_trigger = trigger; }
            self.sides.settings = true;
        }
        self.focus_side(target);
    }

    pub(super) fn focus_side(&mut self, target: Panel) {
        if !self.sides.has(target) { return; }
        self.sides.last = target;
        self.panel = target;
        self.chrome_motion.panel_trigger = self.sides.trigger(target);
    }

    pub(super) fn restore_side(&mut self) {
        if self.panel == Panel::None { self.focus_side(self.sides.active()); }
    }

    pub(super) fn focus_target_side(&mut self, w: &Window, cx: &Context<Self>) {
        if !self.panel.side() || self.sides.navigation == Panel::None || !self.sides.settings { return; }
        if self.search.focus_handle(cx).is_focused(w) {
            self.focus_side(self.sides.navigation);
        } else if let Some((name, rect)) = self.controls.current(w) {
            if matches!(name, "close-panel" | "nav-tab" | "nav-entry" | "remove") {
                self.focus_side(self.sides.navigation);
            } else if rect.center().y >= px(self.page_top_in_window())
                && rect.center().x >= px(self.viewport.w - 340.) {
                self.focus_side(Panel::Settings);
            }
        }
    }

    pub(super) fn close_side(&mut self, target: Panel, w: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.sides.trigger(target);
        self.sides.close(target);
        self.panel = Panel::None;
        self.chrome_motion.panel_trigger = None;
        self.restore_side();
        if let Some(name) = trigger.filter(|name| self.controls.bounds(name).is_some()) {
            self.controls.focus(name, w, cx);
        } else {
            self.focus.focus(w, cx);
        }
        cx.notify();
    }
}

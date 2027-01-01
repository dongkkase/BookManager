//! Interval and speed selects use the same popup in the player and its settings.
//! The cursor can move without updating playback until the user confirms it.
use super::*;

pub(in crate::audio) type Popup = crate::style::SelectPopup<Choice>;

impl Panel {
    pub(in crate::audio) fn active_choice(&self) -> Option<(Choice, usize)> {
        self.choice.as_ref().filter(|p| !p.motion.closing).map(|p| (p.field, p.cursor))
    }

    pub(in crate::audio) fn toggle_choice(&mut self, field: Choice, w: &mut Window, cx: &mut Context<Self>) {
        self.select_search = Default::default();
        self.controls.focus(field.name(), w, cx);
        if self.active_choice().is_some_and(|(open, _)| open == field) {
            self.close_choice(cx);
            return;
        }
        let Some(anchor) = self.controls.bounds(field.name()) else { return; };
        let labels = (0..field.len()).map(|i| field.label(i)).collect();
        self.choice = Some(Popup::new(field, anchor, labels, field.index(self.now.status.prefs), field.len() - 1, w, cx));
        cx.notify();
    }

    pub(in crate::audio) fn close_choice(&mut self, cx: &mut Context<Self>) {
        if cx.global::<settings::Motion>().reduced(cx) {
            self.choice = None;
        } else if let Some(popup) = &mut self.choice {
            popup.motion.advance(false, Instant::now());
        }
        cx.notify();
    }

    pub(in crate::audio) fn choice_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let active = self.controls.current(w).map(|(id, _)| id);
        if let Some((field, _)) = self.active_choice() {
            if active != Some(field.name()) || key == "tab" {
                self.close_choice(cx);
                return false;
            }
            match key {
                "escape" | "f4" => self.close_choice(cx),
                "up" if mods.alt => self.close_choice(cx),
                // GPUI sends one keyboard click on key-up.
                "enter" | "space" => {}
                _ => {
                    if let Some(popup) = &mut self.choice { popup.navigate(key, w, cx); }
                }
            }
            return true;
        }
        let Some(field) = active.and_then(Choice::from_control) else { return false; };
        if matches!(key, "up" | "down" | "f4") {
            if !e.is_held { self.toggle_choice(field, w, cx); }
            return true;
        }
        if let Some(prefix) = self.select_search.typed(e, w, cx) {
            let current = field.index(self.now.status.prefs);
            if let Some(i) = prefix.find(field.len(), Some(current), |i| field.label(i)) {
                self.act(Action::Apply(field, i), w, cx);
            }
            return true;
        }
        false
    }

    pub(in crate::audio) fn choice_view(&mut self, w: &mut Window, cx: &Context<Self>) -> Option<Div> {
        let popup = self.choice.as_mut()?;
        let field = popup.field;
        let anchor = popup.anchor;
        if !popup.anchored(self.controls.bounds(field.name()), w)
            || !popup.motion.closing && self.controls.current(w).map(|(id, _)| id) != Some(field.name()) {
            self.choice = None;
            return None;
        }
        let selected = field.index(self.now.status.prefs);
        let Some(list) = popup.view(selected, self.c, w, cx, move |s, i, w, cx| {
            s.act(Action::Apply(field, i), w, cx);
        }) else {
            self.choice = None;
            return None;
        };
        if popup.motion.closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) { s.close_choice(cx); }
        })))
    }
}

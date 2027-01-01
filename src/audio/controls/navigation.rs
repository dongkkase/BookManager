//! Keep navigation of an individual control separate from player-wide shortcuts.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::audio) enum Choice {
    Back,
    Forward,
    Speed,
}

impl Choice {
    pub(in crate::audio) fn from_control(active: &str) -> Option<Self> {
        [Self::Speed, Self::Back, Self::Forward].into_iter().find(|field| field.name() == active)
    }

    pub(in crate::audio) fn name(self) -> &'static str {
        match self {
            Self::Back => "skip-back",
            Self::Forward => "skip-front",
            Self::Speed => "rate",
        }
    }

    pub(in crate::audio) fn index(self, p: state::Preferences) -> usize {
        let seconds = match self {
            Self::Back => p.back,
            Self::Forward => p.forward,
            Self::Speed => return p.speed,
        };
        SKIPS.iter().position(|&s| s == seconds).unwrap_or(0)
    }

    pub(in crate::audio) fn len(self) -> usize {
        if self == Self::Speed { SPEEDS.len() } else { SKIPS.len() }
    }

    pub(in crate::audio) fn label(self, i: usize) -> String {
        if self == Self::Speed { format!("{}×", SPEEDS[i]) } else { format!("{}s", SKIPS[i]) }
    }

    pub(in crate::audio) fn command(self, i: usize) -> Command {
        if self == Self::Speed { Command::Rate(i) } else { Command::Interval(self == Self::Forward, SKIPS[i]) }
    }
}

fn step(key: &str, current: usize, last: usize) -> Option<usize> {
    Some(match key {
        "up" | "left" => current.saturating_sub(1),
        "down" | "right" => (current + 1).min(last),
        "home" => 0,
        "end" => last,
        _ => return None,
    })
}

pub(in crate::audio) fn range(key: &str, current: f64, last: f64, delta: f64) -> Option<f64> {
    Some(match key {
        "left" | "down" => current - delta,
        "right" | "up" => current + delta,
        "home" => 0.,
        "end" => last,
        "pageup" => current + last / 10.,
        "pagedown" => current - last / 10.,
        _ => return None,
    }.clamp(0., last))
}

impl Panel {
    pub(in crate::audio) fn reveal_track(&self, list: &UniformListScrollHandle, w: &Window, cx: &mut App) {
        crate::style::scroll::reveal_row(list, self.cursor, px(sheets::TRACK_HEIGHT), w, cx);
    }

    fn move_tab(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.sheet == Sheet::None {
            // At both breakpoints the audio element precedes the transport controls in tab order.
            let order = ["playlist", "bookmarks", "info", "fullscreen", "settings", "position",
                "mute", "volume", "prev", "back", "toggle", "ahead", "next", "rate", "queue"];
            let names = order.into_iter().filter(|&id| {
                if id == "queue" {
                    let list = &self.now.playlist;
                    list.ready && !list.failed && !list.queue.is_empty()
                } else { self.controls.bounds(id).is_some() }
            }).collect::<Vec<_>>();
            if names.is_empty() { return; }
            let current = if self.queue_focus.is_focused(w) { "queue" } else {
                self.controls.current(w).map(|(id, _)| id).unwrap_or_default()
            };
            let next = match names.iter().position(|&name| name == current) {
                Some(i) if reverse => (i + names.len() - 1) % names.len(),
                Some(i) => (i + 1) % names.len(),
                None if reverse => names.len() - 1,
                None => 0,
            };
            if names[next] == "queue" {
                self.queue_focus.focus(w, cx);
                self.reveal_track(&self.queue, w, cx);
                crate::keyboard::reveal(&self.page, self.queue.0.borrow().base_handle.bounds());
            } else {
                self.controls.focus(names[next], w, cx);
                if let Some(rect) = self.controls.bounds(names[next]) { crate::keyboard::reveal(&self.page, rect); }
            }
            return;
        }
        if self.sheet == Sheet::Bookmarks && let Some(time) = self.removed_mark.take() {
            // Navigate relative to the removed row even if the playback
            // worker has not sent the shorter list yet.
            let marks = &self.now.status.marks;
            let next = if reverse {
                marks.partition_point(|&t| t < time).checked_sub(1).map(|i| i * 2 + 1)
            } else {
                let i = marks.partition_point(|&t| t <= time);
                (i < marks.len()).then_some(i * 2)
            };
            if let Some(i) = next {
                self.queue_focus.focus(w, cx);
                self.mark_focus = Some(i);
                self.reveal_mark(i / 2);
            } else if reverse {
                self.controls.focus("add-mark", w, cx);
                self.settings.set_offset(Point::default());
            } else {
                self.dialog_focus.focus(w, cx);
            }
            return;
        }
        let was_list = self.queue_focus.is_focused(w);
        let marks = self.now.status.marks.len() * 2;
        if self.sheet == Sheet::Bookmarks && was_list && let Some(i) = self.mark_focus
            && let Some(next) = i.checked_add_signed(if reverse { -1 } else { 1 }).filter(|&j| j < marks) {
            self.mark_focus = Some(next);
            self.reveal_mark(next / 2);
            return;
        }
        if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        if self.queue_focus.is_focused(w) {
            match self.sheet {
                Sheet::Bookmarks if marks > 0 => {
                    let next = if reverse { marks - 1 } else { 0 };
                    self.mark_focus = Some(next);
                    self.reveal_mark(next / 2);
                }
                _ => self.reveal_track(self.active_list(), w, cx),
            }
        } else if let Some((name, rect)) = self.controls.current(w) && name != "close-sheet" {
            if name == "add-mark" { self.settings.set_offset(Point::default()); }
            else { crate::keyboard::reveal(&self.settings, rect); }
        }
    }

    pub(in crate::audio) fn control_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let reverse = e.keystroke.modifiers.shift;
        if key == "escape" { return false; }
        if key == "tab" {
            let handle = if self.sheet == Sheet::None { &self.page } else { &self.settings }.clone();
            let before = handle.offset();
            self.move_tab(reverse, w, cx);
            if handle.offset() != before { crate::style::scroll::reveal(&handle, before, w, cx); }
            return true;
        }
        // Native dialog scrolling still works with its sticky close button,
        // add button or a bookmark action focused. Leave selects and ranges
        // in charge of their own arrows, and Space activates focused buttons.
        if matches!(self.sheet, Sheet::Info | Sheet::Bookmarks | Sheet::Settings) {
            let active = self.controls.current(w).map(|(id, _)| id);
            let dialog = self.dialog_focus.is_focused(w);
            let can_scroll = matches!(active, None | Some("close-sheet" | "add-mark" | "timer" | "continuous"));
            if can_scroll && self.scroll_dialog(key, dialog, reverse, w, cx) { return true; }
        }
        if self.queue_focus.is_focused(w) {
            if self.sheet == Sheet::Bookmarks {
                if !e.is_held && matches!(key, "enter" | "space")
                    && let Some(i) = self.mark_focus && let Some(&t) = self.now.status.marks.get(i/2) {
                    self.act(Action::Send(if i%2 == 0 { Command::Seek(t) } else { Command::Delete(t) }), w, cx);
                }
                return true;
            }
            let list = &self.now.playlist;
            if matches!(key, "pageup" | "pagedown") {
                // Native listbox paging moves the viewport independently
                // of the selected row. An arrow reveals the selection again.
                let scroll = &self.active_list().0.borrow().base_handle;
                let step = crate::keyboard::page_step(scroll.bounds().size.height);
                let delta = if key == "pageup" { step } else { -step };
                crate::style::scroll::step(scroll, delta, w, cx);
                return true;
            }
            if matches!(key, "up" | "down" | "home" | "end") {
                let last = list.queue.len().saturating_sub(1);
                self.cursor = step(key, self.cursor, last).unwrap_or(self.cursor);
                self.reveal_track(self.active_list(), w, cx);
                return true;
            }
            if matches!(key, "space" | "enter") {
                if !e.is_held && !self.now.busy && self.cursor != list.index {
                    self.act(Action::Open(self.cursor), w, cx);
                }
                return true;
            }
            // The two lists share playback shortcuts. The header and all
            // dialog form controls continue to consume their own keys.
            if let Some(action) = self.playback_shortcut(key, e.is_held) {
                self.act(action, w, cx);
                return true;
            }
        }
        if let Some((name, _)) = self.controls.current(w) {
            let status = &self.now.status;
            if name == "position" && status.duration > 0. {
                if let Some(t) = range(key, status.position, status.duration, 0.1) {
                    self.act(Action::Send(Command::Seek(t)), w, cx);
                }
            } else if matches!(name, "volume" | "settings-volume") {
                let start = status.prefs.volume;
                if let Some(n) = range(key, f64::from(start), 100., 1.) {
                    self.act(Action::Send(Command::Volume(n as i32 - i32::from(start))), w, cx);
                }
            }
            return true;
        }
        self.sheet != Sheet::None
    }

    fn scroll_dialog(&self, key: &str, dialog: bool, reverse: bool, w: &Window, cx: &mut App) -> bool {
        if self.settings.max_offset().y <= px(0.) { return false; }
        let key = if dialog { crate::style::scroll::page_key(key, reverse) } else { key };
        let page = self.settings.bounds().size.height;
        crate::style::scroll::vertical_steps(&self.settings, key, px(40.), page, w, cx).is_some()
    }
}

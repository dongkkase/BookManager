//! Page turns stop at the final spread. A new forward input can then open
//! the next book in the same window, using the reader's existing file list.
use super::*;
use gpui::ScrollEvent;

pub(super) const HINT: &str = "마지막 페이지입니다. 다음장 입력을 한 번 더 하면 다음 파일이 열립니다.";

#[derive(Default)]
pub(super) struct State {
    pub(super) request: OpenRequests,
    pub(super) loading: bool,
    announced: Option<(Flow, usize)>,
    started_at_end: bool,
}

impl Reader {
    pub(super) fn has_next_file(&self) -> bool {
        !self.session.proof && self.session.index + 1 < self.session.paths.len()
    }

    pub(super) fn at_end(&self) -> bool {
        self.count() > 0 && if self.scrolling() {
            self.scroll_position() + 2. >= self.scroll_limit()
        } else {
            self.end_of(self.page) + 1 >= self.count()
        }
    }

    pub(super) fn can_step(&self, delta: i32) -> bool {
        if self.count() == 0 || self.adjacent.loading { return false; }
        if delta > 0 { return !self.at_end() || self.has_next_file(); }
        if self.scrolling() { self.scroll_position() > 0. } else { self.first_of(self.page) > 0 }
    }

    pub(super) fn update_end_hint(&mut self, cx: &mut Context<Self>) {
        if !self.has_next_file() || self.fatal || self.reflowing || self.adjacent.loading
            || self.animation.is_some() || self.facing.deferred.is_some() { return; }
        if !self.at_end() {
            self.adjacent.announced = None;
            if self.notice.as_deref() == Some(HINT) { self.notice = None; }
            return;
        }
        let mode = if self.scrolling() { Flow::Scroll } else if self.spread() { Flow::Spread } else { Flow::Single };
        let key = (mode, self.count());
        if self.adjacent.announced != Some(key) && self.ready(self.page) {
            self.adjacent.announced = Some(key);
            self.message(HINT, cx);
        }
    }

    pub(super) fn adjacent(&mut self, n: i32, w: &mut Window, cx: &mut Context<Self>) {
        if self.adjacent.loading || self.saved || self.session.proof { return; }
        let Some(index) = self.session.index.checked_add_signed(n as isize) else { return };
        let Some(path) = self.session.paths.get(index).cloned() else { return };
        self.cancel_motion(w, cx);
        self.scroller.stop();
        self.save();
        self.adjacent.loading = true;
        cx.notify();

        let queue = self.session.paths.to_vec();
        let snapshot = self.session.snapshot.clone();
        let shared = self.session.shared.clone();
        let request = self.adjacent.request.begin();
        let background = request.clone();
        let task = cx.background_spawn(async move { super::prepare(path, queue, snapshot, shared, &background) });
        cx.spawn_in(w, async move |weak, cx| {
            let result = task.await;
            if request.cancelled() { return; }
            let _ = weak.update_in(cx, |reader, w, cx| {
                reader.adjacent.loading = false;
                let Ok(Opened(session, bytes)) = result else {
                    let message = if n == 0 { "이 책을 다시 열 수 없습니다." } else { "인접한 파일을 열 수 없습니다." };
                    reader.notify_message(Tone::Error, message, cx);
                    return;
                };
                let Some(handle) = w.window_handle().downcast::<Reader>() else { return };
                let automated = reader.automated;
                // Keep window placement and fullscreen. Retire resources
                // owned by this book before replacing its GPUI view.
                reader.finish();
                reader.cancel_motion(w, cx);
                reader.interaction_cmd(interactions::Cmd::Close, w, cx);
                reader.clear_ambient(w, cx);
                reader.navigation_placeholder.clear(w, cx);
                if let Some(art) = reader.navigation_art.take() { cx.drop_image(art, Some(w)); }
                for (_, tile) in reader.cache.drain() {
                    cx.drop_image(tile.image, Some(w));
                }
                let id = preview::serial(false).fetch_add(1, Ordering::Relaxed);
                ACTIVE.set(Some((id, handle)));
                w.set_window_title(&session.name());
                w.replace_root(cx, move |w, cx| Reader::new(id, session, bytes, automated, w, cx));
            });
        }).detach();
    }
}

impl State {
    // Inertial deltas can continue after the last spread has appeared. Only a
    // gesture that started on that spread may cross a file boundary.
    pub(super) fn wheel(&mut self, event: &ScrollEvent, at_end: bool) -> bool {
        if !event.delta.precise() { return true; }
        match event.touch_phase {
            gpui::TouchPhase::Started => self.started_at_end = at_end,
            gpui::TouchPhase::Moved => {}
            _ => self.started_at_end = false,
        }
        self.started_at_end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{ScrollDelta, TouchPhase};

    #[test]
    fn coasting_across_the_last_page_does_not_open_the_next_book() {
        let mut state = State::default();
        let mut gesture = ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.),px(-12.))),
            touch_phase: TouchPhase::Started,
            ..Default::default()
        };
        assert!(!state.wheel(&gesture, false));
        gesture.touch_phase = TouchPhase::Moved;
        assert!(!state.wheel(&gesture, true));
        gesture.touch_phase = TouchPhase::Started;
        assert!(state.wheel(&gesture, true));
        gesture.touch_phase = TouchPhase::Moved;
        assert!(state.wheel(&gesture, true));
        gesture.touch_phase = TouchPhase::Ended;
        assert!(!state.wheel(&gesture, true));
        gesture.touch_phase = TouchPhase::Moved;
        assert!(!state.wheel(&gesture, true));
        gesture.delta = ScrollDelta::Lines(point(0., -1.));
        assert!(state.wheel(&gesture, true));
    }
}

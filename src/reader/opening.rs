//! Only the owner keeps a strong reference. Waiting for file I/O must
//! not keep a closed window or a superseded open request alive.
use std::sync::{Arc,Weak};

#[derive(Default)]
pub(crate) struct OpenRequests(Arc<()>);

#[derive(Clone)]
pub(crate) struct Request(Weak<()>);

impl OpenRequests {
    pub(crate) fn current(&self)->Request {Request(Arc::downgrade(&self.0))}

    pub(crate) fn cancel(&mut self) {self.0=Arc::new(());}

    pub(crate) fn begin(&mut self)->Request {
        self.cancel();
        self.current()
    }
}

impl Request {
    pub(crate) fn cancelled(&self)->bool {self.0.strong_count()==0}
}

#[derive(Default)]
pub(super) struct InitialRender {
    target: Option<(u64, usize)>,
    frames: u8,
    pub(super) refresh: bool,
    timeout: Option<gpui::Task<()>>,
}

impl InitialRender {
    // Wait for three consecutive ready frames for the same visible page.
    // Republishing a layout or restoring a different page restarts the count.
    fn settled(&mut self, ready: Option<(u64, usize)>) -> bool {
        if self.target != ready { self.frames = 0; }
        self.target = ready;
        if ready.is_some() { self.frames += 1; }
        self.frames >= 3
    }
}

impl super::Reader {
    pub(super) fn advance_opening(&mut self, w: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        use std::time::Duration;
        if self.initial_render.is_none() { return; }
        if self.fatal || (!self.reflowing && self.count() == 0) {
            self.initial_render = None;
            return;
        }
        let ready = self.ready(self.page).then_some((self.generation, self.page));
        let Some(state) = &mut self.initial_render else { return; };
        if state.settled(ready) {
            self.initial_render = None;
            return;
        }
        if ready.is_some() { w.request_animation_frame(); }
        // Proof windows have an in-memory manuscript, not a path to reopen.
        if !self.session.proof && state.timeout.is_none() {
            state.timeout = Some(cx.spawn(async move |reader, cx| {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                let _ = reader.update(cx, |s, cx| {
                    if let Some(initial) = &mut s.initial_render {
                        initial.refresh = true;
                        cx.notify();
                    }
                });
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_paint_needs_three_ready_frames_after_layout_or_page_changes() {
        let mut state = InitialRender::default();
        for target in [None, Some((1, 2)), Some((1, 2)), None, Some((1, 2)), Some((1, 3)), Some((1, 3)),
            Some((2, 3)), Some((2, 3))] {
            assert!(!state.settled(target));
        }
        assert!(state.settled(Some((2, 3))));
    }

    #[test]
    fn replacement_escape_and_window_release_retire_only_the_old_request() {
        let mut requests=OpenRequests::default();
        let pending_drop=requests.current();
        let first=requests.begin();
        let background=first.clone();
        assert!(pending_drop.cancelled());
        assert!(!first.cancelled() && !background.cancelled());
        let second=requests.begin();
        assert!(first.cancelled() && background.cancelled());
        assert!(!second.cancelled());
        requests.cancel();
        assert!(second.cancelled());
        let third=requests.begin();
        drop(requests);
        assert!(third.cancelled());
    }
}

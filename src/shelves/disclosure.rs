use super::*;
use crate::style::bezier;

const DURATION: f32 = 0.22;

#[derive(Default)]
pub(crate) struct Disclosure {
    source: Option<(usize, Route, bool)>,
    open: bool,
    settled: Option<(bool, f32)>,
    pub(super) anchor: rows::ResizeAnchor,
    tween: Option<(Instant, f32)>,
    pub(super) amount: f32,
    pub(super) outgoing: Option<Outgoing>,
}

pub(super) struct Outgoing {
    pub(super) entry: Entry,
    pub(super) scroll: ScrollHandle,
    start: Instant,
    pub(super) opacity: f32,
}

impl Disclosure {
    fn update(&mut self, source: (usize, Route, bool), open: bool, reduced: bool, now: Instant) {
        let value = u8::from(open) as f32;
        if self.source.is_none_or(|(generation, route, _)| (generation, route) != (source.0, source.1)) {
            self.settled = None;
        }
        if self.source != Some(source) || reduced {
            self.source = Some(source);
            self.tween = None;
            self.outgoing = None;
            self.amount = value;
        } else if self.open != open {
            self.anchor = Default::default();
            self.tween = Some((now, self.amount));
            self.outgoing = None;
        }
        self.open = open;
        if let Some((start, from)) = self.tween {
            let progress = now.saturating_duration_since(start).as_secs_f32() / DURATION;
            if progress >= 1. {
                self.tween = None;
                self.amount = value;
            } else {
                self.amount = from + (value - from) * bezier(progress, [0.22, 1., 0.36, 1.]);
            }
        }
        if let Some(old) = &mut self.outgoing {
            let progress = now.saturating_duration_since(old.start).as_secs_f32() / DURATION;
            if progress >= 1. { self.outgoing = None; }
            else { old.opacity = 1. - bezier(progress, [0., 0., 0.58, 1.]); }
        }
    }

    // The last frame can have the same rounded grid dimensions as its
    // predecessor. Recheck the selection once when the panel has settled.
    pub(super) fn settled_changed(&mut self, span: f32) -> bool {
        let Some((_, _, side)) = self.source else { return false; };
        if self.resizing() { return false; }
        let current = (side, span);
        self.settled.replace(current).is_some_and(|old| old != current)
    }

    pub(super) fn resizing(&self) -> bool { self.tween.is_some() }
    pub(crate) fn running(&self) -> bool { self.resizing() || self.outgoing.is_some() }

    pub(super) fn visible(&self, open: bool, side: bool) -> f32 {
        if self.source.is_some_and(|(_, _, right)| side == right) && open == self.open {
            self.amount
        } else {
            u8::from(open) as f32
        }
    }
}

impl Desk {
    pub(crate) fn advance_details(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let b = &self.browser;
        if !self.work.folder() || b.route == Route::Dashboard || (b.route == Route::Notes && self.notebook.feed)
            || !self.has_detail_panel() {
            self.details_motion = Disclosure::default();
            self.detail_entry = None;
            return;
        }
        let source = (self.generation, b.route, self.right_detail);
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let now = Instant::now();
        let animatable = self.details_motion.source == Some(source) && self.details_motion.open && self.detail && !reduced;
        self.details_motion.update(source, self.detail, reduced, now);
        let current = b.selection.active.filter(|_| b.selection.indices.len() == 1)
            .and_then(|ix| b.entries.get(ix).copied());
        let valid = |entry: Entry| match entry {
            Entry::Book(id) => id < self.lib.books.len(),
            Entry::Folder(id) => id < self.lib.folders.len(),
            _ => false,
        };
        if self.details_motion.outgoing.as_ref().is_some_and(|v| !valid(v.entry)) {
            self.details_motion.outgoing = None;
        }
        if self.detail_entry != current {
            let scroll = std::mem::take(&mut self.detail_scroll);
            self.details_motion.outgoing = self.detail_entry.filter(|old| animatable && valid(*old)
                && current.is_some_and(valid)).map(|entry| Outgoing { entry, scroll, start: now, opacity: 1. });
            self.detail_entry = current;
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        if self.details_motion.running() { w.request_animation_frame(); }
    }
}

#[cfg(test)]
mod tests {
    use super::{Disclosure, Duration, Instant, Route};

    #[test]
    fn resize_is_immediate_and_visibility_can_reverse_without_jumping() {
        let mut d = Disclosure::default();
        let now = Instant::now();
        let source = (3, Route::All, false);
        d.update(source, true, false, now);
        assert_eq!(d.amount, 1.);
        assert!(!d.settled_changed(320.));
        d.update(source, false, false, now);
        let mid = now + Duration::from_millis(70);
        d.update(source, false, false, mid);
        let partial = d.amount;
        assert!(partial > 0. && partial < 0.5);
        assert!(!d.settled_changed(320. * partial));
        d.update(source, true, false, mid);
        assert_eq!(partial, d.amount);
        d.update(source, true, false, mid + Duration::from_millis(221));
        assert_eq!(d.amount, 1.);
        assert!(!d.running());
        assert!(!d.settled_changed(320.));
        assert!(d.settled_changed(380.));
        d.update(source, false, true, mid);
        assert_eq!(d.amount, 0.);
        assert!(d.settled_changed(0.));
        assert!(!d.settled_changed(0.));
        d.update((3, Route::All, true), true, false, mid);
        assert!(d.settled_changed(320.));
        d.update((4, Route::All, true), true, false, mid);
        assert!(!d.settled_changed(400.));
        assert_eq!(d.amount, 1.);
        assert!(!d.running());
    }
}

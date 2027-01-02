//! Animate discrete scroll steps on the same handle that drives layout and hit testing.
use gpui::*;
use std::{cell::Cell, rc::{Rc, Weak}, time::{Duration, Instant}};

const DURATION: Duration = Duration::from_millis(150);

#[derive(Default)]
struct Active(Vec<Weak<Movement>>);
impl Global for Active {}

pub(crate) fn moving(cx: &App) -> bool {
    cx.try_global::<Active>().is_some_and(|active| active.0.iter().any(|run| run.strong_count() > 0))
}

pub(crate) fn panel_moving(handle: &ScrollHandle, w: &Window, cx: &App) -> bool {
    let window = w.window_handle().window_id();
    let panel = Viewport::Panel(handle.clone());
    cx.try_global::<Active>().is_some_and(|active| {
        active.0.iter().filter_map(Weak::upgrade).any(|run| {
            run.window == window && !run.stopped.get() && run.handle.same_region(&panel)
        })
    })
}

#[cfg(feature = "visual-checks")]
#[derive(Default)]
pub(crate) struct Samples(pub Vec<f32>);
#[cfg(feature = "visual-checks")]
impl Global for Samples {}

#[derive(Clone)]
enum Viewport {
    Panel(ScrollHandle),
    Rows(ListState),
}

impl Viewport {
    fn offset(&self) -> Point<Pixels> {
        match self {
            Self::Panel(handle) => handle.offset(),
            Self::Rows(list) => list.scroll_px_offset_for_scrollbar(),
        }
    }

    fn maximum(&self) -> Point<Pixels> {
        match self {
            Self::Panel(handle) => handle.max_offset(),
            Self::Rows(list) => list.max_offset_for_scrollbar(),
        }
    }

    fn set(&self, value: Point<Pixels>) {
        match self {
            Self::Panel(handle) => handle.set_offset(value),
            Self::Rows(list) => list.set_offset_from_scrollbar(value),
        }
    }

    fn same_region(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Panel(a), Self::Panel(b)) => a.bounds() == b.bounds(),
            (Self::Rows(a), Self::Rows(b)) => a.viewport_bounds() == b.viewport_bounds(),
            _ => false,
        }
    }

    fn anchor(&self) -> Option<ListOffset> {
        match self {
            Self::Panel(_) => None,
            Self::Rows(list) => Some(list.logical_scroll_top()),
        }
    }
}

struct Movement {
    window: WindowId,
    handle: Viewport,
    anchor: Cell<Option<ListOffset>>,
    to_end: bool,
    from: Point<Pixels>,
    target: Point<Pixels>,
    current: Cell<Point<Pixels>>,
    started: Instant,
    stopped: Cell<bool>,
}

fn limited(value: Point<Pixels>, max: Point<Pixels>) -> Point<Pixels> {
    point(value.x.clamp(-max.x, px(0.)), value.y.clamp(-max.y, px(0.)))
}

fn accumulate(from: Pixels, requested: Pixels, pending: Pixels) -> Pixels {
    // A reversal should move the viewport back immediately, without first
    // finishing a previous wheel notch in the opposite direction.
    if (pending > from && requested > from) || (pending < from && requested < from) {
        pending + (requested - from)
    } else { requested }
}

fn progress(elapsed: Duration) -> f32 {
    let remaining = 1. - (elapsed.as_secs_f32() / DURATION.as_secs_f32()).min(1.);
    1. - remaining * remaining * remaining
}

fn reduced(cx: &App) -> bool {
    cx.try_global::<crate::settings::Motion>().is_some_and(|m| m.reduced(cx))
}

// Text editors scroll a document anchor rather than a GPUI ScrollHandle.
// Emit only the distance covered since the previous layout.
#[derive(Default)]
pub(crate) struct Wheel {
    started: Option<Instant>,
    distance: Pixels,
    applied: Pixels,
}

impl Wheel {
    pub(crate) fn stop(&mut self) {
        self.started = None;
    }

    pub(crate) fn push(&mut self, event: &ScrollEvent, delta: Pixels, cx: &App) -> bool {
        if event.delta.precise() || event.source == ScrollSource::Touch {
            self.stop();
            return false;
        }
        self.step(delta, cx)
    }

    pub(crate) fn step(&mut self, delta: Pixels, cx: &App) -> bool {
        if reduced(cx) {
            self.stop();
            return false;
        }
        self.start(delta, Instant::now());
        true
    }

    fn start(&mut self, delta: Pixels, now: Instant) {
        let rest = if self.started.is_some() { self.distance - self.applied } else { px(0.) };
        self.distance = accumulate(px(0.), delta, rest);
        self.applied = px(0.);
        self.started = Some(now);
    }

    pub(crate) fn advance(&mut self, w: &mut Window, cx: &App) -> Option<Pixels> {
        let started = self.started?;
        let t = if reduced(cx) { 1. } else { progress(started.elapsed()) };
        if t < 1. { w.request_animation_frame(); }
        Some(self.update(t))
    }

    pub(crate) fn displacement(&mut self, w: &mut Window, cx: &App) -> Option<Pixels> {
        self.advance(w, cx)?;
        Some(self.applied)
    }

    fn update(&mut self, t: f32) -> Pixels {
        let next = self.distance * t;
        let delta = next - self.applied;
        self.applied = next;
        if t >= 1. { self.stop(); }
        delta
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn moving(&self) -> bool { self.started.is_some() }
}

impl Movement {
    fn frame(self: Rc<Self>, w: &Window) {
        w.on_next_frame(move |w, cx| {
            // Dragging the thumb, restoring a location or revealing a focused
            // control takes precedence over an animation already in progress.
            if self.stopped.get() { return; }
            let max = self.handle.maximum();
            let at = self.handle.offset();
            if let Some(anchor) = self.anchor.get() {
                // Wrapping a row can change its pixel offset while the same
                // logical row and offset within it remain at the top.
                if self.handle.anchor() != Some(anchor) { return; }
            } else if at != self.current.get() && at != limited(self.current.get(), max) {
                // Collapsing a section can clamp the previous frame to a new
                // scroll limit. Keep moving toward the focused control.
                return;
            }
            let t = if reduced(cx) { 1. } else { progress(self.started.elapsed()) };
            // Measuring newly visible rows can extend a nested list while
            // End is scrolling. Keep the horizontal position independent.
            let mut target = limited(self.target, max);
            if self.to_end { target.y = -max.y; }
            let next = if t >= 1. { target } else { self.from + (target - self.from) * t };
            let next = limited(next, max);
            #[cfg(feature = "visual-checks")]
            cx.default_global::<Samples>().0.push(f32::from(-next.y));
            if self.to_end && next == target && let Viewport::Rows(list) = &self.handle {
                // Unseen wrapped rows may be taller than their estimates.
                list.scroll_to_end();
            } else {
                self.handle.set(next);
            }
            self.current.set(self.handle.offset());
            self.anchor.set(self.handle.anchor());
            w.refresh();
            if next != target { self.frame(w); }
        });
    }
}

// GPUI applies its own line height, axis constraints and scroll direction
// before dispatching the element's on_scroll listener. Use that actual change.
fn animate(handle: Viewport, before: Point<Pixels>, relative: bool, w: &Window, cx: &mut App) {
    let requested = handle.offset();
    let max = handle.maximum();
    let to_end = !relative && requested.y < px(0.) && requested.y <= -max.y;
    let instant = before == requested || reduced(cx) || max == Point::default();
    let window = w.window_handle().window_id();
    let from = limited(before, max);
    let mut target = requested;
    let active = &mut cx.default_global::<Active>().0;
    active.retain(|weak| {
        let Some(run) = weak.upgrade() else { return false; };
        // A clone of this handle observes the same change from before to
        // requested. An independent pane still holds its last frame.
        if run.window != window || run.current.get() != before || run.handle.offset() != requested {
            return true;
        }
        // Home can arrive after End but before the first frame. Both offsets
        // still equal zero, so distinguish unrelated panels at the same offset.
        if before == requested && !run.handle.same_region(&handle) { return true; }
        run.stopped.set(true);
        if relative {
            target.x = accumulate(from.x, requested.x, run.target.x);
            target.y = accumulate(from.y, requested.y, run.target.y);
        }
        false
    });
    if instant {
        if to_end && let Viewport::Rows(list) = &handle { list.scroll_to_end(); }
        return;
    }
    let target = limited(target, max);
    handle.set(from);
    if from == target {
        if to_end && let Viewport::Rows(list) = &handle { list.scroll_to_end(); }
        return;
    }
    let run = Rc::new(Movement {
        anchor: Cell::new(handle.anchor()), current: Cell::new(handle.offset()),
        window, handle, to_end, from, target, started: Instant::now(), stopped: Cell::new(false),
    });
    active.push(Rc::downgrade(&run));
    #[cfg(feature = "visual-checks")]
    cx.default_global::<Samples>().0.clear();
    run.frame(w);
}

pub(crate) fn reveal(handle: &ScrollHandle, before: Point<Pixels>, w: &Window, cx: &mut App) {
    animate(Viewport::Panel(handle.clone()), before, false, w, cx);
}

// Resolve nested focus scrolling from the inside out before starting any
// animation. Outer panes need the destination of the inner control.
pub(crate) fn capture<const N: usize>(panes: [&ScrollHandle; N]) -> impl FnOnce(&Window, &mut App) {
    let offsets = panes.map(ScrollHandle::offset);
    move |w, cx| {
        for (handle, before) in panes.into_iter().zip(offsets) {
            if handle.offset() != before { reveal(handle, before, w, cx); }
        }
    }
}

fn nearest(offset: Pixels, start: Pixels, end: Pixels, low: Pixels, high: Pixels) -> Pixels {
    if end - start > high - low || start + offset < low {
        low - start
    } else if end + offset > high {
        high - end
    } else {
        offset
    }
}

// ScrollHandle measures its children before applying the viewport offset.
// Match GPUI's nearest-edge placement once those measurements are available.
pub(crate) fn reveal_item(handle: &ScrollHandle, index: usize, w: &Window, cx: &mut App) {
    let view = handle.bounds();
    let Some(item) = handle.bounds_for_item(index).filter(|_| view.size.height > px(0.)) else {
        handle.scroll_to_item(index);
        return;
    };
    let before = handle.offset();
    let max = handle.max_offset();
    let x = if max.x > px(0.) {
        nearest(before.x, item.left(), item.right(), view.left(), view.right())
    } else { before.x };
    let y = nearest(before.y, item.top(), item.bottom(), view.top(), view.bottom());
    handle.set_offset(limited(point(x, y), max));
    reveal(handle, before, w, cx);
}

pub(crate) fn align_top(handle: &ScrollHandle, index: usize, w: &Window, cx: &mut App) {
    let view = handle.bounds();
    let Some(item) = handle.bounds_for_item(index).filter(|_| view.size.height > px(0.)) else {
        handle.scroll_to_top_of_item(index);
        return;
    };
    let before = handle.offset();
    handle.set_offset(limited(point(before.x, view.top() - item.top()), handle.max_offset()));
    reveal(handle, before, w, cx);
}

// UniformList normally jumps to the row in prepaint. When the list has
// already been measured, use that same nearest edge as the destination.
pub(crate) fn reveal_row(list: &UniformListScrollHandle, row: usize, height: Pixels, w: &Window, cx: &mut App) {
    let mut state = list.0.borrow_mut();
    let top = height * row;
    let bottom = top + height;
    let Some(size) = state.last_item_size.filter(|s| s.item.height > px(0.) && bottom <= s.contents.height) else {
        drop(state);
        list.scroll_to_item(row, ScrollStrategy::Nearest);
        return;
    };
    state.deferred_scroll_to_item = None;
    let handle = state.base_handle.clone();
    drop(state);
    let before = handle.offset();
    let y = if top < -before.y { -top }
        else if bottom > size.item.height - before.y { size.item.height - bottom }
        else { before.y };
    handle.set_offset(point(before.x, y));
    reveal(&handle, before, w, cx);
}

fn shift(handle: &ScrollHandle, delta: Point<Pixels>, w: &Window, cx: &mut App) {
    let before = handle.offset();
    handle.set_offset(limited(before + delta, handle.max_offset()));
    animate(Viewport::Panel(handle.clone()), before, true, w, cx);
}

pub(crate) fn wheel_over_header(handle: &ScrollHandle, event: &ScrollEvent, w: &Window, cx: &mut App) {
    let delta = event.delta.pixel_delta(w.line_height());
    let y = if delta.y != px(0.) { delta.y } else { delta.x };
    if event.delta.precise() || event.source == ScrollSource::Touch {
        let at = handle.offset();
        handle.set_offset(limited(point(at.x, at.y + y), handle.max_offset()));
    } else {
        step(handle, y, w, cx);
    }
}

pub(crate) fn step(handle: &ScrollHandle, delta: Pixels, w: &Window, cx: &mut App) {
    shift(handle, point(px(0.), delta), w, cx);
}

pub(crate) fn horizontal(handle: &ScrollHandle, key: &str, w: &Window, cx: &mut App) {
    shift(handle, point(if key == "left" { px(40.) } else { px(-40.) }, px(0.)), w, cx);
}

// Return the requested change even while the first frame is pending. Nested
// panels use zero to hand the key to the outer region at a scroll boundary.
pub(crate) fn vertical(handle: &ScrollHandle, key: &str, w: &Window, cx: &mut App) -> Option<Pixels> {
    if handle.max_offset().y <= px(0.) { return None; }
    vertical_steps(handle, key, px(40.), crate::keyboard::page_step(handle.bounds().size.height), w, cx)
}

pub(crate) fn vertical_steps(handle: &ScrollHandle, key: &str, line: Pixels, page: Pixels, w: &Window, cx: &mut App) -> Option<Pixels> {
    vertical_key(Viewport::Panel(handle.clone()), key, line, page, w, cx)
}

pub(crate) fn list_key(list: &ListState, key: &str, line: Pixels, page: Pixels, w: &Window, cx: &mut App) -> bool {
    vertical_key(Viewport::Rows(list.clone()), key, line, page, w, cx).is_some()
}

fn vertical_key(handle: Viewport, key: &str, line: Pixels, page: Pixels, w: &Window, cx: &mut App) -> Option<Pixels> {
    let limit = handle.maximum().y;
    let before = handle.offset();
    let next = match key {
        "home" => px(0.),
        "end" => -limit,
        "up" => before.y + line,
        "down" => before.y - line,
        "pageup" => before.y + page,
        "pagedown" => before.y - page,
        _ => return None,
    }.clamp(-limit, px(0.));
    if key == "end" && let Viewport::Rows(list) = &handle {
        list.scroll_to_end();
    } else {
        handle.set(point(before.x, next));
    }
    animate(handle, before, !matches!(key, "home" | "end"), w, cx);
    Some(next - before.y)
}

pub(crate) fn page_key(key: &str, shift: bool) -> &str {
    if key == "space" {
        if shift { "pageup" } else { "pagedown" }
    } else { key }
}

fn wheel<T: InteractiveElement>(node: T, handle: Viewport, accept: impl Fn(&ScrollEvent) -> bool + 'static) -> T {
    let position = Cell::new(handle.offset());
    node.on_scroll(move |event, w, cx| {
        if !accept(event) {
            // GPUI maps the other axis to a one-axis viewport. Restore the
            // row position when the table handles the gesture horizontally.
            handle.set(position.get());
            return;
        }
        if !event.delta.precise() && event.source != ScrollSource::Touch {
            let before = position.get();
            if let Viewport::Rows(list) = &handle {
                // GPUI List coalesces multiple wheel events against the last
                // paint. Add each notch just once to the pending destination.
                let delta = event.delta.pixel_delta(px(20.)).y;
                if delta == px(0.) || !list.viewport_bounds().contains(&event.position) { return; }
                handle.set(limited(point(before.x, before.y + delta), handle.maximum()));
            }
            animate(handle.clone(), before, true, w, cx);
        }
        position.set(handle.offset());
    })
}

// One-off panels without an application-owned thumb still need a stable
// handle for consecutive frames. Reuse the element's existing lifetime.
#[derive(IntoElement)]
pub(crate) struct Area(pub Stateful<Div>);

impl RenderOnce for Area {
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        let Some(id) = Element::id(&self.0) else { return self.0; };
        let handle = w.with_global_id(id, |id, w| w.with_element_state(id, |previous: Option<ScrollHandle>, _| {
            let handle = previous.unwrap_or_default();
            (handle.clone(), handle)
        }));
        self.0.smooth_scroll(&handle)
    }
}

pub(crate) trait SmoothScroll<H>: Sized {
    fn smooth_scroll(self, handle: &H) -> Self {
        self.smooth_scroll_if(handle, |_| true)
    }

    fn smooth_scroll_if(self, handle: &H, accept: impl Fn(&ScrollEvent) -> bool + 'static) -> Self;
}

impl SmoothScroll<ListState> for Div {
    fn smooth_scroll_if(self, list: &ListState, accept: impl Fn(&ScrollEvent) -> bool + 'static) -> Self {
        wheel(self, Viewport::Rows(list.clone()), accept)
    }
}

impl SmoothScroll<ScrollHandle> for Stateful<Div> {
    fn smooth_scroll_if(self, handle: &ScrollHandle, accept: impl Fn(&ScrollEvent) -> bool + 'static) -> Self {
        wheel(self.track_scroll(handle), Viewport::Panel(handle.clone()), accept)
    }
}

impl SmoothScroll<UniformListScrollHandle> for UniformList {
    fn smooth_scroll_if(self, handle: &UniformListScrollHandle, accept: impl Fn(&ScrollEvent) -> bool + 'static) -> Self {
        wheel(self.track_scroll(handle), Viewport::Panel(handle.0.borrow().base_handle.clone()), accept)
    }
}

#[cfg(test)]
mod tests {
    use super::{DURATION, Wheel, accumulate, limited, nearest, progress};
    use gpui::{point, px};
    use std::time::{Duration, Instant};

    #[test]
    fn measured_children_reveal_only_the_hidden_edge() {
        let view = |start, end| nearest(px(-70.), px(start), px(end), px(20.), px(120.));
        assert_eq!(view(90., 190.), px(-70.));
        assert_eq!(view(85., 120.), px(-65.));
        assert_eq!(view(174., 211.), px(-91.));
        assert_eq!(view(144., 266.), px(-124.));
    }

    #[test]
    fn continuous_steps_accumulate_until_a_reversal_or_interruption() {
        let mut wheel = Wheel::default();
        let now = Instant::now();
        wheel.start(px(48.), now);
        assert_eq!(wheel.update(0.25), px(12.));
        wheel.start(px(48.), now);
        assert_eq!(wheel.update(1.), px(84.));
        assert!(wheel.started.is_none());
        wheel.start(px(48.), now);
        assert_eq!(wheel.update(0.25), px(12.));
        wheel.start(px(-48.), now);
        assert_eq!(wheel.update(1.), px(-48.));
        wheel.start(px(48.), now);
        wheel.stop();
        wheel.start(px(24.), now);
        assert_eq!(wheel.update(1.), px(24.));
    }

    #[test]
    fn a_scroll_eases_out_and_stops_at_its_exact_destination() {
        assert_eq!(progress(Duration::ZERO), 0.);
        let half = progress(DURATION / 2);
        assert!(half > 0.5 && half < 1.);
        assert_eq!(progress(DURATION), 1.);
        assert_eq!(progress(DURATION * 3), 1.);
        assert_eq!(limited(point(px(-90.), px(15.)), point(px(32.), px(48.))), point(px(-32.), px(0.)));
        assert_eq!(accumulate(px(-30.), px(-42.), px(-40.)), px(-52.));
        assert_eq!(accumulate(px(-30.), px(-24.), px(-40.)), px(-24.));
    }
}

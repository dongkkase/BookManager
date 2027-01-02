use super::*;
use crate::style::{Visibility, ease};

struct Hover {
    entry: Entry,
    view: View,
    lift: Visibility,
    light: Visibility,
    offset: f32,
    brightness: f32,
}

impl Hover {
    fn sample_cover(&mut self, on: bool, reduced: bool, now: Instant) {
        if self.view == View::Grid {
            self.offset = -2. * self.lift.reversible(on && !reduced, 300., reduced, now);
        }
        self.brightness = self.light.reversible(on, 120., reduced, now);
    }
}

struct Highlight {
    entry: Entry,
    seen: bool,
    fill: Visibility,
    selected: Visibility,
    current: Visibility,
}

#[derive(Clone, Copy, Default)]
pub(super) struct RowPaint {
    pub hover: f32,
    pub fill: f32,
    pub selected: f32,
    pub current: f32,
}

#[derive(Default)]
pub(crate) struct Effects {
    pub(super) zoom: layout::Zoom,
    hovered: Option<(usize, Entry)>,
    items: HashMap<usize, Hover>,
    rows: HashMap<usize, Highlight>,
    arrivals: HashMap<usize, (Instant, f32)>,
}

impl Effects {
    pub(crate) fn clear_hover(&mut self) {
        self.hovered = None;
        self.items.clear();
        self.rows.clear();
    }

    pub(crate) fn cover_loaded(&mut self, id: usize) {
        self.arrivals.insert(id, (Instant::now(), 0.));
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn fading(&self) -> bool {
        self.zoom.running() || !self.arrivals.is_empty() || self.items.values().any(|i| i.light.running() || i.lift.running())
            || self.rows.values().any(|r| r.fill.running() || r.selected.running() || r.current.running())
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn first(&self) -> Option<[f32; 2]> {
        self.items.get(&0).map(|v| [v.offset, v.brightness])
    }

    pub(crate) fn frame(&mut self, w: &mut Window, cx: &App) {
        // Only mounted rows transition. Recycled slots must start with the
        // new entry's selection, even during a long marquee or Select All.
        self.rows.retain(|_, row| std::mem::take(&mut row.seen));
        if self.arrivals.is_empty() && self.items.is_empty() { return; }
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let now = Instant::now();
        self.arrivals.retain(|_, (start, opacity)| {
            let ratio = now.duration_since(*start).as_secs_f32() / 0.14;
            if reduced || ratio >= 1. { return false; }
            *opacity = ease(ratio);
            true
        });
        let mut animate = !self.arrivals.is_empty();
        self.items.retain(|&slot, item| {
            let on = self.hovered == Some((slot, item.entry));
            if item.view == View::Table {
                item.brightness = item.light.ease_out(on, 300., reduced, w);
            } else {
                item.sample_cover(on, reduced, now);
                animate |= item.lift.running() || item.light.running();
            }
            on || item.lift.running() || item.light.running()
        });
        if animate { w.request_animation_frame(); }
    }

    pub(crate) fn opacity(&self, id: usize) -> f32 {
        self.arrivals.get(&id).map_or(1., |&(_, opacity)| opacity)
    }

    pub(super) fn highlight(&mut self, item: ShelfItem, view: View, hover: f32, w: &mut Window, cx: &App) -> RowPaint {
        let tinted = item.preview.unwrap_or(item.selected);
        let initial = || Highlight {
            entry: item.entry, seen: true,
            fill: Visibility::new(tinted), selected: Visibility::new(item.selected), current: Visibility::new(item.current),
        };
        let row = self.rows.entry(item.ix).or_insert_with(initial);
        if row.entry != item.entry { *row = initial(); }
        row.seen = true;
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let mut tween = |fade: &mut Visibility, show| {
            if view == View::Table { fade.ease_out(show, 300., reduced, w) }
            else { fade.frame(show, 120., reduced, w) }
        };
        RowPaint {
            hover,
            fill: tween(&mut row.fill, tinted),
            selected: tween(&mut row.selected, item.selected),
            current: tween(&mut row.current, item.current),
        }
    }

    pub(crate) fn drag_hover(&mut self, hovered: Option<(usize, Entry)>, view: View) {
        self.change_hover(hovered, view, Instant::now());
    }

    pub(crate) fn hover(&mut self, slot: usize, entry: Entry, view: View, on: bool) -> bool {
        if !on && self.hovered != Some((slot, entry)) { return false; }
        self.change_hover(on.then_some((slot, entry)), view, Instant::now())
    }

    fn change_hover(&mut self, next: Option<(usize, Entry)>, view: View, now: Instant) -> bool {
        if self.hovered == next { return false; }
        // Reverse at the pointer event, not one redraw later. Both the
        // departing and arriving cards use the same instant.
        if let Some((ix, _)) = self.hovered && let Some(item) = self.items.get_mut(&ix)
            && item.view != View::Table {
            item.sample_cover(false, false, now);
        }
        self.hovered = next;
        if let Some((ix, entry)) = next {
            let fresh = || Hover {
                entry, view, lift: Visibility::new(false), light: Visibility::new(false), offset: 0., brightness: 0.,
            };
            let item = self.items.entry(ix).or_insert_with(fresh);
            if item.entry != entry || item.view != view { *item = fresh(); }
            if view != View::Table { item.sample_cover(true, false, now); }
        }
        true
    }

    pub(crate) fn values(&self, slot: usize, entry: Entry) -> (f32, f32) {
        self.items.get(&slot).filter(|v| v.entry == entry).map_or((0., 0.), |v| (v.offset, v.brightness))
    }
}

pub(super) fn bright(color: u32, amount: f32) -> u32 {
    let factor = 1. + 0.08 * amount;
    let channel = |shift: u32| ((((color >> shift) & 255) as f32 * factor).round() as u32).min(255) << shift;
    channel(0) | channel(8) | channel(16)
}

#[cfg(test)]
mod tests {
    use super::{Effects, Entry, View};

    #[test]
    fn fast_pointer_reversals_keep_the_current_position_and_shorten_the_return() {
        use std::time::{Duration, Instant};
        let mut fx = Effects::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let file = Some((0, Entry::Book(2)));
        let folder = Some((1, Entry::Folder(3)));
        fx.change_hover(file, View::Grid, at(0));
        fx.change_hover(folder, View::Grid, at(60));
        let (y, light) = fx.values(0, Entry::Book(2));
        assert!(y < -0.5 && y > -0.7 && light > 0.8 && light < 0.81);
        fx.change_hover(file, View::Grid, at(85));
        let (return_y, return_light) = fx.values(0, Entry::Book(2));
        assert!(return_y > y && return_y < 0. && return_light > 0. && return_light < light);
        let previous = fx.items.get_mut(&1).unwrap();
        previous.sample_cover(false, false, at(130));
        assert_eq!((previous.offset, previous.brightness), (0., 0.));
        let active = fx.items.get_mut(&0).unwrap();
        active.sample_cover(true, false, at(390));
        assert_eq!((active.offset, active.brightness), (-2., 1.));
        active.sample_cover(true, true, at(391));
        assert_eq!((active.offset, active.brightness), (0., 1.));
    }

    #[test]
    fn a_reused_virtual_row_never_keeps_another_books_hover() {
        let mut fx = Effects::default();
        let start = std::time::Instant::now();
        fx.change_hover(Some((0, Entry::Book(2))), View::Grid, start);
        fx.change_hover(Some((1, Entry::Folder(3))), View::Grid, start + std::time::Duration::from_millis(300));
        fx.hover(0, Entry::Book(2), View::Grid, false);
        assert_eq!(fx.hovered, Some((1, Entry::Folder(3))));
        assert!(!fx.hover(1, Entry::Folder(3), View::Grid, true));
        assert_eq!(fx.values(0, Entry::Book(2)), (-2., 1.));
        assert_eq!(fx.values(0, Entry::Book(7)), (0., 0.));
        fx.clear_hover();
        assert!(fx.items.is_empty());
    }
}

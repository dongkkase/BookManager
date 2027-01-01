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
        if !self.arrivals.is_empty() { w.request_animation_frame(); }
        self.items.retain(|&slot, item| {
            let on = self.hovered == Some((slot, item.entry));
            item.offset = if item.view == View::Grid { -2. * item.lift.frame(on && !reduced, 300., reduced, w) } else { 0. };
            item.brightness = if item.view == View::Table {
                item.light.ease_out(on, 300., reduced, w)
            } else { item.light.frame(on, 120., reduced, w) };
            on || item.lift.running() || item.light.running()
        });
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
        if let Some((ix, entry)) = hovered { self.hover(ix, entry, view, true); }
        else { self.hovered = None; }
    }

    pub(crate) fn hover(&mut self, slot: usize, entry: Entry, view: View, on: bool) {
        if on {
            self.hovered = Some((slot, entry));
            if self.items.get(&slot).is_some_and(|item| item.entry == entry) { return; }
            self.items.insert(slot, Hover {
                entry, view, lift: Visibility::new(false), light: Visibility::new(false), offset: 0., brightness: 0.,
            });
        } else if self.hovered == Some((slot, entry)) {
            self.hovered = None;
        }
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

impl Desk {
    pub(super) fn shelf_image(&self, image: Picture, light: f32, size: [f32; 2], radius: f32, fit: fn() -> ObjectFit) -> Div {
        let [width, height] = size;
        let frame = div().relative().flex_none().w(px(width)).h(px(height)).rounded(px(radius)).overflow_hidden();
        let layer = |source| img(source).size_full().object_fit(fit()).rounded(px(radius));
        if light > 0. && let Some(highlight) = self.thumbnails.highlight(&image) {
            if light >= 1. { return frame.child(layer(highlight)); }
            return frame.child(layer(image)).child(layer(highlight).absolute().top_0().left_0().opacity(light));
        }
        frame.child(layer(image))
    }

    pub(super) fn shelf_photo(&self, id: usize, width: f32, height: f32, radius: f32, light: f32) -> Div {
        if light > 0. && let Some(source) = self.picture_for(id) {
            let image = self.thumbnails.fit(source, width, height, false);
            return self.shelf_image(image, light, [width, height], radius, || ObjectFit::Cover);
        }
        self.book_cover(id, width, height, radius)
    }
}

#[cfg(test)]
mod tests {
    use super::{Effects, Entry, View};

    #[test]
    fn a_reused_virtual_row_never_keeps_another_books_hover() {
        let mut fx = Effects::default();
        fx.hover(0, Entry::Book(2), View::Grid, true);
        fx.items.get_mut(&0).unwrap().offset = -1.;
        fx.hover(1, Entry::Folder(3), View::Grid, true);
        fx.hover(0, Entry::Book(2), View::Grid, false);
        assert_eq!(fx.hovered, Some((1, Entry::Folder(3))));
        assert_eq!(fx.values(0, Entry::Book(2)), (-1., 0.));
        assert_eq!(fx.values(0, Entry::Book(7)), (0., 0.));
        fx.clear_hover();
        assert!(fx.items.is_empty());
    }
}

//! The legacy library overlay centers the five newest jackets. Layout motion
//! and the arrival of a new jacket run on independent clocks.
use super::*;

#[cfg(target_os = "macos")]
use gpui_platform_apple::card::slide;
#[cfg(target_os = "windows")]
use gpui_renderer_d3d11::card::slide;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn slide(node: Div, _: f32, contents: impl FnOnce(Div) -> Div) -> Div { contents(node) }

const WIDTH: f32 = 213.;
const HEIGHT: f32 = 297.;
const STRIDE: f32 = WIDTH + 12.;
const STAGE: f32 = HEIGHT + 12.;

fn position(index: usize, count: usize) -> f32 {
    (index as f32 - (count as f32 - 1.) * 0.5) * STRIDE
}

#[derive(Clone, Copy)]
struct Movement {
    from: f32,
    to: f32,
    start: Instant,
    entered: Instant,
}

impl Movement {
    fn new(x: f32, now: Instant) -> Self {
        Self { from: x, to: x, start: now, entered: now }
    }

    fn layout(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.start).as_secs_f32() / 0.48;
        self.from + (self.to - self.from) * style::bezier(t, [0., 0., 0.58, 1.])
    }

    fn move_to(&mut self, x: f32, now: Instant) {
        if x == self.to { return; }
        self.from = self.layout(now);
        self.to = x;
        self.start = now;
    }

    fn at(&self, now: Instant) -> (f32, f32) {
        let t = now.saturating_duration_since(self.entered).as_secs_f32() / 0.52;
        let opacity = style::bezier(t, [0.18, 0.86, 0.32, 1.]);
        (self.layout(now) + 180. * (1. - opacity), opacity)
    }

    fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.entered) < Duration::from_millis(520)
            || self.from != self.to && now.saturating_duration_since(self.start) < Duration::from_millis(480)
    }
}

pub(super) struct Tile {
    pub item: Card,
    motion: Movement,
}

impl Tile {
    fn new(item: Card, x: f32, now: Instant) -> Self {
        debug_assert!(!matches!(item.image, Some(Thumbnail::Encoded(_))));
        Self { item, motion: Movement::new(x, now) }
    }

    pub(super) fn picture(&self) -> Option<&art::Picture> {
        match &self.item.image {
            Some(Thumbnail::Ready(pic)) => Some(pic),
            _ => None,
        }
    }

    pub fn release(self, w: &mut Window, cx: &mut Context<Panel>) {
        if let Some(Thumbnail::Ready(pic)) = self.item.image { cx.drop_image(pic, Some(w)); }
    }
}

impl Panel {
    pub(super) fn update_cards(&mut self, cards: Vec<Card>, w: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let count = cards.len();
        let mut old = std::mem::take(&mut self.cards);
        // A replay can wrap even a two-book set. The first tile exits left
        // while its replacement enters at the right, never through the other books.
        if count > 1 && count == old.len() && old[1].item.key == cards[0].key {
            let mut leaving = old.remove(0);
            leaving.motion.move_to(position(0, count) - STRIDE, now);
            if let Some(previous) = self.leaving.replace(leaving) { previous.release(w, cx); }
        }
        for (index, item) in cards.into_iter().enumerate() {
            let x = position(index, count);
            let tile = if let Some(i) = old.iter().position(|v| v.item.key == item.key) {
                let mut tile = old.remove(i);
                if tile.item.version != item.version {
                    let mut replacement = Tile::new(item, x, now);
                    replacement.motion = tile.motion;
                    tile.release(w, cx);
                    tile = replacement;
                }
                tile.motion.move_to(x, now);
                tile
            } else {
                Tile::new(item, x, now)
            };
            self.cards.push(tile);
        }
        for tile in old { tile.release(w, cx); }
    }

    pub(super) fn retire_card(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.leaving.as_ref().is_some_and(|v| !v.motion.moving(Instant::now()))
            && let Some(tile) = self.leaving.take() {
            if !self.cards.iter().any(|card| card.item.version == tile.item.version) {
                tile.release(w, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn slides(&self, width: f32, height: f32, w: &mut Window) -> Div {
        let stage = (width - 80.).clamp(1., 770.);
        let scale = (height / 620.).clamp(0.5, 1.);
        let stage_height = STAGE * scale;
        let fade = (stage * 0.06).round().max(1.);
        let mut area = div().relative().overflow_hidden().w(px(stage)).h(px(stage_height)).flex_none();
        let now = Instant::now();
        let weight = if cfg!(target_os = "macos") && interface::uses_bundled_face() { 600. } else { 800. };
        let face = Lettering::workspace(11., weight, 0xffffff);
        let line_height = leading(face.size, 1.25);
        let dpi = w.scale_factor();
        let snap = |n: f32| (n * dpi).round() / dpi;
        for (tile, exiting) in self.leaving.iter().map(|tile| (tile, true))
            .chain(self.cards.iter().map(|tile| (tile, false))) {
            if tile.motion.moving(now) { w.request_animation_frame(); }
            let (center, mut opacity) = tile.motion.at(now);
            if exiting {
                let t = now.saturating_duration_since(tile.motion.start).as_secs_f32() / 0.48;
                opacity *= 1. - style::bezier(t, [0., 0., 0.58, 1.]);
            }
            let zoom = scale * (0.97 + 0.03 * opacity);
            let card = snap(WIDTH * zoom);
            let h = snap(HEIGHT * zoom);
            let x = (stage - card) * 0.5 + center * scale;
            if x + card <= 0. || x >= stage || opacity == 0. { continue; }
            let left = snap(x);
            let top = snap((stage_height - h) * 0.5);
            let name = intake::filename(&tile.item.key);
            let label = face.truncate(&name, px(card - 20.), w);
            let cover = tile.picture().or(self.placeholder.as_ref());
            let frame = div().absolute().left(px(left)).top_0().w(px(card)).h_full();
            area = area.child(slide(frame, x - left, |mut frame| {
                // Paint a single canvas per visible mask span. In particular,
                // don't lay out the whole image, gradients and text 28 times.
                for (a, b, alpha) in rail_mask(stage, fade, left, card) {
                    let offset = point(px(left - a), px(top));
                    let label = label.clone();
                    let image = cover.cloned();
                    let placeholder = tile.picture().is_none();
                    let artwork = canvas(|_, _, _| (), move |bounds, _, w, cx| {
                        let rect = Bounds::new(bounds.origin + offset, size(px(card), px(h)));
                        paint(rect, image.as_ref(), placeholder, &label, line_height, w, cx);
                    });
                    frame = frame.child(div().absolute().left(px(a - left)).top_0().w(px(b - a)).h_full()
                        .overflow_hidden().opacity(opacity * alpha).child(artwork.size_full()));
                }
                frame
            }));
            // The re-entering copy owns the hint when a short set wraps.
            if exiting { continue; }
            let caption_height = line_height + 48.;
            let hint = div().absolute().left(px(x)).top(px(top + h - caption_height))
                .w(px(card)).h(px(caption_height)).id(("lock-caption", tile.item.version as usize));
            area = area.child(style::title_hint(hint, tile.item.key.to_string_lossy().into_owned(), self.theme));
        }
        area
    }
}

fn paint(rect: Bounds<Pixels>, cover: Option<&art::Picture>, placeholder: bool, label: &ShapedLine,
    line_height: f32, w: &mut Window, cx: &mut App) {
    let corners = px(8.).into();
    w.paint_drop_shadows(rect, corners, &shadow(0x0000006b, 18., 20.));
    let background = if placeholder {
        linear_gradient(180., linear_color_stop(rgba(0x1e303cf2), 0.), linear_color_stop(rgba(0x0c1217f5), 1.))
    } else { Background::from(rgba(0x0c1012e0)) };
    w.paint_quad(gpui::fill(rect, background).corner_radii(corners).border_widths(px(1.)).border_color(rgba(0x7db1d257)));
    let inner = rect.inset(px(1.));
    if let Some(pic) = cover {
        let fit = if placeholder { ObjectFit::Contain } else { ObjectFit::Cover };
        let bounds = fit.get_bounds(inner, pic.size(0));
        let _ = w.paint_image(inner, bounds, px(7.).into(), pic.clone(), 0, false);
    }
    let caption = px(line_height + 48.);
    let start = inner.bottom() - caption;
    let split = (caption * 0.7).round();
    let shade = |top, h, from, to| gpui::fill(Bounds::new(point(inner.left(), top), size(inner.size.width, h)),
        linear_gradient(180., linear_color_stop(rgba(from), 0.), linear_color_stop(rgba(to), 1.)));
    w.paint_quad(shade(start, split, 0, 0x000000d1));
    w.paint_quad(shade(start + split, caption - split, 0x000000d1, 0x000000f0)
        .corner_radii(Corners { bottom_left: px(7.), bottom_right: px(7.), ..Default::default() }));
    let origin = point(inner.left() + px(9.), inner.bottom() - px(line_height + 8.));
    let _ = label.paint(origin, px(line_height), TextAlign::Left, None, w, cx);
}

// GPUI clips rectangular layers. Subdivide only the short fading ends of
// the rail, leaving each interior cover and its caption in one layer.
fn rail_mask(stage: f32, fade: f32, x: f32, width: f32) -> impl Iterator<Item = (f32, f32, f32)> {
    const STEPS: usize = 28;
    let start = if x >= fade { STEPS } else { 0 };
    let end = if x + width <= stage - fade { STEPS } else { 2 * STEPS };
    (start..=end).filter_map(move |i| {
        let (left, right, alpha) = if i == STEPS {
            (fade, stage - fade, 1.)
        } else {
            let step = i.min(2 * STEPS - i);
            let a = (fade * step as f32 / STEPS as f32).round();
            let b = (fade * (step + 1) as f32 / STEPS as f32).round();
            let opacity = (a + b) * 0.5 / fade;
            if i < STEPS { (a, b, opacity) } else { (stage - b, stage - a, opacity) }
        };
        (right > x && left < x + width && right > left).then_some((left, right, alpha))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn decoding_a_jacket_does_not_spend_its_entrance_time() {
        let mut encoded = Vec::new();
        image::DynamicImage::new_rgb8(4, 4).write_to(&mut std::io::Cursor::new(&mut encoded), image::ImageFormat::Png).unwrap();
        let mut card = Card {
            version: 1,
            key: std::sync::Arc::from(std::path::Path::new("하늘.cbz")),
            image: Some(Thumbnail::Encoded(std::sync::Arc::new(encoded))),
        };
        let copy = card.clone();
        assert!(decode_cards(std::slice::from_mut(&mut card)).is_empty());
        let now = Instant::now();
        let tile = Tile::new(card.clone(), 0., now);
        assert!(tile.picture().is_some());
        assert_eq!(tile.motion.at(now), (180., 0.));
        let mut copy = copy;
        copy.version = 2;
        assert_eq!(decode_cards(&mut [card, copy]), [2]);
    }

    #[::core::prelude::v1::test]
    fn card_motion_does_not_restart_on_texture_or_layout_changes() {
        let now = Instant::now();
        let mut motion = Movement::new(position(0, 1), now);
        let at = |millis| now + Duration::from_millis(millis);
        assert_eq!(motion.at(now), (180., 0.));
        let halfway = motion.at(at(210));
        motion.move_to(position(0, 2), at(210));
        assert_eq!(motion.at(at(210)), halfway);
        let before = motion.at(at(315));
        motion.move_to(position(0, 3), at(315));
        assert_eq!(motion.at(at(315)), before);
        motion.move_to(position(0, 3), at(620));
        assert_eq!(motion.at(at(795)), (-225., 1.));
        assert!(!motion.moving(at(795)));
        assert_eq!(position(0, 5), -450.);
        assert_eq!(position(4, 5), 450.);
    }

    #[::core::prelude::v1::test]
    fn stage_fades_at_the_edges_without_splitting_interior_cards() {
        for (stage, fade, width) in [(770., 46., 213.), (650., 39., 213.)] {
            let center = rail_mask(stage, fade, 210., width).collect::<Vec<_>>();
            assert_eq!(center, [(fade, stage - fade, 1.)]);
            let spans = rail_mask(stage, fade, -20., stage + 40.).collect::<Vec<_>>();
            assert_eq!(spans.first().unwrap().0, 0.);
            assert_eq!(spans.last().unwrap().1, stage);
            for pair in spans.windows(2) {
                assert_eq!(pair[0].1, pair[1].0);
                assert_eq!(pair[0].2 < pair[1].2, pair[0].0 < fade);
            }
            for (a, b) in spans.iter().zip(spans.iter().rev()) {
                assert_eq!(a.2, b.2);
                assert!(a.2 > 0. && a.2 <= 1.);
            }
        }
    }
}

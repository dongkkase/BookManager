//! The backdrop stays fixed to the window. Image glows travel with each
//! visible page, so reversing a spread also reverses its two light sources.
use super::*;
use super::view::at;
use gpui::{Div, ObjectFit, img, rgba};
use image::{Rgba, RgbaImage};

const WASHES: [([f32; 3], f32, [f32; 3]); 5] = [
    ([52., 152., 219.], 0.48, [18., 26., 38.]),
    ([155., 89., 182.], 0.44, [30., 18., 38.]),
    ([46., 204., 113.], 0.38, [14., 32., 22.]),
    ([231., 76., 60.], 0.34, [38., 16., 18.]),
    ([241., 196., 15.], 0.30, [40., 34., 16.]),
];

fn gradient(view: Size, page: usize) -> RgbaImage {
    let (light, strength, shade) = WASHES[page % WASHES.len()];
    let (width, height) = (view.w.max(1.) + 128., view.h.max(1.) + 128.);
    let scale = 192. / width.max(height);
    let radial = |x: f32, y: f32, stop: f32| {
        let radius = ((x.max(1. - x) * width).hypot(y.max(1. - y) * height) * stop).max(1.);
        move |u: f32, v: f32| (1. - (u - x * width).hypot(v - y * height) / radius).max(0.)
    };
    let first = radial(0.28, 0.24, 0.42);
    let second = radial(0.78, 0.72, 0.48);
    let center = radial(0.5, 0.5, 1.);
    RgbaImage::from_fn((width * scale).ceil() as u32, (height * scale).ceil() as u32, |x, y| {
        let u = (x as f32 + 0.5) / scale;
        let v = (y as f32 + 0.5) / scale;
        let base = 16. + 9. * (u + v) / (width + height);
        let a = strength * first(u, v);
        let b = 0.96 * second(u, v);
        let dim = 0.22 + 0.38 * v / height;
        let vignette = 0.58 + 0.42 * center(u, v);
        let rgb: [f32; 3] = std::array::from_fn(|i| {
            let color = (base * (1. - b) + shade[i] * b) * (1. - a) + light[i] * a;
            (color * (1. - dim) + 12. * dim) * vignette
        });
        let luma = 0.213 * rgb[0] + 0.715 * rgb[1] + 0.072 * rgb[2];
        let [r, g, b] = rgb.map(|v| ((v - luma) * 1.18 + luma).round().clamp(0., 255.) as u8);
        Rgba([r, g, b, 255])
    })
}

// The PDF page canvas overflows its container by 12 px on either side.
// In a paired spread or a flipbook both canvases fill the same frame.
fn light_width(width: f32, inset: bool) -> f32 {
    if inset { (width - 24.).max(1.) } else { width }
}

// A CSS transition blends complete spreads. Draw the fading light on the
// background, leaving the area behind either set of pages for the image pass.
fn exposed_regions(view: Size, pages: impl Iterator<Item = Rect>) -> Vec<Rect> {
    let mut regions = vec![Rect { w: view.w, h: view.h, ..Default::default() }];
    for page in pages {
        let mut next = Vec::new();
        for r in regions {
            let Some(p) = super::view::page_intersection(r, page) else { next.push(r); continue; };
            next.extend([
                Rect { h: p.y - r.y, ..r },
                Rect { y: p.y + p.h, h: r.y + r.h - p.y - p.h, ..r },
                Rect { x: r.x, w: p.x - r.x, ..p },
                Rect { x: p.x + p.w, w: r.x + r.w - p.x - p.w, ..p },
            ].into_iter().filter(|a| a.w > 0. && a.h > 0.));
        }
        regions = next;
    }
    regions
}

fn masked_glow(image: Picture, rect: Rect, clips: Arc<[Rect]>, opacity: f32) -> impl IntoElement {
    // GPUI applies opacity to a div's descendants, not the canvas paint callback.
    let glow = gpui::canvas(|_, _, _| (), move |b, _, w, _| {
        let bounds = |r: Rect| Bounds::new(b.origin + point(px(r.x), px(r.y)), size(px(r.w), px(r.h)));
        let dest = bounds(rect);
        for &clip in clips.iter() {
            let _ = w.paint_image(bounds(clip), dest, Default::default(), image.clone(), 0, false);
        }
    });
    gpui::div().absolute().inset_0().opacity(opacity).child(glow.size_full())
}

// The flipbook fades the two spreads independently of the folded page.
// Store only their indices so the ordinary tile budget still owns all images.
#[derive(Default)]
struct SpreadFade {
    current: Option<usize>,
    outgoing: Option<(usize, Instant)>,
}

impl SpreadFade {
    fn frame(&mut self, target: usize, now: Instant, reduced: bool) -> Option<(usize, f32)> {
        let previous = self.current.replace(target);
        if reduced {
            self.outgoing = None;
            return None;
        }
        let duration = Duration::from_millis(curl::FLIP_MS as u64);
        if let Some(old) = previous && old != target {
            // On a cancelled drag, reverse at the current opacity.
            let start = if let Some((from, start)) = self.outgoing && from == target {
                let left = duration.saturating_sub(now.saturating_duration_since(start));
                now.checked_sub(left).unwrap_or(now)
            } else { now };
            self.outgoing = Some((old, start));
        }
        let (from, start) = self.outgoing?;
        let elapsed = now.saturating_duration_since(start);
        if elapsed >= duration {
            self.outgoing = None;
            return None;
        }
        Some((from, curl::fade(elapsed.as_secs_f32() / duration.as_secs_f32())))
    }
}

#[derive(Default)]
pub(super) struct Backdrop {
    spread: SpreadFade,
    size: Option<Size>,
    images: [Option<Picture>; WASHES.len()],
}

impl Backdrop {
    pub(super) fn clear(&mut self, w: &mut Window, cx: &mut App) {
        self.size = None;
        self.spread = SpreadFade::default();
        for picture in self.images.iter_mut().filter_map(Option::take) {
            cx.drop_image(picture, Some(w));
        }
    }
}

impl Tile {
    pub(super) fn bytes(&self) -> u64 {
        let size = |image: &Picture| image.as_bytes(0).map_or(0, |data| data.len() as u64);
        size(&self.image) + self.ambient.as_ref().map_or(0, |glow| size(&glow.image))
    }
}

impl Reader {
    pub(super) fn clear_ambient(&mut self, w: &mut Window, cx: &mut App) {
        self.backdrop.clear(w, cx);
        for glow in self.cache.values_mut().filter_map(|tile| tile.ambient.take()) {
            cx.drop_image(glow.image, Some(w));
        }
    }

    fn wash(&mut self, index: usize, opacity: f32) -> Div {
        let view = self.viewport;
        let image = self.backdrop.images[index % WASHES.len()]
            .get_or_insert_with(|| crate::art::texture(gradient(view, index))).clone();
        at(-64., -64. - self.top(), view.w + 128., view.h + 128.).opacity(opacity)
            .child(img(image).size_full().object_fit(ObjectFit::Fill))
    }

    pub(super) fn strip_light_key(&self, index: usize) -> Key {
        // The PNG reader downsamples a row at a time. Keep enough columns
        // for both 4% edges even on exceptionally narrow pages.
        let natural = self.meta.sizes[index];
        Key { w: (natural.w as u32).min(180), h: (natural.h as u32).min(360), ..self.thumbnail(index) }
    }

    pub(super) fn light_sources(&self, index: usize) -> Vec<Place> {
        let mut places = self.places(index);
        if self.scrolling() && !self.facing.tiled.is_empty() {
            places.dedup_by_key(|p| p.index);
            for p in &mut places {
                if let Some(row) = p.key.band {
                    let height = self.page_size(p.index).h;
                    // The first cached band may be well below the start of the page.
                    p.rect.y -= (height * row as f32 / self.meta.sizes[p.index].h).round();
                    p.rect.h = height;
                    p.key = self.strip_light_key(p.index);
                }
            }
        }
        places
    }

    fn page_glows(&mut self, index: usize, offset: f32, opacity: f32) -> Div {
        let area = self.stage();
        let inset = self.session.kind == "pdf" && !self.pdf_flipbook()
            && (self.scrolling() || self.first_of(index) == self.end_of(index));
        let places = self.light_sources(index);
        let clips = self.animation.as_ref().filter(|a| a.effect == Effect::Fade).map(|a| {
            let other = if index == self.page { a.target } else { self.page };
            let other = self.places(other);
            let background = exposed_regions(area, places.iter().chain(&other).map(|p| p.rect));
            let behind = other.iter().map(|p| p.rect).collect::<Arc<[_]>>();
            (Arc::<[Rect]>::from(background), behind)
        });
        let mut layer = at(offset, 0., area.w, area.h).opacity(if clips.is_some() { 0.78 } else { opacity * 0.78 });
        for place in places {
            let r = place.rect;
            if r.y > area.h + 224. || r.y + r.h < -224. { continue; }
            let Some(tile) = self.cache.get_mut(&place.key) else { continue };
            if tile.ambient.is_none() {
                tile.ambient = if place.key.small {
                    crate::cover::strip_ambient(&tile.image, r.w, r.h)
                } else {
                    crate::cover::page_ambient(&tile.image, r.h)
                };
            }
            let Some(glow) = tile.ambient.as_ref() else { continue };
            let width = light_width(r.w, inset) * 1.22 * glow.width;
            let height = r.h * 1.22 * glow.height;
            let x = r.x + (r.w - width) / 2.;
            let y = r.y + (r.h - height) / 2.;
            let image = glow.image.clone();
            if let Some((background, behind)) = &clips {
                // Under the other spread, the page itself supplies the fade.
                let rect = Rect { x, y, w: width, h: height };
                layer = layer.child(masked_glow(image.clone(), rect, background.clone(), opacity))
                    .child(masked_glow(image, rect, behind.clone(), 1.));
            } else {
                layer = layer.child(at(x, y, width, height).child(img(image).size_full().object_fit(ObjectFit::Fill)));
            }
        }
        layer
    }

    pub(super) fn ambient_layers(&mut self, book: Div, w: &mut Window, cx: &mut App) -> Div {
        if !self.prefs.immersive {
            if self.backdrop.size.is_some() { self.clear_ambient(w, cx); }
            return book;
        }
        if self.backdrop.size != Some(self.viewport) {
            self.backdrop.clear(w, cx);
            self.backdrop.size = Some(self.viewport);
        }
        let turning = self.animation.as_ref()
            .filter(|a| a.effect != Effect::None && self.ready(a.target))
            .map(|a| (a.target, a.progress.clamp(0., 1.), a.effect, a.left, a.elapsed_fraction));
        let flip = self.pdf_flipbook();
        if !flip { self.backdrop.spread = SpreadFade::default(); }
        let base = if flip { 0 } else { self.page };
        let mut book = book.child(self.wash(base, 0.95));
        if let Some((target, _, Effect::Fade | Effect::Slide, _, elapsed)) = turning {
            // The backdrop crossfade is linear even when the pages ease.
            book = book.child(self.wash(target, elapsed * 0.95));
        }
        // The content overlay darkens only the window background. The
        // light sampled from the visible pages is drawn on top of it.
        let area = self.stage();
        book = book.child(at(0., 0., area.w, area.h).bg(rgba(0x0a0a0a3d)));
        if self.session.reflowable() { return book; }
        if flip {
            let to = match turning {
                Some((target, _, Effect::Page, _, _)) if self.animation.as_ref().is_some_and(|a| a.to > 0.) => target,
                _ => self.page,
            };
            let to = self.first_of(to);
            let reduced = self.reduce(cx);
            if let Some((from, amount)) = self.backdrop.spread.frame(to, Instant::now(), reduced) {
                w.request_animation_frame();
                return book.child(self.page_glows(from, 0., 1. - amount))
                    .child(self.page_glows(to, 0., amount));
            }
            return book.child(self.page_glows(to, 0., 1.));
        }
        if let Some((target, t, effect, left, _)) = turning {
            let dx = if effect == Effect::Slide { self.stage().w * if left { -1. } else { 1. } } else { 0. };
            book.child(self.page_glows(self.page, -dx * t, if dx == 0. { 1. - t } else { 1. }))
                .child(self.page_glows(target, dx * (1. - t), if dx == 0. { t } else { 1. }))
        } else {
            book.child(self.page_glows(self.page, 0., 1.))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_light_crossfades_during_a_paused_drag_and_reverses_without_a_jump() {
        let mut fade = SpreadFade::default();
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        assert_eq!(fade.frame(0, start, false), None);
        assert_eq!(fade.frame(2, start, false), Some((0, 0.)));
        let (_, partial) = fade.frame(2, at(150), false).unwrap();
        assert!((0.12..0.14).contains(&partial));
        let (prior, reversed) = fade.frame(0, at(150), false).unwrap();
        assert_eq!(prior, 2);
        assert!((partial + reversed - 1.).abs() < 0.001);
        assert_eq!(fade.frame(0, at(300), false), None);
        assert_eq!(fade.frame(2, at(310), false), Some((0, 0.)));
        assert_eq!(fade.frame(2, at(910), false), None);
        assert_eq!(fade.frame(4, at(920), true), None);
        assert_eq!(fade.frame(4, at(921), false), None);
    }

    #[test]
    fn ambient_excludes_both_pages_during_fades_even_when_zoomed_and_panned() {
        let area = Size { w: 100., h: 80. };
        let pages = [
            Rect { x: -12., y: 8., w: 55., h: 76. },
            Rect { x: 43., y: 0., w: 35., h: 69. },
        ];
        let clips = exposed_regions(area, pages.into_iter());
        for y in 0..80 {
            for x in 0..100 {
                let hits = clips.iter().filter(|p| p.contains(x as f32, y as f32)).count();
                let paper = pages.iter().any(|p| p.contains(x as f32, y as f32));
                assert_eq!(hits, usize::from(!paper), "{x}, {y}");
            }
        }
    }

    #[test]
    fn a_single_pdf_has_a_narrower_light_source_than_a_spread() {
        assert_eq!(light_width(436., true), 412.);
        assert_eq!(light_width(436., false), 436.);
        assert_eq!(light_width(2., true), 1.);
    }

    #[test]
    fn gradient_cycles_with_the_page_and_preserves_the_text_backdrop() {
        for view in [Size { w: 1280., h: 900. }, Size { w: 600., h: 1080. }] {
            let first = gradient(view, 0);
            assert_eq!(first, gradient(view, 5));
            let x = first.width() * 28 / 100;
            let y = first.height() * 24 / 100;
            let blue = first.get_pixel(x, y);
            assert!(blue[2] > blue[1] && blue[1] > blue[0]);
            let green = gradient(view, 2);
            assert!(green.get_pixel(x, y)[1] > green.get_pixel(x, y)[2]);
            assert!(first.get_pixel(0, 0)[2] < blue[2]);
            assert!(first.width().max(first.height()) <= 193);
        }
    }
}

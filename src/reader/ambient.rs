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

#[derive(Default)]
pub(super) struct Backdrop {
    size: Option<Size>,
    images: [Option<Picture>; WASHES.len()],
}

impl Backdrop {
    pub(super) fn clear(&mut self, w: &mut Window, cx: &mut App) {
        self.size = None;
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

    fn page_glows(&mut self, index: usize, offset: f32, opacity: f32) -> Div {
        let area = self.stage();
        let mut layer = at(offset, 0., area.w, area.h).opacity(opacity * 0.78);
        let inset = self.session.kind == "pdf" && !self.pdf_flipbook()
            && (self.scrolling() || self.first_of(index) == self.end_of(index));
        for place in self.places(index) {
            let r = place.rect;
            if r.y > area.h + 224. || r.y + r.h < -224. { continue; }
            let Some(tile) = self.cache.get_mut(&place.key) else { continue };
            if tile.ambient.is_none() {
                tile.ambient = crate::cover::page_ambient(&tile.image, r.h);
            }
            let Some(glow) = tile.ambient.as_ref() else { continue };
            let width = light_width(r.w, inset) * 1.22 * glow.width;
            let height = r.h * 1.22 * glow.height;
            layer = layer.child(at(r.x + (r.w - width) / 2., r.y + (r.h - height) / 2., width, height)
                .child(img(glow.image.clone()).size_full().object_fit(ObjectFit::Fill)));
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
        let base = if self.pdf_flipbook() { 0 } else { self.page };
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

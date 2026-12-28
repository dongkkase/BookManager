//! One background for the whole workspace. No book pixels pass through this renderer.
use super::{Theme, Slider, palette::{BACKGROUNDS, Tile}};
use crate::{art::{self, Picture}, style::{Colors, mix}};
use image::{RgbaImage, Rgba};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Paint {
    pub theme: Theme,
    dark: bool,
    size: [u32; 2],
    raster: [u32; 2],
    swatch: bool,
}

impl Paint {
    pub fn new(theme: Theme, dark: bool, w: f32, h: f32, scale: f32) -> Self {
        let width = w.clamp(1., 16384.).round();
        let height = h.clamp(1., 16384.).round();
        // The gradient layer is smooth even at a lower resolution. For fine lines
        // use the display's native scale within a 16 MiB upload budget.
        let max_pixels = if theme.tiled() { 4_000_000. } else { 250_000. };
        let ratio = scale.clamp(1., 3.).min((max_pixels / (width * height)).sqrt())
            .min(4096. / width.max(height));
        let raster = [width, height].map(|n| (n * ratio).round().max(1.) as u32);
        Self { theme, dark, size: [width as u32, height as u32], raster, swatch: false }
    }

    pub fn preview(mut theme: Theme, dark: bool, index: usize, [width, height]: [u16; 2]) -> Self {
        theme.background = index;
        theme.scale = 30;
        theme.glow = 0;
        theme.opacity = 100;
        let mut paint = Self::new(theme, dark, f32::from(width), f32::from(height), 2.);
        paint.swatch = true;
        paint
    }

    pub fn texture(self) -> Picture { art::texture(self.draw()) }

    fn draw(self) -> RgbaImage {
        let theme = self.theme;
        let c = Colors::workspace(theme, self.dark);
        let [width, height] = self.raster;
        let [w, h] = self.size.map(|v| v as f32);
        let (sx, sy) = (width as f32 / w, height as f32 / h);
        let paper = if self.swatch { c.panel } else { c.paper };
        let ink = Ink::new(self, c);
        let tile = BACKGROUNDS[theme.background].tile.as_ref().and_then(|tile| {
            let [tw, th] = tile.dimensions(theme.scale, sx, sy);
            let bytes = leaf::epub::svg_pixels(tile.svg[usize::from(c.dark)], tw, th, false)?;
            let mut pixels = RgbaImage::from_raw(tw, th, bytes)?;
            let density = if self.swatch { 1. } else { f32::from(Slider::Density.value(theme, c.dark)) * 0.01 };
            for p in pixels.pixels_mut() {
                let [r, g, b, a] = p.0;
                *p = pixel(mix(paper, u32::from_be_bytes([0, r, g, b]), density * f32::from(a) / 255.));
            }
            Some(pixels)
        });
        let glow = f32::from(theme.glow) * 0.001;
        RgbaImage::from_fn(width, height, |x, y| {
            let (u, v) = ((x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32);
            let mut paint = if let Some(ref image) = tile {
                let (tw, th) = image.dimensions();
                let tx = (x + tw - (width.saturating_sub(tw) / 2) % tw + tw.saturating_sub(width) / 2) % tw;
                let ty = (y + th - (height.saturating_sub(th) / 2) % th + th.saturating_sub(height) / 2) % th;
                let p = *image.get_pixel(tx, ty);
                if glow == 0. { return p; }
                u32::from_be_bytes([0, p[0], p[1], p[2]])
            } else {
                ink.paint(theme.background, paper, u, v, w, h)
            };
            if glow > 0. && v < 0.51 {
                paint = mix(paint, c.accent, glow * ellipse(u - 0.5, v, 0.75, 0.51));
            }
            pixel(paint)
        })
    }
}

impl Tile {
    fn dimensions(&self, scale: u8, sx: f32, sy: f32) -> [u32; 2] {
        let w = (self.width * f32::from(scale) / 100.).round();
        let h = (w * self.ratio).round();
        [(w * sx).round().max(1.) as u32, (h * sy).round().max(1.) as u32]
    }
}

fn pixel(color: u32) -> Rgba<u8> {
    let [_, r, g, b] = color.to_be_bytes();
    Rgba([r, g, b, 255])
}

fn fade(position: f32, low: f32, high: f32) -> f32 {
    ((high - position) / (high - low)).clamp(0., 1.)
}

fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> f32 {
    let (u, v) = (x / rx, y / ry);
    (1. - (u * u + v * v).sqrt()).max(0.)
}

struct Ink {
    ink: u32,
    accent: u32,
    tile: f32,
    hair: f32,
    speck: f32,
    bloom: f32,
}

impl Ink {
    fn new(paint: Paint, c: Colors) -> Self {
        if paint.swatch {
            return Self { ink: c.ink, accent: c.accent, tile: 9., hair: 0.15, speck: 0.42, bloom: 0.50 };
        }
        let initial = if c.dark { 18. } else { 13. };
        let strength = f32::from(Slider::Density.value(paint.theme, c.dark)) / initial;
        Self { ink: c.ink, accent: c.accent, tile: 22. * f32::from(paint.theme.scale) / 100.,
            hair: 0.07 * strength, speck: 0.15 * strength, bloom: if c.dark { 0.20 } else { 0.17 } * strength }
    }

    // Composite in CSS background order, starting with the furthest layer.
    fn paint(&self, id: usize, paper: u32, u: f32, v: f32, w: f32, h: f32) -> u32 {
        let (x, y, t) = (u * w, v * h, self.tile);
        let (mut color, k, a) = (paper, self.ink, self.accent);
        let mut layer = |ink, amount: f32| {
            if amount > 0. { color = mix(color, ink, amount.min(1.)); }
        };
        let dist = |dx: f32, dy: f32| (dx * dx + dy * dy).sqrt();
        let radial = |cx: f32, cy: f32, range: f32| {
            let r = std::f32::consts::SQRT_2 * range;
            ellipse(u - cx, v - cy, cx.abs().max((1. - cx).abs()) * r, cy.abs().max((1. - cy).abs()) * r)
        };
        let angle = |deg: f32| {
            let (sx, cy) = deg.to_radians().sin_cos();
            0.5 + ((x - w * 0.5) * sx - (y - h * 0.5) * cy) / (w * sx.abs() + h * cy.abs())
        };
        let band = |z: f32, lo: f32, peak: f32, hi: f32| fade(z, peak, lo).min(fade(z, peak, hi));
        let (hair, speck, bloom) = (self.hair, self.speck, self.bloom);
        match id {
            1 | 2 => {
                let (dx, dy) = (x % t - 0.5 * t, y % t - 0.5 * t);
                if id == 1 {
                    layer(k, speck * fade(dist(dx, dy), 1., 1.25));
                } else {
                    layer(k, speck * fade(dist(dx, dy / 3.5), 0.7, 1.));
                    layer(k, speck * fade(dist(dx / 3.5, dy), 0.7, 1.));
                }
            }
            3 | 4 | 6 => {
                let unit = if id == 4 { 0.5 * t } else { t };
                if x % unit < 1. && id != 6 { layer(k, hair); }
                if y % unit < 1. { layer(k, hair); }
                if id == 4 {
                    if x % (2. * t) < 1. { layer(a, bloom); }
                    if y % (2. * t) < 1. { layer(a, bloom); }
                }
            }
            5 => if ((x + y) * std::f32::consts::FRAC_1_SQRT_2) % (t * 0.5) < 1. { layer(k, hair); },
            7 => layer(k, hair * fade(dist(x - w * 0.5, y + h * 0.2) % t, 1., 1.5)),
            8 => if (x % t - 0.5 * t).abs() > (y % t - 0.5 * t).abs() { layer(k, hair); },
            9 => {
                let (tw, th) = (t * 2.5, t * 2.);
                let spot = |dx, dy| dist(x % tw - tw * dx, y % th - th * dy);
                layer(k, speck * fade(spot(0.7, 0.1), 0.7, 1.));
                layer(a, bloom * fade(spot(0.65, 0.60), 1.5, 2.));
                layer(k, speck * fade(spot(0.2, 0.3), 1., 1.5));
            }
            10 => layer(a, bloom * radial(0.5, 0.42, 0.68)),
            11 => {
                layer(k, hair * band(v, 0.55, 0.72, 1.));
                layer(a, bloom * band(v, 0.05, 0.48, 0.56));
            }
            12 => {
                layer(k, speck * radial(0.3, 1.25, 0.65));
                layer(a, bloom * ellipse(u - 0.76, v, 0.60, 0.90));
            }
            13 => {
                layer(k, hair * ellipse(u - 0.40, v - 0.82, 0.52, 0.45));
                layer(a, bloom * ellipse(u - 0.94, v - 0.71, 0.60, 0.80));
                layer(k, speck * ellipse(u - 0.06, v - 0.15, 0.60, 0.70));
            }
            14 => {
                layer(k, speck * fade(angle(150.), 1., 0.32));
                layer(a, bloom * fade(angle(35.), 0., 0.45));
            }
            15 => {
                layer(0xe2c546, bloom * radial(0.9, 0.06, 0.65));
                layer(0x29bd81, bloom * radial(0., 1., 0.75));
            }
            16 => {
                layer(0x4d64ff, bloom * fade(angle(160.), 1., 0.35));
                layer(0x00c4dc, bloom * radial(0.13, 0., 0.74));
            }
            17 => {
                layer(0x5082f1, bloom * radial(0.5, 1., 0.72));
                layer(0x00d6c6, bloom * radial(0.75, 0., 0.60));
                layer(0x9d6aff, bloom * radial(0.1, 0.2, 0.66));
            }
            18 => {
                layer(0x757eff, bloom * radial(0.45, 1., 0.72));
                layer(0x53ded1, bloom * radial(0.98, 0.6, 0.72));
                layer(0xf46caf, bloom * radial(0., 0.46, 0.68));
                layer(0xffd45f, bloom * radial(0.45, 0., 0.68));
            }
            19 => {
                layer(0x805ab7, bloom * radial(1., 0., 0.60));
                layer(0xed6385, bloom * band(angle(35.), 0.2, 0.6, 0.98));
                layer(0xfd9b39, bloom * fade(angle(145.), 0., 0.55));
            }
            _ => {}
        }
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_tiles_keep_their_pitch_when_the_palette_changes_size() {
        let dots = |w, h| Paint::preview(Theme::default(), false, 1, [w, h]).draw();
        let compact = dots(59, 26);
        let large = dots(92, 41);
        assert_eq!(compact.dimensions(), (118, 52));
        assert_eq!(large.dimensions(), (184, 82));
        assert_eq!(compact, image::imageops::crop_imm(&large, 0, 0, 118, 52).to_image());
        assert_ne!(large.get_pixel(8, 8), large.get_pixel(1, 1));
        assert_eq!(large.get_pixel(8, 8), large.get_pixel(26, 26));
    }

    #[test]
    fn both_svg_sets_and_all_native_backdrops_produce_distinct_pixels() {
        for dark in [false, true] {
            let mut unique = std::collections::HashSet::new();
            for index in 0..BACKGROUNDS.len() {
                let preview = Paint::preview(Theme::default(), dark, index, [63, 36]).draw();
                assert!(unique.insert(preview.into_raw()), "preview {index}");
                let mut theme = Theme { background: index, ..Theme::default() };
                let full = Paint::new(theme, dark, 180., 136., 1.).draw();
                if index > 0 { assert!(full.pixels().any(|p| p != full.get_pixel(0, 0)), "blank {index}"); }
                theme.density = Some(0);
                let off = Paint::new(theme, dark, 80., 48., 1.).draw();
                assert!(off.pixels().all(|p| p == off.get_pixel(0, 0)));
            }
        }
    }

    #[test]
    fn textures_are_bounded_during_resize_and_tiles_follow_the_viewbox() {
        for [w, h] in [[0., 0.], [8000., 8000.], [99999., 400.]] {
            let [w, h] = Paint::new(Theme { background: 21, ..Theme::default() }, true, w, h, 3.).raster;
            assert!(w.max(h) <= 4096 && w * h <= 4_005_000 && w.min(h) > 0);
        }
        let jogakbo = BACKGROUNDS[21].tile.as_ref().unwrap();
        assert_eq!(jogakbo.dimensions(100, 2., 2.), [508, 444]);
    }
}

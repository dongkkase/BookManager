//! GPUI scene coordinates are already scaled to physical pixels.
use super::atlas::Bitmap;
use anyhow::{Context as _, Result, ensure};
use gpui::{AtlasTextureId, Bounds, Corners, DevicePixels, Hsla, PrimitiveBatch, ScaledPixels, Scene, Size};
use image::RgbaImage;
use std::collections::HashMap;

pub(super) type Pixel = [u8; 4];

pub(super) fn rgba(c: Hsla) -> Pixel {
    let v = c.to_rgb();
    [v.r, v.g, v.b, v.a].map(|component| (component * 255. + 0.5) as u8)
}

#[inline]
pub(super) fn mix(from: Pixel, to: Pixel, amount: f32) -> Pixel {
    let t = amount.clamp(0., 1.);
    std::array::from_fn(|i| (from[i] as f32 + t * (to[i] as f32 - from[i] as f32) + 0.5) as u8)
}

#[inline]
pub(super) fn over(pixel: &mut Pixel, color: Pixel, coverage: f32) {
    let a = (coverage.clamp(0., 1.) * color[3] as f32 + 0.5) as u32;
    if a == 0 { return; }
    if a == 255 { *pixel = color; return; }
    let b = 255 - a;
    for i in 0..3 {
        pixel[i] = ((color[i] as u32 * a + pixel[i] as u32 * b + 127) / 255) as u8;
    }
    pixel[3] = (a + (pixel[3] as u32 * b + 127) / 255) as u8;
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl From<Bounds<ScaledPixels>> for Rect {
    fn from(b: Bounds<ScaledPixels>) -> Self {
        let (left, top) = (b.origin.x.0, b.origin.y.0);
        Self { left, top, right: left + b.size.width.0, bottom: top + b.size.height.0 }
    }
}

impl Rect {
    pub fn width(self) -> f32 { self.right - self.left }
    pub fn height(self) -> f32 { self.bottom - self.top }

    pub fn clip(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left), top: self.top.max(other.top),
            right: self.right.min(other.right), bottom: self.bottom.min(other.bottom),
        }
    }

    #[inline]
    pub fn distance(self, x: f32, y: f32, radii: Corners<ScaledPixels>) -> f32 {
        let x0 = x - self.left;
        let x1 = self.right - x;
        let y0 = y - self.top;
        let y1 = self.bottom - y;
        let radius = match (x0 < x1, y0 < y1) {
            (true, true) => radii.top_left.0,
            (false, true) => radii.top_right.0,
            (true, false) => radii.bottom_left.0,
            (false, false) => radii.bottom_right.0,
        };
        let dx = radius - x0.min(x1);
        let dy = radius - y0.min(y1);
        if dx > 0. && dy > 0. { (dx * dx + dy * dy).sqrt() - radius }
        else { dx.max(dy) - radius }
    }

    #[inline]
    pub fn coverage(self, x: f32, y: f32, radii: Corners<ScaledPixels>) -> f32 {
        (0.5 - self.distance(x, y, radii)).clamp(0., 1.)
    }
}

pub(super) struct Canvas {
    pub pixels: RgbaImage,
}

impl Canvas {
    pub fn new(size: Size<DevicePixels>) -> Result<Self> {
        let width = u32::try_from(size.width.0)?;
        let height = u32::try_from(size.height.0)?;
        let count = u64::from(width) * u64::from(height);
        ensure!((1..=134_217_728).contains(&count), "Invalid CPU canvas size");
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(count as usize * 4)?;
        bytes.resize(count as usize * 4, 0);
        let pixels = RgbaImage::from_raw(width, height, bytes).context("Invalid RGBA layout")?;
        Ok(Self { pixels })
    }

    #[inline]
    pub fn rows(&mut self, rect: Rect, mut visit: impl FnMut(&mut [Pixel], f32, f32)) {
        let (width, height) = (self.pixels.width() as usize, self.pixels.height() as usize);
        let bound = |n: f32, end: usize| ((n - 0.5).ceil() as usize).min(end);
        let x0 = bound(rect.left, width);
        let x1 = bound(rect.right, width);
        let y0 = bound(rect.top, height);
        let y1 = bound(rect.bottom, height);
        if x1 <= x0 || y1 <= y0 { return; }
        let (pixels, _) = self.pixels.as_mut().as_chunks_mut::<4>();
        for y in y0..y1 {
            let at = y * width;
            visit(&mut pixels[at + x0..at + x1], x0 as f32 + 0.5, y as f32 + 0.5);
        }
    }

    #[inline]
    pub fn paint(&mut self, rect: Rect, mut visit: impl FnMut(&mut Pixel, f32, f32)) {
        self.rows(rect, |row, left, y| {
            for (i, dst) in row.iter_mut().enumerate() {
                visit(dst, left + i as f32, y);
            }
        });
    }

    fn blur_edges(&mut self, top: u32, bottom: u32, sigma: f32) {
        let width = self.pixels.width();
        if width == 0 { return; }
        let height = bottom - top;
        // Sample the moving wall at a fraction of the blur radius and blend
        // the result only where the radial mask is visible.
        let step = (sigma / 2.5).round().max(1.) as u32;
        let crop = image::imageops::crop_imm(&self.pixels, 0, top, width, height);
        let small = image::imageops::thumbnail(&*crop, width.div_ceil(step), height.div_ceil(step));
        let layer = image::imageops::blur(&small, sigma / step as f32);
        let axis = |span: u32, reduced: u32, i: u32| {
            let fraction = (i as f32 + 0.5) / span as f32;
            let pos = (fraction * reduced as f32 - 0.5).clamp(0., (reduced - 1) as f32);
            let delta = fraction - 0.5;
            (2. * delta * delta, pos as usize, (pos as usize + 1).min(reduced as usize - 1), pos.fract())
        };
        let columns: Vec<_> = (0..width).map(|x| axis(width, layer.width(), x)).collect();
        let rows = self.pixels.rows_mut().skip(top as usize).take(height as usize);
        let mut line = vec![[0f32; 4]; layer.width() as usize];
        for (y, dest) in rows.enumerate() {
            let (v, y0, y1, ty) = axis(height, layer.height(), y as u32);
            for (x, color) in line.iter_mut().enumerate() {
                let a = layer[(x as u32, y0 as u32)].0;
                let b = layer[(x as u32, y1 as u32)].0;
                *color = std::array::from_fn(|i| a[i] as f32 + ty * (b[i] as f32 - a[i] as f32));
            }
            for (target, &(u, x0, x1, tx)) in dest.zip(&columns) {
                if u + v <= 0.25 { continue; }
                let radius = (u + v).sqrt();
                let fade = ((radius - 0.5) / 0.2).min(1.) * (4. / 15.)
                    + ((radius - 0.7) / 0.22).clamp(0., 1.) * (11. / 15.);
                let (a, b) = (line[x0], line[x1]);
                target.0 = std::array::from_fn(|i| {
                    let val = target.0[i] as f32;
                    let sample = a[i] + (b[i] - a[i]) * tx;
                    (val + (sample - val) * fade + 0.5) as u8
                });
            }
        }
    }

    pub fn draw(&mut self, scene: &Scene, tiles: &HashMap<AtlasTextureId, Bitmap>) {
        use PrimitiveBatch::*;
        let cards = crate::card::Instances::new(scene);
        for batch in scene.batches() {
            match batch {
                Shadows(range) => for shadow in &cards.shadows[range] { self.shadow(shadow); },
                Quads(range) => for quad in &cards.quads[range] {
                    if let Some(blur) = crate::backdrop::filter(quad) {
                        if blur.bottom > 0. {
                            let (width, height) = self.pixels.dimensions();
                            let top = blur.top.round() as u32;
                            let bottom = (blur.bottom.round() as u32).min(height);
                            if bottom > top && blur.edges {
                                self.blur_edges(top, bottom, blur.sigma);
                            } else if bottom > top {
                                let region = image::imageops::crop_imm(&self.pixels, 0, top, width, bottom - top).to_image();
                                let layer = image::imageops::fast_blur(&region, blur.sigma);
                                image::imageops::replace(&mut self.pixels, &layer, 0, i64::from(top));
                            }
                        } else if blur.fade == 0. {
                            self.pixels = image::imageops::fast_blur(&self.pixels, blur.sigma);
                        } else {
                            // Include the kernel's upper halo when cropping the software pass.
                            let (width, height) = self.pixels.dimensions();
                            let y0 = ((blur.top - 3. * blur.sigma).floor() as u32).min(height);
                            if y0 < height {
                                let region = image::imageops::crop_imm(&self.pixels, 0, y0, width, height - y0).to_image();
                                let layer = image::imageops::fast_blur(&region, blur.sigma);
                                for (y, (dest, row)) in self.pixels.rows_mut().skip(y0 as usize).zip(layer.rows()).enumerate() {
                                    let y = y0 + y as u32;
                                    let fade = (y as f32 + 0.5 - blur.top) / blur.fade;
                                    if fade <= 0. { continue; }
                                    for (target, source) in dest.zip(row) {
                                        target.0 = mix(target.0, source.0, fade);
                                    }
                                }
                            }
                        }
                    }
                    self.quad(quad);
                },
                Paths(range) => self.paths(&scene.paths[range]),
                Underlines(range) => for line in &scene.underlines[range] { self.underline(line); },
                MonochromeSprites { texture_id, range } => {
                    if let Some(tile) = tiles.get(&texture_id) {
                        for s in &cards.monochrome_sprites[range] { self.glyph(s, tile); }
                    }
                }
                PolychromeSprites { texture_id, range } => {
                    if let Some(tile) = tiles.get(&texture_id) {
                        for s in &cards.polychrome_sprites[range] { self.image(s, tile); }
                    }
                }
                // GPUI on macOS provides grayscale glyphs. BookManager has no
                // external pixel buffers or embedded native video or web views.
                SubpixelSprites { .. } | Surfaces(_) | NativeViews(_) => {}
            }
        }
    }
}

//! Keep the rotated wall tiles for the duration of a shuffle. GPUI and the
//! raster buffers both use BGRA here, so resizing does not need a channel swap.
use crate::{Picture, RenderImage, art, mix};
use image::{Frame, RgbaImage};
use std::sync::Arc;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};

pub(super) struct Cover(Pixmap);

#[derive(Clone)]
pub(super) struct Projection {
    pub image: Picture,
    pub width: f32,
    pub height: f32,
}

impl Cover {
    pub fn new(source: &Picture, width: u32, paper: Option<(u32, u32)>) -> Option<Self> {
        let size = source.size(0);
        let (sw, sh): (u32, u32) = (size.width.into(), size.height.into());
        let src = source.as_bytes(0)?;
        let mut bytes;
        let data = if src.as_chunks::<4>().0.iter().all(|p| p[3] == 255) { src } else {
            bytes = src.to_vec();
            for [b, g, r, a] in bytes.as_chunks_mut::<4>().0 {
                for channel in [b, g, r] { *channel = ((*channel as u16 * *a as u16 + 127) / 255) as u8; }
            }
            &bytes
        };
        let source = PixmapRef::from_bytes(data, sw, sh)?;
        let height = width * 3 / 2;
        let mut raster = Pixmap::new(width, height)?;
        let scale = if let Some((light, shade)) = paper {
            for (i, p) in raster.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (i % width as usize) as f32 / width as f32;
                let y = (i / width as usize) as f32 / height as f32;
                let color = mix(light, shade, 0.33 * x + 0.67 * y);
                *p = [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255];
            }
            (width as f32 / sw as f32).min(height as f32 / sh as f32)
        } else {
            raster.fill(tiny_skia::Color::from_rgba8(43, 33, 23, 255));
            (width as f32 / sw as f32).max(height as f32 / sh as f32)
        };
        let tx = (width as f32 - sw as f32 * scale) * 0.5;
        let ty = (height as f32 - sh as f32 * scale) * 0.5;
        let ink = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        raster.draw_pixmap(0, 0, source, &ink, Transform::from_row(scale, 0., 0., scale, tx, ty), None);
        let radius = width / 36;
        for y in 0..radius {
            for x in 0..radius {
                if (radius - x).pow(2) + (radius - y).pow(2) <= radius * radius { continue; }
                for col in [x, width - 1 - x] {
                    for row in [y, height - 1 - y] {
                        raster.pixels_mut()[(row * width + col) as usize] = tiny_skia::PremultipliedColorU8::TRANSPARENT;
                    }
                }
            }
        }
        Some(Self(raster))
    }

    pub fn project(&self, inclination: f32) -> Option<Projection> {
        let (sin, cos) = (-32f32.to_radians() * inclination).sin_cos();
        let tilt = (38f32.to_radians() * inclination).cos();
        let width = self.0.width() as f32;
        let height = self.0.height() as f32;
        let w = (width * cos + height * sin.abs()).ceil();
        let h = ((width * sin.abs() + height * cos) * tilt).ceil();
        let cx = (w - width * cos + height * sin) * 0.5;
        let cy = (h - (width * sin + height * cos) * tilt) * 0.5;
        let mut result = Pixmap::new(w as u32, h as u32)?;
        let transform = Transform::from_row(cos, sin * tilt, -sin, cos * tilt, cx, cy);
        let ink = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        result.draw_pixmap(0, 0, self.0.as_ref(), &ink, transform, None);
        let pixels = RgbaImage::from_raw(w as u32, h as u32, result.take())?;
        Some(Projection {
            image: Arc::new(RenderImage::new([Frame::new(pixels)])),
            width: w / width, height: h / width,
        })
    }
}

// All wall tiles share a single soft shadow, including the two copies used
// for scrolling. Project the selected book's shadow with the same angles as
// its cover, so the transparent corners of a tilted book never cast a box.
pub(super) struct Shade {
    mask: Cover,
    span: f32,
}

impl Shade {
    pub fn new(width: f32, y: f32, blur: f32, opacity: u8) -> Option<Self> {
        const SPAN: u32 = 64;
        if width < 32. { return None; }
        let scale = SPAN as f32 / width;
        let sigma = blur * 0.5 * scale;
        let offset = (y * scale).round() as u32;
        let pad = (3. * sigma).ceil() as u32 + offset;
        let w = SPAN + 2 * pad;
        let h = SPAN * 3 / 2 + 2 * pad;
        let rect = image::GrayImage::from_fn(w, h, |x, y| {
            let inside = (pad..w - pad).contains(&x) && (pad + offset..h - pad + offset).contains(&y);
            image::Luma([if inside { opacity } else { 0 }])
        });
        let alpha = image::imageops::blur(&rect, sigma);
        let mut mask = Pixmap::new(w, h)?;
        for (pixel, alpha) in mask.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(alpha.as_raw()) {
            pixel[3] = *alpha;
        }
        Some(Self { mask: Cover(mask), span: w as f32 / SPAN as f32 })
    }

    pub fn project(&self, tilt: f32) -> Option<Projection> {
        let mut layer = self.mask.project(tilt)?;
        layer.width *= self.span;
        layer.height *= self.span;
        Some(layer)
    }
}

pub(super) fn vignette() -> Picture {
    let pixels = RgbaImage::from_fn(256, 192, |x, y| {
        let x = x as f32 / 255.;
        let y = y as f32 / 191.;
        let d = ((x - 0.5).hypot(y - 0.5) * std::f32::consts::SQRT_2).min(1.);
        let radial = if d < 0.65 { 0.55 - 0.33 * ((d - 0.05) / 0.6).max(0.) }
            else { 0.22 + 0.40 * (d - 0.65) / 0.35 };
        let linear = if y < 0.60 { 0.2 * (1. - y / 0.60) } else { 0.9 * (y - 0.60) / 0.40 };
        image::Rgba([8, 14, 21, (255. * (1. - (1. - radial) * (1. - linear))).round() as u8])
    });
    art::texture(pixels)
}

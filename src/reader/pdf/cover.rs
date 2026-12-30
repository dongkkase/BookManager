//! Library thumbnails use the first page's main image, without rendering its text and margins.
use super::{BezPath, GlyphRun, KRect, Pdf, TransformExt, hi};
use hayro::hayro_syntax::{Filter, content::TypedIter, page::Rotation};
use image::{DynamicImage, GrayImage, RgbImage, RgbaImage};

pub struct CatalogImage {
    pub pixels: RgbaImage,
    pub original: (u32, u32),
}

pub fn catalog_cover(pdf: &Pdf, bounds: (u32, u32)) -> Option<CatalogImage> {
    extract(pdf, bounds, true)
}

/// Full-size cover previews show the embedded artwork in its original orientation.
pub fn original_cover(pdf: &Pdf, bounds: (u32, u32)) -> Option<RgbaImage> {
    extract(pdf, bounds, false).map(|image| image.pixels)
}

fn extract(pdf: &Pdf, bounds: (u32, u32), transform: bool) -> Option<CatalogImage> {
    let page = pdf.pages().first()?;
    let stream = page.page_stream().unwrap_or_default();
    let resources = page.resources();
    if resources.x_objects.is_empty() && !stream.windows(2).any(|op| op == b"BI") {
        return None;
    }
    let (width, height) = page.render_dimensions();
    let viewport = KRect::new(0., 0., width.into(), height.into());
    let media = page.media_box();
    let crop = page.intersected_crop_box();
    let cropped = (media.x0, media.y0, media.x1, media.y1) != (crop.x0, crop.y0, crop.x1, crop.y1);
    let mut cover = Cover {
        area: 0, decode: false, picture: None, bounds,
        rotation: if transform { page.rotation() } else { Rotation::None },
        clip: (transform && cropped).then_some(viewport),
    };
    let cache = hi::InterpreterCache::new();
    let visit = |data: &[u8], target: &mut Cover| {
        let mut context = hi::Context::new(page.initial_transform(true).to_kurbo(), viewport,
            &cache, page.xref(), hi::InterpreterSettings::default());
        hi::interpret(TypedIter::new(data), resources, &mut context, target);
    };
    // Count pixels before decoding. A page can reuse a logo many times and
    // its resources may contain unused images belonging to other pages.
    visit(stream, &mut cover);
    let mut fallback = String::new();
    let data = if cover.area > 0 { stream } else {
        use std::fmt::Write as _;
        for key in resources.x_objects.keys().take(1024).filter(|key| key.len() <= 256) {
            fallback.push_str("q /");
            for byte in key.iter() { write!(fallback, "#{byte:02X}").ok()?; }
            fallback.push_str(" Do Q\n");
        }
        cover.clip = None;
        cover.rotation = Rotation::None;
        visit(fallback.as_bytes(), &mut cover);
        if cover.area == 0 { return None; }
        fallback.as_bytes()
    };
    cover.decode = true;
    visit(data, &mut cover);
    cover.picture
}

struct Cover {
    area: u64,
    decode: bool,
    picture: Option<CatalogImage>,
    bounds: (u32, u32),
    rotation: Rotation,
    clip: Option<KRect>,
}

impl hi::Device<'_> for Cover {
    fn draw_path(&mut self, _: &BezPath, _: hi::DrawProps<'_>, _: &hi::DrawMode) {}
    fn push_clip_path(&mut self, _: &hi::ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<hi::SoftMask<'_>>, _: hi::BlendMode, _: bool, _: bool) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, '_>, _: hi::DrawProps<'_>, _: &hi::DrawMode) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_image(&mut self, image: hi::Image<'_, '_>, props: hi::ImageDrawProps<'_>) {
        let hi::Image::Raster(image) = image else { return; };
        let (w, h) = (image.width(), image.height());
        let area = u64::from(w) * u64::from(h);
        if w < 32 || h < 32 || area > 32 * 1024 * 1024 { return; }
        if !self.decode {
            self.area = self.area.max(area);
        } else if area == self.area {
            // The legacy thumbnail encoder applies the page crop and rotation
            // through jpegtran. Lossless images keep their original orientation.
            self.area = 0;
            if image.stream().filters().last() != Some(&Filter::DctDecode) {
                self.clip = None;
                self.rotation = Rotation::None;
            }
            let clip = self.clip.map(|rect| props.transform.inverse().transform_rect_bbox(rect));
            let hint = clip.is_none().then_some(self.bounds);
            image.with_rgba(|pixels, alpha| {
                self.picture = self.thumbnail(pixels, alpha, clip, (w, h))
                    .map(|pixels| CatalogImage { pixels, original: (w, h) });
            }, hint);
        }
    }
}

impl Cover {
    fn thumbnail(&self, data: hi::ImageData, alpha: Option<hi::LumaData>, clip: Option<KRect>, original: (u32, u32)) -> Option<RgbaImage> {
        let (w, h) = (data.width(), data.height());
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 32 * 1024 * 1024 { return None; }
        let mut image = match data {
            hi::ImageData::Rgb(i) => DynamicImage::ImageRgb8(RgbImage::from_raw(w, h, i.data)?),
            hi::ImageData::Luma(i) => DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, i.data)?),
        };
        if let Some(mask) = alpha.filter(|m| (m.width, m.height) == (w, h)) {
            let mut rgba = image.into_rgba8();
            for (pixel, a) in rgba.pixels_mut().zip(mask.data) { pixel[3] = a; }
            image = DynamicImage::ImageRgba8(rgba);
        }
        if let Some(rect) = clip.filter(KRect::is_finite) {
            let sx = f64::from(w) / f64::from(original.0);
            let sy = f64::from(h) / f64::from(original.1);
            let x = (rect.x0 * sx).floor() as u32;
            let y = (rect.y0 * sy).floor() as u32;
            let right = ((rect.x1 * sx).ceil() as u32).min(w);
            let bottom = ((rect.y1 * sy).ceil() as u32).min(h);
            if x < right && y < bottom && (x, y, right, bottom) != (0, 0, w, h) {
                image = image.crop_imm(x, y, right - x, bottom - y);
            }
        }
        let (max_w, max_h) = self.bounds;
        let (max_w, max_h) = match self.rotation {
            Rotation::Horizontal | Rotation::FlippedHorizontal => (max_h, max_w),
            _ => (max_w, max_h),
        };
        if image.width() > max_w || image.height() > max_h {
            image = image.thumbnail(max_w, max_h);
        }
        Some(match self.rotation {
            Rotation::None => image,
            Rotation::Horizontal => image.rotate90(),
            Rotation::Flipped => image.rotate180(),
            Rotation::FlippedHorizontal => image.rotate270(),
        }.into_rgba8())
    }
}

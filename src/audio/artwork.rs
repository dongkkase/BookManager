//! Artwork for the audiobook stage. Decode once with the track metadata.
//! The blurred layer depends on the stage aspect ratio, not the cover frame.
use super::*;
use image::{DynamicImage, Rgba, RgbaImage, imageops};
use std::{cell::RefCell, rc::Rc};

pub(super) struct Artwork {
    large: Picture,
    small: Option<Picture>,
    sample: Arc<RgbaImage>,
}

impl Artwork {
    pub(super) fn read(path: &Path) -> Option<Self> {
        let data = crate::publication::artwork::embedded_audio(path).ok()?;
        let bitmap = crate::work::bitmap::decode(&data).ok()?;
        Some(Self::from_bitmap(&bitmap))
    }

    fn from_bitmap(bitmap: &DynamicImage) -> Self {
        // Linear atlas filtering alone aliases fine lines when reducing a
        // large cover to the 170–300px player. Prefilter on the decode worker.
        let resize = |width: u32| art::texture(bitmap.resize(
            bitmap.width().min(width), bitmap.height().min(width * 3 / 2), imageops::FilterType::Triangle,
        ).into_rgba8());
        let large = resize(600);
        let small = (bitmap.width() > 300 || bitmap.height() > 450).then(|| resize(240));
        let sample = Arc::new(bitmap.thumbnail(112, 112).into_rgba8());
        Self { large, small, sample }
    }

    pub(super) fn picture(&self, width: f32) -> &Picture {
        if width <= 300. && let Some(small) = &self.small { return small; }
        &self.large
    }
}

// Work in logical pixels. A 60px blur needs only a low-resolution source.
// Keep the transparent perimeter in the filter, then apply the horizontal
// opacity mask, as with background-size:cover and filter:blur in the viewer.
fn blurred(sample: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    const SIGMA: f32 = 6.;
    const PAD: u32 = 18;
    let full_width = (width as f32 * 0.57 / 0.52).round() as u32;
    let full_height = (height as f32 * 1.12).round() as u32;
    let (w, h) = (full_width as f32, full_height as f32);
    let fit = (w / sample.width() as f32).max(h / sample.height() as f32);
    let mut layer = RgbaImage::new(full_width + 2 * PAD, full_height + 2 * PAD);
    for y in 0..full_height {
        for x in 0..full_width {
            let u = 0.5 + (x as f32 + 0.5 - w * 0.5) / (fit * sample.width() as f32);
            let v = 0.5 + (y as f32 + 0.5 - h * 0.5) / (fit * sample.height() as f32);
            let Rgba([r, g, b, a]) = imageops::sample_bilinear(sample, u, v).unwrap_or(Rgba([0; 4]));
            let premultiply = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            layer.put_pixel(x + PAD, y + PAD, Rgba([premultiply(r), premultiply(g), premultiply(b), a]));
        }
    }
    let layer = imageops::blur(&layer, SIGMA);
    let top = PAD + (full_height - height) / 2;
    RgbaImage::from_fn(width, height, |x, y| {
        let i = full_width - width + x;
        let Rgba([r, g, b, a]) = *layer.get_pixel(PAD + i, top + y);
        let restore = |c: u8| (f32::from(c) * 255. / f32::from(a.max(1))).round() as u8;
        let alpha = f32::from(a) * 0.25 * (1. - (i as f32 + 0.5) / w);
        Rgba([restore(r), restore(g), restore(b), alpha.round() as u8])
    })
}

struct Frame {
    key: (ImageId, u32, u32),
    image: Picture,
}

#[derive(Default)]
pub(super) struct Backdrop(Rc<RefCell<Option<Frame>>>);

impl Backdrop {
    pub(super) fn clear(&self, w: &mut Window, cx: &mut App) {
        if let Some(old) = self.0.take() { cx.drop_image(old.image, Some(w)); }
    }

    pub(super) fn view(&self, art: &Artwork, radius: Pixels) -> impl IntoElement + use<> {
        let id = art.large.id;
        let sample = art.sample.clone();
        let cache = self.0.clone();
        canvas(move |bounds, w, cx| {
            let extent = |pixels: Pixels| (f32::from(pixels) / 10.).round().clamp(1., 96.) as u32;
            let (width, height) = (extent(bounds.size.width), extent(bounds.size.height));
            let mut frame = cache.borrow_mut();
            if let Some(current) = &*frame && current.key == (id, width, height) {
                return current.image.clone();
            }
            if let Some(old) = frame.take() { cx.drop_image(old.image, Some(w)); }
            let image = art::texture(blurred(&sample, width, height));
            *frame = Some(Frame { key: (id, width, height), image: image.clone() });
            image
        }, move |bounds, image, w, _| {
            let corners = Corners { top_left: radius, bottom_left: radius, ..Default::default() };
            let _ = w.paint_image(bounds, bounds, corners, image, 0, false);
        }).absolute().top_0().left_0().h_full().w(relative(0.52))
    }
}

#[cfg(test)]
mod tests {
    use super::{Artwork, DynamicImage, Rgba, RgbaImage, blurred};

    #[test]
    fn background_preserves_color_through_blur_and_fades_to_the_right() {
        let source = RgbaImage::from_pixel(42, 61, Rgba([227, 97, 40, 255]));
        for (width, height) in [(1, 1), (40, 30), (55, 39), (63, 51)] {
            let image = blurred(&source, width, height);
            assert_eq!(image.dimensions(), (width, height));
            assert!(image.pixels().all(|p| p[3] <= 64));
            if width == 1 { continue; }
            let middle = image.get_pixel(width / 2, height / 2);
            assert!((25..=32).contains(&middle[3]));
            assert!(middle[0].abs_diff(227) <= 2 && middle[2].abs_diff(40) <= 2);
            assert!(image.get_pixel(0, 0)[3] < image.get_pixel(0, height / 2)[3]);
            assert!(image.get_pixel(0, height / 2)[3] > middle[3]);
            assert!(image.get_pixel(width - 1, height / 2)[3] <= 1);
        }
        let empty = blurred(&RgbaImage::new(18, 17), 55, 39);
        assert!(empty.pixels().all(|p| p[3] == 0));
    }

    #[test]
    fn the_small_player_and_retina_player_share_the_decoded_artwork() {
        let art = Artwork::from_bitmap(&DynamicImage::new_rgb8(720, 1080));
        assert_eq!(u32::from(art.picture(220.).size(0).width), 240);
        assert_eq!(u32::from(art.picture(440.).size(0).width), 600);
        assert_eq!(art.picture(220.).id, art.picture(64.).id);
        let small = Artwork::from_bitmap(&DynamicImage::new_rgb8(100, 120));
        assert_eq!(small.picture(200.).id, small.picture(440.).id);
        assert_eq!(u32::from(small.picture(440.).size(0).width), 100);
    }
}

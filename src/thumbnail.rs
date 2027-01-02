//! Reduce cover art on the existing decode worker. The PDF renderer already
//! uses pic-scale. Keep each resize single threaded, even for a large folder.
use image::{DynamicImage, ImageBuffer, Pixel, Rgba, RgbaImage, imageops};
use pic_scale::{ImageStore, ImageStoreMut, ImageStoreScaling, ResamplingFunction, ScalingOptions};
use std::ops::Deref;

fn shrink<const N: usize, P: Pixel<Subpixel = u8> + 'static, S: Deref<Target = [u8]>>(
    source: &ImageBuffer<P, S>, width: u32, height: u32,
) -> ImageBuffer<P, Vec<u8>>
where
    for<'a> ImageStore<'a, u8, N>: ImageStoreScaling<'a, u8, N>,
{
    debug_assert_eq!(N, P::CHANNEL_COUNT as usize);
    let mut result = ImageBuffer::new(width, height);
    let input = ImageStore::<u8, N>::from_slice(source.as_raw(), source.width() as usize, source.height() as usize);
    let scaled = input.and_then(|input| {
        let mut output = ImageStoreMut::from_slice(&mut result, width as usize, height as usize)?;
        input.scale(&mut output, ScalingOptions {
            resampling_function: ResamplingFunction::Lanczos3,
            premultiply_alpha: N == 4,
            ..Default::default()
        })
    });
    if scaled.is_err() { return imageops::resize(source, width, height, imageops::FilterType::Lanczos3); }
    let _ = result.set_color_space(source.color_space());
    result
}

/// RenderImage stores BGRA. Filtering keeps the original channel order and
/// only premultiplies a temporary copy when the image has transparent pixels.
pub fn shrink_bgra(bytes: &[u8], (w, h): (u32, u32), width: u32, height: u32) -> Option<RgbaImage> {
    if !(1..=w).contains(&width) || !(1..=h).contains(&height) { return None; }
    let source = ImageBuffer::<Rgba<u8>, _>::from_raw(w, h, bytes)?;
    Some(shrink::<4, _, _>(&source, width, height))
}

/// Preserve the aspect ratio and never enlarge a small original.
pub fn fit_cover(image: DynamicImage, (width, height): (u32, u32)) -> DynamicImage {
    if image.width() == 0 || image.height() == 0 || image.width() <= width && image.height() <= height { return image; }
    let ratio = (width as f64 / image.width() as f64).min(height as f64 / image.height() as f64);
    let side = |n: u32| ((n as f64 * ratio).round() as u32).max(1);
    let (w, h) = (side(image.width()), side(image.height()));
    match &image {
        DynamicImage::ImageRgba8(pixels) => DynamicImage::ImageRgba8(shrink::<4, _, _>(pixels, w, h)),
        DynamicImage::ImageRgb8(pixels) => DynamicImage::ImageRgb8(shrink::<3, _, _>(pixels, w, h)),
        DynamicImage::ImageLuma8(pixels) => DynamicImage::ImageLuma8(shrink::<1, _, _>(pixels, w, h)),
        _ => image.resize_exact(w, h, imageops::FilterType::Lanczos3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    #[test]
    fn opaque_covers_preserve_ink_detail_and_target_dimensions() {
        for (w, h, target) in [(500, 751, (132, 198)), (721, 1080, (550, 760)), (1182, 1330, (204, 280))] {
            let paper = RgbaImage::from_fn(w, h, |x, y| {
                let ink = (x % 13 < 2 || y % 17 == 1) && x % 71 < 63 && y % 25 < 23;
                Rgba([if ink { 8 } else { 252 }, 112, 231, 255])
            });
            let example = DynamicImage::ImageRgba8(paper);
            for source in [
                DynamicImage::ImageLuma8(example.to_luma8()),
                DynamicImage::ImageRgb8(example.to_rgb8()),
                example,
            ] {
                let reference = source.resize(target.0, target.1, imageops::FilterType::Lanczos3);
                let result = fit_cover(source, target);
                assert_eq!(result.dimensions(), reference.dimensions());
                assert_eq!(result.color(), reference.color());
                let delta: u64 = result.as_bytes().iter().zip(reference.as_bytes())
                    .map(|(&a, &b)| u64::from(a.abs_diff(b))).sum();
                assert!(delta < 2 * result.as_bytes().len() as u64, "{w}×{h} {:?}", result.color());
            }
        }
    }

    #[test]
    fn transparent_pixels_cannot_tint_a_scaled_jacket_or_change_the_source() {
        let source = RgbaImage::from_fn(64, 48, |x, _| {
            if x < 32 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 10, 255, 0]) }
        });
        assert!(shrink_bgra(&source, source.dimensions(), 64, 49).is_none());
        assert!(shrink_bgra(&source.as_raw()[..10], source.dimensions(), 12, 8).is_none());
        let scaled = shrink_bgra(&source, source.dimensions(), 17, 13).unwrap();
        let edge = scaled.get_pixel(8, 6).0;
        assert!(edge[0] >= 250 && (122..=134).contains(&edge[3]));
        assert!(scaled.pixels().all(|p| p[3] == 0 || p[2] == 0));
        assert_eq!(source.get_pixel(63, 0).0, [0, 10, 255, 0]);
    }
}

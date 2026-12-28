//! The recommendation's hit area stays still while the jacket turns towards
//! the reader. Project only the small, visible cover, never the source bitmap.
use super::*;
use image::{Frame, ImageBuffer, Rgba, RgbaImage, imageops};
use std::sync::Arc;

const DISTANCE: f32 = 700.;
const PAD: f32 = 6.;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Projection {
    width: f32,
    scale: f32,
    cos: f32,
    depth: f32,
}

impl Projection {
    fn new(width: f32, hover: f32) -> Self {
        let (sin, cos) = ((1. - hover) * 12f32.to_radians()).sin_cos();
        Self { width, scale: 1. + 0.035 * hover, cos, depth: sin / DISTANCE }
    }

    // Coordinates are relative to the center of the untransformed book.
    fn project(self, x: f32, y: f32) -> (f32, f32) {
        let factor = self.scale / (1. - x * self.scale * self.depth);
        (x * self.cos * factor, y * factor)
    }

    fn inverse(self, u: f32, v: f32) -> (f32, f32) {
        let factor = 1. / (self.scale * (self.cos + u * self.depth));
        (u * factor, v * self.cos * factor)
    }

    pub(super) fn caption(self, line: &mut ShapedLine, top: Pixels) {
        // Lettering::shape gives us a private layout. Keep the same line
        // breaks throughout the turn, including when the title is truncated.
        let Some(layout) = Arc::get_mut(&mut *line) else { return; };
        let left = -self.width * 0.37;
        let center = -self.width * 0.61 + f32::from(top);
        layout.font_size *= self.scale;
        for run in &mut layout.runs {
            let mut glyphs = std::mem::take(&mut run.glyphs).into_vec();
            for glyph in &mut glyphs {
                let (x, y) = self.project(left + f32::from(glyph.position.x), center);
                glyph.position.x = px(x - left);
                glyph.position.y += px(y - center);
            }
            run.glyphs = glyphs.into_iter().collect();
        }
    }

    fn raster(self, density: f32, image: Option<&Picture>, colors: (u32, u32)) -> Picture {
        let width = self.width;
        let height = width * 1.5;
        let sw = ((width + 2. * PAD) * density).round() as u32;
        let sh = ((height + 2. * PAD) * density).round() as u32;
        let photo = image.and_then(|image| {
            let size = image.size(0);
            let (a, b): (u32, u32) = (size.width.into(), size.height.into());
            if a == 0 || b == 0 { return None; }
            let data = ImageBuffer::<Rgba<u8>, _>::from_raw(a, b, image.as_bytes(0)?)?;
            let fit = (width / a as f32).max(height / b as f32);
            Some((data, a as f32, b as f32, fit.recip()))
        });
        let (paper, ink) = colors;
        let shade = mix(paper, ink, 0.16);
        let mut pixels = RgbaImage::new(sw, sh);
        // Rotation is about Y. Each column needs just one perspective divide.
        for i in 0..sw {
            let u = (i as f32 + 0.5 - sw as f32 * 0.5) / density;
            let (x, step) = self.inverse(u, 1. / density);
            let dx = width * 0.5 - x.abs();
            if dx * density <= -0.5 { continue; }
            let radius = if x < 0. { 4. } else { 7. };
            for j in 0..sh {
                let y = (j as f32 + 0.5 - sh as f32 * 0.5) * step;
                let dy = height * 0.5 - y.abs();
                let edge = if dx < radius && dy < radius {
                    radius - ((radius - dx).powi(2) + (radius - dy).powi(2)).sqrt()
                } else { dx.min(dy) };
                let coverage = (edge * density + 0.5).clamp(0., 1.);
                if coverage == 0. { continue; }
                let mut pixel = if let Some((data, w, h, scale)) = &photo {
                    let u = (x * scale + (w - 1.) * 0.5).clamp(0., w - 1.);
                    let v = (y * scale + (h - 1.) * 0.5).clamp(0., h - 1.);
                    imageops::interpolate_bilinear(data, u, v).unwrap_or(Rgba([0; 4]))
                } else {
                    let r = ((x - 0.29 * width).powi(2) + (y - 0.67 * width).powi(2)).sqrt() - 0.56 * width;
                    let ring = r.min((r - 10.5).abs() - 0.5).min((r - 18.5).abs() - 0.5);
                    let color = if ring > 0.5 { paper } else if ring < -0.5 { shade }
                        else { mix(paper, shade, (0.5 - ring * density).clamp(0., 1.)) };
                    Rgba([color as u8, (color >> 8) as u8, (color >> 16) as u8, 255])
                };
                // Match the spine gradient and inset border on the other jackets.
                let side = x / width + 0.5;
                if side < 0.07 {
                    let light = (1. - (side - 0.035).abs() / 0.015).max(0.) * (34. / 255.);
                    let dark = (1. - side / 0.02).max(0.) * (34. / 255.)
                        + (1. - (side - 0.05).abs() / if side < 0.05 { 0.015 } else { 0.02 }).max(0.) * (17. / 255.);
                    for channel in &mut pixel.0[..3] {
                        *channel = (f32::from(*channel) * (1. - light - dark) + 255. * light).round() as u8;
                    }
                }
                if edge < 1. {
                    for (p, c) in pixel.0[..3].iter_mut().zip([59u16, 32, 20]) {
                        *p = ((u16::from(*p) * 243 + c * 12 + 127) / 255) as u8;
                    }
                }
                pixel.0[3] = (f32::from(pixel.0[3]) * coverage).round() as u8;
                pixels.put_pixel(i, j, pixel);
            }
        }
        // Both the atlas and the generated pixels above use BGRA.
        Arc::new(RenderImage::new([Frame::new(pixels)]))
    }
}

#[derive(PartialEq)]
struct Key {
    source: Option<ImageId>,
    projection: Projection,
    colors: (u32, u32),
    density: f32,
}

#[derive(Default)]
pub(crate) struct JacketCache(Option<(Key, Picture)>);

impl JacketCache {
    #[cfg(feature = "visual-checks")]
    pub(crate) fn frame(&self) -> Option<String> {
        self.0.as_ref().map(|(_, image)| format!("{:?}", image.id))
    }

    pub(crate) fn clear(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if let Some((_, frame)) = self.0.take() { cx.drop_image(frame, Some(w)); }
    }

    fn picture(&mut self, key: Key, source: Option<&Picture>, w: &mut Window, cx: &mut Context<Desk>) -> Picture {
        if let Some((old, image)) = &self.0 && *old == key { return image.clone(); }
        self.clear(w, cx);
        let image = key.projection.raster(key.density, source, key.colors);
        self.0 = Some((key, image.clone()));
        image
    }
}

impl Desk {
    pub(super) fn recommendation_jacket(&mut self, id: usize, width: f32, hover: f32, reduced: bool,
        w: &mut Window, cx: &mut Context<Self>) -> Div {
        let source = self.picture_for(id);
        let height = width * 1.5;
        let pose = Projection::new(width, hover);
        if reduced || (!self.lib.local && source.is_none()) {
            self.daily.jacket.clear(w, cx);
            let (w, h) = if reduced { (width, height) } else { (width * pose.scale * pose.cos, height * pose.scale) };
            return self.dashboard_jacket(id, w, h).absolute().left(px((width - w) * 0.5)).top(px((height - h) * 0.5));
        }
        let book = &self.lib.books[id];
        let colors = JACKET_COLORS[book.dashboard_tone()];
        let key = Key { source: source.as_ref().map(|p| p.id), projection: pose, colors,
            density: w.scale_factor().clamp(1., 2.) };
        let image = self.daily.jacket.picture(key, source.as_ref(), w, cx);
        let left = pose.project(-width * 0.5, 0.).0;
        let right = pose.project(width * 0.5, 0.).0;
        let surface = div().absolute().inset_0()
            .child(div().absolute().left(px(width * 0.5 + left)).top(px((1. - pose.scale) * height * 0.5))
                .w(px(right - left)).h(px(height * pose.scale)).rounded(px(7.)).rounded_l(px(4.)).shadow(jackets::cover_shadows()))
            .child(img(image).absolute().top(px(-PAD)).left(px(-PAD))
                .w(px(width + 2. * PAD)).h(px(height + 2. * PAD)).object_fit(ObjectFit::Fill));
        if source.is_some() { return surface; }
        let content = width * 0.74;
        let icon_width = content * 0.18;
        let (x, y) = pose.project((icon_width - content) * 0.5, height * 0.5 - width * 0.14 - icon_width * 0.5);
        let size = icon_width * pose.scale;
        surface.child(div().absolute().left(px(width * 0.13)).top(px(width * 0.14)).w(px(content))
            .child(lettering::cover(book.title.clone(), book.format.clone(), content, colors.1, Some(pose))))
            .child(div().absolute().left(px(x + (width - size) * 0.5)).top(px(y + (height - size) * 0.5))
                .child(icon("BookOpen", size, colors.1)))
    }
}

#[cfg(test)]
mod tests {
    use super::{art, JACKET_COLORS, Projection, Rgba, RgbaImage};

    #[test]
    fn recommendation_follows_css_perspective_and_flattens_on_focus() {
        let rest = Projection::new(150., 0.);
        let (left, top) = rest.project(-75., -112.5);
        let (right, bottom) = rest.project(75., 112.5);
        assert!((left + 71.76).abs() < 0.05);
        assert!((right - 75.03).abs() < 0.05);
        assert!((bottom * 2. - 230.13).abs() < 0.05);
        assert!(bottom > -top);
        for hover in [0., 0.3, 0.5, 0.7, 1.] {
            let pose = Projection::new(150., hover);
            for x in [-75., -34., 0., 75.] {
                let (u, v) = pose.project(x, -112.5);
                let (a, b) = pose.inverse(u, v);
                assert!((x - a).abs() < 0.001 && (b + 112.5).abs() < 0.001);
            }
        }
        let (right, bottom) = Projection::new(150., 1.).project(75., 112.5);
        assert!((right * 2. - 155.25).abs() < 0.001);
        assert!((bottom * 2. - 232.875).abs() < 0.001);
    }

    #[test]
    fn projection_crops_photos_and_clips_the_generated_jacket_to_the_same_corners() {
        let source = art::texture(RgbaImage::from_fn(180, 120, |x, _| {
            if (50..130).contains(&x) { Rgba([230, 120, 30, 255]) } else { Rgba([0; 4]) }
        }));
        for density in [1., 1.5, 2.] {
            let pose = Projection::new(150., 0.);
            let photo = pose.raster(density, Some(&source), JACKET_COLORS[0]);
            let text = pose.raster(density, None, JACKET_COLORS[0]);
            let a = photo.as_bytes(0).unwrap();
            let b = text.as_bytes(0).unwrap();
            assert_eq!(a.len(), b.len());
            assert_eq!(a[3], 0);
            assert_eq!(b[b.len() - 1], 0);
            let index = (a.len() / 8) * 4 + (40. * density) as usize * 4;
            assert_eq!(a[index..index+4], [30, 120, 230, 255]);
            assert_eq!(b[index+3], 255);
        }
    }
}

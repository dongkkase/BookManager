//! Folder and collection covers share the same stack. Only the rear jackets
//! need a rotated image. The front stays at the original preview resolution.
use super::*;
use image::{Frame, ImageBuffer, Rgba, RgbaImage, imageops};
use std::{cell::RefCell, sync::Arc};

#[derive(Clone, Copy)]
struct Stack {
    width: f32,
    height: f32,
    front: [f32; 2],
    inset: f32,
    radius: f32,
}

impl Stack {
    fn new(width: f32, height: f32, table: bool, multiple: bool) -> Self {
        let width = if table { width.min(height * if multiple { 0.8 } else { 0.7 }) } else { width };
        let inset = if table { (height * 0.14).max(3.) } else { (width * 0.05).clamp(3.5, 10.) };
        let gap = if multiple { inset } else { 0. };
        let front = [(width - gap).max(1.), (height - gap * 0.75).max(1.)];
        let radius = if table { 3.84 } else { (width * 0.04).clamp(3., 8.) };
        Self { width, height, front, inset, radius }
    }

    fn layer(&self, source: &Picture, back: bool, contain: Option<u32>) -> Option<Picture> {
        let size = source.size(0);
        let (a, b): (u32, u32) = (size.width.into(), size.height.into());
        if a == 0 || b == 0 { return None; }
        let data = ImageBuffer::<Rgba<u8>, _>::from_raw(a, b, source.as_bytes(0)?)?;
        let [w, h] = self.front;
        let (ox, oy) = (w * 0.1, h * 0.95);
        let step = if back { 2f32 } else { 1. };
        let (sin, cos) = step.to_radians().sin_cos();
        let scale = (1. - step * 0.02).recip();
        let offset = self.inset * 0.5 * step;
        let (aw, ah) = (a as f32, b as f32);
        let (sx, sy) = (aw / (w - 2.).max(1.), ah / (h - 2.).max(1.));
        let fit = if contain.is_some() { sx.max(sy) } else { sx.min(sy) };

        // Only a thin right and bottom edge can be seen behind the opaque
        // front card. Sampling a softer back layer also keeps it inexpensive.
        let density = if back { 1f32 } else { 2f32 }.min(224. / self.height);
        let sw = (self.width * density).ceil() as u32;
        let sh = (self.height * density).ceil() as u32;
        let mut pixels = RgbaImage::new(sw, sh);
        for j in 0..sh {
            let sy = (j as f32 + 0.5) * self.height / sh as f32;
            let dy = sy - oy - offset * 0.75;
            let first = if sy > h - self.radius - 1. { 0 } else { ((w - self.radius - 1.) * density) as u32 };
            for i in first..sw {
                let sx = (i as f32 + 0.5) * self.width / sw as f32;
                let dx = sx - ox - offset;
                let x = (dx * cos + dy * sin) * scale + ox;
                let y = (dy * cos - dx * sin) * scale + oy;
                let (rx, ry) = (x.min(w - x), y.min(h - y));
                let r = self.radius;
                let edge = if rx < r && ry < r { r - (r - rx).hypot(r - ry) } else { rx.min(ry) };
                let alpha = (edge * density + 0.5).clamp(0., 1.);
                if alpha == 0. { continue; }
                let u = (x - w * 0.5) * fit + (aw - 1.) * 0.5;
                let v = (y - h * 0.5) * fit + (ah - 1.) * 0.5;
                let mut p = if let Some(bg) = contain && (u < 0. || v < 0. || u >= aw || v >= ah) {
                    Rgba([bg as u8, (bg >> 8) as u8, (bg >> 16) as u8, 255])
                } else {
                    imageops::interpolate_bilinear(&data, u.clamp(0., aw - 1.), v.clamp(0., ah - 1.))?
                };
                let border = (1.5 - edge).clamp(0., 1.) * 0.5;
                let shade = 1. - 0.12 * (1. - edge / 3.).max(0.);
                for (ch, tint) in p.0[..3].iter_mut().zip([193., 185., 180.]) {
                    *ch = (f32::from(*ch) * shade * (1. - border) + tint * border).round() as u8;
                }
                p.0[3] = (f32::from(p.0[3]) * alpha).round() as u8;
                pixels.put_pixel(i, j, p);
            }
        }
        Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
    }
}

#[derive(Hash, PartialEq, Eq)]
struct LayerKey {
    source: ImageId,
    bounds: [u32; 3],
    back: bool,
    contain: Option<u32>,
}

#[derive(Default)]
pub(super) struct Layers(RefCell<HashMap<LayerKey, (Picture, bool)>>);

impl Layers {
    pub(super) fn begin(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.0.get_mut().retain(|_, (image, seen)| {
            if std::mem::take(seen) { return true; }
            cx.drop_image(image.clone(), Some(w));
            false
        });
    }

    fn picture(&self, stack: Stack, source: Picture, back: bool, contain: Option<u32>) -> Option<Picture> {
        let key = LayerKey {
            source: source.id, bounds: [stack.width, stack.height, stack.inset].map(f32::to_bits), back, contain,
        };
        let mut layers = self.0.borrow_mut();
        let (image, seen) = match layers.entry(key) {
            std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
            std::collections::hash_map::Entry::Vacant(slot) => slot.insert((stack.layer(&source, back, contain)?, true)),
        };
        *seen = true;
        Some(image.clone())
    }
}

pub(super) fn folder_badge(c: Colors) -> Div {
    let size = interface::size(18.);
    center().absolute().left(px(5.)).top(px(5.)).size(px(size + 8.)).rounded(px(4.))
        .bg(rgb(c.card)).shadow(shadow(0x1c21344a, 1., 2.)).child(icon("FolderFill", size, c.accent))
}

impl Desk {
    pub(super) fn table_picture(&self, entry: Entry, room: f32, height: f32) -> Div {
        if matches!(entry, Entry::Folder(_) | Entry::Collection(_)) {
            return self.folder_picture(entry, room, height, View::Table, 0.);
        }
        let width = room.min(height * 0.7);
        let card = if let Some(id) = entry.book(&self.lib) && let Some(source) = self.picture_for(id) {
            let (w, h) = ((width - 2.).max(1.), (height - 2.).max(1.));
            let image = self.thumbnails.fit(source, w, h, true);
            center().w(px(width)).h(px(height)).bg(rgb(self.c.card))
                .child(img(image).w(px(w)).h(px(h)).rounded(px(3.)).object_fit(ObjectFit::Contain)
                    .opacity(self.shelf_effects.opacity(id)))
        } else if self.lib.local {
            // The table cover and its placeholder share the same frame.
            self.file_art(width, height, false)
        } else {
            self.picture(entry, width, height, false, CoverSlot::Table, 0.)
        };
        card.rounded(px(4.)).border_1().border_color(rgba(0xffffff24)).shadow(css_shadow(0x00000033, 2., 4.))
    }

    pub(super) fn folder_picture(&self, entry: Entry, width: f32, height: f32, view: View, light: f32) -> Div {
        let c = self.c;
        let ids = self.loaded_covers(entry);
        let table = view == View::Table;
        let stack = Stack::new(width, height, table, ids.len() > 1);
        let [w, h] = stack.front;
        let mut frame = div().relative().flex_none().w(px(stack.width)).h(px(height));
        for (i, &id) in ids.iter().enumerate().skip(1).rev() {
            let back = i == 2;
            if let Some(source) = self.picture_for(id)
                && let Some(image) = self.placeholders.layers.picture(stack, source, back, table.then_some(c.card)) {
                let opacity = self.shelf_effects.opacity(id) * if back { 0.75 } else { 1. };
                frame = if light > 0. {
                    let layer = self.shelf_image(image, light, [stack.width, height], 0., || ObjectFit::Fill);
                    frame.child(layer.absolute().top_0().left_0().opacity(opacity))
                } else {
                    frame.child(img(image).absolute().top_0().left_0().size_full().opacity(opacity))
                };
            }
        }
        let shadows = match view {
            View::Grid => thumbnail_shadow(),
            View::Tile => {
                let mut shadows = shadow(0x0000007a, stack.inset * 2.4, stack.inset * 2.4);
                shadows[0].spread_radius = px(-stack.inset * 2.6);
                shadows
            }
            View::Table => css_shadow(0x00000033, 2., 4.),
        };
        let front = if let Some(&id) = ids.first() {
            let radius = if table { 4. } else { stack.radius };
            let border = if table { 0xffffff24 } else { (c.ink << 8) | 23 };
            let mut front = div().relative().flex_none().w(px(w)).h(px(h)).rounded(px(radius))
                .bg(rgb(c.card)).border_1().border_color(rgba(border));
            if let Some(image) = self.picture_for(id) {
                let image = self.thumbnails.fit(image, (w - 2.).max(1.), (h - 2.).max(1.), table);
                let size = [(w - 2.).max(1.), (h - 2.).max(1.)];
                let opacity = self.shelf_effects.opacity(id);
                front = if light > 0. {
                    front.child(self.shelf_image(image, light, size, radius - 1., || ObjectFit::Cover).opacity(opacity))
                } else {
                    front.child(img(image).w(px(size[0])).h(px(size[1]))
                        .object_fit(if table { ObjectFit::Contain } else { ObjectFit::Cover })
                        .rounded(px(radius - 1.)).opacity(opacity))
                };
            }
            if !table {
                front = front.child(folder_badge(c));
            }
            front
        } else if self.lib.local || matches!(entry, Entry::Collection(_)) {
            self.lit_art(w, h, true, light).when(view == View::Grid, |n| {
                n.rounded(px(5.)).rounded_l(px(3.)).border_color(rgba((c.ink << 8) | 23))
            })
        } else {
            center().w(px(w)).h(px(h)).bg(rgb(c.tint)).rounded(px(6.)).child(icon("Folder", w * 0.47, c.accent))
        };
        frame.child(front.shadow(shadows))
    }
}

#[cfg(test)]
mod tests {
    use super::Stack;
    use crate::art;
    use image::{Rgba, RgbaImage};

    #[test]
    fn only_stacked_covers_reserve_space_at_the_right_and_bottom() {
        assert_eq!(Stack::new(126., 189., false, false).front, [126., 189.]);
        let grid = Stack::new(126., 189., false, true);
        assert_eq!(grid.front, [119.7, 184.275]);
        let table = Stack::new(48., 53., true, true);
        assert!((table.width - 42.4).abs() < 0.01);
        assert!((table.front[0] - 34.98).abs() < 0.01);
        assert_eq!(Stack::new(1., 53., true, true).front[0], 1.);
        let solid = art::texture(RgbaImage::from_pixel(40, 30, Rgba([90, 30, 60, 255])));
        let middle = grid.layer(&solid, false, None).unwrap();
        let back = grid.layer(&solid, true, None).unwrap();
        assert_ne!(middle.id, back.id);
        for layer in [middle, back] {
            let data = layer.as_bytes(0).unwrap();
            assert_eq!(data[3], 0);
            let painted = data.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
            assert!(painted > 100 && painted < data.len() / 16);
        }
    }
}

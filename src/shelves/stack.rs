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
    table: bool,
}

impl Stack {
    fn new(width: f32, height: f32, table: bool, multiple: bool) -> Self {
        let width = if table { width.min(height * if multiple { 0.8 } else { 0.7 }) } else { width };
        let inset = if table { (height * 0.14).max(3.) } else { (width * 0.05).clamp(3.5, 10.) };
        let gap = if multiple { inset } else { 0. };
        let front = [(width - gap).max(1.), (height - gap * 0.75).max(1.)];
        let radius = if table { 3.84 } else { (width * 0.04).clamp(3., 8.) };
        Self { width, height, front, inset, radius, table }
    }

    // The rotation origin is close to the lower left. The rear corners
    // extend past the frame, which still owns the normal grid hit box.
    fn canvas(&self, back: bool) -> [f32; 2] {
        let [w, h] = self.front;
        let (sin, cos) = 2f32.to_radians().sin_cos();
        let right = (0.95 * h * sin * 0.96 - 0.9 * w * (1. - 0.96 * cos)).max(0.);
        let bottom = (0.9 * w * sin * 0.96 - 0.05 * h * (1. - 0.96 * cos)).max(0.);
        let padding = if back { 3. } else { 1. };
        [self.width + right + padding, self.height + bottom + padding]
    }

    fn layer(&self, source: &Picture, back: bool, card: u32) -> Option<Picture> {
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
        // The table's cell rule overrides the shared layer's object-fit.
        let fit = if self.table { sx.max(sy) } else { sx.min(sy) };
        let background = [card as u8, (card >> 8) as u8, (card >> 16) as u8];

        // Leave room under the front card for the back layer's blur kernel.
        let [width, height] = self.canvas(back);
        let density = 2f32.min(512. / height);
        let sw = (width * density).ceil() as u32;
        let sh = (height * density).ceil() as u32;
        let margin = self.radius + if back { 3. } else { 1. };
        let [right, bottom] = [w, h].map(|size| ((size - margin) * density) as u32);
        let mut pixels = RgbaImage::new(sw, sh);
        for j in 0..sh {
            let sy = (j as f32 + 0.5) * height / sh as f32;
            let dy = sy - oy - offset * 0.75;
            let first = if j >= bottom { 0 } else { right };
            for i in first..sw {
                let sx = (i as f32 + 0.5) * width / sw as f32;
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
                let mut p = if self.table && (u < -0.5 || v < -0.5 || u >= aw - 0.5 || v >= ah - 0.5) {
                    Rgba([0; 4])
                } else {
                    imageops::interpolate_bilinear(&data, u.clamp(0., aw - 1.), v.clamp(0., ah - 1.))?
                };
                let opacity = f32::from(p.0[3]) / 255.;
                let border = ((0.5 - edge) * density + 0.5).clamp(0., 1.) * 0.5;
                let shade = 1. - 0.12 * (1. - edge / 3.).max(0.);
                for ((ch, bg), tint) in p.0[..3].iter_mut().zip(background).zip([193., 185., 180.]) {
                    let color = f32::from(*ch) * opacity + f32::from(bg) * (1. - opacity);
                    let painted = color * shade * (1. - border) + tint * border;
                    // Filter the image, inset shading and border together in premultiplied alpha.
                    *ch = (if back { painted * alpha } else { painted }).round() as u8;
                }
                p.0[3] = (255. * alpha).round() as u8;
                pixels.put_pixel(i, j, p);
            }
        }
        if back {
            blur_back(&mut pixels, right, bottom, 0.5 * density / scale);
        }
        Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
    }
}

// Only the exposed strips need filtering. Read both with an overlap before
// writing either, so the bottom right corner is blurred exactly once.
fn blur_back(pixels: &mut RgbaImage, right: u32, bottom: u32, sigma: f32) {
    let (width, height) = pixels.dimensions();
    let halo = (3. * sigma).ceil() as u32;
    let start = bottom.saturating_sub(halo);
    let side = imageops::crop_imm(pixels, right, 0, width - right, (bottom + halo).min(height));
    let foot = imageops::crop_imm(pixels, 0, start, width, height - start);
    let side = imageops::blur(&*side, sigma);
    let foot = imageops::blur(&*foot, sigma);
    for y in 0..height {
        let (strip, first, row) = if y < bottom { (&side, right, y) } else { (&foot, 0, y - start) };
        for x in first..width {
            let mut p = strip[(x - first, row)];
            let alpha = u16::from(p[3]);
            if alpha != 0 && alpha != 255 {
                for ch in &mut p.0[..3] {
                    *ch = ((u16::from(*ch) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
            pixels.put_pixel(x, y, p);
        }
    }
}

#[derive(Hash, PartialEq, Eq)]
struct LayerKey {
    source: ImageId,
    bounds: [u32; 3],
    back: bool,
    card: u32,
    table: bool,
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

    fn picture(&self, stack: Stack, source: Picture, back: bool, card: u32, resizing: bool) -> Option<Picture> {
        let mut layers = self.0.borrow_mut();
        if resizing && let Some((_, (image, seen))) = layers.iter_mut().find(|(key, _)| {
            key.source == source.id && key.back == back && key.card == card && key.table == stack.table
        }) {
            *seen = true;
            return Some(image.clone());
        }
        let key = LayerKey {
            source: source.id, bounds: [stack.width, stack.height, stack.inset].map(f32::to_bits),
            back, card, table: stack.table,
        };
        let (image, seen) = match layers.entry(key) {
            std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
            std::collections::hash_map::Entry::Vacant(slot) => slot.insert((stack.layer(&source, back, card)?, true)),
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
            let canvas = stack.canvas(back);
            if let Some(source) = self.picture_for(id)
                && let Some(image) = self.placeholders.layers.picture(stack, source, back, c.card, self.shelf_effects.zoom.running()) {
                let opacity = self.shelf_effects.opacity(id) * if back { 0.75 } else { 1. };
                let mut shadow = css_shadow(0x00000059, stack.inset * 1.8, stack.inset * 3.4);
                shadow[0].spread_radius = px(-stack.inset * 2.2);
                let offset = stack.inset * if back { 1. } else { 0.5 };
                frame = frame.child(div().absolute().top(px(offset * 0.75)).left(px(offset))
                    .w(px(w)).h(px(h)).rounded(px(stack.radius)).shadow(shadow).opacity(opacity));
                frame = frame.child(img(image).absolute().top_0().left_0().w(px(canvas[0])).h(px(canvas[1])).opacity(opacity));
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
            let (left, radius, border) = match view {
                View::Grid => (3., 5., (c.ink << 8) | 23),
                View::Tile => (5., 5., 0xb4b9c180),
                View::Table => (4., 4., 0xffffff24),
            };
            let mut front = div().relative().flex_none().w(px(w)).h(px(h)).rounded(px(radius)).rounded_l(px(left))
                .bg(rgb(c.card)).border_1().border_color(rgba(border));
            if let Some(image) = self.picture_for(id) {
                let image = self.thumbnails.fit(image, (w - 2.).max(1.), (h - 2.).max(1.), table);
                let size = [(w - 2.).max(1.), (h - 2.).max(1.)];
                let opacity = self.shelf_effects.opacity(id);
                let fit = if table { ObjectFit::Contain } else { ObjectFit::Cover };
                front = front.child(img(image).w(px(size[0])).h(px(size[1]))
                    .object_fit(fit).rounded(px(radius - 1.)).rounded_l(px(left - 1.)).opacity(opacity));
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
        let front = front.shadow(shadows);
        if view == View::Tile { animate_cover(frame, 0., light, |p| p.child(front)) } else { frame.child(front) }
    }
}

#[cfg(test)]
mod tests {
    use super::Stack;
    use crate::art;
    use image::{Rgba, RgbaImage};

    #[test]
    fn only_the_rearmost_cover_blurs_the_composited_border_and_alpha() {
        let stack = Stack::new(126., 189., false, true);
        let solid = art::texture(RgbaImage::from_pixel(40, 30, Rgba([0, 0, 0, 255])));
        for back in [false, true] {
            let layer = stack.layer(&solid, back, 0xffffff).unwrap();
            let width: u32 = layer.size(0).width.into();
            let row = layer.as_bytes(0).unwrap().chunks_exact(width as usize * 4).nth(120).unwrap();
            let pixels = row.as_chunks::<4>().0;
            let end = pixels.iter().rposition(|p| p[3] == 255).unwrap();
            let fringe = pixels[end + 1..].iter().filter(|p| p[3] != 0).count();
            if back {
                assert!(fringe >= 4);
                assert!(pixels[end..].iter().filter(|p| p[0] > 0).count() >= 3);
                assert!(pixels[end + 2][0] > pixels[end][0]);
            } else {
                assert!(fringe <= 1);
                assert_eq!(pixels[end - 1][0], 0);
            }
            assert_eq!(pixels.last().unwrap()[3], 0);
        }
    }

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
        let middle = grid.layer(&solid, false, 0xffffff).unwrap();
        let back = grid.layer(&solid, true, 0xffffff).unwrap();
        assert_ne!(middle.id, back.id);
        let [width, height] = grid.canvas(true);
        let sw: u32 = back.size(0).width.into();
        let sh: u32 = back.size(0).height.into();
        let rows = back.as_bytes(0).unwrap().chunks_exact(sw as usize * 4);
        let below = (grid.height * sh as f32 / height).ceil() as usize;
        assert!(rows.clone().skip(below).any(|row| row.as_chunks::<4>().0.iter().any(|p| p[3] > 127)));
        let right = (grid.width * sw as f32 / width).ceil() as usize;
        assert!(rows.clone().any(|row| row.as_chunks::<4>().0.iter().skip(right).any(|p| p[3] > 64)));
        assert!(rows.last().unwrap().as_chunks::<4>().0.iter().all(|p| p[3] == 0));
        for layer in [middle, back] {
            let data = layer.as_bytes(0).unwrap();
            assert_eq!(data[3], 0);
            let painted = data.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
            assert!(painted > 100 && painted < data.len() / 16);
        }
    }
}

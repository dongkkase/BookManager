use super::{atlas::Bitmap, canvas::{Canvas, Rect, Pixel, rgba, over}};
use gpui::{MonochromeSprite, PolychromeSprite};

impl Bitmap {
    // GPUI hands the platform one tightly packed, unpadded tile. Clamp the
    // sample at both edges, just as for a dedicated texture in Metal.
    #[inline]
    fn sample<const N: usize>(&self, u: f32, v: f32) -> [u8; N] {
        let x = (u - 0.5).clamp(0., (self.width - 1) as f32);
        let y = (v - 0.5).clamp(0., (self.height - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let start = |row: usize, col: usize| (row * self.width + col) * self.stride;
        let p = start(y0, x0);
        if tx == 0. && ty == 0. { return std::array::from_fn(|i| self.data[p + i]); }
        let (q, r, s) = (start(y0, x1), start(y1, x0), start(y1, x1));
        std::array::from_fn(|i| {
            let a = self.data[p + i] as f32;
            let b = self.data[r + i] as f32;
            let top = a + (self.data[q + i] as f32 - a) * tx;
            let bottom = b + (self.data[s + i] as f32 - b) * tx;
            (top + (bottom - top) * ty + 0.5) as u8
        })
    }
}

impl Canvas {
    pub fn image(&mut self, sprite: &PolychromeSprite, tile: &Bitmap) {
        let rect = Rect::from(sprite.bounds);
        if rect.width() <= 0. || rect.height() <= 0. || tile.stride != 4 { return; }
        if sprite.corner_radii.top_left.0 < 0. {
            self.poster(sprite, tile, rect);
            return;
        }
        // ObjectFit::Cover uses a sub-tile centered on the visible crop.
        // The backing bitmap may be larger than the UV rectangle in the scene.
        let source = sprite.tile.bounds;
        let (u, v) = (source.origin.x.0 as f32, source.origin.y.0 as f32);
        let sx = source.size.width.0 as f32 / rect.width();
        let sy = source.size.height.0 as f32 / rect.height();
        let rounded = sprite.corner_radii != Default::default();
        let gray = sprite.grayscale.as_bool();
        let gain = 1. + f32::from_bits(sprite.pad);
        self.paint(rect.clip(sprite.content_mask.bounds.into()), |pixel, x, y| {
            let [b, g, r, a] = tile.sample::<4>(u + (x - rect.left) * sx, v + (y - rect.top) * sy);
            let mut color: Pixel = if gray {
                let n = (r as f32 * 0.2126 + g as f32 * 0.7152 + b as f32 * 0.0722 + 0.5) as u8;
                [n, n, n, a]
            } else { [r, g, b, a] };
            if gain != 1. {
                for c in &mut color[..3] { *c = (f32::from(*c) * gain + 0.5) as u8; }
            }
            let opacity = if rounded { rect.coverage(x, y, sprite.corner_radii) } else { 1. };
            over(pixel, color, sprite.opacity * opacity);
        });
    }

    // Same inverse projection as the Metal and D3D11 cover preview passes.
    // The software atlas stores one bitmap per texture.
    fn poster(&mut self, sprite: &PolychromeSprite, tile: &Bitmap, rect: Rect) {
        let radii = sprite.corner_radii;
        let dpi = -radii.top_left.0;
        let pad = radii.bottom_right.0;
        let (sx, sy) = (radii.top_right.0 / dpi, radii.bottom_left.0 / dpi);
        let (cx, cy) = ((1. - sx * sx).sqrt(), (1. - sy * sy).sqrt());
        let (ox, oy) = ((rect.left + rect.right) * 0.5, (rect.top + rect.bottom) * 0.5);
        let w = (rect.width() * 0.5 - pad.abs()).max(0.5);
        let h = (rect.height() * 0.5 - pad.abs()).max(0.5);
        let tx = tile.width as f32 * 0.5 / w;
        let ty = tile.height as f32 * 0.5 / h;
        let focal = 1200. * dpi;
        self.paint(rect.clip(sprite.content_mask.bounds.into()), |pixel, x, y| {
            let (u, v) = (x - ox, y - oy);
            let depth = (cy * cx + (v * sx - u * sy * cx) / focal).max(0.01);
            let (a, b) = ((u * cx - v * sy * sx) / depth, v * cy / depth);
            let sample = || {
                let [blue, green, red, alpha] = tile.sample::<4>((a + w) * tx, (b + h) * ty);
                [red, green, blue, alpha]
            };
            if pad < 0. {
                let edge = (w - a.abs()).min(h - b.abs());
                if edge > 0. { over(pixel, sample(), sprite.opacity * edge.min(1.)); }
                return;
            }
            let r = (dpi * if a < 0. { 6. } else { 11. }).min(w).min(h);
            let distance = |b: f32| {
                let dx = a.abs() - w + r;
                let dy = b.abs() - h + r;
                if dx > 0. && dy > 0. { (dx * dx + dy * dy).sqrt() - r } else { dx.max(dy) - r }
            };
            let d = distance(b);
            let aa = (1. / depth).clamp(0.85, 2.);
            let coverage = (0.5 - d / aa).clamp(0., 1.);
            if coverage == 1. {
                over(pixel, sample(), sprite.opacity);
                return;
            }
            let far = distance(b - 36. * dpi) / dpi + 12.;
            if far > 96. { return; }
            let near = distance(b - 7. * dpi) / dpi + 3.;
            let mut frame = *pixel;
            over(&mut frame, [3, 7, 19, 117], 1. / (1. + (far * (1.7 / 26.)).exp()));
            over(&mut frame, [3, 6, 21, 80], 1. / (1. + (near * (1.7 / 10.)).exp()));
            over(&mut frame, [255, 255, 255, 46], 0.5 - (d - dpi) / aa);
            let mut image = *pixel;
            if coverage > 0. { over(&mut image, sample(), 1.); }
            *pixel = super::canvas::mix(*pixel, super::canvas::mix(frame, image, coverage), sprite.opacity);
        });
    }

    pub fn glyph(&mut self, sprite: &MonochromeSprite, tile: &Bitmap) {
        let rect = Rect::from(sprite.bounds);
        let color = rgba(sprite.color);
        if color[3] == 0 || tile.stride != 1 || rect.width() <= 0. || rect.height() <= 0. { return; }
        let clip = Rect::from(sprite.content_mask.bounds);
        let [[a, b], [c, d]] = sprite.transformation.rotation_scale;
        let [dx, dy] = sprite.transformation.translation;
        let sx = tile.width as f32 / rect.width();
        let sy = tile.height as f32 / rect.height();
        if [a,b,c,d] == [1.,0.,0.,1.] && sx == 1. && sy == 1.
            && (rect.left + dx).fract() == 0. && (rect.top + dy).fract() == 0. {
            let r = Rect { left: rect.left + dx, right: rect.right + dx, top: rect.top + dy, bottom: rect.bottom + dy };
            self.rows(r.clip(clip), |line, x, y| {
                let start = (y - r.top) as usize * tile.width + (x - r.left) as usize;
                for (pixel, &mask) in line.iter_mut().zip(&tile.data[start..]) {
                    if mask != 0 { over(pixel, color, mask as f32 / 255.); }
                }
            });
            return;
        }
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-8 { return; }
        let (hx, hy) = (rect.width() * 0.5, rect.height() * 0.5);
        let (mx, my) = (rect.left + hx, rect.top + hy);
        let (cx, cy) = (a * mx + b * my + dx, c * mx + d * my + dy);
        let (w, h) = (a.abs() * hx + b.abs() * hy, c.abs() * hx + d.abs() * hy);
        let outer = Rect { left: cx - w, right: cx + w, top: cy - h, bottom: cy + h };
        self.paint(outer.clip(clip), |dst, x, y| {
            let u = (d * (x - dx) - b * (y - dy)) / det - rect.left;
            let v = (a * (y - dy) - c * (x - dx)) / det - rect.top;
            if u >= 0. && v >= 0. && u < rect.width() && v < rect.height() {
                over(dst, color, tile.sample::<1>(u * sx, v * sy)[0] as f32 / 255.);
            }
        });
    }
}

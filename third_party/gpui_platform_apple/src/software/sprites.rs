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
        // ObjectFit::Cover uses a sub-tile centered on the visible crop.
        // The backing bitmap may be larger than the UV rectangle in the scene.
        let source = sprite.tile.bounds;
        let (u, v) = (source.origin.x.0 as f32, source.origin.y.0 as f32);
        let sx = source.size.width.0 as f32 / rect.width();
        let sy = source.size.height.0 as f32 / rect.height();
        let rounded = sprite.corner_radii != Default::default();
        let gray = sprite.grayscale.as_bool();
        self.paint(rect.clip(sprite.content_mask.bounds.into()), |pixel, x, y| {
            let [b, g, r, a] = tile.sample::<4>(u + (x - rect.left) * sx, v + (y - rect.top) * sy);
            let color: Pixel = if gray {
                let n = (r as f32 * 0.2126 + g as f32 * 0.7152 + b as f32 * 0.0722 + 0.5) as u8;
                [n, n, n, a]
            } else { [r, g, b, a] };
            let opacity = if rounded { rect.coverage(x, y, sprite.corner_radii) } else { 1. };
            over(pixel, color, sprite.opacity * opacity);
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

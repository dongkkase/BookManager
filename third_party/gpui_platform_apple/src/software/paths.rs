//! Quadratic path coverage adapted from the GPUI 0.3.0 Metal shader (Apache-2.0).
use super::{canvas::{Canvas, Rect, over}, paint::Paint};
use gpui::{PaintedPath, PathCurve, PathTile};

impl Canvas {
    pub fn paths(&mut self, batch: &[PaintedPath]) {
        let (mut paints, mut curves, mut tiles) = (Vec::new(), Vec::new(), Vec::new());
        for path in batch { path.append_to(&mut paints, &mut curves, &mut tiles); }
        let colors = paints.iter().map(|p| Paint::new(p.color, p.bounds.into())).collect::<Vec<_>>();
        for tile in tiles {
            let i = tile.paint as usize;
            let p = &paints[i];
            let fill = colors[i];
            let rect = Rect {
                left: tile.top_left.x, top: tile.top_left.y,
                right: tile.bottom_right.x, bottom: tile.bottom_right.y,
            };
            let start = tile.curve_start as usize;
            let edges = &curves[start..start + tile.curve_count as usize];
            self.paint(rect.clip(p.content_mask.bounds.into()), |dst, x, y| {
                let alpha = coverage(&tile, edges, p.even_odd.as_bool(), x, y);
                if alpha > 0. { over(dst, fill.at(x, y), alpha); }
            });
        }
    }
}

fn root(a: f32, b: f32, c: f32, direction: f32) -> f32 {
    let d = b + direction * (b * b - 4. * a * c).max(0.).sqrt();
    if d == 0. { 0. } else { (-2. * c / d).clamp(0., 1.) }
}

fn coverage(tile: &PathTile, curves: &[PathCurve], even: bool, x: f32, y: f32) -> f32 {
    let (mut wx, mut wy) = (tile.backdrop as f32, tile.backdrop as f32);
    let (mut ax, mut ay) = (0f32, 0f32);
    let r = tile.reference;
    for edge in curves {
        let (p, q, a, b, sign) = (edge.p0, edge.p1, edge.a, edge.b, edge.sign);
        let (left, right) = (p.x.min(q.x), p.x.max(q.x));
        if left >= x + 0.5 { break; }
        if p.y >= y + 0.5 { continue; }
        if p.y <= y && y < q.y {
            if right <= x - 0.5 {
                wx += sign;
            } else {
                let t = root(a.y, b.y, p.y - y, 1.);
                let dx = x - ((a.x * t + b.x) * t + p.x);
                wx += sign * (dx + 0.5).clamp(0., 1.);
                ax = ax.max(1. - 2. * dx.abs());
            }
        }
        if left <= x && x < right {
            let dir = if q.x > p.x { 1. } else { -1. };
            if q.y <= y - 0.5 {
                wy -= sign * dir;
            } else {
                let t = root(a.x, b.x, p.x - x, dir);
                let dy = y - ((a.y * t + b.y) * t + p.y);
                wy -= sign * dir * (dy + 0.5).clamp(0., 1.);
                ay = ay.max(1. - 2. * dy.abs());
            }
        }
        for (point, step) in [(p, sign), (q, -sign)] {
            if point.x <= r.x {
                wx -= step * ((point.y <= y) as i32 - (point.y <= r.y) as i32) as f32;
            }
            if point.y <= r.y && point.x <= x { wy += step; }
        }
    }
    let n = ((wx * ax + wy * ay).abs() / (ax + ay).max(1. / 65536.)).max(wx.abs().min(wy.abs()));
    if even { 1. - (1. - n % 2.).abs() } else { n.min(1.) }
}

//! CPU drawing rules adapted from GPUI 0.3.0 shaders.metal (Apache-2.0).
use super::canvas::{Canvas, Rect, Pixel, mix, over, rgba};
use gpui::{Background, BorderStyle, Corners, Hsla, LinearColorStop, Quad, ScaledPixels, Shadow, Underline};

#[derive(Clone, Copy)]
pub(super) enum Paint {
    Solid(Pixel),
    Gradient(Pixel, Pixel, f32, f32, f32),
    Checker(Pixel, Rect, f32),
    Stripes(Pixel, Rect, f32, f32),
}

impl Paint {
    pub fn new(fill: Background, bounds: Rect) -> Self {
        if let Some(c) = fill.as_solid() { return Self::Solid(rgba(c)); }
        // GPUI only exposes a direct accessor for solid colors. Read its
        // public serialized representation once per non-solid primitive.
        let raw = serde_json::to_value(fill).unwrap_or_default();
        let value = raw["gradient_angle_or_pattern_height"].as_f64().unwrap_or_default() as f32;
        if raw["tag"] == "LinearGradient" {
            let stops: [LinearColorStop; 2] = serde_json::from_value(raw["colors"].clone()).unwrap_or_default();
            let (w, h) = (bounds.width(), bounds.height());
            let (mut y, mut x) = (value - 90.).to_radians().sin_cos();
            let edge = w.max(h).max(0.001);
            x *= w / edge;
            y *= h / edge;
            let extent = if x.abs() > y.abs() { w } else { h };
            let span = stops[1].percentage - stops[0].percentage;
            let scale = if span == 0. { 1e30 } else { 1. / span };
            let factor = scale / (extent * x.hypot(y)).max(0.001);
            let (dx, dy) = (x * factor, y * factor);
            let z = (0.5 - stops[0].percentage) * scale
                - dx * (bounds.left + w * 0.5) - dy * (bounds.top + h * 0.5);
            return Self::Gradient(rgba(stops[0].color), rgba(stops[1].color), dx, dy, z);
        }
        let color = rgba(serde_json::from_value::<Hsla>(raw["solid"].clone()).unwrap_or_default());
        if raw["tag"] == "PatternSlash" {
            let width = value / 65535. / 255.;
            let period = width + (value % 65535.) / 255.;
            Self::Stripes(color, bounds, width, period.max(0.001))
        } else {
            Self::Checker(color, bounds, value.max(0.001))
        }
    }

    #[inline]
    pub fn at(self, x: f32, y: f32) -> Pixel {
        match self {
            Self::Solid(c) => c,
            Self::Gradient(a, b, dx, dy, z) => mix(a, b, x * dx + y * dy + z),
            Self::Checker(c, rect, size) => {
                let i = ((x - rect.left) / size).floor() as i32;
                let j = ((y - rect.top) / size).floor() as i32;
                if i & 1 == j & 1 { [0; 4] } else { c }
            }
            Self::Stripes(mut c, rect, width, period) => {
                let t = ((x - rect.left) + (y - rect.top)).rem_euclid(period);
                let distance = (t.min(period - t) - width * 0.5) * std::f32::consts::FRAC_1_SQRT_2;
                c[3] = (c[3] as f32 * (0.5 - distance).clamp(0., 1.)) as u8;
                c
            }
        }
    }
}

impl Canvas {
    pub fn quad(&mut self, q: &Quad) {
        let rect = Rect::from(q.bounds);
        let area = rect.clip(q.content_mask.bounds.into());
        let fill = Paint::new(q.background, rect);
        let border = rgba(q.border_color);
        let w = q.border_widths;
        let r = q.corner_radii;
        if border[3] == 0 || w == Default::default() {
            if let Paint::Solid(c) = fill {
                if c[3] == 0 { return; }
                if c[3] == 255 && r == Default::default() {
                    self.rows(area, |line, _, _| line.fill(c));
                    return;
                }
            }
            self.paint(area, |dst, x, y| over(dst, fill.at(x, y), rect.coverage(x, y, r)));
            return;
        }
        let inner = Rect {
            left: rect.left + w.left.0, right: rect.right - w.right.0,
            top: rect.top + w.top.0, bottom: rect.bottom - w.bottom.0,
        };
        let radius = |r: ScaledPixels, a: ScaledPixels, b: ScaledPixels| ScaledPixels((r.0 - a.0.min(b.0)).max(0.));
        let inner_r = Corners {
            top_left: radius(r.top_left, w.top, w.left),
            top_right: radius(r.top_right, w.top, w.right),
            bottom_left: radius(r.bottom_left, w.bottom, w.left),
            bottom_right: radius(r.bottom_right, w.bottom, w.right),
        };
        self.paint(area, |dst, x, y| {
            let mask = rect.coverage(x, y, r);
            if mask <= 0. { return; }
            let mut edge = 1. - inner.coverage(x, y, inner_r);
            if q.border_style == BorderStyle::Dashed && edge > 0. {
                let horiz = (y - rect.top).min(rect.bottom - y) <= (x - rect.left).min(rect.right - x);
                let (d, gap) = if horiz { (x - rect.left, w.top.0.max(w.bottom.0)) }
                    else { (y - rect.top, w.left.0.max(w.right.0)) };
                if (d / gap.max(1.)).rem_euclid(6.) >= 3. { edge = 0.; }
            }
            over(dst, fill.at(x, y), mask);
            over(dst, border, mask * edge);
        });
    }

    pub fn underline(&mut self, line: &Underline) {
        let rect = Rect::from(line.bounds);
        let h = rect.height().max(0.01);
        let thickness = line.thickness.0;
        let frequency = std::f32::consts::TAU * thickness / h;
        let color = rgba(line.color);
        self.paint(rect.clip(line.content_mask.bounds.into()), |dst, x, y| {
            let mask = if line.wavy.as_bool() {
                let (sin, cos) = ((x - rect.left) / h * frequency).sin_cos();
                let dy = y - rect.top - h * 0.5 - sin * thickness * 0.8;
                let slope = cos * thickness * 0.8 / h * frequency;
                (0.5 + thickness * 0.5 - dy.abs() / (1. + slope * slope).sqrt()).clamp(0., 1.)
            } else { 1. };
            over(dst, color, mask);
        });
    }

    pub fn shadow(&mut self, s: &Shadow) {
        let ink = rgba(s.color);
        if ink[3] == 0 { return; }
        let outer = Rect::from(s.bounds);
        let shape = Rect::from(s.shape_bounds);
        let area = outer.clip(s.content_mask.bounds.into());
        let (w, h) = (shape.width(), shape.height());
        if w <= 0. || h <= 0. { return; }
        let cx = shape.left + w * 0.5;
        let cy = shape.top + h * 0.5;
        let sigma = (s.blur_radius.0 * std::f32::consts::SQRT_2).max(1e-6);
        let inv = 1. / sigma;
        let edge = w.min(h);
        let adjust = |n: f32| (-(0.5 * inv * n).powi(2)).exp();
        let delta = 1.25 * sigma * (adjust(w) - adjust(h));
        let a = (w + delta.min(0.)) * 0.5;
        let b = (h - delta.max(0.)) * 0.5;
        let r = s.shape_corner_radii;
        let corners = [r.top_left, r.top_right, r.bottom_left, r.bottom_right].map(|r| {
            let r0 = r.0.hypot(1.15 * sigma).min(edge * 0.5);
            let r1 = r.0.hypot(2. * sigma).min(edge * 0.5);
            (r1, 2. * r1 / r0, 0.5 * erf(inv * (a.max(b) - r.0 * 0.25)))
        });
        self.paint(area, |dst, x, y| {
            let mut alpha = if s.blur_radius.0 <= 0. {
                shape.coverage(x, y, r)
            } else {
                let (radius, exponent, scale) = corners[usize::from(x > cx) + 2 * usize::from(y > cy)];
                let dx = (x - cx).abs() - a + radius;
                let dy = (y - cy).abs() - b + radius;
                let distance = if dx > 0. && dy > 0. {
                    (dx.powf(exponent) + dy.powf(exponent)).powf(1. / exponent)
                } else { dx.max(dy) } - radius;
                scale * (erf(inv * (edge + distance)) - erf(inv * distance))
            };
            if s.inset.as_bool() {
                alpha = (1. - alpha) * outer.coverage(x, y, s.corner_radii);
            }
            over(dst, ink, alpha);
        });
    }
}

#[inline]
fn erf(x: f32) -> f32 {
    let x = x.clamp(-10., 10.) * std::f32::consts::FRAC_2_SQRT_PI;
    let t = x * x;
    let u = x + (0.24295 + (0.03395 + 0.0104 * t) * t) * x * t;
    u / (1. + u * u).sqrt()
}

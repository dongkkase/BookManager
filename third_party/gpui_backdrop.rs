//! BookManager's full-window backdrop pass, shared by the two bundled GPUI renderers.
//! The tint remains an ordinary GPUI quad so it preserves paint order and clipping.
//! A zero-width dashed border has no visible pixels. Its transparent color carries
//! the physical blur radius without changing GPUI's primitive or shader ABI.
use gpui::{BorderStyle, Bounds, Pixels, Quad, Rgba, Window, fill, hsla};

const MAX_SIGMA: f32 = 24.;
const MAX_PAIRS: usize = 36;

/// Paint once before the dialog's own shadow, surface and controls.
pub fn paint(bounds: Bounds<Pixels>, tint: Rgba, sigma: f32, window: &mut Window) {
    // GPUI omits fully transparent fills before they reach the renderer.
    // Keep blur-only layers in the scene without changing an 8-bit channel.
    let mut tint = tint;
    if sigma > 0. && tint.a == 0. { tint.a = f32::EPSILON; }
    let mut quad = fill(bounds, tint);
    let size = window.viewport_size();
    if sigma > 0. && bounds.origin == Default::default() && bounds.size == size {
        quad.border_style = BorderStyle::Dashed;
        let radius = (sigma * window.scale_factor()).clamp(0., MAX_SIGMA);
        quad.border_color = hsla(0.5, 1., radius / MAX_SIGMA, 0.);
    }
    window.paint_quad(quad);
}

pub(crate) fn radius(quad: &Quad) -> Option<f32> {
    let marker = quad.border_color;
    (quad.border_style == BorderStyle::Dashed && marker.a == 0. && marker.h == 0.5
        && marker.s == 1. && marker.l > 0. && quad.border_widths == Default::default())
        .then(|| (marker.l * MAX_SIGMA).clamp(0.5, MAX_SIGMA))
}

// One float4 header (pair count and center weight), followed by paired offsets
// and weights. A bilinear sample at the weighted midpoint replaces two taps.
#[repr(C)]
pub(crate) struct Kernel {
    coefficients: [[f32; 4]; MAX_PAIRS + 1],
}

impl Kernel {
    pub(crate) fn new(sigma: f32, horizontal: bool) -> Self {
        let mut coefficients = [[0.; 4]; MAX_PAIRS + 1];
        let pairs = ((1.5 * sigma).ceil() as usize).min(MAX_PAIRS);
        let weight = |x: f32| (-0.5 * (x / sigma).powi(2)).exp();
        let mut total = 1.;
        for (i, pair) in coefficients[1..=pairs].iter_mut().enumerate() {
            let x = (2 * i + 1) as f32;
            let (left, right) = (weight(x), weight(x + 1.));
            let sum = left + right;
            total += 2. * sum;
            pair[usize::from(!horizontal)] = x + right / sum;
            pair[2] = sum;
        }
        coefficients[0] = [pairs as f32, 1. / total, 0., 0.];
        for pair in &mut coefficients[1..=pairs] { pair[2] /= total; }
        Self { coefficients }
    }
}

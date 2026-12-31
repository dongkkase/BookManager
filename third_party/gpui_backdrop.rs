//! BookManager's backdrop pass, shared by the two bundled GPUI renderers.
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
    if sigma > 0. && bounds.origin.x == Pixels::ZERO && bounds.size.width == size.width && bounds.size.height > Pixels::ZERO {
        quad.border_style = BorderStyle::Dashed;
        let radius = (sigma * window.scale_factor()).clamp(0., MAX_SIGMA);
        let full = bounds.origin.y == Pixels::ZERO && bounds.size.height == size.height;
        quad.border_color = hsla(if full { 0.5 } else { 0.75 }, 1., radius / MAX_SIGMA, 0.);
    }
    window.paint_quad(quad);
}

/// Blur the edges of a full-width scene, keeping its center and the title bar clear.
pub fn edges(bounds: Bounds<Pixels>, sigma: f32, window: &mut Window) {
    if sigma <= 0. || bounds.size.height <= Pixels::ZERO { return; }
    let mut quad = fill(bounds, hsla(0., 0., 0., f32::EPSILON));
    let radius = (sigma * window.scale_factor()).clamp(0., MAX_SIGMA);
    quad.border_style = BorderStyle::Dashed;
    quad.border_color = hsla(0.875, 1., radius / MAX_SIGMA, 0.);
    window.paint_quad(quad);
}

/// Fade the blur into the bottom band of a view. The same mask is applied
/// to the tint by the caller, independently of the Gaussian kernel.
pub fn bottom(bounds: Bounds<Pixels>, sigma: f32, window: &mut Window) {
    if sigma <= 0. || bounds.size.height <= Pixels::ZERO { return; }
    let mut quad = fill(bounds, hsla(0., 0., 0., f32::EPSILON));
    let radius = (sigma * window.scale_factor()).clamp(0., MAX_SIGMA);
    quad.border_style = BorderStyle::Dashed;
    quad.border_color = hsla(0.625, 1., radius / MAX_SIGMA, 0.);
    window.paint_quad(quad);
}

#[derive(Clone, Copy)]
pub(crate) struct Filter {
    pub sigma: f32,
    pub top: f32,
    pub fade: f32,
    pub bottom: f32,
    pub edges: bool,
}

pub(crate) fn filter(quad: &Quad) -> Option<Filter> {
    let marker = quad.border_color;
    if quad.border_style != BorderStyle::Dashed || marker.a != 0. || marker.s != 1.
        || marker.l <= 0. || quad.border_widths != Default::default() { return None; }
    let (top, fade, bottom) = match marker.h {
        0.5 => (0., 0., 0.),
        0.625 => (quad.bounds.origin.y.0, quad.bounds.size.height.0 * 0.45, 0.),
        0.75 | 0.875 => (quad.bounds.origin.y.0, 0., quad.bounds.bottom().0),
        _ => return None,
    };
    Some(Filter { sigma: (marker.l * MAX_SIGMA).clamp(0.5, MAX_SIGMA), top, fade, bottom, edges: marker.h == 0.875 })
}

// One float4 header (pair count, center weight, mask top and fade height), followed by paired offsets
// and weights. A bilinear sample at the weighted midpoint replaces two taps.
#[repr(C)]
pub(crate) struct Kernel {
    coefficients: [[f32; 4]; MAX_PAIRS + 1],
}

impl Kernel {
    pub(crate) fn new(Filter { sigma, top, fade, bottom, edges }: Filter, horizontal: bool) -> Self {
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
        coefficients[0] = [pairs as f32, 1. / total, top, fade];
        // The spare component of the first pair clips full-width editor overlays.
        coefficients[1][3] = bottom;
        // Negative on the first pass to include the vertical kernel's halo.
        // The second pass blends with the original, unfiltered layer only once.
        if edges && bottom > top {
            coefficients[2][3] = if horizontal {
                -(pairs as f32 * 2. * std::f32::consts::SQRT_2 / (bottom - top))
            } else { 1. };
        }
        for pair in &mut coefficients[1..=pairs] { pair[2] /= total; }
        Self { coefficients }
    }
}

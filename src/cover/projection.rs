//! The pointer and the bundled renderers use the same inverse perspective.
//! Each frame reuses the cover and ambient textures already in the atlas.
use super::*;
use gpui::Corners;

#[derive(Clone, Copy)]
pub(super) struct Projection {
    sin: [f32; 2],
}

impl Projection {
    pub(super) fn new([x, y]: [f32; 2]) -> Self {
        let angle = 6f32.to_radians();
        Self { sin: [(-y * angle).sin(), (x * angle).sin()] }
    }

    pub(super) fn contains(self, [u, v]: [f32; 2], width: f32, height: f32) -> bool {
        let (w, h) = (width * 0.5, height * 0.5);
        let (u, v) = (u * w, v * h);
        let [sx, sy] = self.sin;
        let [cx, cy] = self.sin.map(|s| (1. - s * s).sqrt());
        let depth = cy * cx + (v * sx - u * sy * cx) / 1200.;
        if depth <= 0. { return false; }
        let (x, y) = ((u * cx - v * sy * sx) / depth, v * cy / depth);
        let r = f32::min(if x < 0. { 6. } else { 11. }, w.min(h));
        let dx = (x.abs() - w + r).max(0.);
        let dy = (y.abs() - h + r).max(0.);
        dx * dx + dy * dy <= r * r
    }

    // Bound the largest possible projected corner, including the shadow.
    // A fixed percentage cuts off tall covers near the top of a large display.
    fn margin(self, width: f32, height: f32, glow: bool) -> f32 {
        let [sx, sy] = self.sin.map(f32::abs);
        let outer = if glow { 1. } else { 120. };
        let half = width.max(height) * 0.5 + outer;
        let depth = ((width * 0.5 + outer) * sy + (height * 0.5 + outer) * sx).min(900.);
        outer + half * (depth + sx * sy * 1200.) / (1200. - depth)
    }

    pub(super) fn layer(self, image: Picture, center: Point<Pixels>, width: f32, height: f32, glow: bool) -> Div {
        let origin = center - point(px(width * 0.5), px(height * 0.5));
        let layer = div().absolute().left(origin.x).top(origin.y).w(px(width)).h(px(height));
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            layer.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                let density = w.scale_factor();
                let pad = (self.margin(width, height, glow) * density).ceil() / density;
                // Negative top-left radius reserves a projected image in the
                // Metal, D3D11 and software sprite passes. GPUI scales all four
                // lengths to device pixels together with the painted bounds.
                let projection = Corners {
                    top_left: px(-1.),
                    top_right: px(self.sin[0]),
                    bottom_left: px(self.sin[1]),
                    bottom_right: px(if glow { -pad } else { pad }),
                };
                let outer = bounds.dilate(px(pad));
                let _ = w.paint_image(outer, outer, projection, image, 0, false);
            }).size_full())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            layer.child(img(image).size_full().when(!glow, |i| i.rounded_l(px(6.)).rounded_r(px(11.))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Projection;

    #[test]
    fn projected_cover_matches_its_rounded_pointer_region() {
        let still = Projection::new([0., 0.]);
        assert!(still.contains([-0.99, 0.99], 400., 600.));
        assert!(!still.contains([0.99, 0.99], 400., 600.));
        assert!(!still.contains([-1., -1.], 400., 600.));
        let tilt = Projection::new([1., -0.5]);
        for (point, inside) in [([0., 0.], true), ([-1.005, 0.], true),
            ([0.99, 0.], false), ([-1.1, 0.], false), ([0., 1.1], false)] {
            assert_eq!(tilt.contains(point, 413., 620.), inside);
        }
    }

    #[test]
    fn viewport_padding_covers_projected_corners_even_on_tall_displays() {
        for (width, height) in [(770., 1115.), (480., 1700.), (2100., 700.), (1100., 2600.)] {
            let tilt = Projection::new([-1., 1.]);
            let [sx, sy] = tilt.sin;
            let [cx, cy] = tilt.sin.map(|s| (1. - s * s).sqrt());
            let pad = tilt.margin(width, height, false);
            for x in [-0.5 * width, 0.5 * width] {
                for y in [-0.5 * height, 0.5 * height] {
                    let depth = 1. - (y * sx * cy - x * sy) / 1200.;
                    assert!(((x * cy + y * sx * sy) / depth).abs() <= width * 0.5 + pad);
                    assert!((y * cx / depth).abs() <= height * 0.5 + pad);
                }
            }
        }
    }
}

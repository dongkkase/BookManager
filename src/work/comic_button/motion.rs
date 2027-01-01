use super::{CLICK_MS, Rect, Pixels, Point, point, px};

const DOT_START: f32 = 0.475;
const DOT_END: f32 = 0.605;
const HOLD_MS: f32 = 110.;

// Keep the dot on screen for 110 ms, independent of the display's frame rate.
pub(super) fn progress(ms: f32) -> f32 {
    let speed = (1. + DOT_START - DOT_END) / (CLICK_MS - HOLD_MS);
    let start = DOT_START / speed;
    if ms < start {
        ms * speed
    } else if ms < start + HOLD_MS {
        DOT_START + (ms - start) * (DOT_END - DOT_START) / HOLD_MS
    } else {
        DOT_END + (ms - start - HOLD_MS) * speed
    }
}

pub(super) fn smooth(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

pub(super) fn pulse(t: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    smooth(t, a, b) * (1. - smooth(t, c, d))
}

pub(super) type Pt = Point<Pixels>;
pub(super) fn p(x: f32, y: f32) -> Pt { point(px(x), px(y)) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Part {
    pub pivot: Pt,
    pub position: Pt,
    pub angle: f32,
    pub scale: f32,
    pub alpha: f32,
}

impl Part {
    // Shapes and their lettering use the same pivot in button-local space.
    pub fn map(self, at: Pt) -> Pt {
        let delta = (at - self.pivot) * self.scale;
        let (sin, cos) = self.angle.to_radians().sin_cos();
        self.position + point(delta.x * cos - delta.y * sin, delta.x * sin + delta.y * cos)
    }
}

pub(super) struct Pose {
    pub icon: Part,
    pub body: Part,
    pub wings: Option<[Part; 2]>,
    pub drift: Pt,
    pub spread: f32,
    pub detail: f32,
    pub seed: Option<Seed>,
}

pub(super) struct Seed {
    pub bounds: Rect,
    pub alpha: f32,
    pub round: f32,
}

impl Pose {
    pub fn new(t: f32, hover: f32, bounds: Rect, split: f32, clip: Rect) -> Self {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let mid = h * 0.5;
        let center = p(w * 0.5, mid);
        let rebound = 1. + 0.045 * pulse(t, 0.763, 0.886, 0.89, 0.954)
            - 0.009 * pulse(t, 0.9, 0.951, 0.953, 1.);
        let settled = t >= 0.89 && hover > 0.;
        let seed = if t > 0.38 && !settled {
            let born = smooth(t, 0.38, 0.474);
            let diameter = 6.6 * born + 1.58 * pulse(t, 0.41, 0.472, 0.477, 0.539);
            let expand = |span, end| (diameter + (span - diameter) * smooth(t, DOT_END, end)) * rebound;
            let half = p(expand(w, 0.891), expand(h, 0.843)) * 0.5;
            Some(Seed {
                bounds: Rect::from_corners(bounds.center() - half, bounds.center() + half),
                alpha: born, round: smooth(t, 0.705, 0.846),
            })
        } else { None };

        // The flying pieces disappear completely. The new symbol and caption
        // both grow from the center, never following the flight paths backwards.
        if t >= 0.485 && !settled {
            let label = Part {
                pivot: center, position: bounds.center(), angle: 0.,
                scale: rebound * (0.15 + 0.85 * smooth(t, 0.665, 0.873)),
                alpha: smooth(t, 0.691, 0.812),
            };
            return Self { icon: label, body: label, wings: None, drift: Pt::default(), spread: 0., detail: 0., seed };
        }

        let hover = if settled { hover * smooth(t, 0.89, 1.) } else { hover };
        let t = if settled { 0. } else { t };
        let press = pulse(t, 0., 0.055, 0.056, 0.155);
        let open = smooth(t, 0.045, 0.182);
        let over = hover * (1. - 0.22 * press) * (1. - open);
        let kick = pulse(t, 0.075, 0.17, 0.177, 0.30);
        let spread = 0.322 * over + open;
        let force = 0.322 * over + 1.22 * open + 0.25 * kick;
        let fan = 0.112 * over + 1.43 * open + 0.19 * kick;
        let zoom = rebound * (1. - 0.057 * press + 0.035 * kick);
        let lift = 0.8 * press - 0.5 * over;
        let detail = (0.51 * over + smooth(t, 0.038, 0.115)).min(1.);
        // A wide title at the window edge needs extra room. Move the burst
        // inward as it opens, but keep the new button centered on the hitbox.
        let reach = 52. + (w - 120.).max(0.) * 0.66;
        let right = f32::from(clip.right() - bounds.right());
        let drift = p(-(reach * 0.64 + 6. - right).max(0.) * smooth(t, 0.12, 0.305), 0.);
        let space = |gap: Pixels| ((f32::from(gap) - 7.) / (32. + 0.13 * w)).clamp(0., 1.);
        let up = space(bounds.top() - clip.top());
        let down = space(clip.bottom() - bounds.bottom());
        let shard = |pivot: Pt, offset: Pt, tilt, distance: Pt, spin, arc: f32, lag: f32| {
            let u = ((t - 0.114 - lag) / 0.357).clamp(0., 1.);
            let travel = u * u * (3.9 - u * (3.8 - 0.9 * u));
            let vertical = if distance.y < px(0.) { up } else { down };
            let rise = arc * (std::f32::consts::PI * travel).sin();
            let flight = point(distance.x * travel, (distance.y * travel + px(rise)) * vertical);
            Part {
                pivot,
                position: bounds.center() + drift + p(0., lift) + (pivot - center + offset + flight) * zoom,
                angle: tilt + spin * vertical * (0.32 * u * u + 0.68 * travel),
                scale: zoom * (1. - 0.875 * smooth(u, 0.433, 1.)),
                alpha: 1. - smooth(u, 0.512, 1.),
            }
        };
        let wing = (w - split - 8.) * 0.62;
        let hinge = split + 8. + wing;
        let icon = shard(p(split / 2., mid), p(-3.5, -1.8) * force, -6.6 * force,
            p(-51., -25.), -37., -5.5, 0.);
        let upper = shard(p(hinge, 3.), p(1.9 * force, -(2.6 + wing * 0.033) * fan), -1.9 * fan,
            p(24., -34.), 25., -2., 0.008);
        let lower = shard(p(hinge, h - 3.), p(1.65 * force, (2.65 + wing * 0.033) * fan), 1.9 * fan,
            p(-0.56 * w, 26.), -25., 6., 0.014);
        let body = shard(p((w + split) / 2., mid), p(1.8, 0.35) * force, 0.,
            p(reach, 24.), 21., 3., 0.004);
        Self { icon, body, wings: Some([upper, lower]), drift, spread, detail, seed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ms: f32, hover: f32, bounds: Rect) -> Pose {
        Pose::new(progress(ms), hover, bounds, 36., bounds.inset(px(-90.)))
    }

    #[test]
    fn click_press_and_four_distinct_flights_return_to_the_current_hover() {
        let bounds = Rect::from_corners(p(220., 160.), p(340., 197.));
        let hover = frame(0., 1., bounds);
        assert!(hover.spread > 0. && hover.spread < 0.4);
        assert!(frame(44., 1., bounds).body.scale < 0.95);
        let peak = frame(218., 1., bounds);
        let [top, bottom] = peak.wings.unwrap();
        let shifted = |part: Part| part.position - (bounds.origin + part.pivot);
        for (part, dx, dy) in [(peak.icon, -1., -1.), (top, 1., -1.), (bottom, -1., 1.), (peak.body, 1., 1.)] {
            assert!(shifted(part).x * dx > px(7.) && shifted(part).y * dy > px(7.));
            assert_eq!(part.alpha, 1.);
        }
        let fading = frame(325., 0., bounds);
        assert!(fading.body.alpha > 0. && fading.body.alpha < 0.5 && fading.icon.scale < 0.6);
        for over in [0.25, 0.5, 1.] {
            let rest = frame(CLICK_MS, over, bounds);
            let start = frame(0., over, bounds);
            assert_eq!((rest.icon, rest.body, rest.wings), (start.icon, start.body, start.wings));
        }
        assert_eq!(frame(CLICK_MS, 0., bounds).seed.unwrap().bounds, bounds);
    }

    #[test]
    fn seed_holds_for_110_ms_then_opens_from_the_exact_center_at_any_size() {
        let start = (CLICK_MS - HOLD_MS) * DOT_START / (1. + DOT_START - DOT_END);
        assert!((progress(start) - DOT_START).abs() < 0.0001);
        assert!((progress(start + 110.) - DOT_END).abs() < 0.0001);
        for (width, height) in [(102., 34.), (120., 37.), (156., 34.), (235., 45.)] {
            let bounds = Rect::from_corners(p(41., 82.), p(41. + width, 82. + height));
            for ms in [390., 432., 486.] {
                let hold = frame(ms, 1., bounds);
                assert!(hold.wings.is_none());
                assert_eq!((hold.icon.alpha, hold.body.alpha), (0., 0.));
                let dot = hold.seed.unwrap().bounds;
                assert!((dot.size.width - dot.size.height).abs() < px(0.001));
                assert!(dot.size.width >= px(6.59) && dot.size.width < px(8.2));
            }
            let mut last = px(0.);
            for ms in 487..704 {
                let pose = frame(ms as f32, 0., bounds);
                let seed = pose.seed.unwrap();
                assert!(pose.wings.is_none() && seed.bounds.size.width >= last);
                assert_eq!(pose.body.position, bounds.center());
                assert!((seed.bounds.center().x - bounds.center().x).abs() < px(0.001));
                assert!((seed.bounds.center().y - bounds.center().y).abs() < px(0.001));
                last = seed.bounds.size.width;
            }
            assert!(last > bounds.size.width);
        }
    }

    #[test]
    fn narrow_result_footer_keeps_flying_panels_inside_the_available_strip() {
        let button = Rect::from_corners(p(627., 545.), p(781., 579.));
        let clip = Rect::from_corners(p(0., 524.), p(808., 600.));
        for ms in 0..380 {
            let frame = Pose::new(progress(ms as f32), 1., button, 27., clip);
            let [top, bottom] = frame.wings.unwrap();
            for (part, corners) in [
                (frame.icon, [p(0., 0.), p(33., 0.), p(0., 34.)]),
                (top, [p(35., 0.), p(154., 0.), p(154., 7.8)]),
                (bottom, [p(35., 34.), p(154., 34.), p(154., 26.2)]),
                (frame.body, [p(21., 34.), p(154., 7.8), p(154., 26.2)]),
            ] {
                for corner in corners {
                    assert!(clip.contains(&part.map(corner)), "{ms} ms: {part:?} at {corner:?}");
                }
            }
        }
    }
}

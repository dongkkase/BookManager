//! Share the five static star faces. Only a selection burst needs rotated frames.
use crate::{Picture, art, style::{Visibility, bezier, center, dot}};
use gpui::{prelude::*, *};
use image::{GrayImage, RgbaImage, imageops::fast_blur};
use std::{sync::OnceLock, time::Instant};
use tiny_skia::{Color, FillRule, GradientStop, Paint, PathBuilder, Pixmap, Point as Pt, RadialGradient, SpreadMode, Stroke, Transform};

const SIDE: u32 = 216;
const OUTLINE: [(f32, f32); 10] = [(24.,3.),(30.2,16.4),(45.,18.2),(34.2,28.4),(37.,43.),
    (24.,35.8),(11.,43.),(13.8,28.4),(3.,18.2),(17.8,16.4)];

// Project the five-point path with the editor's perspective(240px),
// rotateX(8deg) and rotateY(-7deg). The input rectangles stay stationary.
fn tilt(x: f32, y: f32) -> (f32, f32) {
    let (sx, cx) = 8_f32.to_radians().sin_cos();
    let (sy, cy) = (-7_f32).to_radians().sin_cos();
    let (dx, dy) = (x - 24., y - 24.);
    let z = dy * sx - dx * sy * cx;
    let depth = 240. / (240. - z * (68.4 / 48.));
    (24. + dx * cy * depth, 24. + (dy * cx + dx * sy * sx) * depth)
}

#[derive(Clone, Copy)]
enum Face { Normal, Glowing, Tilted }

fn raster(fill: u8, face: Face) -> Option<Pixmap> {
    let hover = !matches!(face, Face::Normal);
    let shape = if matches!(face, Face::Tilted) { OUTLINE.map(|(x, y)| tilt(x, y)) } else { OUTLINE };
    let mut points = PathBuilder::new();
    points.move_to(shape[0].0, shape[0].1);
    for (x, y) in &shape[1..] { points.line_to(*x, *y); }
    points.close();
    let path = points.finish()?;
    let transform = Transform::from_scale(3., 3.).post_translate(36., 36.);
    let mut layer = Pixmap::new(SIDE, SIDE)?;
    let mut paint = Paint::default();
    let line = Stroke { width: 1.3, ..Stroke::default() };
    if fill == 0 { paint.set_color_rgba8(0x8d, 0x82, 0x5c, 255); }
    else { paint.set_color_rgba8(0xf6, 0xbf, 0x43, 255); }
    layer.stroke_path(&path, &paint, &line, transform, None);
    if fill == 0 { return Some(layer); }
    let mut gold = Pixmap::new(SIDE, SIDE)?;
    // The SVG gradient is relative to the path bounds.
    let center = Pt::from_xy(3. + 42. * 0.38, 3. + 40. * 0.25);
    paint.shader = RadialGradient::new(center, 0., center, 42. * 0.8, vec![
        GradientStop::new(0., Color::from_rgba8(255, 243, 181, 255)),
        GradientStop::new(0.45, Color::from_rgba8(255, 211, 78, 255)),
        GradientStop::new(1., Color::from_rgba8(233, 148, 22, 255)),
    ], SpreadMode::Pad, Transform::identity())?;
    gold.fill_path(&path, &paint, FillRule::Winding, transform, None);
    paint.set_color_rgba8(255, 218, 118, 255);
    gold.stroke_path(&path, &paint, &line, transform, None);
    let len = SIDE as usize * 4;
    let end = len * fill as usize / 2;
    for (base, lit) in layer.data_mut().chunks_mut(len).zip(gold.data().chunks(len)) {
        base[..end].copy_from_slice(&lit[..end]);
    }
    let alpha = GrayImage::from_fn(SIDE, SIDE, |x, y| image::Luma([layer.pixel(x, y).unwrap().alpha()]));
    let ratio = 144. / 68.4;
    let (blur, intensity, drop, offset) = if hover { (12., 0.70, 4., 5.) } else { (7., 0.50, 3., 4.) };
    let glow = fast_blur(&alpha, blur * ratio);
    // The second drop-shadow receives both the SVG and its first shadow.
    let mut combined = alpha;
    for (pixel, light) in combined.iter_mut().zip(glow.iter()) {
        let a = f32::from(*pixel);
        *pixel = (a + (1. - a / 255.) * f32::from(*light) * intensity).round() as u8;
    }
    let shade = fast_blur(&combined, drop * ratio);
    let shift = (offset * ratio).round() as u32;
    let mut surface = Pixmap::new(SIDE, SIDE)?;
    for (i, pixel) in surface.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % SIDE as usize) as u32;
        let y = (i / SIDE as usize) as u32;
        let r = (x as f32 - 108.).hypot(y as f32 - 108.);
        let light = f32::from(glow.get_pixel(x, y).0[0]) * intensity;
        let black = f32::from(shade.get_pixel(x, y.saturating_sub(shift)).0[0]) * 0.40 * (1. - light / 255.);
        let halo = (1. - r / 94.).max(0.) * 92. * (1. - (light + black) / 255.);
        let (green, blue) = if hover { (202., 73.) } else { (197., 62.) };
        *pixel = [(light + halo) as u8, ((light * green + halo * 188.) / 255.) as u8,
            ((light * blue + halo * 49.) / 255.) as u8, (light + black + halo) as u8];
    }
    surface.draw_pixmap(0, 0, layer.as_ref(), &Default::default(), Transform::identity(), None);
    Some(surface)
}

fn texture(frame: Pixmap) -> Option<Picture> {
    Some(art::texture(RgbaImage::from_raw(SIDE, SIDE, frame.take_demultiplied())?))
}

fn highlighted(fill: u8, flat: bool) -> Option<Picture> {
    static TILTED: [OnceLock<Option<Picture>>; 2] = [const { OnceLock::new() }; 2];
    static FLAT: [OnceLock<Option<Picture>>; 2] = [const { OnceLock::new() }; 2];
    let (frames, face) = if flat { (&FLAT, Face::Glowing) } else { (&TILTED, Face::Tilted) };
    frames.get(fill.checked_sub(1)? as usize)?.get_or_init(|| texture(raster(fill, face)?)).clone()
}

fn artwork(fill: u8, degrees: f32) -> Option<Picture> {
    static BASE: [OnceLock<Option<Pixmap>>; 3] = [const { OnceLock::new() }; 3];
    static FRAMES: [[OnceLock<Option<Picture>>; 17]; 3] = [const { [const { OnceLock::new() }; 17] }; 3];
    let angle = degrees.round().clamp(-10., 6.) as i32;
    FRAMES[fill as usize][(angle + 10) as usize].get_or_init(|| {
        let source = BASE[fill as usize].get_or_init(|| raster(fill, Face::Normal)).as_ref()?;
        let mut frame = Pixmap::new(SIDE, SIDE)?;
        let transform = Transform::from_rotate_at(angle as f32, 108., 108.);
        let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
        frame.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
        texture(frame)
    }).clone()
}

#[derive(Default)]
pub(super) struct Motion {
    lit: Visibility,
    hovered: Visibility,
    down: Visibility,
    highlight: Visibility,
}

fn burst(t: f32) -> (f32, f32, f32) {
    let keys = [(0., (1., 0., 0.)), (0.35, (1.25, -6., -8.)), (0.65, (1.1, -2., 4.)), (1., (1., 0., 0.))];
    for [(start, a), (end, b)] in keys.array_windows::<2>() {
        if t <= *end {
            let p = bezier((t - start) / (end - start), [0.2, 0.8, 0.3, 1.2]);
            return (a.0 + (b.0 - a.0) * p, a.1 + (b.1 - a.1) * p, a.2 + (b.2 - a.2) * p);
        }
    }
    (1., 0., 0.)
}

fn star_transform(lit: f32, hover: f32, press: f32, reduced: bool) -> (f32, f32) {
    if reduced { return (1., 0.); }
    let scale = 1. + (0.06 * lit + 0.11 * hover) * (1. - press) - 0.06 * press;
    let lift = (1. - press) * (-3. * lit - 3. * hover);
    (scale, lift)
}

impl Motion {
    pub fn new(lit: bool) -> Self {
        Self { lit: Visibility::new(lit), ..Self::default() }
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn moving(&self) -> bool {
        self.lit.running() || self.hovered.running() || self.down.running() || self.highlight.running()
    }

    pub fn star(&mut self, size: f32, idx: u8, draft: &super::StarState, w: &mut Window) -> Div {
        let current = |score: u8| score.div_ceil(2) == idx + 1;
        let fill = draft.preview.saturating_sub(idx * 2).min(2);
        let lit = self.lit.rating(fill != 0, draft.reduced, w);
        let hover = self.hovered.rating(current(draft.hover), draft.reduced, w);
        let press = self.down.rating(current(draft.pressed), draft.reduced, w);
        let light = self.highlight.frame(current(draft.hover), 240., draft.reduced, w);
        let age = draft.flash.filter(|_| current(draft.score) && !draft.reduced)
            .map_or(1., |start: Instant| start.elapsed().as_secs_f32());
        if age < 0.56 { w.request_animation_frame(); }
        let (scale, y, angle) = burst(age / 0.48);
        // Reduced motion preserves the preview and glow without changing geometry.
        let (base, lift) = star_transform(lit, hover, press, draft.reduced);
        let offset = lift + base * y;
        let side = size * 1.5 * scale * base;
        let mut cell = center().relative().size(px(size)).flex_none();
        let left = (size - side) * 0.5;
        let draw = |image| img(image).absolute().size(px(side)).left(px(left)).top(px(left + offset));
        let glow = if angle.abs() < 0.5 && fill > 0 { light } else { 0. };
        if glow < 1. && let Some(image) = artwork(fill, angle) { cell = cell.child(draw(image)); }
        if glow > 0. && let Some(image) = highlighted(fill, draft.reduced || current(draft.pressed)) {
            cell = cell.child(draw(image).opacity(glow));
        }
        if age < 0.56 {
            let t = age / 0.56;
            let r = bezier(t, [0., 0., 0.58, 1.]);
            let out = |v| bezier(v, [0., 0., 0.58, 1.]);
            let alpha = if t < 0.15 { out(t / 0.15) } else { 1. - out((t - 0.15) / 0.85) };
            let side = 4. * (0.5 - 0.3 * r) * base;
            for i in 0..12 {
                let a = i as f32 * std::f32::consts::FRAC_PI_6;
                let distance = if i % 2 == 0 { 35. } else { 46. };
                let origin = (size - side) * 0.5;
                cell = cell.child(dot(side, 0xffe49b).rounded(px(1.)).opacity(alpha)
                    .shadow(crate::style::shadow(0xffc43eff, 0., 2.5)).absolute()
                    .left(px(origin + (distance * a.cos()).round() * r * base))
                    .top(px(origin + lift + (distance * a.sin()).round() * r * base)));
            }
        }
        cell
    }
}

#[cfg(test)]
mod tests {
    use super::{Face, burst, raster, star_transform, tilt};

    #[test]
    fn choosing_the_same_rating_replays_the_stars_without_restarting_the_label() {
        let mut draft = super::super::Draft::default();
        let first = std::time::Instant::now();
        let next = first + std::time::Duration::from_millis(100);
        draft.pick(5, first);
        draft.pick(5, next);
        assert_eq!(draft.label_reveal, Some(first));
        assert_eq!(draft.flash, Some(next));
        draft.pick(6, next);
        assert_eq!(draft.label_reveal, Some(next));
    }

    #[test]
    fn reduced_motion_keeps_half_star_previews_in_place_but_still_lights_them() {
        for (hover, press) in [(0., 0.), (1., 0.), (1., 1.)] {
            assert_eq!(star_transform(1., hover, press, true), (1., 0.));
        }
        let (scale, lift) = star_transform(1., 1., 0., false);
        assert!((scale - 1.17).abs() < 0.001);
        assert_eq!(lift, -6.);
        let normal = raster(1, Face::Normal).unwrap();
        let flat = raster(1, Face::Glowing).unwrap();
        assert_eq!(flat.pixel(92, 108), normal.pixel(92, 108));
        assert!(flat.pixel(108, 18).unwrap().alpha() > normal.pixel(108, 18).unwrap().alpha());
    }

    #[test]
    fn pointer_preview_tilts_around_the_center_and_strengthens_the_glow() {
        assert_eq!(tilt(24., 24.), (24., 24.));
        assert!(tilt(24., 3.).1 > 3.);
        let normal = raster(2, Face::Normal).unwrap();
        let hover = raster(2, Face::Tilted).unwrap();
        let glow = |frame: &tiny_skia::Pixmap| frame.pixels().iter().map(|p| u64::from(p.alpha())).sum::<u64>();
        assert!(glow(&hover) > glow(&normal));
        assert_eq!(hover.pixel(108, 108).unwrap().alpha(), 255);
    }

    #[test]
    fn half_score_keeps_the_other_half_hollow_and_burst_settles() {
        let half = raster(1, Face::Normal).unwrap();
        let blank = raster(0, Face::Normal).unwrap();
        assert_eq!(blank.pixel(86, 108).unwrap().alpha(), 0);
        assert_eq!(half.pixel(86, 108).unwrap().alpha(), 255);
        assert!(half.pixel(130, 108).unwrap().alpha() < 245);
        assert_eq!(burst(0.), (1., 0., 0.));
        assert_eq!(burst(0.35), (1.25, -6., -8.));
        assert_eq!(burst(1.), (1., 0., 0.));
        assert_eq!(burst(2.), (1., 0., 0.));
    }
}

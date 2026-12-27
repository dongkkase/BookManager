//! The five stars share three small raster images. During a burst the selected
//! star is the only one that needs a rotated image.
use crate::{Picture, art, style::{Visibility, bezier, center, dot}};
use gpui::{prelude::*, *};
use image::{GrayImage, RgbaImage, imageops::fast_blur};
use std::{sync::OnceLock, time::Instant};
use tiny_skia::{Color, FillRule, GradientStop, Paint, PathBuilder, Pixmap, Point as Pt, RadialGradient, SpreadMode, Stroke, Transform};

const SIDE: u32 = 216;
const OUTLINE: [(f32, f32); 10] = [(24.,3.),(30.2,16.4),(45.,18.2),(34.2,28.4),(37.,43.),
    (24.,35.8),(11.,43.),(13.8,28.4),(3.,18.2),(17.8,16.4)];

fn raster(fill: u8) -> Option<Pixmap> {
    let mut points = PathBuilder::new();
    points.move_to(OUTLINE[0].0, OUTLINE[0].1);
    for (x, y) in &OUTLINE[1..] { points.line_to(*x, *y); }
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
    let center = Pt::from_xy(48. * 0.38, 12.);
    paint.shader = RadialGradient::new(center, 0., center, 48. * 0.8, vec![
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
    let glow = fast_blur(&alpha, 14.);
    let shade = fast_blur(&alpha, 6.);
    let mut surface = Pixmap::new(SIDE, SIDE)?;
    for (i, pixel) in surface.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % SIDE as usize) as u32;
        let y = (i / SIDE as usize) as u32;
        let r = (x as f32 - 108.).hypot(y as f32 - 108.);
        let light = glow.get_pixel(x, y).0[0] as f32 * 0.50;
        let halo = (1. - r / 96.).max(0.) * 92.;
        let black = shade.get_pixel(x, y.saturating_sub(8)).0[0] as f32 * 0.40;
        let yellow = (halo * (1. - light / 255.) + light) * (1. - black / 255.);
        *pixel = [yellow as u8, (yellow * 0.77) as u8, (yellow * 0.24) as u8, (yellow + black) as u8];
    }
    surface.draw_pixmap(0, 0, layer.as_ref(), &Default::default(), Transform::identity(), None);
    Some(surface)
}

fn artwork(fill: u8, degrees: f32) -> Option<Picture> {
    static BASE: [OnceLock<Option<Pixmap>>; 3] = [const { OnceLock::new() }; 3];
    static FRAMES: [[OnceLock<Option<Picture>>; 17]; 3] = [const { [const { OnceLock::new() }; 17] }; 3];
    let angle = degrees.round().clamp(-10., 6.) as i32;
    FRAMES[fill as usize][(angle + 10) as usize].get_or_init(|| {
        let source = BASE[fill as usize].get_or_init(|| raster(fill)).as_ref()?;
        let mut frame = Pixmap::new(SIDE, SIDE)?;
        let transform = Transform::from_rotate_at(angle as f32, 108., 108.);
        let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
        frame.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
        Some(art::texture(RgbaImage::from_raw(SIDE, SIDE, frame.take_demultiplied())?))
    }).clone()
}

#[derive(Default)]
pub(super) struct Motion {
    lit: Visibility,
    hovered: Visibility,
    down: Visibility,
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

impl Motion {
    pub fn new(lit: bool) -> Self {
        Self { lit: Visibility::new(lit), ..Self::default() }
    }

    pub fn star(&mut self, size: f32, idx: u8, draft: &super::StarState, w: &mut Window) -> Div {
        let current = |score: u8| score.div_ceil(2) == idx + 1;
        let fill = draft.preview.saturating_sub(idx * 2).min(2);
        let lit = self.lit.frame(fill != 0, 240., draft.reduced, w);
        let hover = self.hovered.frame(current(draft.hover), 240., draft.reduced, w);
        let press = self.down.frame(current(draft.pressed), 240., draft.reduced, w);
        let age = draft.flash.filter(|_| current(draft.score) && !draft.reduced)
            .map_or(1., |start: Instant| start.elapsed().as_secs_f32());
        if age < 0.56 { w.request_animation_frame(); }
        let (scale, y, angle) = burst(age / 0.48);
        let base = 1. + (0.06 * lit + 0.11 * hover) * (1. - press) - 0.06 * press;
        let offset = (1. - press) * (-3. * lit - 3. * hover) + y;
        let side = size * 1.5 * scale * base;
        let mut cell = center().relative().size(px(size)).flex_none();
        if let Some(image) = artwork(fill, angle) {
            let left = (size - side) * 0.5;
            cell = cell.child(img(image).absolute().size(px(side)).left(px(left)).top(px(left + offset)));
        }
        if age < 0.56 {
            let t = age / 0.56;
            let r = bezier(t, [0., 0., 0.58, 1.]);
            let alpha = if t < 0.15 { t / 0.15 } else { (1. - t) / 0.85 };
            for i in 0..12 {
                let a = i as f32 * std::f32::consts::FRAC_PI_6;
                let distance = r * if i % 2 == 0 { 35. } else { 46. };
                cell = cell.child(dot(4. - 3. * r, 0xffe49b).rounded(px(1.)).opacity(alpha)
                    .shadow(crate::style::shadow(0xffc43eff, 0., 5.)).absolute()
                    .left(px(size * 0.5 + distance * a.cos())).top(px(size * 0.5 + offset + distance * a.sin())));
            }
        }
        cell
    }
}

#[cfg(test)]
mod tests {
    use super::{burst, raster};
    #[test]
    fn half_score_keeps_the_other_half_hollow_and_burst_settles() {
        let half = raster(1).unwrap();
        let blank = raster(0).unwrap();
        assert_eq!(blank.pixel(86, 108).unwrap().alpha(), 0);
        assert_eq!(half.pixel(86, 108).unwrap().alpha(), 255);
        assert!(half.pixel(130, 108).unwrap().alpha() < 245);
        assert_eq!(burst(0.), (1., 0., 0.));
        assert_eq!(burst(0.35), (1.25, -6., -8.));
        assert_eq!(burst(1.), (1., 0., 0.));
        assert_eq!(burst(2.), (1., 0., 0.));
    }
}

//! Keep each card's face independent of the animated transform. A stationary
//! pointer reuses all three textures, including when other workspace tasks tick.
use super::*;
use crate::style::Visibility;
use image::RgbaImage;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

#[path = "face.rs"]
mod face;

#[derive(PartialEq)]
struct Skin {
    width: f32,
    height: f32,
    scale: f32,
    palette: [u32; 5],
    language: usize,
    font: SharedString,
    text_scale: f32,
    counts: [usize; 3],
    total: usize,
}

#[derive(Default)]
struct Card {
    lift: Visibility,
    faces: [Option<Pixmap>; 2],
    frame: Option<(bool, f32, Picture)>,
}

impl Card {
    fn release(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if let Some((_, _, picture)) = self.frame.take() { cx.drop_image(picture, Some(w)); }
    }

    fn image(&mut self, active: bool, rotation: f32, w: &mut Window, cx: &mut Context<Desk>) -> Option<Picture> {
        if let Some((old, degrees, image)) = &self.frame && *old == active && *degrees == rotation {
            return Some(image.clone());
        }
        let source = self.faces[usize::from(active)].as_ref()?;
        let (width, height) = (source.width(), source.height());
        let mut canvas = Pixmap::new(width, height)?;
        let (x, y) = (width as f32 / 2., height as f32 / 2.);
        let transform = Transform::from_translate(-x, -y).post_rotate(rotation).post_translate(x, y);
        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        canvas.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
        let image = art::texture(RgbaImage::from_raw(width, height, canvas.take_demultiplied())?);
        self.release(w, cx);
        self.frame = Some((active, rotation, image.clone()));
        Some(image)
    }
}

#[derive(Default)]
pub(in crate::work::transfer) struct Renderer {
    skin: Option<Skin>,
    entry: Visibility,
    cards: [Card; 3],
}

impl Renderer {
    #[cfg(feature = "visual-checks")]
    pub(in crate::work::transfer) fn moving(&self) -> bool {
        self.entry.running() || self.cards.iter().any(|card| card.lift.running())
    }

    pub(in crate::work::transfer) fn release(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        for card in &mut self.cards { card.release(w, cx); }
    }

    pub(in crate::work::transfer) fn render(&mut self, selection: &Selection, hover: Option<usize>, c: Colors,
        [width, height]: [f32; 2], w: &mut Window, cx: &mut Context<Desk>) -> Div {
        let (_, top, cw, ch) = card_rect(width, height, 0);
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let skin = Skin {
            width: cw, height: ch, scale: w.scale_factor().clamp(1.5, 2.5),
            palette: [c.line, c.ink, c.muted, c.accent, c.card], language: interface::current(),
            font: interface::ui_font(400.).family, text_scale: interface::scale(),
            counts: selection.counts, total: selection.total,
        };
        if self.skin.as_ref() != Some(&skin) {
            self.release(w, cx);
            for card in &mut self.cards { card.faces = [None, None]; }
            self.skin = Some(skin);
        }
        let skin = self.skin.as_ref().unwrap();
        for (i, card) in self.cards.iter_mut().enumerate() {
            let active = hover == Some(i);
            let face = &mut card.faces[usize::from(active)];
            if face.is_none() {
                *face = face::raster(i, active, &selection.status(i, active), skin, w, cx);
            }
        }
        let open = self.entry.fan(true, reduced, w);
        let mut layer = div().absolute().inset_0().overflow_hidden().child(shade(height - top + 90.));
        // Painting and hit testing use the same stacking order. Only the child
        // moves when an accepting card lifts above its neighbours.
        for i in [0, 2, 1].into_iter().filter(|i| Some(*i) != hover).chain(hover) {
            let active = hover == Some(i);
            let card = &mut self.cards[i];
            let lift = card.lift.fan(active && !reduced, reduced, w);
            let (x, y, _, _) = card_rect(width, height, i);
            let side = i as f32 - 1.;
            let (sin, cos) = angle(i).to_radians().sin_cos();
            let dx = -side * 150. * (1. - open);
            let dy = 125. * (1. - open) - 17. * lift;
            let rotate = angle(i) - side * 23. * (1. - open);
            let scale = 0.74 + 0.26 * open + 0.045 * lift;
            if open <= 0. { continue; }
            if let Some(picture) = card.image(active, rotate, w, cx) {
                let size = picture.size(0);
                let (dw, dh) = (size.width.0 as f32 * scale / skin.scale, size.height.0 as f32 * scale / skin.scale);
                layer = layer.child(img(picture).absolute().opacity(open.min(1.))
                    .left(px(x + (cw - dw) / 2. + dx * cos - dy * sin))
                    .top(px(y + (ch - dh) / 2. + dx * sin + dy * cos)).w(px(dw)).h(px(dh)));
            } else {
                layer = layer.child(col().absolute().left(px(x)).top(px(y)).w(px(cw)).h(px(ch)).rounded(px(18.))
                    .items_center().justify_center().bg(rgb(c.card)).child(label(TARGETS[i].caption(), 13., 700., c.ink))
                    .child(label(selection.status(i, active), 11., 540., if active { c.accent } else { c.muted })));
            }
        }
        layer
    }
}

fn shade(height: f32) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, w, _| {
        #[cfg(target_os = "macos")]
        gpui_platform_apple::backdrop::bottom(bounds, 5., w);
        #[cfg(target_os = "windows")]
        gpui_renderer_d3d11::backdrop::bottom(bounds, 5., w);
        // Combine the two gradient stops with the upper 45% opacity mask.
        for (start, end, a, b) in [(0., 0.2, 0, 7), (0.2, 0.4, 7, 28), (0.4, 0.45, 28, 36), (0.45, 1., 36, 82)] {
            let origin = bounds.origin + point(px(0.), bounds.size.height * start);
            let area = Bounds::new(origin, size(bounds.size.width, bounds.size.height * (end - start)));
            let stop = |opacity: u32, t| linear_color_stop(rgba(0x0a182c00 | opacity), t);
            w.paint_quad(fill(area, linear_gradient(180., stop(a, 0.), stop(b, 1.))));
        }
    }).absolute().bottom_0().left_0().right_0().h(px(height))
}

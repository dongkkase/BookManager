use super::*;
use crate::publication::artwork::Candidate;
use crate::work::images::Artwork;
use crate::style::bezier;
use std::{cell::Cell, rc::Rc};

type Rect = Bounds<Pixels>;
type Anchor = Rc<Cell<Rect>>;

const FLIGHT: f32 = 0.8;
const CONFIRM: f32 = 0.42;

#[derive(Default)]
pub(crate) struct Anchors {
    pub panel: Anchor,
    pub picker: Anchor,
    pub target: Anchor,
}

pub(crate) fn measure(anchor: &Anchor) -> impl IntoElement {
    let anchor = anchor.clone();
    canvas(move |bounds, _, _| anchor.set(bounds), |_, _, _, _| {}).absolute().left_0().top_0().size_full()
}

#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    panel: Rect,
    source: Rect,
    target: Rect,
}

impl Anchors {
    fn geometry(&self, viewport: Rect) -> Option<Geometry> {
        let panel = self.panel.get();
        let visible = panel.intersect(&viewport);
        let source = self.picker.get().intersect(&visible);
        let target = self.target.get();
        if source.size.width <= px(0.) || source.size.height <= px(0.) || !target.intersects(&visible) { return None; }
        Some(Geometry { panel, source, target })
    }
}

#[derive(Default)]
pub(crate) struct Arrival {
    flight: Option<(Geometry, Instant)>,
    flash: Option<Instant>,
    previous: Option<(Candidate, Artwork)>,
}

fn travel(t: f32) -> (f32, f32) {
    let movement = bezier((t - 0.4) / 0.525, [0.55, 0.05, 0.82, 0.52]);
    let opacity = if t < 0.175 { bezier(t / 0.175, [0., 0., 0.58, 1.]) }
        else { ((1. - t) / 0.075).clamp(0., 1.) };
    (movement, opacity)
}

impl Arrival {
    pub(super) fn showing<'a>(&'a self, current: &'a Option<(Candidate, Artwork)>) -> Option<&'a (Candidate, Artwork)> {
        if self.flight.is_some() { self.previous.as_ref() } else { current.as_ref() }
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn phase(&self) -> Option<&'static str> {
        if let Some((_, start)) = self.flight {
            match start.elapsed().as_millis() {
                165..=300 => Some("lift"),
                575..=705 => Some("move"),
                _ => None,
            }
        } else {
            self.flash.filter(|t| (80..=220).contains(&t.elapsed().as_millis())).map(|_| "highlight")
        }
    }

    pub(crate) fn active(&self) -> bool { self.flight.is_some() || self.flash.is_some() }

    pub(super) fn clear(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if let Some((_, old)) = self.previous.take() { old.release(w, cx); }
        self.flight = None;
        self.flash = None;
    }

    pub(super) fn start(&mut self, anchors: &Anchors, previous: Option<(Candidate, Artwork)>, w: &mut Window) {
        self.flight = anchors.geometry(Bounds::new(Point::default(), w.viewport_size())).map(|g| (g, Instant::now()));
        self.previous = previous;
    }

    pub(crate) fn advance(&mut self, anchors: &Anchors, interrupt: bool, w: &mut Window, cx: &mut Context<Desk>) {
        if !self.active() && self.previous.is_none() { return; }
        if interrupt || cx.global::<settings::Motion>().reduced(cx) {
            self.clear(w, cx);
            return;
        }
        if let Some((initial, start)) = self.flight
            && (start.elapsed().as_secs_f32() >= FLIGHT
                || Some(initial) != anchors.geometry(Bounds::new(Point::default(), w.viewport_size()))) {
            self.clear(w, cx);
            self.flash = Some(Instant::now());
        } else if self.flight.is_none() && self.previous.is_some() {
            self.clear(w, cx);
        }
        if self.flash.is_some_and(|start| start.elapsed().as_secs_f32() >= CONFIRM) { self.flash = None; }
        if self.active() { cx.on_next_frame(w, |_, _, cx| cx.notify()); }
    }

    pub(super) fn flying(&self, image: Option<&(Candidate, Artwork)>) -> Option<Div> {
        let (asset, picture) = image?;
        self.flying_picture(&picture.picture, asset.dimensions())
    }

    pub(crate) fn start_photo(&mut self, anchors: &Anchors, w: &mut Window) {
        self.flash = None;
        self.start(anchors, None, w);
    }

    pub(crate) fn in_flight(&self) -> bool { self.flight.is_some() }

    pub(crate) fn flying_picture(&self, picture: &Picture, (x, y): (u32, u32)) -> Option<Div> {
        let (g, start) = self.flight?;
        let (width, height) = (x as f32, y as f32);
        let fit = (f32::from(g.target.size.width) / width).min(f32::from(g.target.size.height) / height);
        let scale = (fit * 2.).min((f32::from(g.panel.size.width) - 32.) / width)
            .min((f32::from(g.panel.size.height) - 32.) / height);
        if scale <= 0. { return None; }
        let (t, opacity) = travel(start.elapsed().as_secs_f32() / FLIGHT);
        let ratio = scale + t * (fit.min(scale * 0.32) - scale);
        let axis = |a: Pixels, b: Pixels, limit: Pixels, length: f32| {
            let margin = 16. + length * scale / 2.;
            let origin = f32::from(a).clamp(margin, (f32::from(limit) - margin).max(margin));
            px(origin + (f32::from(b) - origin) * t - length * ratio / 2.)
        };
        let from = g.source.center() - g.panel.origin;
        let to = g.target.center() - g.panel.origin;
        Some(div().absolute().opacity(opacity)
            .left(axis(from.x, to.x, g.panel.size.width, width)).top(axis(from.y, to.y, g.panel.size.height, height))
            .w(px(width * ratio)).h(px(height * ratio)).rounded(px(7.)).bg(rgb(0x1b1b1b))
            .border_1().border_color(rgba(0xa6d8f7a6)).shadow(shadow(0x00000099, 18., 46.))
            .child(img(picture.clone()).size_full().rounded(px(6.)).object_fit(ObjectFit::Contain)))
    }

    pub(crate) fn highlight(&self) -> Option<Div> {
        let t = self.flash?.elapsed().as_secs_f32() / CONFIRM;
        let opening = t < 0.24;
        let ease = bezier(if opening { t / 0.24 } else { (t - 0.24) / 0.76 }, [0., 0., 0.58, 1.]);
        let opacity = if opening { ease } else { 1. - ease };
        let inset = if opening { 0.015 * (1. - ease) } else { -0.0125 * ease };
        Some(div().absolute().inset(relative(inset)).rounded(px(5.)).opacity(opacity * 0.85)
            .shadow(shadow(0x8bcdf445, 0., 18.)).border_2().border_color(rgb(0x8bcdf4)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn motion_fades_in_holds_then_reaches_the_preview_before_fading_out() {
        assert_eq!(travel(0.), (0., 0.));
        assert_eq!(travel(0.25), (0., 1.));
        assert_eq!(travel(0.4), (0., 1.));
        let (distance, opacity) = travel(0.7);
        assert!(distance > 0. && distance < 1.);
        assert_eq!(opacity, 1.);
        assert!(travel(0.96).1 < 1.);
        assert_eq!(travel(1.), (1., 0.));
    }
}

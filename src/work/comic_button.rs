//! Only the artwork moves. The original footer keeps its layout and input.
use super::*;
use crate::shell::BarButton;
use std::{cell::Cell, rc::Rc};

mod motion;
mod overlay;
mod paint;
use motion::{Pose, smooth};

pub(super) const CLICK_MS: f32 = 800.;
type Rect = Bounds<Pixels>;
type DialogBounds = Rc<Cell<Option<Rect>>>;

pub(super) struct Impact {
    tab: Tab,
    button: BarButton,
    started: Instant,
    hover: f32,
    progress: f32,
    result: DialogBounds,
    sound: Option<sound::Preview>,
}

impl Impact {
    pub(super) fn sound_end(&self) -> Option<Instant> {
        self.sound.as_ref().map(|_| self.started + Duration::from_millis(CLICK_MS as u64))
    }
}

impl Desk {
    pub(super) fn comic_click(&self, face: Div, id: impl Into<ElementId>, button: BarButton, cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let node = click(face, id, cx, move |s, w, cx| {
            if !cx.global::<settings::Motion>().reduced(cx) {
                let started = Instant::now();
                s.work.impact = Some(Impact {
                    tab: s.work.tab, button, started,
                    hover: s.bar_hover.amount(button), progress: 0., result: Rc::default(),
                    sound: (!s.automated && s.prefs.comic_button_sound()).then(|| sound::comic_click(started)),
                });
            }
            action(s, w, cx);
        });
        self.bar_button(node, button, cx)
    }

    pub(crate) fn advance_comic_button(&mut self, w: &Window, cx: &App) {
        let Some(impact) = &mut self.work.impact else { return; };
        let elapsed = impact.started.elapsed().as_secs_f32() * 1000.;
        if impact.tab != self.work.tab || elapsed >= CLICK_MS || cx.global::<settings::Motion>().reduced(cx) {
            self.work.impact = None;
        } else {
            impact.progress = motion::progress(elapsed);
            impact.result.set(None);
            w.request_animation_frame();
        }
    }

    pub(super) fn comic_effect(&self, button: BarButton, enabled: bool, cx: &App) -> Effect {
        let over = if enabled { self.bar_hover.amount(button) } else { 0. };
        let impact = self.work.impact.as_ref().filter(|v| v.button == button);
        if (over == 0. && impact.is_none()) || cx.global::<settings::Motion>().reduced(cx) {
            return Effect { over, panels: None, overlay: None };
        }
        // A job can disable its button and clear the hover on the first frame.
        let t = impact.map_or(0., |v| v.progress);
        let hover = impact.map_or(over, |v| over.max(v.hover * (1. - smooth(t, 0.1, 0.3))));
        let covered = impact.is_some() && (self.work_busy() || self.menu != Menu::None);
        let panels = Panels { t, hover, covered, c: self.c, button };
        Effect { over: hover, panels: Some(panels), overlay: impact.map(|v| v.result.clone()) }
    }
}

pub(super) struct Effect {
    pub over: f32,
    panels: Option<Panels>,
    overlay: Option<DialogBounds>,
}

#[derive(Clone, Copy)]
struct Panels {
    t: f32,
    hover: f32,
    covered: bool,
    c: Colors,
    button: BarButton,
}

impl Panels {
    fn radius(self) -> Pixels {
        if matches!(self.button, BarButton::Archive(..)) { self.c.round(8.) } else { px(8.) }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub ink: u32,
    pub bg: u32,
    pub split: f32,
}

impl Effect {
    pub(super) fn face(self, base: Div, title: Div, key: Option<Div>, style: Face,
        labels: impl FnOnce(&Window) -> (ShapedLine, Option<ShapedLine>) + 'static) -> Div {
        let save = key.is_some();
        let (symbol, side) = if save { ("Save", 15.) } else { ("Play", 16.) };
        let Some(panels) = self.panels else {
            return base.child(icon(symbol, side, style.ink)).child(title).children(key);
        };
        // Measure the real localized children once per layout. Moving the painted
        // glyphs never reflows the footer, even as a shortcut shrinks to a point.
        let positions = Rc::new(Cell::new(Vec::new()));
        let measured = positions.clone();
        let drawing = canvas(|_, _, _| (), move |bounds, _, w, cx| {
            let children = positions.take();
            let mut clip = w.content_mask().bounds;
            if !panels.covered && panels.button == BarButton::Metadata("save", 0) {
                clip.size.width = clip.size.width.min(bounds.right() + px(6.) - clip.left());
            }
            let pose = Pose::new(panels.t, panels.hover, bounds, style.split, clip);
            panels.paint(w, bounds, style, &pose);
            if pose.icon.alpha > 0. || pose.body.alpha > 0. {
                paint::legend(w, cx, &pose, &children, symbol, style, labels(w));
            }
        }).absolute().inset(px(if save { -1. } else { 0. }));
        let face = base.relative().bg(transparent_black()).border_color(transparent_black()).shadow(Vec::new())
            .child(div().size(px(side)).flex_none()).child(title.invisible()).children(key.map(|v| v.invisible()))
            .child(drawing).on_children_prepainted(move |children, _, _| measured.set(children));
        // Draw outside the footer's scroll mask, also above the immediate job
        // blur. The button's own hitbox stays in its original row.
        if let Some(result) = self.overlay {
            // Restore the color behind the blur as the foreground fades out.
            let fade = if panels.covered { smooth(panels.t, 0.89, 1.) } else { 0. };
            let face = face.opacity(1. - fade).into_any_element();
            div().flex_none().rounded(panels.radius()).bg(rgb(style.bg).alpha(fade))
                .child(gpui::deferred(overlay::Artwork { face, result }))
        } else {
            face
        }
    }
}

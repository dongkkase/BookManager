use gpui::ElementId;
use std::time::Instant;

// Like CSS cubic-bezier(), solve for the time coordinate before reading the value.
pub(crate) fn bezier(x: f32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    if x <= 0. || x >= 1. { return x.clamp(0., 1.); }
    let value = |t: f32, a: f32, b: f32| {
        3. * t * (1. - t) * (a * (1. - t) + b * t) + t * t * t
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..17 {
        let mid = (low + high) / 2.;
        if value(mid, x1, x2) < x { low = mid; } else { high = mid; }
    }
    value((low + high) / 2., y1, y2)
}

pub(crate) fn ease(x: f32) -> f32 {
    bezier(x, [0.25, 0.1, 0.25, 1.])
}

// Only hovered or fading controls need state, including in virtual lists.
#[derive(Default)]
pub(crate) struct ButtonHover {
    over: Option<ElementId>,
    changes: Vec<(ElementId, Visibility, f32)>,
}

impl ButtonHover {
    pub(crate) fn update(&mut self, id: &ElementId, over: bool) -> bool {
        if over {
            if self.over.as_ref() == Some(id) { return false; }
            self.over = Some(id.clone());
            if !self.changes.iter().any(|item| &item.0 == id) {
                self.changes.push((id.clone(), Visibility::default(), 0.));
            }
        } else if self.over.as_ref() == Some(id) {
            self.over = None;
        } else {
            return false;
        }
        true
    }

    pub(crate) fn advance(&mut self, w: &gpui::Window, cx: &gpui::App) {
        if self.changes.is_empty() { return; }
        let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
        self.changes.retain_mut(|(id, effect, amount)| {
            let over = self.over.as_ref() == Some(id);
            *amount = effect.ease_out(over, 300., reduced, w);
            over || effect.running()
        });
    }

    pub(crate) fn hover(&self, id: &ElementId) -> (bool, f32) {
        let amount = self.changes.iter().find(|entry| &entry.0 == id).map_or(0., |entry| entry.2);
        (self.over.as_ref() == Some(id), amount)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn running(&self) -> bool {
        self.changes.iter().any(|(_, effect, _)| effect.running())
    }
}

// New lists should start with the current selection fully painted.
#[derive(Default)]
pub(crate) struct SelectionHighlight {
    effect: Option<Visibility>,
    pub(crate) amount: f32,
}

impl SelectionHighlight {
    pub(crate) fn update(&mut self, selected: bool, reduced: bool, w: &gpui::Window) {
        let effect = self.effect.get_or_insert_with(|| Visibility::new(selected));
        self.amount = effect.ease_out(selected, 300., reduced, w);
    }
}

#[derive(Default)]
pub(crate) struct Visibility {
    start: Option<Instant>,
    from: f32,
    open: bool,
}

impl Visibility {
    pub(crate) fn new(open: bool) -> Self {
        Self { start: None, from: u8::from(open) as f32, open }
    }

    pub(crate) fn running(&self) -> bool { self.start.is_some() }

    pub(crate) fn frame(&mut self, open: bool, ms: f32, reduced: bool, w: &mut gpui::Window) -> f32 {
        let value = self.at(open, ms, reduced, Instant::now());
        if self.start.is_some() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn slide(&mut self, open: bool, ms: f32, reduced: bool, w: &mut gpui::Window) -> f32 {
        let value = self.interpolate(open, ms, reduced, Instant::now(), |t| bezier(t, [0.2, 0.8, 0.2, 1.]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn fan(&mut self, open: bool, reduced: bool, w: &mut gpui::Window) -> f32 {
        let value = self.interpolate(open, 310., reduced, Instant::now(), |t| bezier(t, [0.19, 0.86, 0.33, 1.08]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn rating(&mut self, open: bool, reduced: bool, w: &mut gpui::Window) -> f32 {
        let value = self.interpolate(open, 240., reduced, Instant::now(), |t| bezier(t, [0.2, 0.8, 0.3, 1.3]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn metadata_search(&mut self, reduced: bool, w: &gpui::Window) -> f32 {
        let value = self.interpolate(true, 220., reduced, Instant::now(), |t| bezier(t, [0.16, 1., 0.3, 1.]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn sidebar(&mut self, open: bool, reduced: bool, w: &mut gpui::Window) -> f32 {
        let value = self.interpolate(open, 240., reduced, Instant::now(), |t| bezier(t, [0.22, 1., 0.36, 1.]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn ease_out(&mut self, open: bool, ms: f32, reduced: bool, w: &gpui::Window) -> f32 {
        if !self.running() && self.open == open { return u8::from(open) as f32; }
        let value = self.interpolate(open, ms, reduced, Instant::now(), |t| bezier(t, [0., 0., 0.58, 1.]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn ease_in(&mut self, open: bool, ms: f32, reduced: bool, w: &mut gpui::Window) -> f32 {
        let value = self.interpolate(open, ms, reduced, Instant::now(), |t| bezier(t, [0.42, 0., 1., 1.]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    pub(crate) fn ease_in_out(&mut self, open: bool, ms: f32, reduced: bool, w: &gpui::Window) -> f32 {
        let value = self.interpolate(open, ms, reduced, Instant::now(), |t| bezier(t, [0.42, 0., 0.58, 1.]));
        if self.running() { w.request_animation_frame(); }
        value
    }

    // For a reversible CSS transition between 0 and 1 the shortening
    // factor is the distance from the last reversal to the current target.
    pub(crate) fn reversible(&mut self, open: bool, ms: f32, reduced: bool, now: Instant) -> f32 {
        let distance = (u8::from(self.open) as f32 - self.from).abs();
        let value = self.at(open, (ms * distance).max(f32::EPSILON), reduced, now);
        if value == u8::from(open) as f32 { self.start = None; }
        value
    }

    fn at(&mut self, open: bool, ms: f32, reduced: bool, now: Instant) -> f32 {
        self.interpolate(open, ms, reduced, now, ease)
    }

    fn interpolate(&mut self, open: bool, ms: f32, reduced: bool, now: Instant, curve: fn(f32) -> f32) -> f32 {
        let target = u8::from(self.open) as f32;
        let mut value = target;
        if let Some(start) = self.start {
            let time = now.saturating_duration_since(start).as_secs_f32() * 1000. / ms;
            if time >= 1. { self.start = None; }
            else { value = self.from + (target - self.from) * curve(time); }
        }
        if reduced {
            *self = Self::new(open);
            return self.from;
        }
        if self.open != open {
            self.from = value;
            self.open = open;
            self.start = Some(now);
        }
        value
    }
}

#[derive(Clone, Copy)]
pub(crate) struct MenuFrame {
    pub(crate) alpha: f32,
    pub(crate) y: f32,
    pub(crate) scale: f32,
}

impl MenuFrame {
    const START: Self = Self { alpha: 0., y: -4., scale: 0.98 };
    pub(crate) const OPEN: Self = Self { alpha: 1., y: 0., scale: 1. };
    const END: Self = Self { alpha: 0., y: 2., scale: 0.98 };

    fn interpolate(self, to: Self, t: f32) -> Self {
        let blend = |from: f32, to| from + (to - from) * t;
        Self { alpha: blend(self.alpha, to.alpha), y: blend(self.y, to.y), scale: blend(self.scale, to.scale) }
    }
}

pub(crate) struct MenuMotion {
    from: MenuFrame,
    pub(crate) frame: MenuFrame,
    start: Option<Instant>,
    pub(crate) closing: bool,
}

impl MenuMotion {
    pub(crate) fn new(now: Instant, animate: bool) -> Self {
        Self {
            from: MenuFrame::START,
            frame: if animate { MenuFrame::START } else { MenuFrame::OPEN },
            start: animate.then_some(now),
            closing: false,
        }
    }

    pub(crate) fn running(&self) -> bool { self.start.is_some() }

    pub(crate) fn advance(&mut self, opening: bool, now: Instant) {
        if self.closing == opening {
            self.from = self.frame;
            self.closing = !opening;
            self.start = Some(now);
        }
        let Some(start) = self.start else { return; };
        let (target, duration, curve) = if opening { (MenuFrame::OPEN, 0.17, [0.2, 0.7, 0.2, 1.]) }
            else { (MenuFrame::END, 0.14, [0.42, 0., 1., 1.]) };
        let time = now.saturating_duration_since(start).as_secs_f32() / duration;
        if time >= 1. {
            self.frame = target;
            self.start = None;
        } else {
            self.frame = self.from.interpolate(target, bezier(time, curve));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn css_curves_preserve_endpoints_and_monotonic_motion() {
        for curve in [[0.22, 1., 0.36, 1.], [0.2, 0.8, 0.2, 1.], [0.2, 0.7, 0.2, 1.], [0.42, 0., 1., 1.]] {
            assert_eq!(bezier(0., curve), 0.);
            assert_eq!(bezier(1., curve), 1.);
            let mut old = 0.;
            for index in 1..=100 {
                let current = bezier(index as f32 / 100., curve);
                assert!(current >= old && current <= 1.);
                old = current;
            }
        }
    }

    #[test]
    fn reversing_a_slide_resumes_at_its_current_position_and_reduced_motion_snaps() {
        let t = Instant::now();
        let mut slide = Visibility::new(false);
        assert_eq!(slide.at(true, 180., false, t), 0.);
        let halfway = t + Duration::from_millis(90);
        let shown = slide.at(true, 180., false, halfway);
        assert!((shown - 0.8024).abs() < 0.0001);
        assert_eq!(slide.at(false, 180., false, halfway), shown);
        assert_eq!(slide.at(false, 180., false, halfway + Duration::from_millis(180)), 0.);
        assert!(slide.start.is_none());
        assert_eq!(slide.at(true, 160., true, halfway), 1.);
        assert!(slide.start.is_none());
    }

    #[test]
    fn opening_and_closing_reverse_at_the_displayed_position() {
        let start = Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        let mut s = MenuMotion::new(start, true);
        s.advance(true, at(70));
        let rising = s.frame;
        assert!(rising.alpha > 0.6 && rising.alpha < 1.);
        s.advance(false, at(70));
        assert_eq!(s.frame.alpha, rising.alpha);
        s.advance(false, at(145));
        let falling = s.frame;
        assert!(falling.alpha < rising.alpha && falling.y > rising.y);
        s.advance(true, at(145));
        assert_eq!(s.frame.y, falling.y);
        s.advance(true, at(315));
        assert_eq!(s.frame.alpha, 1.);
        s.advance(false, at(315));
        s.advance(false, at(455));
        assert_eq!(s.frame.alpha, 0.);
        assert!(s.start.is_none());
    }
}

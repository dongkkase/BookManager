//! Continuous reading uses the same time constants and input accumulation as
//! viewerScroll.js. A cumulative height index keeps dragging and seeking cheap.
use super::*;

const SPEEDS: [u32; 5] = [40, 30, 20, 12, 8];
const WHEEL: [f32; 4] = [1., 0.5, 1.5, 2.];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Behavior, Wheel, Keyboard, Seconds,
}

impl Field {
    pub(super) fn choices(self) -> Vec<String> {
        match self {
            Self::Behavior => ["기본", "부드러운 이동"].map(|s|crate::interface::tr(s).to_owned()).into(),
            Self::Wheel => ["시스템", "0.5×", "1.5×", "2×"].map(|s|crate::interface::tr(s).to_owned()).into(),
            Self::Keyboard => (10..=100).step_by(5).map(|n| n.to_string()).collect(),
            Self::Seconds => SPEEDS.map(|n| crate::interface::translated!("화면당 {}초", n)).into(),
        }
    }

    pub(super) fn selected(self, prefs: &Preferences) -> usize {
        match self {
            Self::Behavior => prefs.smooth as usize,
            Self::Wheel => prefs.wheel.min(WHEEL.len() - 1),
            Self::Keyboard => (prefs.keyboard.clamp(10, 100) - 10) / 5,
            Self::Seconds => SPEEDS.iter().position(|s| *s == prefs.auto_seconds).unwrap_or(2),
        }
    }

    pub(super) fn change(self, index: usize, prefs: &mut Preferences) {
        match self {
            Self::Behavior => prefs.smooth = index == 1,
            Self::Wheel => prefs.wheel = index.min(WHEEL.len() - 1),
            Self::Keyboard => prefs.keyboard = 10 + 5 * index.min(18),
            Self::Seconds => prefs.auto_seconds = SPEEDS[index.min(SPEEDS.len() - 1)],
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) menu: Option<Field>,
    pub(super) auto: bool,
    target: Option<f64>,
    previous: Option<Instant>,
    offsets: Vec<f64>,
}

impl State {
    pub(super) fn stop(&mut self) {
        self.auto = false;
        self.target = None;
        self.previous = None;
    }

    fn position(&self, page: usize, local: f32) -> f64 {
        self.offsets.get(page).copied().unwrap_or(0.) + local as f64
    }

    fn locate(&self, absolute: f64) -> (usize, f32) {
        let page = self.offsets.partition_point(|o| *o <= absolute).saturating_sub(1)
            .min(self.offsets.len().saturating_sub(2));
        let local = absolute - self.position(page, 0.);
        (page, local.max(0.) as f32)
    }

    fn tick(&mut self, here: f64, limit: f64, velocity: f64, reduced: bool, now: Instant) -> f64 {
        let elapsed = self.previous.replace(now).map_or(0., |t| now.duration_since(t).as_secs_f64().min(0.050));
        if self.auto {
            let next = (here + elapsed * velocity).min(limit);
            if next >= limit { self.stop(); }
            return next;
        }
        if let Some(goal) = self.target {
            let goal = goal.min(limit);
            let remaining = (goal - here) * (-elapsed / 0.085).exp();
            if reduced || remaining.abs() < 0.5 {
                self.stop();
                return goal;
            }
            return goal - remaining;
        }
        here
    }
}

impl Reader {
    pub(super) fn scrolling(&self) -> bool {
        self.prefs.mode==Flow::Scroll || (self.prefs.mode==Flow::Auto && self.facing.decided==Some(true))
    }

    pub(super) fn scroll_padding(&self) -> f32 {
        if self.session.reflowable() { 0. } else { 18. }
    }

    pub(super) fn scroll_fraction(&self) -> f32 {
        let Some(span) = self.scroller.offsets.get(self.page..self.page + 2) else { return 0.; };
        (self.scroll / (span[1] - span[0]).max(1.) as f32).clamp(0., 1.)
    }

    pub(super) fn index_scroll(&mut self) {
        self.scroller.stop();
        self.scroller.menu = None;
        self.build_offsets();
    }

    fn build_offsets(&mut self) {
        self.scroller.offsets.clear();
        if !self.scrolling() || self.count() == 0 || self.reflowing { return; }
        self.scroller.offsets.reserve(self.count() + 1);
        let mut top = 0.;
        for i in 0..self.count() {
            self.scroller.offsets.push(top);
            top += self.page_size(i).h as f64;
        }
        self.scroller.offsets.push(top);
    }

    pub(super) fn update_scroll_metrics(&mut self, fraction: f32) {
        let old = self.scroll_position();
        self.build_offsets();
        self.restore_scroll(fraction);
        if let Some(goal) = self.scroller.target {
            self.scroller.target = Some((goal + self.scroll_position() - old).clamp(0., self.scroll_limit()));
        }
    }

    pub(super) fn scroll_target(&self,ratio:f64)->(usize,f32) {
        if self.count()==0 {return (0,0.);}
        let (page,local)=self.scroller.locate(ratio.clamp(0.,1.)*self.scroll_limit());
        (page,local/self.page_size(page).h.max(1.))
    }

    pub(super) fn restore_scroll(&mut self, fraction: f32) {
        if !self.scrolling() || self.page >= self.count() || self.reflowing { return; }
        let local = fraction.clamp(0., 1.) * self.page_size(self.page).h;
        let absolute = self.scroller.position(self.page, local).min(self.scroll_limit());
        (self.page, self.scroll) = self.scroller.locate(absolute);
    }

    pub(super) fn scroll_position(&self) -> f64 {
        self.scroller.position(self.page, self.scroll)
    }

    pub(super) fn scroll_limit(&self) -> f64 {
        let length = self.scroller.offsets.last().copied().unwrap_or(0.);
        (length + (2. * self.scroll_padding() - self.stage().h) as f64).max(0.)
    }

    pub(super) fn scroll_percent(&self) -> f32 {
        (self.scroll_position() / self.scroll_limit().max(1.)).clamp(0., 1.) as f32
    }

    pub(super) fn thumb(&self) -> (f32, f32) {
        let height = (self.stage().h - 4.).max(1.);
        let total = self.scroll_limit() as f32 + self.stage().h;
        let h = (height * self.stage().h / total).max(26.).min(height);
        (2. + (height - h) * self.scroll_percent(), h)
    }

    pub(super) fn drag_thumb(&mut self, y: f32, grab: f32, w: &mut Window, cx: &mut Context<Self>) {
        let travel = (self.stage().h - 4. - self.thumb().1).max(1.);
        let ratio = ((y - 2. - grab) / travel).clamp(0., 1.);
        self.scroller.stop();
        self.write_scroll(ratio as f64 * self.scroll_limit(), w, cx);
        self.drag = Some(Drag::Thumb(grab));
        cx.notify();
    }

    fn write_scroll(&mut self, value: f64, w: &mut Window, cx: &mut Context<Self>) {
        if self.count() == 0 || self.reflowing { return; }
        self.facing.deferred=None;
        let previous = self.page;
        (self.page, self.scroll) = self.scroller.locate(value.clamp(0., self.scroll_limit()));
        if self.page != previous {
            self.page_input.update(cx, |el,cx| el.set(&(self.page+1).to_string(), w, cx));
            self.follow_tray();
            self.save();
        }
    }

    pub(super) fn auto_scroll(&mut self, cx: &mut Context<Self>) {
        let running = self.scroller.auto;
        self.scroller.stop();
        if !running && self.scrolling() && !self.reflowing && !self.fatal && self.scroll_position() < self.scroll_limit() {
            self.scroller.auto = true;
            self.scroller.previous = Some(Instant::now());
        }
        cx.notify();
    }

    pub(super) fn move_scroll(&mut self, delta: f32, w: &mut Window, cx: &mut Context<Self>) {
        if !self.scrolling() || self.reflowing || self.fatal || !delta.is_finite() { return; }
        self.stop_reading();
        self.scroller.auto = false;
        let start = self.scroller.target.unwrap_or_else(|| self.scroll_position());
        let goal = (start + delta as f64).clamp(0., self.scroll_limit());
        if self.prefs.smooth && !self.reduce(cx) {
            self.scroller.target = Some(goal);
            self.scroller.previous.get_or_insert_with(Instant::now);
        } else {
            self.scroller.stop();
            self.write_scroll(goal, w, cx);
        }
        cx.notify();
    }

    pub(super) fn scroll_key(&mut self, direction: i32, w: &mut Window, cx: &mut Context<Self>) {
        let delta = self.stage().h * self.prefs.keyboard.clamp(10, 100) as f32 * 0.01;
        self.move_scroll(direction.signum() as f32 * delta, w, cx);
    }

    pub(super) fn scroll_wheel(&mut self, delta: f32, w: &mut Window, cx: &mut Context<Self>) {
        let factor = WHEEL[Field::Wheel.selected(&self.prefs)];
        self.move_scroll(delta * factor, w, cx);
    }

    pub(super) fn advance_scroll(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.scroller.previous.is_none() { return; }
        if !self.scrolling() || self.reflowing || self.fatal || (!self.automated && !w.is_window_active()) {
            self.scroller.stop();
            return;
        }
        let velocity = self.stage().h as f64 / SPEEDS[Field::Seconds.selected(&self.prefs)] as f64;
        let next = self.scroller.tick(self.scroll_position(), self.scroll_limit(), velocity, self.reduce(cx), Instant::now());
        self.write_scroll(next, w, cx);
        if self.scroller.previous.is_some() { w.request_animation_frame(); }
    }

    pub(super) fn zoom_at(&mut self,delta:i32,x:f32,y:f32,w:&mut Window,cx:&mut Context<Self>) {
        use super::input::Action;
        if self.session.reflowable() || self.reflowing || self.count()==0 {
            self.action(Action::Zoom(delta),w,cx);
            return;
        }
        let row=self.places(self.page).into_iter().find(|p|p.rect.contains(x,y));
        let local=if self.scrolling() {
            let (index,inside)=self.scroller.locate(self.scroll_position()+(y-self.scroll_padding()) as f64);
            Some((index,inside/self.page_size(index).h.max(1.)))
        } else {None};
        self.action(Action::Zoom(delta),w,cx);
        if let Some((index,fraction))=local {
            let top=self.scroller.position(index,fraction*self.page_size(index).h);
            self.write_scroll(top-(y-self.scroll_padding()) as f64,w,cx);
        }
        if let Some(before)=row && let Some(after)=self.places(self.page).iter().find(|p|p.index==before.index) {
            let dx=x-after.rect.x-(x-before.rect.x)*after.rect.w/before.rect.w;
            let dy=if local.is_some() {0.}else{y-after.rect.y-(y-before.rect.y)*after.rect.h/before.rect.h};
            self.pan_by(dx,dy);
        }
        self.save();
        cx.notify();
    }

    pub(super) fn reposition(&mut self, delta: f32, x: f32, w: &mut Window, cx: &mut Context<Self>) {
        if self.count() == 0 || self.reflowing { return; }
        if self.scrolling() {
            self.scroller.stop();
            self.write_scroll(self.scroll_position() + delta as f64, w, cx);
            if x != 0. { self.pan_by(x, 0.); }
        } else {
            self.pan_by(x, -delta);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tall_index_skips_to_correct_page_and_preserves_subpixel_precision() {
        let s = State { offsets: vec![0., 770., 1480., 94_345_600., 94_346_100.], ..State::default() };
        assert_eq!(s.locate(0.), (0, 0.));
        assert_eq!(s.locate(770.), (1, 0.));
        assert_eq!(s.locate(s.position(3, 1.25)), (3, 1.25));
    }

    #[test]
    fn smooth_input_is_frame_rate_independent_and_obeys_reduce_motion() {
        let start = Instant::now();
        let mut s = State { target: Some(300.), previous: Some(start), ..State::default() };
        let first = s.tick(0., 500., 0., false, start + Duration::from_millis(20));
        let second = s.tick(first, 500., 0., false, start + Duration::from_millis(40));
        assert!((second - 300. * (1. - (-40f64/85.).exp())).abs() < 1e-6);
        assert_eq!(s.tick(second, 500., 0., true, start + Duration::from_millis(60)), 300.);
        assert!(s.previous.is_none());
    }

    #[test]
    fn stalled_auto_scroll_never_skips_a_paragraph_and_stops_at_end() {
        let start = Instant::now();
        let mut s = State { auto: true, previous: Some(start), ..State::default() };
        let next = s.tick(0., 100., 40., false, start + Duration::from_secs(3));
        assert_eq!(next, 2.);
        assert_eq!(s.tick(next, 3., 40., false, start + Duration::from_secs(4)), 3.);
        assert!(!s.auto);
    }
}

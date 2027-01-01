//! Continuous reading uses the same time constants and input accumulation as
//! viewerScroll.js. A cumulative height index keeps dragging and seeking cheap.
use super::*;
use gpui::Focusable;

const SPEEDS: [u32; 5] = [40, 30, 20, 12, 8];
const WHEEL: [f32; 4] = [1., 0.5, 1.5, 2.];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Behavior, Wheel, Keyboard, Seconds,
}

impl Field {
    pub(super) fn id(self, settings: bool) -> usize {
        self as usize + if settings { 4 } else { 0 }
    }

    pub(super) fn at(id: usize) -> (Self, bool) {
        ([Self::Behavior, Self::Wheel, Self::Keyboard, Self::Seconds][id % 4], id >= 4)
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Behavior => "스크롤 방식",
            Self::Wheel => "마우스 휠 이동량",
            Self::Keyboard => "키보드 이동량",
            Self::Seconds => "자동 스크롤 속도",
        }
    }

    pub(super) fn choices(self, settings: bool) -> Vec<String> {
        match self {
            Self::Wheel if settings => ["시스템 설정 사용", "느리게 (0.5배)", "빠르게 (1.5배)", "더 빠르게 (2배)"]
                .map(|text| crate::interface::tr(text).to_owned()).into(),
            Self::Seconds if settings => ["아주 느림 · 화면당 40초", "느림 · 화면당 30초", "보통 · 화면당 20초", "빠름 · 화면당 12초", "아주 빠름 · 화면당 8초"]
                .map(|text| crate::interface::tr(text).to_owned()).into(),
            Self::Behavior => ["기본", "부드러운 이동"].map(|s|crate::interface::tr(s).to_owned()).into(),
            Self::Wheel => ["시스템", "0.5×", "1.5×", "2×"].map(|s|crate::interface::tr(s).to_owned()).into(),
            Self::Keyboard => Vec::new(),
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

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Fraction(f32),
    Section,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) menu: Option<SelectPopup<(Field, bool)>>,
    search: SelectSearch,
    pub(super) editing: Option<bool>,
    repeat: crate::input::NumberRepeat,
    pub(super) auto: bool,
    target: Option<f64>,
    previous: Option<Instant>,
    offsets: Vec<f64>,
    pdf_extent: f64,
}

impl NumberStepper for Reader {
    fn repeat(&self) -> &crate::input::NumberRepeat { &self.scroller.repeat }
    fn repeat_mut(&mut self) -> &mut crate::input::NumberRepeat { &mut self.scroller.repeat }
    fn dark_stepper(&self) -> bool { true }
}

impl State {
    pub(super) fn active_menu(&self) -> Option<(Field, bool)> {
        self.menu.as_ref().filter(|p| !p.motion.closing).map(|p| p.field)
    }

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

    // The label follows the visible section. A positive probe can select
    // the next section while the preceding one is still being painted.
    // With a wrapped toolbar the previous section may stay active longer.
    fn reading_position(&self, absolute: f64, probe: f32, inclusive_end: bool) -> (usize, f32) {
        if absolute <= 0. { return self.locate(absolute); }
        let cut = absolute + f64::from(probe);
        // On a shared boundary the first PDF page includes its bottom edge.
        let (page, _) = self.locate(if inclusive_end { cut.next_down() } else { cut });
        (page, (absolute - self.position(page, 0.)) as f32)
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

fn keyboard_percent(text: &str) -> Option<usize> {
    let n = text.trim().parse::<f64>().ok()?;
    n.is_finite().then(|| (n / 5.).round().clamp(2., 20.) as usize * 5)
}

// Number inputs move to the next valid step in the requested direction.
// Only commit rounds to the nearest step.
fn step_percent(draft: &str, up: bool) -> Option<usize> {
    let Ok(n) = draft.trim().parse::<f64>() else { return Some(10); };
    if !n.is_finite() { return Some(10); }
    if (up && n >= 100.) || (!up && n <= 10.) { return None; }
    let index = if up { (n / 5.).floor() + 1. } else { (n / 5.).ceil() - 1. };
    Some(index.clamp(2., 20.) as usize * 5)
}

impl Reader {
    pub(super) fn create_scroll_input(w: &mut Window, cx: &mut Context<Self>) -> Entity<TextInput> {
        let input = cx.new(|cx| {
            let mut field = TextInput::new("", cx).centered();
            field.inherit_line_height = true;
            field
        });
        cx.on_blur(&input.focus_handle(cx), w, |s, _, cx| s.commit_amount(cx)).detach();
        input
    }

    pub(super) fn commit_amount(&mut self, cx: &mut Context<Self>) {
        if self.scroller.editing.take().is_none() { return; }
        self.stop_number_repeat(cx);
        if let Some(percent) = keyboard_percent(&self.scroll_input.read(cx).content)
            && percent != self.prefs.keyboard {
            self.prefs.keyboard = percent;
            self.save();
        }
        cx.notify();
    }

    pub(super) fn edit_amount(&mut self, settings: bool, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.prefs.keyboard.to_string();
        self.scroller.editing = Some(settings);
        self.scroll_input.update(cx, |field, cx| {
            if w.last_input_was_keyboard() { field.replace_selection(&value, w, cx); }
            else { field.set(&value, w, cx); }
        });
        w.focus(&self.scroll_input.focus_handle(cx), cx);
        cx.notify();
    }

    pub(super) fn step_amount(&self, up: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.scroll_input.update(cx, |field, cx| {
            if let Some(value) = step_percent(&field.content, up) {
                field.set_step(&value.to_string(), w, cx);
            }
        });
    }

    pub(super) fn close_scroll_menu(&mut self, cx: &mut Context<Self>) {
        if cx.global::<crate::settings::Motion>().reduced(cx) {
            self.scroller.menu = None;
        } else if let Some(menu) = &mut self.scroller.menu {
            menu.motion.advance(false, Instant::now());
        }
        cx.notify();
    }

    pub(super) fn toggle_scroll_menu(&mut self, field: Field, settings: bool, w: &mut Window, cx: &mut Context<Self>) {
        let id = field.id(settings);
        let Some(anchor) = self.controls.indexed_bounds("scroll-field", id) else { return; };
        self.controls.focus_index("scroll-field", id, w, cx);
        if self.scroller.active_menu() == Some((field, settings)) {
            self.close_scroll_menu(cx);
            return;
        }
        let labels = field.choices(settings);
        let Some(last) = labels.len().checked_sub(1) else { return; };
        self.scroller.search = Default::default();
        self.scroller.menu = Some(SelectPopup::new((field, settings), anchor, labels, field.selected(&self.prefs), last, w, cx));
        cx.notify();
    }

    pub(super) fn scroll_control_key(&mut self, event: &gpui::KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let alt = event.keystroke.modifiers.alt;
        if self.scroller.editing.is_some() && self.scroll_input.focus_handle(cx).is_focused(w) {
            if alt { return false; }
            if key == "escape" && !self.panel.side() { return true; }
            if !matches!(key, "up" | "down") { return false; }
            self.step_amount(key == "up", w, cx);
            return true;
        }
        let Some((name, _)) = self.controls.current(w) else { return false; };
        if name == "scroll-field" {
            let Some(id) = self.controls.index(w) else { return false; };
            let (field, settings) = Field::at(id);
            if self.scroller.active_menu() == Some((field, settings)) {
                match key {
                    "tab" => {
                        self.close_scroll_menu(cx);
                        return false;
                    }
                    "escape" | "f4" => self.close_scroll_menu(cx),
                    "up" if alt => self.close_scroll_menu(cx),
                    // GPUI activates the field on key-up.
                    "enter" | "space" => {}
                    _ => if let Some(menu) = &mut self.scroller.menu {
                        menu.navigate(key, w, cx);
                        cx.notify();
                    },
                }
                return true;
            }
            if matches!(key, "up" | "down" | "f4") {
                if !event.is_held { self.toggle_scroll_menu(field, settings, w, cx); }
                return true;
            }
            if let Some(prefix) = self.scroller.search.typed(event, w, cx) {
                let choices = field.choices(settings);
                let selected = field.selected(&self.prefs);
                if let Some(i) = prefix.find(choices.len(), Some(selected), |i| &choices[i]) && i != selected {
                    self.action(input::Action::ScrollSet(field, i), w, cx);
                }
                return true;
            }
            return false;
        }
        if alt || name != "scroll-amount-range" { return false; }
        let field = Field::Keyboard;
        let current = field.selected(&self.prefs);
        let last = 18;
        let next = match key {
            "home" => 0,
            "end" => last,
            "pageup" => (current + 2).min(last),
            "pagedown" => current.saturating_sub(2),
            "right" | "up" => (current + 1).min(last),
            "left" | "down" => current.saturating_sub(1),
            _ => return false,
        };
        if next != current {
            field.change(next, &mut self.prefs);
            self.save();
        }
        cx.notify();
        true
    }

    pub(super) fn amount_at(&self, x: f32) -> usize {
        // The caption beside the track changes width with the viewer language.
        let Some(bounds) = self.controls.bounds("scroll-amount-range") else {
            return Field::Keyboard.selected(&self.prefs);
        };
        let start = f32::from(bounds.left()) + 7.5;
        let travel = (f32::from(bounds.size.width) - 15.).max(1.);
        (18. * ((x - start) / travel).clamp(0., 1.)).round() as usize
    }

    pub(super) fn preview_amount(&mut self, x: f32, cx: &mut Context<Self>) {
        self.drag = Some(Drag::ScrollAmount(self.amount_at(x)));
        cx.notify();
    }

    pub(super) fn scrolling(&self) -> bool {
        self.prefs.mode==Flow::Scroll || (self.prefs.mode==Flow::Auto && self.facing.decided==Some(true))
    }

    pub(super) fn scroll_padding(&self) -> f32 {
        if self.session.kind == "comic" { 8. + self.facing.leading } else if self.session.reflowable() { 0. } else { 18. }
    }

    // Comic scroll wrappers overlap by one pixel. Painting and the index used
    // for seeking must advance by the same distance, even across many pages.
    fn scroll_overlap(&self, page: usize) -> f32 {
        if self.session.kind == "comic" && page + 1 < self.count() { 1. } else { 0. }
    }

    pub(super) fn scroll_step(&self, page: usize, height: f32) -> f32 {
        (height - self.scroll_overlap(page)).max(1.)
    }

    // Store the page containing scrollTop and its local fraction as a pair.
    // The label can be on either side of that page. Clamping its fraction
    // alone would shift the text when reopening, resizing or following a link.
    pub(super) fn scroll_checkpoint(&self) -> (usize, f32) {
        if !self.scrolling() || self.scroller.offsets.is_empty() { return (self.page, 0.); }
        let (page, local) = self.scroller.locate(self.scroll_position());
        let Some(span) = self.scroller.offsets.get(page..page + 2) else { return (self.page, 0.); };
        let height = (span[1] - span[0]) as f32 + self.scroll_overlap(page);
        (page, (local / height.max(1.)).min(1.))
    }

    pub(super) fn scroll_tray_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // Only the end padding changes. Preserve the active scroll, its clock
        // and any text being read. If the last pixels no longer exist, clamp
        // the position without resetting the horizontal pan or page cache.
        let limit = self.scroll_limit();
        if let Some(target) = &mut self.scroller.target { *target = target.min(limit); }
        if self.scroll_position() > limit { self.write_scroll(limit, w, cx); }
        self.follow_tray();
        self.save();
    }

    pub(super) fn resize_scroll_for_toolbar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.reflowable() {
            let running = self.scroller.auto;
            self.relayout(w, cx);
            // Keep the intent while the worker rebuilds the text pages. The
            // new clock starts after the reading position has been restored.
            if running {
                if self.reflowing { self.scroller.auto = true; }
                else { self.auto_scroll(cx); }
            }
        } else {
            // A fixed-page scroll container keeps scrollTop when the toolbar
            // changes height. Retaining a page fraction would move every row.
            let y = self.scroll_position();
            self.cancel_motion(w, cx);
            self.build_offsets();
            self.write_scroll(y, w, cx);
            self.follow_tray();
            self.save();
        }
    }

    pub(super) fn index_scroll(&mut self) {
        self.scroller.stop();
        self.scroller.menu = None;
        self.build_offsets();
    }

    fn build_offsets(&mut self) {
        self.size_strip();
        self.scroller.offsets.clear();
        self.scroller.pdf_extent = 0.;
        if !self.scrolling() || self.count() == 0 || self.reflowing { return; }
        self.scroller.offsets.reserve(self.count() + 1);
        let mut top = 0.;
        for i in 0..self.count() {
            self.scroller.offsets.push(top);
            let height = self.page_size(i).h;
            top += f64::from(self.scroll_step(i, height));
            if self.session.kind == "pdf" {
                // The 1.22x ambient canvas extends each page by 11% on both
                // ends, even at zero opacity. A tall penultimate page can
                // extend beyond the last page of a mixed-size PDF.
                let edge = top + (f64::from(height) * 0.11).round();
                self.scroller.pdf_extent = self.scroller.pdf_extent.max(edge);
            }
        }
        self.scroller.offsets.push(top);
    }

    pub(super) fn update_scroll_metrics(&mut self, (page, fraction): (usize, f32)) {
        let old = self.scroll_position();
        self.build_offsets();
        self.page = page;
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

    fn reading_position(&self, absolute: f64) -> (usize, f32) {
        let pdf = self.session.kind == "pdf";
        let probe = if pdf {
            (self.scroll_viewport().h * 0.28).clamp(80., 220.) - self.scroll_padding()
        } else {
            // The archived viewer finds the first element with bottom > 48
            // in window coordinates. Its bounds exclude the chapter margin
            // and include the one-pixel overlap of adjacent comic pages.
            let margin = if self.session.reflowable() && self.layout.scroll.is_some() {
                self.layout.typography.map_or(0., |t| t.paragraph / t.unit)
            } else { 0. };
            48. - self.top() - self.scroll_padding() + margin - self.scroll_overlap(0)
        };
        self.scroller.reading_position(absolute, probe, pdf)
    }

    pub(super) fn scroll_origin(&self) -> (usize, f32) {
        if self.scroll < 0. { self.scroller.locate(self.scroll_position()) } else { (self.page, self.scroll) }
    }

    pub(super) fn align_section(&mut self, previous: f64) {
        if !self.scrolling() || self.page >= self.count() { return; }
        // A thumbnail aligns the element's top edge, not the start of its
        // containing article. PDF pages have an 8px scroll-margin-top.
        let inset = match self.session.kind {
            "pdf" => self.scroll_padding() - 8.,
            "comic" if self.page > 0 => self.scroll_padding(),
            _ if self.page == 0 && self.layout.scroll.is_some() && self.layout.optimized =>
                self.layout.pad_y * self.prefs.zoom as f32 / 100.,
            _ => 0.,
        };
        let top = self.scroller.position(self.page, 0.);
        let target = (top + f64::from(inset)).round().clamp(0., self.scroll_limit());
        if (target - previous).abs() < 0.001 {
            // No new scroll event follows a repeated click. Keep the
            // explicitly selected thumbnail even at a clamped boundary.
            self.scroll = (target - top) as f32;
        } else {
            (self.page, self.scroll) = self.reading_position(target);
        }
    }

    pub(super) fn restore_scroll(&mut self, fraction: f32) {
        if !self.scrolling() || self.page >= self.count() || self.reflowing { return; }
        let local = fraction.min(1.) * self.page_size(self.page).h;
        let absolute = self.scroller.position(self.page, local).clamp(0., self.scroll_limit());
        (self.page, self.scroll) = self.reading_position(absolute);
    }

    pub(super) fn scroll_position(&self) -> f64 {
        self.scroller.position(self.page, self.scroll)
    }

    pub(super) fn scroll_limit(&self) -> f64 {
        let length = self.scroller.offsets.last().copied().unwrap_or(0.);
        if self.session.kind == "pdf" {
            // The absolutely positioned page layer scrolls past the tray's
            // padding. Opening or closing the tray leaves its limit intact.
            return (self.scroller.pdf_extent + f64::from(self.scroll_padding() - self.scroll_viewport().h)).max(0.);
        }
        let bottom = if self.session.kind == "comic" { 24. } else { 0. };
        let tray_gap = if self.prefs.tray { 8. } else { 0. };
        (length + (self.scroll_padding() + bottom + tray_gap - self.stage().h) as f64).max(0.)
    }

    pub(super) fn scroll_percent(&self) -> f32 {
        (self.scroll_position() / self.scroll_limit().max(1.)).clamp(0., 1.) as f32
    }

    pub(super) fn thumb(&self) -> (f32, f32) {
        document_thumb(self.scroll_viewport().h, self.scroll_limit(), self.scroll_percent())
    }

    pub(super) fn press_track(&mut self, y: f32, w: &mut Window, cx: &mut Context<Self>) {
        let (top, height) = self.thumb();
        self.scroller.stop();
        if (top..=top + height).contains(&y) {
            self.drag = Some(Drag::Thumb(y - top));
        } else {
            // A track press pages toward the pointer. The keyboard scroll
            // preference only changes Page Up / Down and the arrow keys.
            let step = (self.scroll_viewport().h * 0.875).floor();
            let delta = if y < top { -step } else { step };
            self.write_scroll(self.scroll_position() + f64::from(delta), w, cx);
        }
        cx.notify();
    }

    pub(super) fn drag_thumb(&mut self, y: f32, grab: f32, w: &mut Window, cx: &mut Context<Self>) {
        let travel = (self.scroll_viewport().h - self.thumb().1).max(1.);
        let ratio = ((y - grab) / travel).clamp(0., 1.);
        self.scroller.stop();
        self.write_scroll(ratio as f64 * self.scroll_limit(), w, cx);
        self.drag = Some(Drag::Thumb(grab));
        cx.notify();
    }

    fn write_scroll(&mut self, value: f64, w: &mut Window, cx: &mut Context<Self>) {
        if self.count() == 0 || self.reflowing { return; }
        self.facing.deferred=None;
        let previous = self.page;
        (self.page, self.scroll) = self.reading_position(value.clamp(0., self.scroll_limit()));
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
        let step = self.scroll_viewport().h * self.prefs.keyboard.clamp(10, 100) as f32 / 100.;
        let delta = direction.signum() as f32 * step;
        let distance = if self.prefs.smooth && !self.reduce(cx) { delta } else {
            let from = self.scroll_position();
            ((from + f64::from(delta)).floor() - from) as f32
        };
        self.move_scroll(distance, w, cx);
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
        let velocity = self.scroll_viewport().h as f64 / SPEEDS[Field::Seconds.selected(&self.prefs)] as f64;
        let next = self.scroller.tick(self.scroll_position(), self.scroll_limit(), velocity, self.reduce(cx), Instant::now());
        self.write_scroll(next, w, cx);
        if self.scroller.previous.is_some() { w.request_animation_frame(); }
    }

    fn scroll_anchor(&self, y: f32) -> (usize, f32) {
        let point = self.scroll_position() + f64::from(y - self.scroll_padding());
        let (index, inside) = self.scroller.locate(point);
        (index, inside / self.page_size(index).h.max(1.))
    }

    fn restore_anchor(&mut self, (index, fraction): (usize, f32), y: f32, w: &mut Window, cx: &mut Context<Self>) {
        self.facing.leading = 0.;
        let top = self.scroller.position(index, fraction * self.page_size(index).h);
        let offset = top - f64::from(y - self.scroll_padding());
        if self.strip_width().is_some() && offset < 0. {
            self.facing.leading = -offset as f32;
        }
        self.write_scroll(offset, w, cx);
    }

    pub(super) fn resize_layout(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // The window already has its new height. The strip still has the old
        // page sizes, so sample its center before recalculating the offsets.
        let y = self.scroll_viewport().h * 0.5;
        let anchor = (self.strip_width().is_some() && !self.facing.manual && !self.reflowing
            && self.facing.deferred.is_none() && self.count() > 0).then(|| self.scroll_anchor(y));
        self.relayout(w, cx);
        if let Some(anchor) = anchor { self.restore_anchor(anchor, y, w, cx); }
    }

    pub(super) fn step_zoom(&mut self, delta: i32, pointer: Option<(f32, f32)>, w: &mut Window, cx: &mut Context<Self>) {
        let step = if self.session.kind == "comic" { delta / 2 } else { delta };
        let next = (self.current_zoom() + f64::from(step)).clamp(10., 500.);
        self.change_zoom(next, pointer, w, cx);
    }

    pub(super) fn change_zoom(&mut self, next: impl Into<f64>, pointer: Option<(f32, f32)>, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.current_zoom();
        let next = (next.into() * 100.).round() / 100.;
        let apply = |s: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            s.facing.manual = s.session.kind == "comic";
            s.facing.leading = 0.;
            s.prefs.zoom = next;
            s.relayout(w, cx);
        };
        if self.session.reflowable() || self.reflowing || self.count()==0 {
            apply(self, w, cx);
            return;
        }
        let places = self.places(self.page);
        let area = if self.scrolling() && self.session.kind == "comic" { self.scroll_viewport() } else { self.stage() };
        // A flipbook zooms as one spread, even on the empty side of a cover.
        let book = self.pdf_flipbook().then(|| self.flipbook_bounds());
        let (x, y) = zoom_anchor(area, current, next, pointer, |x, y| {
            book.map_or_else(|| places.iter().any(|p| p.rect.contains(x, y)), |r| r.contains(x, y))
        });
        let row = places.into_iter().find(|p| p.rect.contains(x, y));
        let local = self.scrolling().then(|| self.scroll_anchor(y));
        apply(self, w, cx);
        if let Some(anchor) = local { self.restore_anchor(anchor, y, w, cx); }
        let frames = if let Some(frame) = book {
            Some((frame, self.flipbook_bounds()))
        } else {
            row.and_then(|before| self.places(self.page).into_iter().find(|p| p.index == before.index)
                .map(|after| (before.rect, after.rect)))
        };
        if let Some((before, after)) = frames {
            let dx = x - after.x - (x - before.x) * after.w / before.w;
            let dy = if local.is_some() { 0. } else { y - after.y - (y - before.y) * after.h / before.h };
            self.pan_by(dx, dy);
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

fn zoom_anchor(stage: Size, current: f64, next: f64, pointer: Option<(f32, f32)>, on_page: impl Fn(f32, f32) -> bool) -> (f32, f32) {
    if current >= 100. && next >= 100. && let Some((x, y)) = pointer && on_page(x, y) {
        return (x, y);
    }
    (stage.w * 0.5, stage.h * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_thumb_uses_the_full_viewport_and_includes_its_transparent_border() {
        assert_eq!(document_thumb(849., 2206.25, 0.), (0., 236.));
        assert_eq!(document_thumb(849., 4201., 0.5), (353., 143.));
        assert_eq!(document_thumb(467., 3110.375, 1.), (406., 61.));
        assert_eq!(document_thumb(432., 3214., 0.), (0., 51.));
        assert_eq!(document_thumb(432., 0., 0.), (0., 432.));
    }

    #[test]
    fn zoom_keeps_the_pointer_on_the_page_or_falls_back_to_the_center() {
        let stage = Size { w: 900., h: 800. };
        let on_page = |x, y| x > 20. && y > 30.;
        let center = (450., 400.);
        let point = Some((200., 110.));
        assert_eq!(zoom_anchor(stage, 100., 110., point, on_page), (200., 110.));
        assert_eq!(zoom_anchor(stage, 100., 90., point, on_page), center);
        assert_eq!(zoom_anchor(stage, 95., 100., point, on_page), center);
        assert_eq!(zoom_anchor(stage, 105., 110., Some((18., 333.)), on_page), center);
        assert_eq!(zoom_anchor(stage, 105., 110., None, on_page), center);
    }

    #[test]
    fn number_arrows_choose_the_adjacent_step_and_leave_outward_values_alone() {
        for (draft, up, down) in [
            ("", Some(10), Some(10)), ("84", Some(85), Some(80)), ("72", Some(75), Some(70)),
            ("27.5", Some(30), Some(25)), ("15", Some(20), Some(10)),
            ("8", Some(10), None), ("10", Some(15), None),
            ("100", None, Some(95)), ("105", None, Some(100)),
        ] {
            assert_eq!(step_percent(draft, true), up);
            assert_eq!(step_percent(draft, false), down);
        }
    }

    #[test]
    fn keyboard_amount_snaps_on_commit_and_ignores_empty_or_invalid_text() {
        for (text, expected) in [("8", 10), ("72", 70), ("72.5", 75), ("1000", 100), (" 85 ", 85)] {
            assert_eq!(keyboard_percent(text), Some(expected));
        }
        for text in ["", " ", "NaN", "inf", "eight"] {
            assert_eq!(keyboard_percent(text), None);
        }
    }

    #[test]
    fn tall_index_skips_to_correct_page_and_preserves_subpixel_precision() {
        let s = State { offsets: vec![0., 770., 1480., 94_345_600., 94_346_100.], ..State::default() };
        assert_eq!(s.locate(0.), (0, 0.));
        assert_eq!(s.locate(770.), (1, 0.));
        assert_eq!(s.locate(s.position(3, 1.25)), (3, 1.25));
    }

    #[test]
    fn pdf_probe_advances_the_label_without_losing_the_top_of_the_viewport() {
        let s = State { offsets: vec![0., 769., 1538., 2307.], ..State::default() };
        assert_eq!(s.reading_position(567., 202., true), (0, 567.));
        assert_eq!(s.reading_position(568., 202., true), (1, -201.));
        let (page, local) = s.reading_position(721., 202., true);
        assert_eq!((page, local), (1, -48.));
        assert_eq!(s.locate(s.position(page, local)), (0, 721.));
        assert_eq!(s.reading_position(1442., 202., true), (2, -96.));
        assert_eq!(s.reading_position(721., 0., false), (0, 721.));
    }

    #[test]
    fn chapter_label_can_lead_or_trail_the_page_at_the_viewport_origin() {
        let s = State { offsets: vec![0., 736.8125, 1437.625], ..State::default() };
        for (top, probe, page) in [(711., 25., 0), (712., 25., 1), (753., -17., 0), (754., -17., 1)] {
            let (label, offset) = s.reading_position(top, probe, false);
            assert_eq!(label, page);
            assert_eq!(s.position(label, offset), top);
        }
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

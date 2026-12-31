//! Wrap clusters as units. The paper layout and the popovers use the same
//! coordinates as the toolbar, including when it is revealed on hover.
use super::*;

pub(super) const ZOOM: usize = 3;
// The native thumb paints a 15px circle inside a 16px input thumb.
pub(super) const ZOOM_INSET: f32 = 1. + 12. + 8.;
pub(super) const MARKS: usize = 10;

#[derive(Clone, Copy, Default)]
pub(super) struct Slot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

pub(super) struct Toolbar {
    pub slots: [Slot; 14],
    pub height: f32,
    pub title_start: f32,
    pub title_end: f32,
    pub button: f32,
    pub gap: f32,
}

impl Toolbar {
    pub fn new(width: f32, document: bool, fit: bool, comic: bool) -> Self {
        let wrap = width < 1120.;
        let gap = if wrap { 0. } else { 1. };
        let between = if wrap { 5. } else { 6. };
        let row_gap = if width > 1320. || (720. < width && width <= 900.) { 8. } else { 6. };
        let title_gap = if width > 1320. { 12. } else if width <= 720. { 6. } else { 8. };
        let button = if width <= 720. { 28. } else { 30. };
        let cluster = |n: f32| 6. + n * button + (n - 1.) * gap;
        let lone = button + 2.;
        let cover = if width <= 720. { 60. } else if width <= 900. { 64. } else { 70. };
        let widths = [
            cluster(2.), cluster(4.), if fit { cluster(4.) } else { 0. }, 95., cluster(4.),
            if document { 50. } else { 0. }, if comic { lone } else { 0. }, lone,
            if comic { cover } else { 0. },
            if comic { 0. } else { lone }, lone, lone, lone, lone,
        ];
        let mut slots = [Slot::default(); 14];
        let mut start = 0;
        let mut used = 0.;
        let mut y = if wrap { 43. + row_gap } else { 8. };
        let available = (width - 28.).max(0.);
        for (i, w) in widths.into_iter().enumerate() {
            if w == 0. { continue; }
            if wrap && used != 0. && used + between + w > available {
                for slot in &mut slots[start..i] { slot.x += (width - used) * 0.5; }
                y += 34. + between;
                start = i;
                used = 0.;
            }
            if used != 0. { used += between; }
            slots[i] = Slot { x: used, y, w };
            used += w;
        }
        let left = if wrap { (width - used) * 0.5 } else { width - 14. - used };
        // The five bordered clusters are 34px tall. A final row containing
        // only standalone buttons is 30px, centered in the same 34px slots.
        let short = start >= 5;
        for slot in &mut slots[start..] {
            slot.x += left;
            if short { slot.y -= 2.; }
        }
        let title_end = if wrap { width - 14. } else { left - title_gap };
        let height = if !wrap { 51. } else if short { y + 38. } else { y + 42. };
        Self { slots, height, title_start: 50. + title_gap, title_end, button, gap }
    }
}

pub(super) struct ChromeMotion {
    pub(super) buttons: controls::ButtonMotion,
    pub(super) menus: menus::Menus,
    pub(super) last_navigation: Panel,
    pub(super) panel_trigger: Option<&'static str>,
    pub(super) last_side: Panel,
    pub(super) hide_after: Option<Instant>,
    pub(super) slide: Visibility,
    pub(super) opacity: Visibility,
    pub(super) side: Visibility,
    pub(super) settings_slide: Visibility,
    pub(super) lookup: Visibility,
    pub(super) tray: Option<(Visibility, Visibility)>,
}

impl Default for ChromeMotion {
    fn default() -> Self {
        Self {
            buttons: controls::ButtonMotion::default(),
            menus: menus::Menus::default(), tray: None,
            last_navigation: Panel::Contents, panel_trigger: None, last_side: Panel::None, hide_after: None,
            slide: Visibility::new(true), opacity: Visibility::new(true), side: Visibility::new(false), settings_slide: Visibility::new(false), lookup: Visibility::new(false),
        }
    }
}

impl Panel {
    pub(super) fn navigation(self) -> bool {
        matches!(self, Self::Contents | Self::Highlights | Self::Find | Self::Bookmarks)
    }
}

fn zoom_level(x: f32, span: f32, comic: bool) -> i32 {
    let step = if comic { 5 } else { 10 };
    let ratio = (x / span.max(1.)).clamp(0., 1.);
    10 + (ratio * 490. / step as f32).round() as i32 * step
}

impl Reader {
    pub(super) fn reversed_arrows(&self) -> bool {
        self.tray_rtl() && !self.prefs.arrows_ltr
    }

    pub(super) fn zoom_origin(&self) -> (f32, f32) {
        let slot = self.tool_layout().slots[ZOOM];
        ((slot.x + slot.w - 323.).clamp(8., (self.viewport.w - 328.).max(8.)), slot.y + 37.)
    }

    pub(super) fn zoom_track(&self, w: &Window) -> (f32, f32) {
        // Use the fractional button advance before GPUI rounds element bounds.
        // A rounded track can shift a comic zoom level by a full five percent.
        let (x, _) = self.zoom_origin();
        let reset = 18. + f32::from(view::zoom_reset_label(w).width);
        let start = 7. + 48. + 8.;
        let width = 320. - start - 8. - reset - 7.;
        (x + start + ZOOM_INSET, width - 2. * ZOOM_INSET)
    }

    pub(super) fn start_zoom(&mut self, x: f32, w: &mut Window, cx: &mut Context<Self>) {
        let (start, width) = self.zoom_track(w);
        self.controls.focus("zoom-range", w, cx);
        let center = start + width * (self.current_zoom() as f32 - 10.) / 490.;
        let grab = ((x - center).abs() <= position_bar::KNOB_RADIUS).then_some(x);
        if grab.is_none() { self.set_zoom_at(x, w, cx); }
        self.drag = Some(Drag::Zoom(grab));
        cx.notify();
    }

    pub(super) fn set_zoom_at(&mut self, x: f32, w: &mut Window, cx: &mut Context<Self>) {
        let (start, width) = self.zoom_track(w);
        let value = zoom_level(x - start, width, self.session.kind == "comic");
        if f64::from(value) != self.prefs.zoom || self.strip_width().is_some() && !self.facing.manual {
            self.change_zoom(value, None, w, cx);
        }
    }

    pub(super) fn zoom_wheel(&mut self, e: &gpui::ScrollEvent, w: &mut Window, cx: &mut Context<Self>) {
        let y = e.delta.pixel_delta(px(42.)).y;
        if y != px(0.) {
            self.action(input::Action::Zoom(if y > px(0.) { 10 } else { -10 }), w, cx);
        }
        cx.stop_propagation();
    }

    pub(super) fn hover_toolbar(&mut self, y: f32, cx: &mut Context<Self>) {
        if self.toolbar || self.voice.open { return; }
        if self.drag.is_none() && y <= if self.peek { self.tool_layout().height + 1. } else { 18. } {
            self.chrome_motion.hide_after = None;
            if !self.peek {
                self.peek = true;
                cx.notify();
            }
        } else if self.peek && self.chrome_motion.hide_after.is_none() {
            let delay = Duration::from_millis(900);
            let until = Instant::now() + delay;
            self.chrome_motion.hide_after = Some(until);
            cx.spawn(async move |reader, cx| {
                cx.background_executor().timer(delay).await;
                let _ = reader.update(cx, |s, cx| {
                    if s.chrome_motion.hide_after == Some(until) {
                        s.chrome_motion.hide_after = None;
                        s.peek = false;
                        cx.notify();
                    }
                });
            }).detach();
        }
    }

    pub(super) fn tool_layout(&self) -> Toolbar {
        Toolbar::new(self.viewport.w, self.session.reflowable(), self.has_fit_choices(), self.session.kind == "comic")
    }
}

#[cfg(test)]
mod tests {
    use super::{Toolbar, zoom_level};

    #[test]
    fn zoom_uses_the_same_steps_as_the_wheel_and_the_full_legacy_range() {
        for comic in [true, false] {
            assert_eq!(zoom_level(-10., 186., comic), 10);
            assert_eq!(zoom_level(350., 186., comic), 500);
            assert_eq!(zoom_level(186. * 90. / 490., 186., comic), 100);
        }
        assert_eq!(zoom_level(93., 186., true), 255);
        assert_eq!(zoom_level(93., 186., false), 260);
    }

    #[test]
    fn widths_wrap_without_removing_actions_or_overlapping_the_title() {
        let wide = Toolbar::new(1280., false, true, false);
        assert_eq!((wide.height, wide.title_start, wide.title_end, wide.slots[0].x), (51., 58., 457., 465.));
        let comic = Toolbar::new(1280., false, true, true);
        assert_eq!(comic.slots[9].w, 0.);
        assert_eq!(comic.slots[0].x, 389.);
        assert_eq!(comic.slots[super::MARKS].x, wide.slots[super::MARKS].x);
        let compact = Toolbar::new(826., false, true, true);
        assert_eq!((compact.height, compact.slots[0].x, compact.slots[8].w), (128., 25., 64.));
        assert_eq!((compact.slots[12].x, compact.slots[12].y), (378.5, 88.));
        let narrow = Toolbar::new(960., false, true, false);
        assert_eq!((narrow.height, narrow.slots[0].x, narrow.slots[0].y), (91., 89.5, 49.));
        for (doc, fit, comic) in [(false,true,true), (false,true,false), (true,true,false), (true,false,false)] {
            let expected = Toolbar::new(1440., doc, fit, comic).slots.map(|s| s.w > 0.);
            for width in [440., 620., 720., 760., 820., 900., 960., 1119., 1120., 1440.] {
                let bar = Toolbar::new(width, doc, fit, comic);
                assert_eq!(bar.slots.map(|s| s.w > 0.), expected);
                assert!(bar.title_end > bar.title_start);
                for s in bar.slots.iter().filter(|s| s.w > 0.) {
                    assert!(s.x >= 14. && s.x + s.w <= width - 14. && s.y + 34. <= bar.height);
                    assert!(s.y >= 43. || s.x >= bar.title_end);
                }
            }
        }
    }
}

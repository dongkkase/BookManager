use super::*;

type Layer<T> = Option<(T, MenuMotion)>;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Dropdown { Paper, Typeface }

#[derive(Default)]
pub(super) struct Menus {
    panel: Layer<Panel>,
    submenu: Layer<Lookup>,
    comic: Layer<(usize, f32, f32)>,
    dropdown: Layer<Dropdown>,
}

fn advance<T: Copy + PartialEq>(layer: &mut Layer<T>, next: Option<T>, now: Instant, reduced: bool) {
    if let Some(key) = next && (reduced || !layer.as_ref().is_some_and(|(old, _)| *old == key)) {
        *layer = Some((key, MenuMotion::new(now, !reduced)));
    } else if let Some((_, motion)) = layer {
        motion.advance(next.is_some(), now);
        if motion.closing && (reduced || !motion.running()) { *layer = None; }
    }
}

impl Menus {
    pub(super) fn running(&self) -> bool {
        self.panel.as_ref().is_some_and(|v| v.1.running()) ||
            self.submenu.as_ref().is_some_and(|v| v.1.running()) ||
            self.comic.as_ref().is_some_and(|v| v.1.running()) ||
            self.dropdown.as_ref().is_some_and(|v| v.1.running())
    }

    pub(super) fn frame(&self) -> MenuFrame {
        self.panel.as_ref().map_or(MenuFrame::OPEN, |v| v.1.frame)
    }

    pub(super) fn closing(&self) -> Option<Panel> {
        self.panel.as_ref().filter(|v| v.1.closing).map(|v| v.0)
    }

    pub(super) fn submenu(&self) -> Option<(Lookup, MenuFrame)> {
        self.submenu.as_ref().map(|v| (v.0, v.1.frame))
    }

    pub(super) fn comic(&self) -> Option<((usize, f32, f32), MenuFrame)> {
        self.comic.as_ref().map(|v| (v.0, v.1.frame))
    }

    pub(super) fn dropdown(&self, kind: Dropdown) -> Option<MenuFrame> {
        self.dropdown.as_ref().filter(|(which, _)| *which == kind).map(|(_, motion)| motion.frame)
    }

    pub(super) fn sync(&mut self, panel: Panel, comic: Option<(usize, f32, f32)>, dropdown: Option<Dropdown>, reduced: bool, w: &mut Window) {
        let now = Instant::now();
        let parent = match panel {
            Panel::Selection(Lookup::Menu | Lookup::Search | Lookup::Dictionary | Lookup::Translation) =>
                Some(Panel::Selection(Lookup::Menu)),
            Panel::BookmarkMenu | Panel::Zoom | Panel::Speech => Some(panel),
            _ => None,
        };
        let submenu = match panel {
            Panel::Selection(level @ (Lookup::Search | Lookup::Dictionary | Lookup::Translation)) => Some(level),
            _ => None,
        };
        if panel != Panel::None && !panel.side() && parent.is_none() { self.panel = None; }
        if parent != Some(Panel::Selection(Lookup::Menu)) { self.submenu = None; }
        advance(&mut self.panel, parent, now, reduced);
        advance(&mut self.submenu, submenu, now, reduced);
        // Retargeting an open menu moves the same surface without replaying its entrance.
        if let (Some((shown, motion)), Some(next)) = (&mut self.comic, comic) && !motion.closing {
            *shown = next;
        }
        advance(&mut self.comic, comic, now, reduced);
        if panel == Panel::Settings { advance(&mut self.dropdown, dropdown, now, reduced); }
        else { self.dropdown = None; }
        if self.running() { w.request_animation_frame(); }
    }
}

#[cfg(test)]
mod tests {
    use super::{Lookup, advance};
    use std::time::{Duration, Instant};

    #[test]
    fn dismissing_an_open_submenu_does_not_keep_a_target_in_reduced_motion() {
        let now = Instant::now();
        let mut layer = None;
        advance(&mut layer, Some(Lookup::Search), now, false);
        advance(&mut layer, Some(Lookup::Search), now + Duration::from_millis(180), false);
        assert_eq!(layer.as_ref().unwrap().1.frame.alpha, 1.);
        advance(&mut layer, None, now + Duration::from_millis(190), false);
        assert!(layer.as_ref().unwrap().1.closing);
        advance(&mut layer, None, now + Duration::from_millis(195), true);
        assert!(layer.is_none());
    }
}

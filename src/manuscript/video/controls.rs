use super::*;
use crate::style::Visibility;
use std::cell::{Cell, RefCell};

pub(in crate::manuscript) struct Controls {
    pub(in crate::manuscript) buttons: [FocusHandle; 2],
    row: Cell<usize>,
    hover: RefCell<Vec<(Hit, Visibility)>>,
}

#[derive(Default)]
pub(in crate::manuscript) struct Feedback {
    pub(super) focus: Option<bool>,
    pub(super) hover: [f32; 2],
}

impl Controls {
    pub(in crate::manuscript) fn new(buttons: [FocusHandle; 2]) -> Self {
        Self { buttons, row: Cell::new(0), hover: RefCell::default() }
    }
}

impl Manuscript {
    pub(crate) fn focused_video(&self, w: &Window) -> Option<(usize, bool)> {
        let keys = &self.navigation.as_ref()?.video;
        let index = keys.buttons.iter().position(|button| button.is_focused(w))?;
        Some((keys.row.get(), index == 1))
    }

    pub(in crate::manuscript) fn video_feedback(&self, at: usize, w: &mut Window, cx: &App) -> Feedback {
        let Some(nav) = &self.navigation else { return Feedback::default(); };
        let focus = self.focused_video(w).filter(|(i, _)| *i == at && w.last_input_was_keyboard()).map(|(_, open)| open);
        let mut hover = [0.; 2];
        let mut fades = nav.video.hover.borrow_mut();
        if let Some(hit) = self.over_video.filter(|hit| hit.at == at)
            && !fades.iter().any(|(key, _)| *key == hit) {
            fades.push((hit, Visibility::default()));
        }
        if !fades.is_empty() {
            let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
            fades.retain_mut(|(key, fade)| {
                let active = Some(*key) == self.over_video;
                let amount = fade.ease_out(active, 300., reduced, w);
                if key.at == at { hover[usize::from(key.open)] = amount; }
                active || fade.running()
            });
        }
        Feedback { focus, hover }
    }

    pub(in crate::manuscript) fn focus_video_button(&self, hit: Hit, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(nav) = &self.navigation {
            nav.video.row.set(hit.at);
            nav.video.buttons[usize::from(hit.open)].focus(w, cx);
        }
    }

    pub(crate) fn movie_selected(&self) -> bool {
        self.layout.selected_movie(&self.range()).is_some()
    }

    pub(crate) fn video_tab(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(page) = &self.page else { return false; };
        if self.navigation.is_none() { return false; }
        if page.videos.is_empty() || !self.tools_available() { return false; }
        let first_open = !cfg!(any(windows, target_os = "macos"));
        let (at, open) = if let Some((at, open)) = self.focused_video(w) {
            let Ok(index) = page.videos.binary_search(&at) else { return false; };
            if !reverse && !open { (at, true) }
            else if reverse && open && !first_open { (at, false) }
            else if reverse && index > 0 { (page.videos[index - 1], true) }
            else if !reverse && index + 1 < page.videos.len() { (page.videos[index + 1], first_open) }
            else if reverse {
                self.focus.focus(w, cx);
                cx.notify();
                return true;
            } else if self.sheet.as_ref().is_some_and(|s| s.has_next()) {
                self.focus_boundary(true, w, cx);
                return true;
            } else { return false; }
        } else if reverse && self.focused_boundary(w) == Some(true) {
            (*page.videos.last().unwrap(), true)
        } else if !reverse && self.focus.is_focused(w)
            && self.movie_selected() {
            (page.videos[0], first_open)
        } else { return false; };
        self.focus_video_button(Hit { at, open }, w, cx);
        let rect = self.layout.movies().find_map(|(range, area, v)| {
            if range.start != at { return None; }
            let button = if open { v.buttons.last()? } else { v.buttons.first()? };
            Some((area, button.1))
        });
        if let Some((area, button)) = rect {
            let view = self.layout.bounds;
            if area.top() + button.top() < view.top() || area.top() + button.bottom() > view.bottom() {
                self.jump = Jump::Position(at, view.size.height * 0.5 - button.center().y);
            }
        } else {
            self.jump = Jump::Position(at, px(8.));
        }
        cx.notify();
        true
    }
}

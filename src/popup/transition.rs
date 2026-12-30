//! The disappearing surface has no focus handles or actions. When the route,
//! selection source or catalog changes, discard it before reading any row IDs.
use super::*;
use std::{cell::Cell, rc::Rc};

struct Surface {
    menu: Menu,
    motion: MenuMotion,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    width: f32,
    scroll: ScrollHandle,
    source: (Route, u64, i64),
}

impl Surface {
    fn safe_to_close(&self, lib: &Library) -> bool {
        match self.menu {
            Menu::Root(id) | Menu::FolderContext(id, _) | Menu::RootLists(id) | Menu::RootTools(id)
            | Menu::AddTo(Entry::Folder(id), _) | Menu::SendTo(Entry::Folder(id), _) => id < lib.folders.len(),
            Menu::Context(id) | Menu::DetailActions(id) | Menu::AddTo(Entry::Book(id), _)
            | Menu::SendTo(Entry::Book(id), _) => id < lib.books.len(),
            Menu::Collection(id) => id < lib.collections.len(),
            Menu::Section | Menu::LibraryDisplay | Menu::OrgFolders | Menu::OrgRules | Menu::ArchivePattern => true,
            menu => menu.browse_dropdown() && !matches!(menu, Menu::LayoutChoice(_)),
        }
    }

    fn advance(slot: &mut Option<Self>, menu: Menu, source: (Route, u64, i64), now: Instant, lib: &Library) {
        if menu == Menu::None {
            if let Some(surface) = slot && surface.source == source && surface.safe_to_close(lib) {
                surface.motion.advance(false, now);
                if !surface.motion.running() { *slot = None; }
            } else { *slot = None; }
        } else if !menu.surface() {
            *slot = None;
        } else if let Some(surface) = slot && surface.menu == menu {
            surface.motion.advance(true, now);
            surface.source = source;
        } else {
            *slot = Some(Self {
                menu, source, motion: MenuMotion::new(now, true), width: 0., bounds: Rc::default(),
                scroll: ScrollHandle::new(),
            });
        }
    }
}

#[derive(Default)]
pub(crate) struct Transition {
    main: Option<Surface>,
    flyout: Option<Surface>,
}

impl Transition {
    pub(crate) fn running(&self) -> bool {
        self.main.iter().chain(&self.flyout).any(|surface| surface.motion.running())
    }

    pub(crate) fn closing_offset(&self) -> Pixels {
        self.main.as_ref().filter(|s| s.motion.closing).map_or(px(0.), |s| s.scroll.offset().y)
    }

    pub(super) fn track(&mut self, menu: Menu, width: f32, scroll: &ScrollHandle) {
        if let Some(surface) = self.main.iter_mut().chain(&mut self.flyout).find(|s| s.menu == menu) {
            surface.width = width;
            surface.scroll = scroll.clone();
        }
    }

    // A pointer can reach a branch during the parent's 170ms entrance.
    // Anchor the new panel to the final layout, independent of that frame's scale.
    pub(crate) fn parent_frame(&self, menu: Menu, mut frame: Bounds<Pixels>, right: Pixels) -> Bounds<Pixels> {
        if let Some(surface) = &self.main && surface.menu == menu && surface.width > 0. && surface.motion.running() {
            frame.size.width = px(surface.width);
            frame.origin.x = frame.left().min(right - frame.size.width);
            frame.origin.y -= px(surface.motion.frame.y);
        }
        frame
    }

    pub(super) fn decorate(&self, menu: Menu, pane: Div, width: f32) -> Div {
        let Some(surface) = self.main.iter().chain(&self.flyout).find(|s| s.menu == menu) else { return pane; };
        let frame = surface.motion.frame;
        let pane = pane.w(px(width * frame.scale)).opacity(frame.alpha);
        if surface.motion.closing { return pane; }
        let recorded = surface.bounds.clone();
        pane.relative().top(px(frame.y)).child(canvas(move |bounds, w, _| {
            // The canvas covers the padding box. Keep the full frame and scroll viewport
            // after the trigger loses focus and its anchor is no longer available.
            let mut outer = bounds.dilate(px(1.));
            outer.origin.y -= crate::titlebar::height(w) + px(frame.y);
            recorded.set(Some(outer));
        }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
    }
}

impl Desk {
    pub(crate) fn advance_popup(&mut self, w: &mut Window, cx: &Context<Self>) {
        if cx.global::<settings::Motion>().reduced(cx) {
            self.popup_transition = Transition::default();
            return;
        }
        let now = Instant::now();
        let source = (self.browser.route, self.browser.revision, self.lib.catalog_revision);
        let parent = self.parent_menu();
        let main = parent.as_ref().map_or(self.menu, |p| p.menu);
        let transition = &mut self.popup_transition;
        // Keep the parent mounted while entering or leaving a branch. Only
        // animate the old flyout over the same menu and the same selection.
        if main != Menu::None && transition.main.as_ref().is_none_or(|s| s.menu != main) {
            transition.flyout = None;
        }
        Surface::advance(&mut transition.main, main, source, now, &self.lib);
        let child = if parent.is_some() { self.menu } else { Menu::None };
        Surface::advance(&mut transition.flyout, child, source, now, &self.lib);
        if transition.running() { w.request_animation_frame(); }
    }

    fn closing_pane(&self, surface: &Surface, window: &Window, cx: &Context<Self>) -> Option<Div> {
        if !surface.motion.closing { return None; }
        let bounds = surface.bounds.get()?;
        let pane = keyboard::passive(|| {
            let content = self.options(surface.menu, window, cx);
            self.context_pane(surface.menu, content, surface.width, &surface.scroll, cx)
        });
        Some(pane.absolute().left(bounds.left()).top(bounds.top() + px(surface.motion.frame.y))
            .max_h(bounds.size.height).overflow_hidden())
    }

    pub(super) fn closing_flyout(&self, window: &Window, cx: &Context<Self>) -> Option<Div> {
        self.closing_pane(self.popup_transition.flyout.as_ref()?, window, cx)
    }

    pub(crate) fn closing_popup(&self, window: &Window, cx: &Context<Self>) -> Option<Div> {
        let main = self.closing_pane(self.popup_transition.main.as_ref()?, window, cx)?;
        Some(div().absolute().inset_0().child(main).children(self.closing_flyout(window, cx)))
    }
}

impl Menu {
    pub(super) fn surface(self) -> bool {
        self.browse_dropdown() || self.context_parent() || self.flyout() ||
            matches!(self, Self::Section | Self::LibraryDisplay | Self::Collection(_) | Self::DetailActions(_) |
                Self::OrgFolders | Self::OrgRules | Self::ArchivePattern | Self::ArchiveSource | Self::ToolChoice(_))
    }
}

#[cfg(test)]
mod tests {
    use super::{Library, Menu, Route, Surface, Transition};
    use gpui::{Bounds, ScrollHandle, point, px, size};
    use std::time::{Duration, Instant};

    #[test]
    fn hovering_during_open_uses_the_final_parent_edge() {
        let mut layers = Transition::default();
        let source = (Route::All, 0, 0);
        let menu = Menu::Context(0);
        Surface::advance(&mut layers.main, menu, source, Instant::now(), &Library::empty());
        layers.track(menu, 232., &ScrollHandle::new());
        let frame = Bounds::new(point(px(1205.), px(455.)), size(px(227.), px(493.)));
        let anchor = layers.parent_frame(menu, frame, px(1432.));
        assert_eq!(anchor.origin, point(px(1200.), px(459.)));
        assert_eq!(anchor.right(), px(1432.));
    }

    #[test]
    fn a_flyout_fades_independently_and_drops_stale_rows() {
        let mut lib = Library::empty();
        let id = lib.add_folder("Series".into(), "Series".into(), String::new(), None);
        let source = (Route::All, 0, 0);
        let mut layers = Transition::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for now in [start, at(180)] {
            Surface::advance(&mut layers.main, Menu::Root(id), source, now, &lib);
            Surface::advance(&mut layers.flyout, Menu::RootTools(id), source, now, &lib);
        }
        assert!(!layers.running());
        Surface::advance(&mut layers.flyout, Menu::None, source, at(200), &lib);
        Surface::advance(&mut layers.flyout, Menu::None, source, at(270), &lib);
        assert!(layers.running());
        assert!(layers.flyout.as_ref().unwrap().motion.frame.alpha < 1.);
        assert_eq!(layers.main.as_ref().unwrap().motion.frame.alpha, 1.);
        Surface::advance(&mut layers.flyout, Menu::None, (Route::All, 1, 0), at(280), &lib);
        assert!(layers.flyout.is_none());
        lib.folders.clear();
        Surface::advance(&mut layers.main, Menu::None, source, at(280), &lib);
        assert!(layers.main.is_none());
    }
}

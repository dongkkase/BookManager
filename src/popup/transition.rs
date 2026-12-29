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
            Menu::Root(id) | Menu::FolderContext(id, _) => id < lib.folders.len(),
            Menu::Context(id) | Menu::DetailActions(id) => id < lib.books.len(),
            Menu::Collection(id) => id < lib.collections.len(),
            Menu::Section | Menu::LibraryDisplay | Menu::OrgFolders | Menu::OrgRules | Menu::ArchivePattern => true,
            menu => menu.browse_dropdown() && !matches!(menu, Menu::LayoutChoice(_)),
        }
    }
}

#[derive(Default)]
pub(crate) struct Transition(Option<Surface>);

impl Transition {
    pub(crate) fn running(&self) -> bool {
        self.0.as_ref().is_some_and(|surface| surface.motion.running())
    }

    pub(crate) fn closing_offset(&self) -> Pixels {
        self.0.as_ref().filter(|s| s.motion.closing).map_or(px(0.), |s| s.scroll.offset().y)
    }

    pub(super) fn track(&mut self, menu: Menu, width: f32, scroll: &ScrollHandle) {
        if let Some(surface) = &mut self.0 && surface.menu == menu {
            surface.width = width;
            surface.scroll = scroll.clone();
        }
    }

    pub(super) fn decorate(&self, menu: Menu, pane: Div, width: f32) -> Div {
        let Some(surface) = self.0.as_ref().filter(|s| s.menu == menu) else { return pane; };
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
            self.popup_transition.0 = None;
            return;
        }
        let menu = self.menu;
        let now = Instant::now();
        let source = (self.browser.route, self.browser.revision, self.lib.catalog_revision);
        let last = &mut self.popup_transition.0;
        if menu == Menu::None {
            if let Some(surface) = last && surface.source == source && surface.safe_to_close(&self.lib) {
                surface.motion.advance(false, now);
                if !surface.motion.running() { *last = None; }
            } else { *last = None; }
        } else if !menu.surface() {
            *last = None;
        } else if let Some(surface) = last && surface.menu == menu {
            surface.motion.advance(true, now);
            surface.source = source;
        } else {
            let returning = menu.context_parent() && last.as_ref().is_some_and(|s| s.menu.flyout());
            *last = Some(Surface {
                menu, source, motion: MenuMotion::new(now, !returning), width: 0., bounds: Rc::default(),
                scroll: self.keys.scroll.clone(),
            });
        }
        if self.popup_transition.running() { w.request_animation_frame(); }
    }

    pub(crate) fn closing_popup(&self, window: &Window, cx: &Context<Self>) -> Option<Div> {
        let surface = self.popup_transition.0.as_ref().filter(|s| s.motion.closing)?;
        let bounds = surface.bounds.get()?;
        let content = keyboard::passive(|| self.options(surface.menu, window, cx));
        let pane = self.context_pane(surface.menu, content, surface.width, &surface.scroll, cx);
        Some(pane.absolute().left(bounds.left()).top(bounds.top() + px(surface.motion.frame.y))
            .max_h(bounds.size.height).overflow_hidden())
    }
}

impl Menu {
    pub(super) fn surface(self) -> bool {
        self.browse_dropdown() || self.context_parent() || self.flyout() ||
            matches!(self, Self::Section | Self::LibraryDisplay | Self::Collection(_) | Self::DetailActions(_) |
                Self::OrgFolders | Self::OrgRules | Self::ArchivePattern | Self::ArchiveSource | Self::ToolChoice(_))
    }
}

//! Keyboard traversal for the ten active cards. Use their measured positions
//! so stacked and side-by-side layouts follow the same focus rules.
use super::*;

impl Desk {
    pub(super) fn catalog_frame(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.catalog_open() {
            self.keys.groups[Area::Catalog as usize]=Group::default();
            self.keys.catalog_hover = None;
            self.keys.catalog_focus = None;
            return;
        }
        self.keys.catalog_focus = self.keys.groups[Area::Catalog as usize].active(w)
            .filter(|button| self.keys.focus_visible(&button.focus, w))
            .and_then(|button| match &button.id {
                ElementId::NamedInteger(_, index) => Some(*index as usize),
                _ => None,
            });
        if self.menu!=Menu::None || self.work_busy() {return;}
        if let Some((id, toolbar)) = self.keys.return_card.take() {
            let origin = w.focused(cx);
            cx.on_next_frame(w,move|s,w,cx|{
                if !s.catalog_open() || s.menu!=Menu::None || w.focused(cx) != origin {return;}
                let area=&s.keys.groups[Area::Catalog as usize];
                if let Some(button)=area.entries.iter().find(|b|b.id==id && b.present()) {
                    button.focus.focus(w,cx);
                    s.reveal_card(w, toolbar, cx);
                    cx.notify();
                }
            });
        }
    }

    // Like the label of a native select, give the control focus without opening it.
    pub(crate) fn tool_control_label(&self, node: Div, id: impl Into<ElementId>, cx: &Context<Self>) -> Stateful<Div> {
        let id = id.into();
        node.id((id.clone(), "label")).on_click(cx.listener(move |s, _, w, cx| {
            if s.menu == Menu::None && !s.work_busy() {
                s.focus_tool_without_scrolling(id.clone(), w, cx);
            }
        }))
    }

    pub(crate) fn focus_tool_without_scrolling(&self, id: ElementId, w: &mut Window, cx: &mut Context<Self>) -> Option<(&str, Bounds<Pixels>)> {
        let button = self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.id == id)?;
        button.focus.focus(w, cx);
        Some((button.name(), button.bounds.get()?))
    }

    pub(crate) fn focus_tool_control(&self, id: ElementId, w: &mut Window, cx: &mut Context<Self>) {
        let Some((name, bounds)) = self.focus_tool_without_scrolling(id.clone(), w, cx) else { return; };
        if self.cleaning_text() {
            self.reveal_txt_control(name, bounds, w, cx);
        } else if self.queue_tool_open() {
            self.reveal_tool_control(Some((id, bounds)), w, cx);
        } else {
            let scroll = if self.work.folder() && self.browser.route == Route::Dashboard { self.home_scroll.clone() }
                else if self.work.tab == work::Tab::Sharing { self.service_scroll(58) }
                else { self.welcome_scroll().clone() };
            let before = scroll.offset();
            dialog::reveal(&scroll, bounds);
            crate::style::scroll::reveal(&scroll, before, w, cx);
        }
    }

    pub(crate) fn recent_file_anchor(&self) -> Option<(Pixels, Pixels)> {
        let scroll = self.welcome_scroll();
        let offset = scroll.offset().y;
        if offset >= px(0.) { return None; }
        let open = self.keys.groups[Area::Toolbar as usize].entries.iter().find(|b| b.name() == "txt-open");
        // Clipped buttons have no measured bounds. Anchor only when the
        // error will be inserted above the visible part of the list.
        if open.and_then(|b| b.bounds.get()).is_some_and(|r| r.bottom() > scroll.bounds().top()) { return None; }
        Some((offset, scroll.max_offset().y))
    }

    pub(crate) fn active_writer_record(&self, w: &Window) -> Option<usize> {
        match &self.keys.groups[Area::Toolbar as usize].active(w)?.id {
            ElementId::NamedInteger(name, i) if matches!(name.as_ref(), "writer-recovery" | "writer-duplicate" | "writer-remove") => Some(*i as usize),
            _ => None,
        }
    }

    fn reveal_card(&self, w: &Window, toolbar: Pixels, cx: &mut App) {
        if let Some(bounds) = self.keys.active(w)
            .filter(|b| matches!(b.name(), "tool-entry" | "tool-settings"))
            .and_then(|b| b.bounds.get()) {
            // A row that starts at the bottom edge is adjacent to the
            // previous one. Returning to a hidden row above centers it.
            let scroll = &self.keys.catalog_scroll;
            let mut view = scroll.bounds();
            view.size.height -= toolbar;
            let gap = if bounds.top() >= view.top() { px(2.) } else { px(0.) };
            let before = scroll.offset();
            dialog::reveal_navigation_in(scroll, bounds, view, gap);
            crate::style::scroll::reveal(scroll, before, w, cx);
        }
    }

    pub(super) fn catalog_key(&mut self,key:&str,shift:bool,w:&mut Window,cx:&mut Context<Self>)->bool {
        if key == "tab" {
            if shift { w.focus_prev(cx); } else { w.focus_next(cx); }
            self.reveal_card(w, px(0.), cx);
        } else {
            // Ordinary buttons keep focus while the containing list scrolls.
            let in_list = self.keys.active(w).is_some_and(|b| matches!(b.name(), "tool-entry" | "tool-settings"));
            if !in_list || !Self::scroll_area_key(&self.keys.catalog_scroll, key, w, cx) { return false; }
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }
}

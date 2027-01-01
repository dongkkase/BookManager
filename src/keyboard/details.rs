use super::*;

impl Desk {
    pub(crate) fn pointer_on_detail_actions(&self, w: &Window) -> bool {
        if !self.right_detail || !self.detail { return false; }
        let pointer = w.mouse_position();
        let button = if self.menu == Menu::None {
            self.keys.groups[Area::Details as usize].active(w)
        } else if self.menu.context_parent() && !self.keys.context_bounds.get().is_some_and(|r| r.contains(&pointer)) {
            // A tall context menu can shift up over the button that opened it.
            self.keys.history.last().and_then(|back| self.keys.trigger(&back.id))
        } else { None };
        button.is_some_and(|b| b.name() == "side-actions" && b.bounds.get().is_some_and(|r| r.contains(&pointer)))
    }

    fn scrolls_with_content(&self, button: &Button) -> bool {
        !matches!(button.name(), "side-clear" | "side-actions" | "detail-handle")
            && !(self.right_detail && matches!(button.name(), "detail-open" | "detail-more"))
    }

    pub(super) fn scroll_sidebar_key(&self, key: &str, w: &Window, cx: &mut App) -> bool {
        let Some(button) = self.keys.groups[Area::Sidebar as usize].active(w) else { return false; };
        if matches!(button.name(), "help" | "manage") { return false; }
        if matches!(button.name(), "root" | "root-menu" | "scan-root")
            && Self::scroll_area_key(&self.libs_scroll, key, w, cx) {
            return true;
        }
        Self::scroll_area_key(&self.sidebar_scroll, key, w, cx)
    }

    pub(super) fn scroll_detail_key(&self, key: &str, w: &Window, cx: &mut App) -> bool {
        let Some(button) = self.keys.groups[Area::Details as usize].active(w) else { return false; };
        if !self.scrolls_with_content(button) { return false; }
        Self::scroll_area_key(&self.detail_scroll, key, w, cx)
    }

    pub(super) fn scroll_dashboard_key(&self, key: &str, w: &Window, cx: &mut App) -> bool {
        if self.browser.route != Route::Dashboard || self.menu != Menu::None { return false; }
        let calendar = self.calendar_focus.is_focused(w);
        if calendar && matches!(key, "up" | "down") { return false; }
        let button = self.keys.groups[Area::Toolbar as usize].active(w);
        // On first launch the document has focus outside the scrollable
        // welcome panel. Page keys reach it once its settings button has focus.
        let in_dashboard = self.focus.is_focused(w) && !(self.lib.local && self.lib.roots.is_empty());
        if button.is_none() && !calendar && !self.journal_focus.is_focused(w) && !in_dashboard {
            return false;
        }
        if button.is_some_and(|b| b.name() == "day-book") && Self::scroll_area_key(&self.day_scroll, key, w, cx) {
            return true;
        }
        Self::scroll_area_key(&self.home_scroll, key, w, cx)
    }

    pub(crate) fn scroll_area_key(scroll: &ScrollHandle, key: &str, w: &Window, cx: &mut App) -> bool {
        crate::style::scroll::vertical(scroll, key, w, cx).is_some()
    }

    // The splitter is painted above the content but precedes it in the Tab order.
    // In the bottom layout the primary actions come before the author links.
    fn step_detail(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let cleared = std::mem::take(&mut self.keys.cleared_detail);
        let area = &self.keys.groups[Area::Details as usize];
        let Some(toggle) = area.entries.iter().find(|b| b.name() == "detail-handle" && b.present()) else { return false; };
        let shelf = &self.keys.groups[Area::ShelfStatus as usize];
        let footer = &self.keys.groups[Area::Footer as usize];
        let before = shelf.entries.iter().rev().find(|b| b.present());
        let after = footer.entries.iter().find(|b| b.present());
        // Clearing removes the focused button. Continue from its old position
        // between the splitter and the footer, while arrows still use the shelf.
        if cleared && self.right_detail && self.focus.is_focused(w) && self.browser.selection.indices.is_empty() {
            if back {
                toggle.focus.focus(w, cx);
            } else if let Some(next) = after {
                next.focus.focus(w, cx);
            } else { return false; }
            return true;
        }
        if !back && before.is_some_and(|b| b.focus.is_focused(w)) {
            toggle.focus.focus(w, cx);
            return true;
        }
        let from_footer = back && after.is_some_and(|b| b.focus.is_focused(w));
        let active = area.active(w);
        if active.is_none() && !from_footer { return false; }
        let mut order: Vec<_> = area.entries.iter().filter(|b| b.present()).collect();
        if !self.right_detail && order.iter().any(|b| b.name() == "detail-open") {
            order.sort_by_key(|b| match b.name() {
                "detail-handle" => 0,
                "detail-pic" => 1,
                "detail-open" => 2,
                "detail-more" => 3,
                "detail-byline" => 4,
                _ => 5,
            });
        }
        let next = if from_footer {
            order.last().copied()
        } else if let Some(index) = order.iter().position(|b| b.focus.is_focused(w)) {
            if back { index.checked_sub(1).map(|i| order[i]).or(before) }
            else { order.get(index + 1).copied().or(after) }
        } else { None };
        let Some(next) = next else { return false; };
        next.focus.focus(w, cx);
        true
    }

    pub(super) fn workspace_tab(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        if back && self.keys.favorite_return.as_ref().is_some_and(|(position, keyboard)| *keyboard && position.is_focused(w)) {
            // Shift+Tab after keyboard activation steps past the star to the path field.
            w.focus_prev(cx);
        }
        let context = self.step_context(back, w, cx);
        if !context && !self.step_author(back, w, cx) {
            if !self.step_detail(back, w, cx) {
                if back { w.focus_prev(cx); } else { w.focus_next(cx); }
            }
            self.enter_author_tab(back, w, cx);
        }
        self.focus_context_command(!context && !back, w, cx);
        if (self.menu == Menu::None || self.keys.pointer_context) && self.query_field().focus_handle(cx).is_focused(w) {
            self.query_field().update(cx, |field, cx| field.highlight_all(w, cx));
            if self.browser.route != Route::Notes || !self.lib.searches.is_empty() {
                self.start_search(w, cx);
            }
        }
        if self.jump.focus_handle(cx).is_focused(w) {
            self.jump.update(cx, |field, cx| field.highlight_all(w, cx));
        }
        if let Some(ElementId::NamedInteger(name, index)) = self.keys.page_focus(w)
            && name == "column-sort" {
            self.table.reveal(index as usize, self.grid.width);
        }
        if let Some(target) = self.keys.groups[Area::Sections as usize].active(w)
            && let ElementId::NamedInteger(_, index) = &target.id {
            let rows = self.shelf_rows();
            let handle = &self.grid_scroll.0.borrow().base_handle;
            let sticky = if self.browser.shelf_view() == View::Table { columns::table::header_height() - 1. } else { 0. };
            if let Some(next) = rows.focus_group(*index as usize, rows.offset(handle), self.grid.height, sticky) {
                let before = handle.offset();
                rows.set_offset(handle, next, self.grid.height);
                crate::style::scroll::reveal(handle, before, w, cx);
            }
        }
        if let Some(target) = self.keys.groups[Area::Details as usize].active(w)
            && self.scrolls_with_content(target) && let Some(bounds) = target.bounds.get() {
            // The tracking canvas is inside the rating button's 1px border.
            let rect = if target.name() == "detail-rating" { bounds.inset(px(-1.)) } else { bounds };
            let before = self.detail_scroll.offset();
            dialog::reveal_navigation(&self.detail_scroll, rect);
            crate::style::scroll::reveal(&self.detail_scroll, before, w, cx);
        }
        if self.tree_focus.is_focused(w) {
            self.focus_visible_folder(w, cx);
        }
        if let Some(target) = self.keys.groups[Area::Sidebar as usize].active(w)
            && !matches!(target.name(), "help" | "manage") && let Some(mut bounds) = target.bounds.get() {
            let mut scrolled = false;
            if matches!(target.name(), "root" | "root-menu" | "scan-root") {
                let before = self.libs_scroll.offset();
                let dy = dialog::reveal_navigation(&self.libs_scroll, bounds);
                crate::style::scroll::reveal(&self.libs_scroll, before, w, cx);
                bounds.origin.y += dy;
                scrolled = dy != px(0.);
            }
            let before = self.sidebar_scroll.offset();
            if dialog::reveal_navigation(&self.sidebar_scroll, bounds) != px(0.) || scrolled {
                self.keys.hints.dismiss(w, cx);
            }
            crate::style::scroll::reveal(&self.sidebar_scroll, before, w, cx);
        }
    }
}

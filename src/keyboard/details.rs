use super::*;

impl Desk {
    fn scrolls_with_content(&self, button: &Button) -> bool {
        !matches!(button.name(), "side-clear" | "side-actions" | "detail-handle")
            && !(self.right_detail && matches!(button.name(), "detail-open" | "detail-more"))
    }

    pub(super) fn scroll_detail_key(&self, key: &str, w: &Window) -> bool {
        let Some(button) = self.keys.groups[Area::Details as usize].active(w) else { return false; };
        if !self.scrolls_with_content(button) { return false; }
        Self::scroll_area_key(&self.detail_scroll, key)
    }

    pub(super) fn scroll_area_key(scroll: &ScrollHandle, key: &str) -> bool {
        let limit = scroll.max_offset().y;
        if limit <= px(0.) { return false; }
        let y = scroll.offset().y;
        let page = page_step(scroll.bounds().size.height);
        let next = match key {
            "home" => px(0.),
            "end" => -limit,
            "up" => y + px(40.),
            "down" => y - px(40.),
            "pageup" => y + page,
            "pagedown" => y - page,
            _ => return false,
        };
        scroll.set_offset(point(px(0.), next.clamp(-limit, px(0.))));
        true
    }

    // The splitter is painted above the content but precedes it in the Tab order.
    // In the bottom layout the primary actions come before the author links.
    fn step_detail(&self, back: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let area = &self.keys.groups[Area::Details as usize];
        let Some(toggle) = area.entries.iter().find(|b| b.name() == "detail-handle" && b.present()) else { return false; };
        let shelf = &self.keys.groups[Area::ShelfStatus as usize];
        let footer = &self.keys.groups[Area::Footer as usize];
        let before = shelf.entries.iter().rev().find(|b| b.present());
        let after = footer.entries.iter().find(|b| b.present());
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
                "detail-info" => 2,
                "detail-open" => 3,
                "detail-more" => 4,
                "detail-byline" => 5,
                _ => 6,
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
        if !self.step_author(back, w, cx) {
            if !self.step_detail(back, w, cx) {
                if back { w.focus_prev(cx); } else { w.focus_next(cx); }
            }
            self.enter_author_tab(back, w, cx);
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
            if let Some(y) = rows.group_top(*index as usize) {
                let handle = &self.grid_scroll.0.borrow().base_handle;
                let top = rows.offset(handle);
                let height = self.grid.height;
                let next = top.min(y).max(y + f64::from(interface::row_height(36.) - height));
                if next != top { rows.set_offset(handle, next, height); }
            }
        }
        if let Some(target) = self.keys.groups[Area::Details as usize].active(w)
            && self.scrolls_with_content(target) && let Some(bounds) = target.bounds.get() {
            let scroll = &self.detail_scroll;
            let view = scroll.bounds();
            if view.size.height > px(0.) && (bounds.top() < view.top() || bounds.bottom() > view.bottom()) {
                let delta = view.center().y - bounds.center().y;
                scroll.set_offset(point(px(0.), (scroll.offset().y + delta).clamp(-scroll.max_offset().y, px(0.))));
            }
        }
        if self.tree_focus.is_focused(w) {
            self.focus_visible_folder();
        }
        if let Some(target) = self.keys.groups[Area::Sidebar as usize].active(w)
            && !matches!(target.name(), "help" | "manage") && let Some(mut bounds) = target.bounds.get() {
            let mut scrolled = false;
            if matches!(target.name(), "root" | "root-menu" | "scan-root") {
                let dy = dialog::reveal_navigation(&self.libs_scroll, bounds);
                bounds.origin.y += dy;
                scrolled = dy != px(0.);
            }
            if dialog::reveal_navigation(&self.sidebar_scroll, bounds) != px(0.) || scrolled {
                self.keys.hints.dismiss(w, cx);
            }
        }
    }
}

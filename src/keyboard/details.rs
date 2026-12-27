use super::*;

impl Desk {
    fn scrolls_with_content(&self, button: &Button) -> bool {
        !matches!(button.name(), "side-clear" | "side-actions")
            && !(self.right_detail && matches!(button.name(), "detail-open" | "detail-more"))
    }

    pub(super) fn scroll_detail_key(&self, key: &str, w: &Window) -> bool {
        let Some(button) = self.keys.groups[Area::Details as usize].active(w) else { return false; };
        if !self.scrolls_with_content(button) { return false; }
        let scroll = &self.detail_scroll;
        let limit = scroll.max_offset().y;
        if limit <= px(0.) { return false; }
        let y = scroll.offset().y;
        let page = scroll.bounds().size.height * 0.875;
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

    // In the bottom layout, the heading is painted before the actions, but
    // Tab reaches the cover and actions before the two sets of author links.
    fn step_detail(&self, back: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let area = &self.keys.groups[Area::Details as usize];
        let Some(current) = area.active(w) else { return false; };
        if self.right_detail || !area.entries.iter().any(|b| b.name() == "detail-open") { return false; }
        let mut order: Vec<_> = area.entries.iter().filter(|b| b.present()).collect();
        order.sort_by_key(|b| match b.name() {
            "detail-pic" => 0,
            "detail-info" => 1,
            "detail-open" => 2,
            "detail-more" => 3,
            "detail-byline" => 4,
            _ => 5,
        });
        let Some(index) = order.iter().position(|b| b.id == current.id) else { return false; };
        let to = if back { index.checked_sub(1) } else { Some(index + 1) };
        let Some(next) = to.and_then(|i| order.get(i)) else { return false; };
        next.focus.focus(w, cx);
        true
    }

    pub(super) fn workspace_tab(&self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !self.step_detail(back, w, cx) {
            if back { w.focus_prev(cx); } else { w.focus_next(cx); }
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
        if let Some(target) = self.keys.groups[Area::Sidebar as usize].active(w)
            && !matches!(target.name(), "help" | "manage") && let Some(mut bounds) = target.bounds.get() {
            if matches!(target.name(), "root" | "root-menu" | "scan-root") {
                bounds.origin.y += dialog::reveal(&self.libs_scroll, bounds);
            }
            dialog::reveal(&self.sidebar_scroll, bounds);
        }
    }
}

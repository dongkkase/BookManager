use super::*;
use gpui::Bounds;

impl Dialog {
    pub(in crate::work::sharing::connection) fn visible_scroll(&self, index: usize) -> ScrollHandle {
        match index {
            61 => self.list.0.borrow().base_handle.clone(),
            62 => self.destination.scroll.0.borrow().base_handle.clone(),
            _ => self.body.clone(),
        }
    }

    fn row(&self, dest: bool) -> usize {
        if dest { self.dest_row } else { self.review_row }
    }

    pub(super) fn selectable(&self, dest: bool, i: usize) -> bool {
        if self.sending || self.job.is_some() { return false; }
        if dest {
            return self.destination.request.is_none() && !self.destination.failed &&
                self.destination.entries.get(i).is_some_and(|v| v.kind == "directory");
        }
        self.show_files && self.plan.as_ref().and_then(|p| p.items.get(i))
            .is_some_and(|v| v.skip.is_none() && v.parent.is_none_or(|parent| self.selected[parent]))
    }

    pub(super) fn next_row(&self, dest: bool, reverse: bool, from: Option<usize>) -> Option<usize> {
        let n = if dest { self.destination.entries.len() } else { self.selected.len() };
        if reverse { (0..from.unwrap_or(n).min(n)).rev().find(|&i| self.selectable(dest, i)) }
        else { (from.map_or(0, |i| i + 1)..n).find(|&i| self.selectable(dest, i)) }
    }

    fn select_row(&mut self, dest: bool, i: usize) {
        if dest {
            self.dest_row = i;
            self.destination.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        } else {
            self.review_row = i;
            self.list.scroll_to_item(i, ScrollStrategy::Nearest);
        }
    }

    fn selected_list(&self, w: &Window) -> Option<bool> {
        if self.dest_focus.is_focused(w) { Some(true) }
        else if self.review_focus.is_focused(w) { Some(false) }
        else { None }
    }

    pub(super) fn highlight(&self, dest: bool, index: usize, c: Colors) -> impl IntoElement {
        let focus = if dest { &self.dest_focus } else { &self.review_focus }.clone();
        let selected = self.row(dest) == index;
        canvas(|_, _, _| (), move |r, _, w, _| {
            if selected && focus.is_focused(w) && (!dest || w.last_input_was_keyboard()) {
                w.paint_quad(gpui::outline(r, rgb(c.accent), gpui::BorderStyle::default()).border_widths(px(2.)));
                if !dest && w.last_input_was_keyboard() {
                    let side = px(interface::size(15.) + 8.);
                    let checkbox = Bounds::new(point(r.left() + px(5.), r.center().y - side * 0.5), size(side, side));
                    w.paint_quad(gpui::outline(checkbox, rgb(c.accent), gpui::BorderStyle::default()).border_widths(px(2.)));
                }
            }
        }).absolute().inset_0().size_full()
    }

    fn reveal_row(&self, dest: bool) {
        let index = if dest { 62 } else { 61 };
        let list = self.visible_scroll(index);
        let mut target = list.bounds();
        if target.size.height <= px(0.) { return; }
        // The inner list reveals its own row. The outer dialog only needs
        // to reveal that row's control, even when the list is partly clipped.
        let height = px(review::entry_height(dest));
        let top = list.offset().y + height * self.row(dest) as f32;
        target.origin.y += top.clamp(px(0.), (target.size.height - height).max(px(0.)));
        target.size.height = height;
        if !dest {
            let side = px(interface::size(15.));
            target.origin.y += (height - side) * 0.5;
            target.size.height = side;
        }
        keyboard::reveal_navigation(&self.body, target);
    }
}

impl Desk {
    pub(in crate::work::sharing::connection) fn delivery_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &mut self.work.share.direct;
        let Some(t) = &mut state.shipment else { return false; };
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if mods.platform || mods.control || mods.alt { return false; }
        if t.picker.focus.is_focused(w) && !t.sending && t.job.is_none() {
            let count = state.devices.len() + 1;
            let current = t.picker.cursor;
            let next = match (current, key) {
                (Some(_), "tab" | "escape") => {
                    t.picker.cursor = None;
                    return key != "tab";
                }
                (Some(i), "enter" | "space") => {
                    self.select_peer(i, w, cx);
                    return true;
                }
                (None, "space" | "enter") => t.active_peer(&state.devices),
                (_, "home") => 0,
                (_, "end") => count - 1,
                (Some(i), "down") => (i + 1) % count,
                (Some(i), "up") => (i + count - 1) % count,
                (None, "up" | "down") => {
                    let i = t.active_peer(&state.devices);
                    self.select_peer(if key == "up" { i.saturating_sub(1) } else { (i + 1).min(count - 1) }, w, cx);
                    return true;
                }
                _ => return current.is_some(),
            };
            t.picker.highlight(next);
            return true;
        }
        let Some(dest) = t.selected_list(w) else { return false; };
        let row = t.row(dest);
        if matches!(key, "enter" | "space") {
            if t.selectable(dest, row) && !event.is_held {
                if dest { self.browse_device("open", Some(row)); }
                else { t.change(Some(row), !t.selected[row]); }
            }
            return true;
        }
        let next = match key {
            "tab" | "down" | "up" => t.next_row(dest, key == "up" || key == "tab" && mods.shift, Some(row)),
            "end" | "home" => t.next_row(dest, key == "end", None),
            _ => return false,
        };
        if let Some(i) = next { t.select_row(dest, i); t.reveal_row(dest); }
        next.is_some() || key != "tab"
    }

    pub(in crate::work::sharing::connection) fn reveal_delivery(&mut self, reverse: bool, w: &Window) {
        let target = self.sharing_target(w).map(|(id, bounds)| (id.to_owned(), bounds));
        let Some(t) = &mut self.work.share.direct.shipment else { return; };
        if let Some(dest) = t.selected_list(w) {
            if let Some(i) = t.next_row(dest, reverse, None) { t.select_row(dest, i); }
            t.reveal_row(dest);
        } else if let Some((id, rect)) = target &&
            !matches!(id.as_str(), "send-close" | "send-done" | "send-cancel" | "send-start") {
            keyboard::reveal_navigation(&t.body, rect);
        }
    }
}

impl Dialog {
    fn active_peer(&self, devices: &[Device]) -> usize {
        self.device.as_ref().and_then(|peer| devices.iter().position(|item| item.same(peer))).map_or(0, |i| i + 1)
    }
}

impl Desk {
    fn select_peer(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.work.share.direct;
        let Some(t) = &mut d.shipment else { return; };
        t.picker.focus.focus(w, cx);
        t.picker.cursor = None;
        if index == t.active_peer(&d.devices) { return; }
        let id = index.checked_sub(1).and_then(|i| d.devices.get(i)).map(|item| item.id.clone());
        if id.is_none() && d.devices.len() == 1 { return; }
        self.pick_device(id.as_deref().unwrap_or_default());
    }

    pub(super) fn peer_picker(&self, t: &Dialog, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let running = d.running();
        let tone = if running { c.good } else { c.muted };
        let status = if running { "연동 켜짐" } else { "연동 꺼짐" };
        let label_text = t.device.as_ref().map_or_else(|| interface::tr("받을 기기를 선택하세요").to_owned(), |v| v.name.clone());
        let bounds = t.picker.bounds.clone();
        let select = row().w_full().relative().h(px(((interface::size(13.) * 1.44).round() + 16.).max(32.))).px(px(11.)).gap(px(6.))
            .border_1().border_color(rgb(c.line)).rounded(c.round(8.)).bg(rgb(c.card))
            .child(line(label_text, 13., 470., c.ink).flex_1().min_w_0()).child(icon("ChevronDown", 14., c.ink))
            .child(canvas(move |r, _, _| bounds.set(Some(r)), |_, _, _, _| {}).absolute().left_0().top_0().size_full());
        let section = col().w_full().flex_none()
            .child(row().w_full().min_h(px(26.)).mb(px(10.))
                .child(label("받을 기기", 13., 600., c.ink)).child(grow()).child(dot(6., tone))
                .child(label(status, 12., 500., tone).ml(px(6.))));
        let section = if running && !t.sending && !d.devices.is_empty() {
            section.child(keyboard::click_with_focus(select, "send-devices".into(), Some(&t.picker.focus), cx, |s, w, cx| {
                let state = &mut s.work.share.direct;
                let Some(t) = &mut state.shipment else { return; };
                t.picker.focus.focus(w, cx);
                t.picker.highlight(t.active_peer(&state.devices));
            }).hover(move |n| n.border_color(rgb(c.edge))).active(move |n| n.bg(rgb(c.soft))))
        } else { section.child(select.opacity(0.5)) };
        section.child(crate::work::sharing::panel::hint("리디브 앱에서 이 PC에 연결해 주세요.", c).mt(px(7.)))
    }

    pub(super) fn peer_options(&self, t: &Dialog, cx: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let d = &self.work.share.direct;
        let cursor = t.picker.cursor?;
        let rect: Bounds<Pixels> = self.content_bounds(t.picker.bounds.get()?);
        let count = d.devices.len() + 1;
        let selected = t.active_peer(&d.devices);
        let h = px(interface::row_height(33.));
        let height = (h * count as f32 + px(10.)).min(px(260.)).min(px(self.height - 16.) - rect.bottom());
        let rows = uniform_list("device-options", count, cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
            range.map(|i| {
                let text = i.checked_sub(1).and_then(|n| s.work.share.direct.devices.get(n))
                    .map_or_else(|| interface::tr("받을 기기를 선택하세요").to_owned(), |item| item.name.clone());
                row().w_full().h(h).px(px(10.)).gap(px(7.)).id(("pick-send-device", i)).cursor_pointer().rounded(px(6.))
                    .when(cursor == i, |n| n.bg(rgb(c.tint))).hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint)))
                    .child(line(text, 13., 490., if i == selected { c.accent } else { c.ink }).flex_1().min_w_0())
                    .when(selected == i, |n| n.child(icon("Check", 15., c.accent)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                        s.select_peer(i, w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }))
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&t.picker.scroll);
        let panel = col().absolute().left(rect.left()).top(rect.bottom() + px(4.)).w(rect.size.width).h(height).p(px(4.))
            .occlude().border_1().border_color(rgb(c.line)).rounded(px(10.)).shadow(c.floating_shadow()).bg(rgb(c.card))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(rows);
        Some(div().absolute().inset_0().size_full().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                if let Some(t) = &mut s.work.share.direct.shipment { t.picker.cursor = None; }
                cx.stop_propagation();
                cx.notify();
            })).child(panel))
    }
}

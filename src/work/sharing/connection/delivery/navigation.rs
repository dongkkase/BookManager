use super::*;
use gpui::Bounds;

impl Dialog {
    pub(in crate::work::sharing::connection) fn visible_scroll(&self, index: usize) -> ScrollHandle {
        match index {
            61 => self.rows.scroll.clone(),
            62 => self.destination.rows.scroll.clone(),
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
        if dest {
            let folders = &self.destination.folders;
            let index = if reverse { folders.range(..from.unwrap_or(usize::MAX)).next_back() }
                else { folders.range(from.map_or(0, |i| i + 1)..).next() };
            return index.copied().filter(|&i| self.selectable(true, i));
        }
        let n = self.selected.len();
        if reverse { (0..from.unwrap_or(n).min(n)).rev().find(|&i| self.selectable(false, i)) }
        else { (from.map_or(0, |i| i + 1)..n).find(|&i| self.selectable(false, i)) }
    }

    fn select_row(&mut self, dest: bool, i: usize) {
        if dest { self.dest_row = i; } else { self.review_row = i; }
        let rows = if dest { &self.destination.rows } else { &self.rows };
        let Some(mut target) = rows.bounds(i) else { return; };
        let height = target.size.height;
        // A destination is a button. In the review list only the checkbox
        // needs to be revealed, even if its label spans several lines.
        if !dest {
            let bottom = if i + 1 < self.selected.len() { px(1.) } else { px(0.) };
            target.size.height = px(interface::size(15.));
            target.origin.y += (height - bottom - target.size.height) * 0.5;
        }
        target.origin.y += keyboard::reveal_navigation(&rows.scroll, target);
        keyboard::reveal_navigation(&self.body, target);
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
}

impl Desk {
    pub(in crate::work::sharing::connection) fn delivery_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let target = self.sharing_target(w).map(|(name, _)| name);
        let in_body = target.is_some_and(|id| !matches!(id, "send-close" | "send-done" | "send-cancel" | "send-start"));
        let state = &mut self.work.share.direct;
        let Some(t) = &mut state.shipment else { return false; };
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if mods.platform || mods.control { return false; }
        if t.peer_focus.is_focused(w) && !state.status_failed && !t.sending && t.job.is_none() && !state.devices.is_empty() {
            if let Some(i) = t.peer_cursor() {
                if key == "tab" { t.close_picker(); return false; }
                match key {
                    "escape" | "f4" => t.close_picker(),
                    "up" if mods.alt => t.close_picker(),
                    "enter" | "space" => if !event.is_held { self.select_peer(i, w, cx); },
                    _ => if let Some(menu) = &mut t.picker { menu.navigate(key, w, cx); },
                }
                return true;
            }
            if matches!(key, "space" | "enter" | "f4" | "up" | "down") {
                if !event.is_held { self.toggle_peer_options(w, cx); }
                return true;
            }
            if let Some(prefix) = self.keys.select_search.typed(event, w, cx) {
                let selected = t.active_peer(&state.devices);
                if let Some(i) = prefix.find(state.devices.len() + 1, Some(selected), |i| peer_name(&state.devices, i))
                    && i != selected {
                    self.select_peer(i, w, cx);
                }
                return true;
            }
        }
        if mods.alt { return false; }
        let list = t.selected_list(w);
        if matches!(key, "up" | "down" | "home" | "end" | "pageup" | "pagedown") {
            // At a scroll boundary the next key scrolls the surrounding
            // dialog. It never changes the focused file or destination.
            if let Some(dest) = list {
                let inner = t.visible_scroll(if dest { 62 } else { 61 });
                if crate::style::scroll::vertical(&inner, key, w, cx).is_some_and(|dy| dy != px(0.)) { return true; }
            }
            return (in_body || list.is_some()) && Self::scroll_area_key(&t.body, key, w, cx);
        }
        let Some(dest) = list else { return false; };
        let row = t.row(dest);
        if matches!(key, "enter" | "space") {
            if t.selectable(dest, row) && !event.is_held {
                if dest {
                    self.focus.focus(w, cx);
                    self.browse_device("open", Some(row));
                }
                else if key == "space" { t.change(Some(row), !t.selected[row]); }
            }
            return true;
        }
        if key != "tab" { return false; }
        let Some(i) = t.next_row(dest, mods.shift, Some(row)) else { return false; };
        t.select_row(dest, i);
        true
    }

    pub(in crate::work::sharing::connection) fn reveal_delivery(&mut self, reverse: bool, w: &Window) {
        let target = self.sharing_target(w).map(|(id, bounds)| (id.to_owned(), bounds));
        let Some(t) = &mut self.work.share.direct.shipment else { return; };
        if let Some(dest) = t.selected_list(w) {
            if let Some(i) = t.next_row(dest, reverse, None) { t.select_row(dest, i); }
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

fn peer_name(devices: &[Device], index: usize) -> &str {
    index.checked_sub(1).and_then(|i| devices.get(i))
        .map_or_else(|| interface::tr("받을 기기를 선택하세요"), |peer| peer.name.as_str())
}

impl Desk {
    fn toggle_peer_options(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.share.direct.status_failed { return; }
        let Some(t) = self.work.share.direct.shipment.as_ref() else { return; };
        t.peer_focus.focus(w, cx);
        let Some(("send-devices", anchor)) = self.sharing_target(w) else { return; };
        let d = &mut self.work.share.direct;
        let Some(t) = d.shipment.as_mut() else { return; };
        if t.peer_cursor().is_some() {
            t.close_picker();
        } else {
            self.keys.select_search = Default::default();
            let labels = (0..=d.devices.len()).map(|i| peer_name(&d.devices, i).to_owned()).collect();
            t.picker = Some(SelectPopup::workspace((), anchor, labels, t.active_peer(&d.devices), vec![], w, cx));
        }
        cx.notify();
    }

    fn select_peer(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.work.share.direct;
        if d.status_failed { return; }
        let Some(t) = &mut d.shipment else { return; };
        t.peer_focus.focus(w, cx);
        t.close_picker();
        cx.notify();
        if index > d.devices.len() || index == t.active_peer(&d.devices) { return; }
        let id = index.checked_sub(1).and_then(|i| d.devices.get(i)).map(|item| item.id.clone());
        if id.is_none() && d.devices.len() == 1 { return; }
        self.pick_device(id.as_deref().unwrap_or_default());
    }

    pub(super) fn peer_picker(&self, t: &Dialog, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.share.direct;
        let running = !d.status_failed && d.running();
        let tone = if running { c.good } else { c.muted };
        let status = if d.status_failed { "연동 상태 확인 필요" } else if running { "연동 켜짐" } else { "연동 꺼짐" };
        let label_text = t.device.as_ref().filter(|_| !d.status_failed)
            .map_or_else(|| interface::tr("받을 기기를 선택하세요").to_owned(), |v| v.name.clone());
        let select = row().w_full().relative().h(px(((interface::size(13.) * 1.44).round() + 16.).max(32.))).pl(px(10.)).pr(px(3.)).gap(px(6.))
            .border_1().border_color(rgb(c.line)).rounded(c.round(8.)).bg(rgb(c.bg))
            .child(line(label_text, 13., 400., c.ink).flex_1().min_w_0()).child(icon("ToolAngleDown", 12., c.ink));
        let section = col().w_full().flex_none()
            .child(row().w_full().min_h(px(26.)).mb(px(10.))
                .child(label("받을 기기", 13., 600., c.ink)).child(grow()).child(dot(6., tone))
                .child(label(status, 12., 400., tone).ml(px(6.))));
        let section = if running && !t.sending && !d.devices.is_empty() {
            section.child(keyboard::focusable_with_handle(select, "send-devices", &t.peer_focus, cx)
                .cursor_default().on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    s.toggle_peer_options(w, cx);
                })))
        } else { section.child(select.opacity(0.5)) };
        section.child(transfer_hint("리디브 앱에서 이 PC에 연결해 주세요.", c).mt(px(7.)))
    }

    pub(in crate::work::sharing) fn peer_options(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let target = self.sharing_target(w).filter(|p| p.0 == "send-devices").map(|p| p.1);
        let d = &mut self.work.share.direct;
        let t = d.shipment.as_mut()?;
        let mut menu = t.picker.take()?;
        let closing = menu.motion.closing;
        if t.sending || t.job.is_some() || !closing && (!menu.anchored(target, w) || !self.automated && !w.is_window_active()) {
            return None;
        }
        let anchor = menu.anchor;
        let selected = t.active_peer(&d.devices);
        let list = menu.workspace_view(selected, self, w, cx, |s, i, w, cx| {
            if s.work.share.direct.shipment.as_ref().is_some_and(|t| t.peer_cursor().is_some()) {
                s.select_peer(i, w, cx);
            }
        })?;
        self.work.share.direct.shipment.as_mut()?.picker = Some(menu);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) && let Some(t) = &mut s.work.share.direct.shipment {
                t.close_picker();
                cx.notify();
            }
        })))
    }
}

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
        if t.picker.focus.is_focused(w) && !t.sending && t.job.is_none() && !state.devices.is_empty() {
            // The legacy select opens on an arrow without changing the connected
            // device. Only a confirmed choice may request a new destination.
            let Some(i) = t.picker.cursor else {
                if !matches!(key, "space" | "enter" | "f4" | "up" | "down") { return false; }
                if !event.is_held { t.open_picker(&state.devices); }
                return true;
            };
            if matches!(key, "tab" | "escape" | "f4") || mods.alt && key == "up" {
                t.picker.cursor = None;
                return key != "tab";
            }
            let last = state.devices.len();
            let next = match key {
                "enter" | "space" => {
                    if !event.is_held { self.select_peer(i, w, cx); }
                    return true;
                }
                "home" => 0,
                "end" => last,
                "down" => (i + 1).min(last),
                "up" => i.saturating_sub(1),
                "pageup" => i.saturating_sub(8),
                "pagedown" => (i + 8).min(last),
                _ if key.chars().count() == 1 => {
                    let mut prefix = t.device_prefix.take()
                        .filter(|(time, _)| time.elapsed() < Duration::from_millis(800))
                        .map(|(_, text)| text).unwrap_or_default();
                    prefix.push_str(&key.to_lowercase());
                    let found = (0..=last).find(|&n| peer_name(&state.devices, n).to_lowercase().starts_with(&prefix));
                    t.device_prefix = Some((Instant::now(), prefix));
                    found.unwrap_or(i)
                }
                _ => return true,
            };
            t.picker.highlight(next);
            return true;
        }
        if mods.alt { return false; }
        let list = t.selected_list(w);
        if matches!(key, "up" | "down" | "home" | "end" | "pageup" | "pagedown") {
            // At a scroll boundary the next key scrolls the surrounding
            // dialog. It never changes the focused file or destination.
            if let Some(dest) = list {
                let inner = t.visible_scroll(if dest { 62 } else { 61 });
                let previous = inner.offset();
                if Self::scroll_area_key(&inner, key) && previous != inner.offset() { return true; }
            }
            return (in_body || list.is_some()) && Self::scroll_area_key(&t.body, key);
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
    fn open_picker(&mut self, devices: &[Device]) {
        self.device_prefix = None;
        self.picker.highlight(self.active_peer(devices));
    }

    fn active_peer(&self, devices: &[Device]) -> usize {
        self.device.as_ref().and_then(|peer| devices.iter().position(|item| item.same(peer))).map_or(0, |i| i + 1)
    }
}

fn peer_name(devices: &[Device], index: usize) -> &str {
    index.checked_sub(1).and_then(|i| devices.get(i))
        .map_or_else(|| interface::tr("받을 기기를 선택하세요"), |peer| peer.name.as_str())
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
        let select = row().w_full().relative().h(px(((interface::size(13.) * 1.44).round() + 16.).max(32.))).pl(px(13.)).pr(px(3.)).gap(px(6.))
            .border_1().border_color(rgb(c.line)).rounded(c.round(8.)).bg(rgb(c.bg))
            .child(line(label_text, 13., 400., c.ink).flex_1().min_w_0()).child(icon("ToolAngleDown", 12., c.ink))
            .child(canvas(move |r, _, _| bounds.set(Some(r)), |_, _, _, _| {}).absolute().left_0().top_0().size_full());
        let section = col().w_full().flex_none()
            .child(row().w_full().min_h(px(26.)).mb(px(10.))
                .child(label("받을 기기", 13., 600., c.ink)).child(grow()).child(dot(6., tone))
                .child(label(status, 12., 400., tone).ml(px(6.))));
        let section = if running && !t.sending && !d.devices.is_empty() {
            section.child(keyboard::click_with_focus(select, "send-devices".into(), Some(&t.picker.focus), cx, |s, w, cx| {
                let state = &mut s.work.share.direct;
                let Some(t) = &mut state.shipment else { return; };
                t.picker.focus.focus(w, cx);
                if t.picker.cursor.take().is_none() { t.open_picker(&state.devices); }
            }).cursor_default())
        } else { section.child(select.opacity(0.5)) };
        section.child(transfer_hint("리디브 앱에서 이 PC에 연결해 주세요.", c).mt(px(7.)))
    }

    pub(super) fn peer_options(&self, t: &Dialog, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let d = &self.work.share.direct;
        let (cursor, frame) = t.picker.frame(w, cx)?;
        let open = t.picker.cursor.is_some();
        let anchor = t.picker.bounds.get()?.inset(px(-1.));
        let rect = self.content_bounds(anchor);
        let count = d.devices.len() + 1;
        let selected = t.active_peer(&d.devices);
        let h = px(interface::size(28.).max(35.));
        let full = h * count as f32 + px(12.);
        let above = rect.top() - px(12.);
        let below = px(self.height) - rect.bottom() - px(12.);
        let up = full > below && above > below;
        let height = full.min(px(420.)).min(above.max(below).max(px(1.))) * frame.scale;
        let top = if up { rect.top() - px(4.) - height } else { rect.bottom() + px(4.) };
        let pointer = w.last_input_was_keyboard().then(|| w.mouse_position());
        let offset = t.picker.scroll.0.borrow().base_handle.offset().y;
        let rows = uniform_list("device-options", count, cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
            let d = &s.work.share.direct;
            range.map(|i| {
                let text = peer_name(&d.devices, i).to_owned();
                let y = s.titlebar + top + px(6.) + h * i as f32 + offset;
                let bounds = Bounds::new(point(rect.left() + px(6.), y), size(rect.size.width - px(12.), h));
                let hover = pointer.is_some_and(|pos| bounds.contains(&pos));
                let current = i == cursor;
                row().w_full().h(h).px(px(10.)).gap(px(10.)).id(("pick-send-device", i)).rounded(px(6.))
                    .text_color(rgb(if current || hover { c.accent } else { c.ink }))
                    .when(current || hover, |n| n.bg(rgb(if current { c.tint } else { c.hover })))
                    .child(center().size(px(14.)).flex_none().when(selected == i, |n| n.child(icon("Check", 14., c.accent))))
                    .child(div().flex_1().min_w_0().truncate().font(interface::ui_font(450.))
                        .text_size(px(interface::size(13.))).line_height(px(1.4 * interface::size(13.))).child(text))
                    .when(open, |n| n.cursor_pointer()
                        .when(!current, |n| n.hover(move |n| n.bg(rgb(c.hover)).text_color(rgb(c.accent))))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.select_peer(i, w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        })))
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&t.picker.scroll);
        let panel = col().absolute().left(rect.left()).top(top + px(frame.y))
            .w(rect.size.width * frame.scale).h(height).p(px(5.)).opacity(frame.alpha)
            .overflow_hidden().border_1().border_color(rgb(c.edge)).rounded(c.card_radius_or(10.).min(px(16.)))
            .shadow(dropdown_shadow()).bg(rgb(c.card)).child(rows);
        if !open { return Some(panel); }
        Some(panel.occlude().on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
        }).on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if anchor.contains(&e.position) { return; }
            if let Some(t) = &mut s.work.share.direct.shipment { t.picker.cursor = None; }
            cx.notify();
        })))
    }
}

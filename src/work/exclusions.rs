//! Analysis warnings belong to the current queue, including after its warning dialog closes.
use super::*;

fn row_size(organizer: bool) -> (f32, f32) {
    let (size, ratio) = if organizer { (11., 1.6) } else { (12., 1.44) };
    (size, (interface::size(size) * ratio).round())
}

impl Queue {
    pub(super) fn receive_analysis(&mut self, tab: Tab, mut batch: Batch, replace: bool) -> usize {
        if tab == Tab::Renamer && !replace && !self.omitted.is_empty() {
            let mut history = std::mem::take(&mut self.omitted);
            // A successful retry removes the old warning for that path.
            let incoming: HashSet<_> = batch.items.iter().map(|item| key(&item.path))
                .chain(batch.omitted.iter().map(|(path, _)| key(path))).collect();
            history.retain(|(path, _)| !incoming.contains(&key(path)));
            let mut seen = HashSet::new();
            history.extend(batch.omitted.drain(..).filter(|(path, _)| seen.insert(key(path))));
            batch.omitted = history;
        }
        let append = tab == Tab::Organizer && !replace && !self.files.is_empty();
        let added = self.receive(batch, replace);
        if append && added > 0 {
            // Merge separately added batches in the same order used for a single folder drop.
            let active = self.active.map(|i| self.files[i].path.clone());
            self.files.sort_by(|a, b| intake::organizer_order(&a.path, &b.path));
            if let Some(index) = active.and_then(|path| self.files.iter().position(|f| f.path == path)) {
                self.activate(index);
            }
        }
        if replace || self.omitted.is_empty() {
            self.omitted_list = None;
        } else if let Some(list) = &self.omitted_list {
            list.reset_with_uniform_height(self.omitted.len(), px(row_size(tab == Tab::Organizer).1));
        }
        added
    }

    fn toggle_omitted(&mut self) {
        self.omitted_list = if self.omitted_list.is_none() && !self.omitted.is_empty() {
            Some(ListState::new(self.omitted.len(), ListAlignment::Top, px(80.)))
        } else { None };
    }
}

impl Desk {
    fn omitted_rows(&self, slot: usize, state: &ListState, height: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (size, line_height) = row_size(slot == 0);
        let height = height.max(line_height);
        let available = px(if slot == 0 {
            self.width - if self.archive_compact() { 42. } else { 58. }
        } else { (self.width - 56.).min(440.) });
        let entries = &self.work.queues[slot].omitted;
        // An inferred virtual list reports its entire scroll extent to a flex parent.
        // Stop measuring as soon as the visible region is full.
        let used = if entries.len() as f32 * line_height >= height { height } else {
            let mut wrapper = cx.text_system().line_wrapper(interface::ui_font(400.), px(interface::size(size)));
            let mut used = 0.;
            'lines: for (path, reason) in entries {
                for line in format!("{} ({})", filename(path), interface::tr(reason)).lines() {
                    let more = wrapper.wrap_line(&[gpui::LineFragment::text(line)], available,
                        gpui::IndentAdjustment::NoIndent).take((height / line_height).ceil() as usize).count();
                    used += (1 + more) as f32 * line_height;
                    if used >= height { break 'lines; }
                }
            }
            used.clamp(line_height, height)
        };
        let geometry = |list: &ListState| (list.max_offset_for_scrollbar().y, list.scroll_px_offset_for_scrollbar().y);
        let measured = geometry(state);
        let track = measured.0 > px(0.);
        let rows = list(state.clone(), cx.processor(move |s, i: usize, _, _| {
            let Some((path, reason)) = s.work.queues[slot].omitted.get(i) else { return div().into_any_element() };
            let text = format!("{} ({})", filename(path), interface::tr(reason));
            label(text, size, 500., if slot == 0 { s.c.danger } else { s.c.gold })
                .line_height(px(line_height)).w_full().whitespace_normal().into_any_element()
        })).w_full().h(px(used)).flex_none();
        let check = state.clone();
        let previous_width = state.viewport_bounds().size.width;
        let entity = cx.entity_id();
        let view = div().relative().w_full().h(px(used)).flex_none()
            .when(track, |n| n.pr(px(10.)))
            .on_children_prepainted(move |_, w, _| {
                // GPUI discards item height hints on first layout and on width changes.
                // Seed the unseen rows after measurement so dragging can reach the tail.
                if check.viewport_bounds().size.width != previous_width {
                    check.clone().with_uniform_item_height(px(line_height));
                }
                if geometry(&check) != measured { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .child(rows);
        if !track { return view; }
        let (top, height) = shell::thumb_metrics(measured.1, used, f32::from(measured.0));
        let c = self.c;
        let list = state.clone();
        let thumb = div().absolute().right(px(if slot == 0 { -6. } else { -8. })).top(px(top))
            .w(px(6.)).h(px(height)).rounded_full().bg(rgb(c.edge))
            .id(("omitted-thumb", slot)).hover(move |n| n.bg(rgb(c.muted)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                let grab = f32::from(e.position.y - list.viewport_bounds().top()) - top;
                s.drag = Some(Drag::OmittedThumb(grab, slot));
                cx.stop_propagation();
            }));
        view.child(thumb)
    }

    pub(crate) fn drag_omitted(&self, slot: usize, y: f32, grab: f32) {
        let Some(list) = &self.work.queues[slot].omitted_list else { return; };
        let bounds = list.viewport_bounds();
        let height = f32::from(bounds.size.height);
        let max = list.max_offset_for_scrollbar().y;
        let (_, h) = shell::thumb_metrics(list.scroll_px_offset_for_scrollbar().y, height, f32::from(max));
        let pct = ((y - grab - 2. - f32::from(bounds.top())) / (height - h - 4.).max(1.)).clamp(0., 1.);
        if pct >= 1. {
            list.scroll_to_end();
        } else {
            list.set_offset_from_scrollbar(point(px(0.), -max * pct));
        }
    }

    pub(super) fn organizer_skipped_button(&self, bar: Div, cx: &Context<Self>) -> Div {
        let q = &self.work.queues[0];
        if q.omitted.is_empty() { return bar; }
        let c = self.c;
        let key = shell::BarButton::Archive("skipped", 0);
        let t = self.bar_hover.amount(key);
        let chip = row().min_h(px(interface::size(28.))).gap(px(6.)).px(px(8.)).rounded(px(6.))
            .bg(rgb(mix(c.card, c.gold, 0.1 * t))).child(icon("AlertCircle", 14., c.gold))
            .child(label(interface::translated!("분석 제외 {}", number(q.omitted.len())), 13., interface::list_weight(630.), c.gold)
                .text_size(px(13.333)).line_height(px(16.667)));
        let toggle = click(chip, "archive-skipped", cx, |s, _, _| s.work.queues[0].toggle_omitted());
        bar.child(self.bar_button(toggle, key, cx))
    }

    pub(super) fn organizer_skipped(&self, body: Div, cx: &Context<Self>) -> Div {
        let Some(state) = &self.work.queues[0].omitted_list else { return body };
        let c = self.c;
        let panel = col().w_full().flex_none().mt(px(6.)).py(px(6.)).px(px(8.)).bg(c.surface(c.card))
            .rounded(c.round(8.)).border_1().border_color(rgb(c.line))
            .child(self.omitted_rows(0, state, self.height * 0.17 - 14., cx));
        body.child(keyboard::focusable(panel, "archive-skipped-list", cx))
    }

    pub(super) fn renamer_skipped(&self, body: Div, cx: &Context<Self>) -> Div {
        let q = &self.work.queues[1];
        if q.omitted.is_empty() { return body; }
        let c = self.c;
        let open = q.omitted_list.is_some();
        let summary = row().gap(px(4.)).child(label(if open { "▼" } else { "▶" }, 9., 500., c.gold))
            .child(label(interface::translated!("분석 제외 {}", number(q.omitted.len())), 12., 500., c.gold));
        let button = click(summary, "archive-skipped", cx, |s, _, _| s.work.queues[1].toggle_omitted());
        let mut notice = col().absolute().right(px(18.)).bottom(px(5.))
            .occlude().on_mouse_move(cx.listener(Self::drag_in_panel))
            .px(px(10.)).py(px(4.)).rounded(c.round(8.)).bg(rgb(mix(c.card, c.gold, 0.1))).child(button);
        if let Some(state) = &q.omitted_list {
            notice = notice.w(px(460f32.min(self.width - 36.)))
                .child(self.omitted_rows(1, state, self.height * 0.13 - row_size(false).1 - 8., cx));
        }
        body.child(notice)
    }

    pub(crate) fn skipped_key(&self, key: &str, w: &Window) -> bool {
        let slot = match self.work.tab { Tab::Organizer => 0, Tab::Renamer => 1, _ => return false };
        let Some(state) = &self.work.queues[slot].omitted_list else { return false };
        let Some(("archive-skipped" | "archive-skipped-list", _)) = self.toolbar_target(w) else { return false };
        let page = (self.height * if slot == 0 { 0.17 } else { 0.13 } - 32.).max(22.);
        match key {
            "down" => state.scroll_by(px(22.)),
            "up" => state.scroll_by(px(-22.)),
            "pageup" => state.scroll_by(px(-page)),
            "pagedown" => state.scroll_by(px(page)),
            "home" => state.scroll_to(ListOffset::default()),
            "end" => state.scroll_to_end(),
            _ => return false,
        }
        true
    }
}

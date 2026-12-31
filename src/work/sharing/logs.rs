use super::*;

const LIMIT: usize = 5_000;

pub(super) struct Entry {
    stamp: String,
    text: String,
    error: bool,
    edges: std::cell::Cell<Option<Edges>>,
}

#[derive(Clone, Copy)]
struct Edges {
    width: f32,
    height: f32,
    scale: f32,
    top: f32,
    bottom: f32,
}

// Each virtual row is a separate GPUI layout root. Carry the fractional
// pixel to the next row so wrapping and device scaling don't shift PageDown.
// Start at either measured neighbour when scrolling backwards or prepending.
fn row_height(logs: &VecDeque<Entry>, i: usize, width: f32, height: f32, scale: f32) -> f32 {
    let index = logs.len() - 1 - i;
    let current = |j: usize| logs.get(j).and_then(|entry| entry.edges.get())
        .filter(|e| e.width == width && e.scale == scale);
    let fraction = |offset: f32| (offset * scale).rem_euclid(1.) / scale;
    let top = current(index).filter(|e| e.height == height).map(|e| e.top)
        .or_else(|| current(index + 1).map(|e| e.bottom))
        .or_else(|| index.checked_sub(1).and_then(current).map(|e| fraction(e.top - height)))
        .unwrap_or(0.);
    let mut bottom = top;
    let pixels = snapped_height(&mut bottom, height, scale);
    logs[index].edges.set(Some(Edges { width, height, scale, top, bottom: fraction(bottom) }));
    pixels
}

impl Service {
    pub(super) fn note(&mut self, line: String, error: bool) {
        let top = self.lines.logical_scroll_top();
        let follow = top.item_ix == 0 && top.offset_in_item < px(12.);
        if self.logs.len() == LIMIT {
            self.logs.pop_front();
            self.omitted += 1;
        }
        let stamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.logs.push_back(Entry { stamp, text: line, error, edges: Default::default() });
        // Inserting at the front preserves the first visible row, including its offset within wrapped text.
        self.lines.splice(0..0, 1);
        if self.omitted > 0 { self.lines.splice(LIMIT..self.lines.item_count(), 1); }
        if follow { self.lines.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) }); }
    }
}

impl Desk {
    pub(super) fn log_key(&self, key: &str, shift: bool, w: &Window) -> bool {
        let service = &self.work.share;
        if !service.log_focus.is_focused(w) { return false; }
        let action = match key {
            "space" if shift => "pageup",
            "space" => "pagedown",
            "up" | "down" | "pageup" | "pagedown" | "home" | "end" => key,
            _ => return false,
        };
        let list = &service.lines;
        let bounds = list.viewport_bounds();
        let page = keyboard::page_step(bounds.size.height);
        let first = list.logical_scroll_top();
        let backwards = matches!(action, "up" | "pageup" | "home");
        let boundary = if backwards { first.item_ix == 0 && first.offset_in_item <= px(0.) }
            else { list.bounds_for_item(list.item_count().saturating_sub(1))
                .is_some_and(|r| r.bottom() <= bounds.bottom() + px(0.5)) };
        if service.logs.is_empty() || boundary {
            Self::scroll_area_key(&self.service_scroll(58), action);
        } else {
            match action {
                "up" => list.scroll_by(px(-40.)),
                "down" => list.scroll_by(px(40.)),
                "pageup" => list.scroll_by(-page),
                "pagedown" => list.scroll_by(page),
                "home" => list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) }),
                // The last row may never have been measured.
                "end" => list.scroll_to_end(),
                _ => unreachable!(),
            }
        }
        true
    }

    fn service_log_row(&self, i: usize, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.work.share;
        let Some(Entry { stamp, text, error, .. }) = m.logs.iter().rev().nth(i) else {
            return panel::hint(&interface::translated!("이전 기록 {}건 생략", number(m.omitted)), c).py(px(13.));
        };
        let id = (usize::MAX / 2 - (m.logs.len() + m.omitted)) * 2 + i * 2;
        let mut time = panel::sharing_face(11., 400., c.muted);
        time.spacing = 0.;
        let (digits, height) = time.code_lines(stamp, px(300.), w);
        let date_width = digits.first().map_or(0., |line| f32::from(line.width));
        let date = Paragraph::from_lines(stamp, time, height, digits);
        let face = panel::sharing_face(12., 400., if *error { c.danger } else { c.ink });
        let step = leading(face.size, 1.6);
        let message = Paragraph::file_lines(text, face, width - date_width - 12., step, w);
        let inset = ((step - height) * 0.5 + 1.).max(0.);
        let divider = i + 1 < m.logs.len() || m.omitted > 0;
        let extent = message.height() + if divider { 27. } else { 26. };
        row().w_full().items_start().gap(px(12.)).py(px(13.))
            .h(px(row_height(&m.logs, i, width, extent, w.scale_factor())))
            .when(divider, |n| n.border_b_1().border_color(rgb(c.line)))
            .child(self.selectable_paragraph(Passage::ServiceLog, id, date, cx).w(px(date_width)).mt(px(inset)))
            .child(self.selectable_paragraph(Passage::ServiceLog, id + 1, message, cx).flex_1().min_w_0())
    }

    fn log_list(&self, width: f32, cx: &Context<Self>) -> Div {
        self.passages.mount_list();
        let list_state = &self.work.share.lines;
        let geometry = |list: &ListState| (list.viewport_bounds().size, list.max_offset_for_scrollbar().y,
            list.scroll_px_offset_for_scrollbar().y);
        let before = geometry(list_state);
        let height = f32::from(before.0.height);
        let track = before.1 > px(0.) && height > 12.;
        let content = width - if track { 10. } else { 0. };
        let rows = list(list_state.clone(), cx.processor(move |s, i: usize, w, cx| {
            s.service_log_row(i, content, w, cx).into_any_element()
        })).size_full();
        let check = list_state.clone();
        let owner = cx.entity_id();
        let estimate = px(leading(interface::size(12.), 1.6) + 27.);
        let view = div().size_full().relative()
            .when(track, |n| n.pr(px(10.)))
            .on_children_prepainted(move |_, w, _| {
                // The list invalidates its height hints on a width change.
                // Unseen lines still contribute one row to the scrollbar.
                if check.viewport_bounds().size.width != before.0.width {
                    check.clone().with_uniform_item_height(estimate);
                }
                if geometry(&check) != before { w.on_next_frame(move |_, cx| cx.notify(owner)); }
            })
            .child(rows);
        if !track { return view; }
        let (top, h) = shell::thumb_metrics(before.2, height, before.1.into());
        let c = self.c;
        view.child(div().absolute().top(px(top)).right(px(2.)).h(px(h)).w(px(6.)).rounded_full()
            .bg(rgb(c.edge)).hover(|n| n.bg(rgb(c.muted)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                let y = s.work.share.lines.viewport_bounds().top();
                s.drag = Some(Drag::ServiceLogThumb(f32::from(e.position.y - y) - top));
                cx.stop_propagation();
            })))
    }

    pub(crate) fn drag_service_log(&self, y: f32, grab: f32) {
        let list = &self.work.share.lines;
        let bounds = list.viewport_bounds();
        let height = f32::from(bounds.size.height);
        let max = list.max_offset_for_scrollbar().y;
        let (_, h) = shell::thumb_metrics(list.scroll_px_offset_for_scrollbar().y, height, max.into());
        let offset = (y - grab - 2. - f32::from(bounds.top())) / (height - h - 4.).max(1.);
        if offset >= 1. { list.scroll_to_end(); }
        else { list.set_offset_from_scrollbar(point(px(0.), -max * offset.max(0.))); }
    }

    pub(super) fn service_logs(&self, column: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.work.share;
        let inset = (self.width * 0.018).clamp(16., 24.);
        let padding = (self.width * 0.016).clamp(14., 20.);
        let width = (column - (inset + 1.) * 2.).max(1.);
        let body = div().w_full().flex_1().min_h_0().relative();
        let step = leading(interface::size(12.), 1.6);
        let body = if m.logs.is_empty() {
            body.child(panel::hint("서버 로그가 준비되었습니다.", c).line_height(px(step)).py(px(13.)))
        } else {
            body.child(self.log_list(width, cx))
        };
        let count = if interface::current() == 1 { format!("{} logs", number(m.logs.len())) }
            else { interface::translated!("{}건", number(m.logs.len())) };
        let mut title_face = panel::sharing_face(18., 700., c.ink);
        title_face.spacing = -0.04;
        let title = title_face.shape(interface::tr("서버 상태 로그"), w);
        let header = shaped_height(&title, w);
        let fixed = m.direct.open || self.width <= 980.;
        let frame = (padding + 1.) * 2. + header + 8.;
        let mut height = 218.;
        if m.direct.open {
            let limit = 28. * interface::size(12.);
            let mut content = 0.;
            if m.logs.len() as f32 * (step + 27.) - 1. >= limit {
                content = limit;
            } else if !m.logs.is_empty() {
                let mut time = panel::sharing_face(11., 400., c.muted);
                time.spacing = 0.;
                let (digits, _) = time.code_lines("00:00:00", px(300.), w);
                let available = width - digits.first().map_or(0., |line| f32::from(line.width)) - 12.;
                let face = panel::sharing_face(12., 400., c.ink);
                for Entry { text, .. } in &m.logs {
                    content += Paragraph::file_lines(text, face, available, step, w).height() + 27.;
                    if content >= limit + 1. { break; }
                }
                content -= 1.;
            }
            height = (frame + content.min(limit)).max(218.);
        }
        self.sharing_card().w_full().min_h(px(218.)).gap(px(8.))
            .bg(c.surface(mix(c.panel, c.line, 0.15))).rounded(c.card_radius())
            .when(fixed, |n| n.h(px(height)).flex_none()).when(!fixed, |n| n.flex_1())
            .child(row().w_full().gap(px(10.)).child(shaped_caption(title, header)).child(grow())
                .child(panel::state_badge(count, c.accent, c.tint)))
            .child(keyboard::focusable_with_handle(body, "service-log", &m.log_focus, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, leading, row_height};
    use std::collections::VecDeque;

    #[test]
    fn each_row_keeps_its_fractional_edge_when_more_records_arrive() {
        let entry = || Entry { stamp: String::new(), text: String::new(), error: false, edges: Default::default() };
        let mut logs: VecDeque<_> = (0..120).map(|_| entry()).collect();
        for scale in [1., 1.25, 2.] {
            let sizes: Vec<_> = (0..logs.len()).map(|i| 27. + leading(12., 1.6) * (1 + i % 4) as f32).collect();
            let rows: Vec<_> = sizes.iter().enumerate().map(|(i, &h)| row_height(&logs, i, 314., h, scale)).collect();
            let expected = sizes.iter().sum::<f32>() * scale;
            assert!((rows.iter().sum::<f32>() * scale - expected).abs() <= 1.);
            logs.push_back(entry());
            let newest = row_height(&logs, 0, 314., 46.1875, scale);
            assert!(((rows.iter().sum::<f32>() + newest - 46.1875) * scale - expected).abs() <= 1.);
            for (i, &h) in sizes.iter().enumerate() {
                assert_eq!(row_height(&logs, i + 1, 314., h, scale), rows[i]);
            }
        }
    }
}


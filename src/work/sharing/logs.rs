use super::*;

const LIMIT: usize = 5_000;

impl Service {
    pub(super) fn note(&mut self, line: String, error: bool) {
        let top = self.lines.logical_scroll_top();
        let follow = top.item_ix == 0 && top.offset_in_item < px(12.);
        if self.logs.len() == LIMIT {
            self.logs.pop_front();
            self.omitted += 1;
        }
        let stamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.logs.push_back((stamp, line, error));
        // Inserting at the front preserves the first visible row, including its offset within wrapped text.
        self.lines.splice(0..0, 1);
        if self.omitted > 0 { self.lines.splice(LIMIT..self.lines.item_count(), 1); }
        if follow { self.lines.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) }); }
    }

    pub(super) fn log_key(&self, key: &str, w: &Window) -> bool {
        if !self.log_focus.is_focused(w) || self.logs.is_empty() { return false; }
        let page = self.lines.viewport_bounds().size.height;
        match key {
            "up" => self.lines.scroll_by(px(-46.)),
            "down" => self.lines.scroll_by(px(46.)),
            "pageup" => self.lines.scroll_by(-page),
            "pagedown" | "space" => self.lines.scroll_by(page),
            "home" => self.lines.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) }),
            "end" => self.lines.scroll_to_reveal_item(self.lines.item_count() - 1),
            _ => return false,
        }
        true
    }
}

impl Desk {
    fn service_log_row(&self, i: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.work.share;
        let Some((stamp, text, error)) = m.logs.iter().rev().nth(i) else {
            return panel::hint(&interface::translated!("이전 기록 {}건 생략", number(m.omitted)), c).py(px(13.));
        };
        let id = (usize::MAX / 2 - (m.logs.len() + m.omitted)) * 2 + i * 2;
        let date = div().font_family("Consolas").text_size(px(interface::size(11.))).text_color(rgb(c.muted)).flex_none();
        let message = div().flex_1().min_w_0().whitespace_normal().text_size(px(interface::size(12.)))
            .line_height(px(interface::size(19.2))).text_color(rgb(if *error { c.danger } else { c.ink }));
        row().w_full().items_start().gap(px(12.)).py(px(13.)).min_h(px(46.))
            .when(i + 1 < m.logs.len() || m.omitted > 0, |n| n.border_b_1().border_color(rgb(c.line)))
            .child(self.selectable(date, Passage::ServiceLog, id, stamp.clone(), cx))
            .child(self.selectable(message, Passage::ServiceLog, id + 1, text.clone(), cx))
    }

    pub(super) fn service_logs(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.work.share;
        let body = div().w_full().flex_1().min_h_0().relative();
        let body = if m.logs.is_empty() {
            body.child(panel::hint("서버 로그가 준비되었습니다.", c).py(px(13.)))
        } else {
            self.passages.mount_list();
            body.child(list(m.lines.clone(), cx.processor(|s, i: usize, _, cx| {
                s.service_log_row(i, cx).into_any_element()
            })).size_full())
        };
        let count = if interface::current() == 1 { format!("{} logs", number(m.logs.len())) }
            else { interface::translated!("{}건", number(m.logs.len())) };
        let fixed = m.direct.open || self.width <= 980.;
        let height = if m.direct.open { (83. + m.logs.len() as f32 * 46.).clamp(218., 418.) } else { 218. };
        col().w_full().px(px((self.width * 0.018).clamp(16., 24.))).py(px((self.width * 0.016).clamp(14., 20.))).min_h(px(218.)).gap(px(8.))
            .bg(c.surface(mix(c.panel, c.line, 0.15))).border_1().border_color(rgb(c.line)).rounded(c.card_radius())
            .when(fixed, |n| n.h(px(height)).flex_none()).when(!fixed, |n| n.flex_1())
            .child(row().w_full().gap(px(8.)).child(label("서버 상태 로그", 17., 680., c.ink)).child(grow())
                .child(row().h(px(22.)).gap(px(5.)).px(px(8.)).rounded_full().bg(rgb(c.tint)).child(dot(4., c.accent))
                    .child(label(count, 11., 570., c.accent))))
            .child(keyboard::focusable_with_handle(body, "service-log", &m.log_focus, cx))
    }
}


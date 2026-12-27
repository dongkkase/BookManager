use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn table_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = &self.studio().matrix;
        if m.composing(cx) { return true; }
        if self.studio().dialog == Dialog::Table(false) { return self.table_picker_key(e, w, cx); }
        let key = e.keystroke.key.as_str();
        if key == "enter" && !e.is_held {
            self.select_table_cells(w, cx);
        } else if matches!(key, "up" | "down") && let Some(i) = m.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)) {
            m.step(i, key == "up", w, cx);
        } else { return false; }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn range_dialog(&self, w: &Window, cx: &Context<Self>) -> Div {
        let hint = label("셀을 드래그하거나 범위 선택 후 병합하세요. 열 경계는 드래그로 조절할 수 있습니다.", 11., 450., self.c.muted)
            .w_full().whitespace_normal().line_height(px(interface::size(18.7)));
        col().w_full().p(px(self.writer_insets().0)).gap(px(14.)).child(hint)
            .child(col().w_full().gap(px(12.)).children([0, 2].map(|i| {
                row().w_full().gap(px(12.)).child(self.table_number(i, w, cx)).child(self.table_number(i + 1, w, cx))
            })))
    }

    pub(in crate::work::tools::writer) fn range_footer(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let pad = self.writer_insets().0;
        let apply = center().h(px(interface::row_height(36.))).px(px(13.)).rounded(px(9.)).bg(rgb(c.accent))
            .child(label("셀 범위 선택", 13., 630., c.button));
        let button = if self.studio().matrix.selection(cx).is_ok() {
            click(apply, "table-range", cx, Self::select_table_cells)
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12)))).active(|n| n.opacity(0.83)).into_any_element()
        } else { apply.opacity(0.42).into_any_element() };
        row().w_full().flex_none().px(px(pad)).py(px(if pad == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line)).child(grow()).child(button)
    }
}

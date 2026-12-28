use super::*;
use super::super::draft::Edit;
use super::super::super::format::Style;
use crate::writer::table::Action as Cell;

impl Desk {
    pub(super) fn template_controls(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.studio().presets;
        let Some(s) = m.session.as_ref() else { return div(); };
        let range = m.body.read(cx).range();
        let mut bar = row().gap(px(4.)).flex_wrap().w_full().flex_none().p(px(7.)).border_b_1().border_color(rgb(c.line));
        let mut index = 0usize;
        let mut add = |glyph: &'static str, title: &'static str, edit: Edit| {
            let key = index;
            index += 1;
            let active = matches!(edit, Edit::Text(style) if s.on(style, range.start));
            let enabled = match &edit {
                Edit::History(redo) => s.history.available(&Scope::Text(s.current().id.clone()), *redo),
                _ => true,
            };
            let item = center().size(px(interface::row_height(30.))).rounded(px(6.))
                .when(active, |n| n.bg(rgb(c.tint))).child(icon(glyph, 14., if active { c.accent } else { c.ink }));
            if !enabled { return item.opacity(0.38); }
            let button = button(item, ("tmpl-tool", key), c, cx, move |d, w, cx| d.draft_edit(edit.clone(), w, cx));
            div().child(explain(button, title, c))
        };
        bar = bar.child(add("ToolRotateLeft", "실행 취소", Edit::History(false)))
            .child(add("ToolRotateRight", "다시 실행", Edit::History(true)));
        for k in 1..=3 { bar = bar.child(self.writer_option(k, true, cx)); }
        for (glyph, title, style) in [
            ("ToolBold", "굵게", Style::Mark("bold")), ("ToolItalic", "기울임", Style::Mark("italic")),
            ("ToolUnderline", "밑줄", Style::Mark("underline")), ("ToolListUl", "글머리 목록", Style::Paragraph(Block::List(false))),
            ("ToolListOl", "번호 목록", Style::Paragraph(Block::List(true))), ("ToolAlignLeft", "왼쪽", Style::Align("left")),
            ("ToolAlignCenter", "가운데", Style::Align("center")), ("ToolAlignRight", "오른쪽", Style::Align("right")),
        ] {
            bar = bar.child(add(glyph, title, Edit::Text(style)));
        }
        bar = bar.child(add("ToolTableCells", "표 삽입", Edit::Insert));
        if s.flow.table(&s.current().content, &range).is_ok() {
            for (glyph, title, op) in [
                ("Plus", "행 추가", Cell::Insert { column: false, after: true }),
                ("ToolTableColumns", "열 추가", Cell::Insert { column: true, after: true }),
                ("ToolTrash", "행 삭제", Cell::Delete { column: false }),
                ("ToolTrash", "열 삭제", Cell::Delete { column: true }),
                ("ToolLayerGroup", "병합", Cell::Merge), ("ToolScissors", "분할", Cell::Split),
            ] {
                bar = bar.child(add(glyph, title, Edit::Change(op)));
            }
        }
        bar
    }
}

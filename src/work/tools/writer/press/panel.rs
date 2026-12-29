use super::*;
use crate::shell::BarButton;

impl Desk {
    pub(in crate::work::tools::writer) fn source_area(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let compare = t.press.compare;
        let tab = t.writer_css_tab().map_or(0, |local| if local { 2 } else { 1 });
        let mut header = row().w_full().gap(px(5.)).flex_wrap().flex_none();
        for (i, (glyph, title)) in [
            (Some("ToolFileCode"), "소스"), (Some("ToolPalette"), "공통 CSS"), (Some("ToolFileCode"), "현재 장 CSS"),
            (None, if compare { "코드만 보기" } else { "나란히 보기" }),
            (Some("ToolEye"), "미리보기"), (Some("ToolBookOpen"), "북매니저 뷰어"),
        ].into_iter().enumerate() {
            let key = BarButton::ToolAction("writer-source", i);
            let amount = self.bar_hover.amount(key);
            let color = if i == tab { c.accent } else { c.ink };
            let node = center().flex_none().gap(px(7.)).px(px(11.)).h(px(((interface::size(11.) * 1.44).round() + 14.).max(28.)))
                .border_1().border_color(rgb(if i == tab { c.accent } else { c.line })).rounded(px(7.))
                .bg(rgb(if i == tab { c.tint } else { mix(c.soft, c.hover, amount) }))
                .children(glyph.map(|g| center().size(px(16.)).flex_none().child(icon(g, 14., color)))).child(label(title, 11., 400., color));
            header = header.child(self.bar_button(click(node, ("writer-source", i), cx, move |d, w, cx| match i {
                0 => d.source_tab(None, w, cx),
                1 | 2 => d.source_tab(Some(i == 2), w, cx),
                3 => d.toggle_source_proof(w, cx),
                4 => d.writer_device(w, cx),
                _ => d.proof_reader(w, cx),
            }), key, cx));
        }
        let narrow = self.width <= if t.compact { 900. } else { 1110. };
        let hint = |text: &'static str| label(text, 11., 400., c.muted).whitespace_normal()
            .line_height(px(interface::size(11.) * 1.7)).flex_none();
        let mut code = col().min_w_0().flex_1().min_h(px(400.)).h_full().gap(px(8.)).child(header);
        let editor = if tab != 0 {
            let css = t.css.read(cx);
            let mut actions = row().w_full().flex_wrap().flex_none().gap(px(8.));
            for (i, (glyph, title)) in [("ToolPalette", "CSS 프리셋"), ("ToolFloppyDisk", "프리셋으로 저장")].into_iter().enumerate() {
                let action = center().flex_none().h(px(interface::row_height(32.))).px(px(11.)).gap(px(7.))
                    .border_1().border_color(rgb(c.line)).rounded(px(7.)).child(center().size(px(16.)).child(icon(glyph, 14., c.ink)))
                    .child(label(title, 12., 400., c.ink));
                actions = if i == 1 && !css.text().chars().any(|ch| !ch.is_whitespace()) {
                    actions.child(action.opacity(0.4))
                } else {
                    actions.child(button(action, if i == 0 { "css-browse" } else { "css-seed" }, c, cx,
                        move |d, w, cx| d.sheet_library(i == 1, w, cx)))
                };
            }
            code = code.child(hint("기본 스타일 → 공통 CSS → 현재 장 CSS 순서로 적용됩니다. 변경은 미리보기와 EPUB에 반영됩니다.").w_full())
                .child(actions.child(hint("선택한 코드가 있으면 선택 부분만 저장합니다.").max_w_full()))
                .when(t.press.styles.applied, |n| n.child(hint("프리셋을 적용했습니다. 코드 편집기에서 실행 취소하거나 미리보기로 확인할 수 있습니다.").w_full()));
            if let Some(problem) = css.css_error() {
                code = code.child(label(problem.message(&css.text().to_string()), 12., 400., c.danger)
                    .flex_none().w_full().whitespace_normal());
            } else {
                code = code.child(hint("CSS 적용 준비됨 · 입력 내용은 자동 저장됩니다.").w_full());
            }
            t.css.clone()
        } else {
            code = code.child(hint("생성되는 XHTML을 확인하는 화면입니다. 본문은 편집 탭에서 수정하세요.").w_full());
            t.press.pane.clone()
        };
        code = code.child(div().w_full().flex_1().min_h(px(260.)).bg(rgb(c.card)).border_1().border_color(rgb(c.edge))
            .rounded(px(5.)).overflow_hidden().child(editor));
        let mut stage = row().items_stretch().w_full().h_full().min_h(px(456.)).gap(px(14.)).p(px(18.));
        if compare && narrow {
            stage = col().w_full().h(px(1095.)).gap(px(14.)).p(px(18.))
                .child(div().h(px(495.)).w_full().flex_none().child(code))
                .child(div().h(px(550.)).w_full().flex_none().child(self.comparison_stage(cx)));
        } else {
            stage = stage.child(code);
            if compare { stage = stage.child(self.comparison_stage(cx)); }
        }
        col().w_full().flex_1().min_h_0().bg(rgb(c.soft))
            .child(div().id("write-source-stack").size_full().overflow_y_scroll().child(stage))
    }

}

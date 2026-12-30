use super::*;
use crate::shell::BarButton;

impl Desk {
    pub(in crate::work::tools::writer) fn source_area(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let compare = t.press.compare;
        let tab = t.writer_css_tab().map_or(0, |local| if local { 2 } else { 1 });
        let caption = |title: &'static str| {
            let size = interface::size(11.);
            label(title, 11., 400., c.muted).text_size(px(size - interface::size(13.) * 0.018))
        };
        let mut header = row().w_full().gap(px(5.)).flex_wrap().flex_none();
        for (i, (glyph, title)) in [
            (Some("ToolFileCode"), "소스"), (Some("ToolPalette"), "공통 CSS"), (Some("ToolFileCode"), "현재 장 CSS"),
            (None, if compare { "코드만 보기" } else { "나란히 보기" }),
            (Some("ToolEye"), "미리보기"), (Some("ToolBookOpen"), "북매니저 뷰어"),
        ].into_iter().enumerate() {
            let key = BarButton::ToolAction("writer-source", i);
            let amount = self.bar_hover.amount(key);
            let color = if i == tab { c.accent } else { c.ink };
            let node = center().flex_none().gap(px(7.)).px(px(11.)).h(px(((interface::size(11.) * 1.45).round() + 14.).max(28.)))
                .border_1().border_color(rgb(if i == tab { c.accent } else { c.line })).rounded(px(7.))
                .bg(rgb(if i == tab { c.tint } else { mix(c.soft, c.tint, amount) }))
                .children(glyph.map(|g| center().size(px(16.)).flex_none().child(icon(g, 14., color)))).child(caption(title).text_color(rgb(color)));
            header = header.child(self.bar_button(keyboard::click_with_focus(node, ("writer-source", i).into(),
                Some(&t.press.tabs[i]), cx, move |d, w, cx| match i {
                0 => d.source_tab(None, w, cx),
                1 | 2 => d.source_tab(Some(i == 2), w, cx),
                3 => d.toggle_source_proof(w, cx),
                4 => d.writer_device(w, cx),
                _ => d.proof_reader(w, cx),
            }), key, cx));
        }
        let narrow = self.width <= if t.compact { 900. } else { 1110. };
        let hint = |text: &'static str| caption(text).whitespace_normal()
            .line_height(px(interface::size(11.) * 1.7)).flex_none();
        let mut code = col().min_w_0().flex_1().min_h_full().gap(px(8.)).child(header);
        let editor = if tab != 0 {
            let css = t.css.read(cx);
            let mut actions = row().w_full().flex_wrap().flex_none().gap(px(8.));
            for (i, (glyph, title)) in [("ToolPalette", "CSS 프리셋"), ("ToolFloppyDisk", "프리셋으로 저장")].into_iter().enumerate() {
                let key = BarButton::ToolAction("writer-css-preset", i);
                let action = center().flex_none().h(px((interface::size(12.) * 1.43).round().max(18.) + 14.)).px(px(11.)).gap(px(7.))
                    .border_1().border_color(rgb(c.line)).rounded(px(7.))
                    .bg(rgb(mix(c.soft, c.tint, self.bar_hover.amount(key)))).child(center().size(px(16.)).child(icon(glyph, 14., c.ink)))
                    .child(label(title, 12., 400., c.ink));
                actions = if i == 1 && !css.text().chars().any(|ch| !ch.is_whitespace()) {
                    actions.child(action.opacity(0.4))
                } else {
                    actions.child(self.bar_button(click(action, if i == 0 { "css-browse" } else { "css-seed" }, cx,
                        move |d, w, cx| d.sheet_library(i == 1, w, cx)), key, cx))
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
            .rounded(px(5.))
            .relative().overflow_hidden().child(div().absolute().inset_0().child(editor)));
        let scroll = &t.press.scroll;
        let stage = if compare && narrow {
            col().child(div().h(px(495.)).w_full().flex_none().child(code))
                .child(div().h(px(550.)).w_full().flex_none().child(self.comparison_stage(cx)))
        } else {
            // The editor may grow beyond the viewport while the preview stays one screen tall.
            row().items_start().child(code)
                .when(compare, |n| n.child(self.comparison_stage(cx).min_h(px(420.))))
        };
        let stack = stage.size_full().gap(px(14.)).p(px(18.))
            .when(scroll.max_offset().y > px(0.), |n| n.pr(px(28.)))
            .id("write-source-stack").overflow_y_scroll();
        col().w_full().flex_1().min_h_0().bg(rgb(c.soft))
            .child(self.scroll_region(stack, scroll, 92, cx))
    }

}

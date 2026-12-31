//! The metadata dialog and preferences edit different drafts, but both show
//! the same exclusion fields and chip controls.
use super::*;

pub(crate) fn type_label(name: &str) -> &str {
    match (name, interface::current()) {
        ("만화", 2) => "漫画",
        ("오디오북", 1) => "Audiobooks",
        _ => interface::tr(name),
    }
}

pub(crate) fn reveal_remove(scroll: &ScrollHandle, index: usize) {
    let Some(mut button) = scroll.bounds_for_item(index) else {
        scroll.scroll_to_item(index);
        return;
    };
    // Focus belongs to the small button in the middle of the chip.
    let height = px(interface::size(11.).max(16.));
    button.origin += scroll.offset();
    button.origin.y += (button.size.height - height) * 0.5;
    button.size.height = height;
    keyboard::reveal_in_padded_view(scroll, button, px(1.));
}

pub(crate) fn entry() -> Div {
    row().min_h(px((interface::size(12.) * 1.5).max(24.))).flex_grow_1().flex_shrink_0()
        .flex_basis(px(120.)).min_w(px(90.)).px(px(4.)).line_height(px(interface::size(12.) * 1.3))
}

pub(crate) fn chip(text: &str, remove: Stateful<Div>, c: Colors) -> Div {
    row().max_w_full().min_h(px((interface::size(12.) * 1.5).max(24.))).px(px(8.)).py(px(3.)).gap(px(4.))
        .rounded(px(6.)).bg(rgb(c.tint))
        .child(line(text.to_owned(), 12., 550., c.accent).line_height(px(interface::size(12.) * 1.1))).child(remove)
}

pub(crate) fn field(focused: bool, scroll: &ScrollHandle, c: Colors) -> Div {
    let gutter = if scroll.max_offset().y > px(0.) { 10. } else { 0. };
    row().relative().w_full().min_w_0().flex_wrap().gap(px(6.)).min_h(px(39.)).max_h(px(130.))
        .pl(px(7.)).pr(px(7. + gutter)).py(px(6.)).border_1().rounded(px(8.)).cursor_text().bg(rgb(c.card))
        .border_color(rgb(if focused { c.accent } else { c.edge }))
        .when(focused, |n| n.shadow(vec![outline_ring(c.tint, 2.)]))
        .font(interface::ui_font(450.)).text_size(px(interface::size(12.)))
}

pub(crate) fn rule(group: usize, width: f32, input: impl IntoElement, c: Colors) -> Div {
    let (title, hint) = crate::providers::FILTER_LABELS[group];
    let title = explain(label(title, 12., 580., c.ink).pr(px(10.)).whitespace_normal()
        .line_height(px((interface::size(12.) * 1.42).round())).id(("meta-label", group)), hint, c);
    if width <= 465. {
        col().w_full().flex_none().gap(px(5.)).child(title).child(input)
    } else {
        row().w_full().flex_none().child(div().w(relative(0.25)).min_w(px(148.)).flex_none().child(title))
            .child(div().min_w_0().flex_1().child(input))
    }
}

pub(crate) fn hint(text: &'static str, c: Colors) -> Div {
    label(text, 12., 450., c.muted).whitespace_normal().line_height(px(interface::size(12.) * 1.5))
}

impl Desk {
    pub(crate) fn exclusion_list(&self, chips: Stateful<Div>, scroll: &ScrollHandle, group: usize, cx: &Context<Self>) -> Div {
        self.scroll_region(chips.overflow_y_scroll(), scroll, 94 + group, cx).flex_none()
    }

    pub(crate) fn search_exclusions(&self, mut rule: impl FnMut(usize) -> Div) -> Div {
        let c = self.c;
        let small = self.height <= 740.;
        let mut rows = col().flex_none().w_full();
        for (icon_name, title, caption, range) in [
            ("SearchX", "검색 결과 제외", "제목에 단어가 포함되거나 장르·태그가 일치하는 책은 목록과 자동 매칭에서 숨깁니다.", 0..2),
            ("Tags", "메타데이터 적용 시 태그 제외", "검색 결과는 유지하고, 선택하거나 자동 매칭할 때 해당 장르·태그만 뺍니다.", 2..3),
        ] {
            let mut section = col().flex_none().py(px(if small { 10. } else { 18. })).w_full()
                .border_t_1().border_color(rgb(c.line))
                .child(row().gap(px(8.)).child(icon(icon_name, 17., c.accent))
                    .child(label(title, 15., interface::list_weight(650.), c.ink).line_height(px(interface::size(21.))).whitespace_normal()))
                .child(hint(caption, c).line_height(px(interface::size(12.) * 1.55)).mt(px(6.))
                    .mb(px(if small { 8. } else { 14. })));
            for i in range {
                section = section.child(rule(i).when(i == 1, |n| n.mt(px(7.))));
            }
            rows = rows.child(section);
        }
        rows.child(hint("Enter 또는 쉼표로 항목을 추가합니다.", c))
    }
}

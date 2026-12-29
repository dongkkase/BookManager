use super::*;

impl Desk {
    fn preset_color(&self, i: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.studio().presets;
        let input = &m.inputs[i];
        let raw = input.read(cx).content.trim().trim_start_matches('#');
        let value = (raw.len() == 6).then(|| u32::from_str_radix(raw, 16).ok()).flatten();
        let sample = value.unwrap_or(if i == 6 { 0x282923 } else { 0xffffff });
        let mut swatch = center().flex_none().w(px(30.)).h(px(interface::row_height(38.))).p(px(3.))
            .rounded(px(6.)).border_1().border_color(rgb(c.edge));
        if let Some(value) = value {
            swatch = swatch.child(div().size_full().rounded(px(3.)).bg(rgb(value)));
        } else {
            swatch = swatch.child(col().size_full().overflow_hidden().rounded(px(3.)).children((0..6).map(|y|
                row().w_full().flex_1().children((0..5).map(move |x|
                    div().h_full().flex_1().bg(rgb(if (x + y) % 2 == 0 { 0x8b8f8c } else { 0xc9ceca })))))));
        }
        let swatch = button(swatch, ("preset-ink", i), c, cx, move |d, w, cx| {
            let owner = d.studio().presets.format.id().to_owned();
            if d.pick_color(sample, move |s| s.in_studio() && s.menu == Menu::Writer &&
                s.studio().dialog == Dialog::Presets(Page::Formats) && s.studio().presets.format.id() == owner
                && s.studio().presets.confirm.is_none(),
                move |s, rgb, w, cx| s.studio().presets.inputs[i].update(cx, |f, cx| f.set(&format!("#{rgb:06x}"), w, cx)),
                w, cx) { return; }
            let input = &d.studio().presets.inputs[i];
            input.update(cx, |f, cx| f.highlight_all(w, cx));
            input.focus_handle(cx).focus(w, cx);
        });
        let clear = center().px(px(5.)).h(px(interface::row_height(32.))).flex_none()
            .border_1().border_color(rgb(c.line)).rounded(px(7.)).child(label("지정 해제", 12., 400., c.ink));
        let mut set = row().w_full().gap(px(4.)).child(swatch)
            .child(div().flex_1().min_w_0().child(field(input, c, w, cx)));
        if raw.is_empty() { set = set.child(clear.opacity(0.42)); }
        else {
            set = set.child(button(clear, ("preset-clear", i), c, cx, move |d, w, cx| {
                d.studio().presets.inputs[i].update(cx, |f, cx| f.set("", w, cx));
            }));
        }
        let note = if i == 6 { "지정 해제하면 책의 기본 글자색을 따릅니다." } else { "지정 해제하면 이 형식에서 배경색을 따로 칠하지 않습니다." };
        col().w_full().gap(px(7.)).child(set).child(hint(note, c.muted))
    }

    pub(super) fn format_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.studio().presets;
        let pair = |l: Div, r: Div| row().w_full().flex_none().items_start().gap(px(10.)).child(l).child(r);
        let form = |label, control| div().w_full().flex_none().child(named(label, control, c));
        let option = |k| self.writer_option(k, m.confirm.is_none(), cx);
        let numeric = |i: usize, title| named(title, field(&m.inputs[i], c, w, cx), c);
        let alignment = col().w_full().gap(px(7.)).child(option(4))
            .child(hint("기본 설정 따르기를 선택하면 책의 기본 정렬을 사용합니다.", c.muted));
        let mut form = col().w_full().gap(px(10.))
            .child(form("형식 이름", field(&m.name, c, w, cx))).child(form("설명", field(&m.description, c, w, cx)))
            .child(pair(named("기본 문단 종류", option(0), c), named("글꼴", option(1), c)))
            .child(pair(numeric(0, "글자 크기 (px)"), numeric(1, "줄 간격")))
            .child(pair(named("굵게", option(2), c), named("기울임", option(3), c)))
            .child(pair(named("글자색", self.preset_color(6, w, cx), c), named("텍스트 배경색", self.preset_color(7, w, cx), c)))
            .child(pair(named(editor_label("정렬"), alignment, c), numeric(5, "첫 줄 들여쓰기·내어쓰기 (em)")))
            .child(pair(numeric(2, "문단 앞 간격 (em)"), numeric(3, "문단 뒤 간격 (em)")))
            .child(pair(named("문단 들여쓰기", option(5), c), div().flex_1()))
            .child(hint("‘기본 설정 따르기’는 이 형식에서 값을 따로 지정하지 않는 옵션입니다. 숫자 입력을 비워도 책의 기본 설정을 따릅니다.", c.muted).w_full());
        if !m.name.read(cx).content.trim().is_empty() && !m.parsed(cx).is_ok_and(|f| f.validate().is_ok()) {
            form = form.child(hint("형식 이름과 설정값을 확인하세요. 색상은 #RRGGBB 형식입니다.", c.danger).w_full());
        }
        form
    }
}

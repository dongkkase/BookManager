use super::*;

fn code(value: &str) -> Option<u32> {
    u32::from_str_radix(value.strip_prefix('#')?, 16).ok()
}

fn next_color(i: usize, key: &str) -> Option<usize> {
    let (lo, hi) = if i < 20 { (0, 19) } else { (20, 29) };
    Some(match key {
        "home" => lo,
        "end" => hi,
        "left" => i.saturating_sub(1).max(lo),
        "right" => (i + 1).min(hi),
        "up" => i.saturating_sub(10).max(lo),
        "down" => (i + 10).min(hi),
        _ => return None,
    })
}

impl Desk {
    fn set_swatch(&mut self, page: Page, i: usize, apply: bool, w: &mut Window, cx: &mut Context<Self>) {
        let form = &mut self.studio_mut().typography;
        form.slot = i.checked_sub(20);
        form.notice = None;
        let value = if let Some(slot) = form.slot {
            form.palette.as_ref().and_then(|p| p.values[slot].clone())
        } else { Some(format!("#{:06x}", color::BASIC[i])) };
        if let Some(value) = value {
            form.field.update(cx, |f, cx| f.set(&value, w, cx));
            if apply { self.set_text_color(page, &value, w, cx); }
        }
        cx.notify();
    }

    fn typeface_chips(&self, page: Page, from: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let f = &self.studio().typography;
        let selected = color::hex(&f.field.read(cx).content);
        let height = (410. - 2. - 2. * self.writer_insets().0 - 45.) / 10.;
        let chips = (from..from + 10).map(|i| {
            let (fill, pressed) = if i < 20 {
                let value = color::BASIC[i];
                (Some(value), selected.as_deref().and_then(code) == Some(value))
            } else {
                (f.palette.as_ref().and_then(|p| p.values[i - 20].as_deref()).and_then(code), f.slot == Some(i - 20))
            };
            let hint = if let Some(color) = fill { format!("#{color:06X}") }
                else { format!("{} {}", interface::tr("빈 색상 칸"), i - 19) };
            let node = center().relative().flex_1().min_w_0().h_full().rounded(px(4.)).border_1()
                .border_color(rgb(if pressed { c.accent } else { mix(c.line, c.ink, 0.35) }))
                .when_some(fill, |n, value| n.bg(rgb(value)))
                .when(pressed, |n| n.border_2().shadow(shadow((c.accent << 8) | 0x66, 0., 3.)))
                .when(fill.is_none(), |n| n.border_dashed().child(icon("Plus", 12., c.muted)));
            let id = ("ink-swatch", i);
            let chip = keyboard::focusable(node, id, cx).cursor_pointer()
                .hover(move |n| n.border_2().border_color(rgb(c.accent)))
                .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    s.focus_popup_option(id, w, cx);
                    s.set_swatch(page, i, e.click_count() >= 2, w, cx);
                    cx.stop_propagation();
                }))
                .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.modifiers.modified() { return; }
                    let key = e.keystroke.key.as_str();
                    if let Some(next) = next_color(i, key) {
                        s.focus_popup_option(("ink-swatch", next), w, cx);
                    } else if matches!(key, "enter" | "space") {
                        if !e.is_held { s.set_swatch(page, i, false, w, cx); }
                    } else { return; }
                    w.prevent_default();
                    cx.stop_propagation();
                }));
            explain(chip, hint, c)
        });
        row().flex_none().h(px(height)).w_full().gap(px(5.)).children(chips)
    }

    pub(in crate::work::tools::writer) fn typeface_dialog(&self, page: Page, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let Some(s) = &t.session else { return div(); };
        let background = page == Page::Background;
        let base = s.project().style["color"].as_str().and_then(code).unwrap_or(0x282923);
        let swatch = div().size(px(18.)).rounded(px(3.)).border_1().border_color(rgb(c.edge)).when(!background, |n| n.bg(rgb(base)));
        let count = t.typography.palette.as_ref().map_or(0, |p| p.values.iter().flatten().count());
        let reset = if background { "텍스트 배경색 제거" } else { "기본 글자색으로 되돌리기" };
        let reset = row().w_full().h(px(interface::row_height(32.))).px(px(11.)).gap(px(7.))
            .border_1().border_color(rgb(c.line)).rounded(px(6.)).child(swatch).child(line(reset, 12., 470., c.ink));
        let text = |s: &'static str| label(s, 11., 460., c.muted).w_full().whitespace_normal().line_height(px(interface::size(18.7)));
        let heading = |s: &'static str| label(s, 12., 570., c.ink);
        let padding = self.writer_insets().0;
        col().w_full().p(px(padding)).gap(px(12.))
            .when(self.keys.scroll.max_offset().y > px(0.), |n| n.pr(px(padding + 8.)))
            .child(text("색상 칸을 더블클릭하거나 색상을 고른 뒤 적용하세요. 선택한 글자 또는 이후 입력할 글자에 적용됩니다."))
            .child(button(reset, "ink-reset", c, cx, move |d, w, cx| d.set_text_color(page, "", w, cx)))
            .child(col().w_full().mt(px(4.)).gap(px(8.)).child(heading("기본 색상"))
                .child(col().gap(px(5.)).child(self.typeface_chips(page, 0, cx)).child(self.typeface_chips(page, 10, cx))))
            .child(col().w_full().mt(px(4.)).gap(px(8.)).child(row().child(heading("사용자 지정 색상")).child(grow())
                .child(label(format!("{count} / 10"), 11., 460., c.muted))).child(self.typeface_chips(page, 20, cx)))
            .child(text("최대 10개를 저장해 다른 책에서도 사용합니다. 색상 칸을 선택하면 덮어쓰기·삭제할 수 있습니다."))
    }

    pub(in crate::work::tools::writer) fn typeface_footer(&self, page: Page, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let form = &self.studio().typography;
        let background = page == Page::Background;
        let (padding, _, height) = self.writer_insets();
        let value = color::hex(&form.field.read(cx).content);
        let sample = value.as_deref().and_then(code).or_else(|| code(&form.initial)).unwrap_or(0x282923);
        let filled = form.slot.is_some_and(|i| form.palette.as_ref().is_some_and(|p| p.values[i].is_some()));
        let can_save = value.is_some() && form.palette.as_ref().is_some_and(|p|
            form.slot.is_some() || p.values.iter().any(|v| v.is_none() || *v == value));
        let swatch = center().h(px(interface::row_height(height))).w(px(42.)).flex_none().bg(rgb(c.soft)).border_1().border_color(rgb(c.line)).rounded(px(6.))
            .child(div().w(px(30.)).h(px(17.)).border_1().border_color(rgb(c.edge)).bg(rgb(sample)));
        let swatch = button(swatch, "ink-picker", c, cx, move |d, w, cx| {
            let owner = d.studio().session.as_ref().map(|s| s.work.id.clone());
            if d.pick_color(sample, move |s| s.in_studio() && s.menu == Menu::Writer
                && s.studio().session.as_ref().map(|s| &s.work.id) == owner.as_ref()
                && s.studio().dialog == Dialog::Typography(page),
                |s, rgb, w, cx| s.studio().typography.field.update(cx, |f, cx| f.set(&format!("#{rgb:06x}"), w, cx)),
                w, cx) { return; }
            let input = &d.studio().typography.field;
            input.focus_handle(cx).focus(w, cx);
            input.update(cx, |f, cx| f.highlight_all(w, cx));
        });
        let input = row().px(px(11.)).w_full().h(px(interface::row_height(height))).rounded(px(7.))
            .bg(rgb(c.card)).border_1().border_color(rgb(if value.is_some() { c.line } else { c.danger }))
            .child(form.field.clone()).id("writer-hex")
            .when(form.field.focus_handle(cx).is_focused(w), |n| n.border_color(rgb(c.accent)));
        let name = format!("{} HEX", interface::tr(page.title()));
        let preview = center().w(px(42.)).h(px(height)).flex_none().when(background, |n| n.bg(rgb(sample)))
            .child(label("Aa", 22., 470., if background { 0x282923 } else { sample }));
        let draft = row().w_full().gap(px(10.)).items_end().flex_none()
            .child(explain(swatch, "색상 선택기", c))
            .child(col().min_w_0().flex_1().gap(px(7.)).child(TextInput::label(&form.field, line(name, 12., 460., c.muted), cx)).child(input))
            .child(preview);
        let save = if filled { "선택한 색상 덮어쓰기" } else { "사용자 색상에 저장" };
        let mut actions = row().w_full().flex_wrap().flex_none().gap(px(8.));
        let mut apply = row().w_full().justify_end().flex_none();
        for (i, (name, enabled)) in [(save, can_save), ("저장 색상 삭제", filled), ("적용", value.is_some())].into_iter().enumerate() {
            let node = center().px(px(12.)).h(px(dialog_action_height())).border_1().rounded(px(9.))
                .border_color(rgb(if i == 2 { c.accent } else { c.line })).when(i == 2, |n| n.bg(rgb(c.accent)))
                .child(label(name, 13., if i == 2 { 630. } else { 460. }, if i == 2 { 0xffffff } else { c.ink }));
            let item = if enabled {
                let hover = if i == 2 { mix(c.accent, c.ink, 0.12) } else { c.hover };
                click(node, ("ink-action", i), cx, move |d, w, cx| {
                    if i == 2 { d.apply_typeface(page, w, cx); }
                    else { d.save_swatch(i == 1, cx); }
                }).hover(move |n| n.bg(rgb(hover))).active(move |n| n.opacity(0.83)).into_any_element()
            } else { node.opacity(0.42).into_any_element() };
            if i == 2 { apply = apply.child(item); } else { actions = actions.child(item); }
        }
        let body = col().w_full().flex_none().gap(px(8.)).px(px(padding)).py(px(if padding == 22. { 14. } else { 10. }))
            .child(draft)
            .when(value.is_none(), |n| n.child(label("3자리 또는 6자리 HEX 색상을 입력하세요. 예: #369, #336699", 11., 500., c.danger)
                .w_full().whitespace_normal()))
            .child(actions)
            .when_some(form.notice, |n, notice| n.child(label(notice, 11., 450., c.muted).w_full().whitespace_normal()))
            .child(apply);
        let scroll = self.keys.inner.clone();
        let geometry = |s: &ScrollHandle| (s.bounds().size.height, s.max_offset().y, s.offset().y);
        let measured = geometry(&scroll);
        let entity = cx.entity_id();
        let content = div().id("ink-bottom").w_full().max_h(px(self.height * 0.48 - 1.)).overflow_y_scroll()
            .smooth_scroll(&scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(body.when(measured.1 > px(0.), |n| n.pr(px(padding + 8.))));
        col().relative().w_full().max_h(px(self.height * 0.48)).border_t_1().border_color(rgb(c.line)).flex_none()
            .child(content)
            .child(self.scroll_thumb(&scroll, f32::from(measured.0), 57, cx))
            .on_children_prepainted(move |_, w, _| {
                if geometry(&scroll) != measured { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::next_color;

    #[test]
    fn move_in_the_basic_and_custom_color_grids_independently() {
        assert_eq!(next_color(8, "down"), Some(18));
        assert_eq!(next_color(19, "right"), Some(19));
        assert_eq!(next_color(21, "up"), Some(20));
        assert_eq!(next_color(28, "end"), Some(29));
        assert_eq!(next_color(10, "home"), Some(0));
    }
}

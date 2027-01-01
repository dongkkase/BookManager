use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn sheet_panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let v = &self.studio().sheets;
        let Some(library) = &v.library else { return div(); };
        let pad = self.writer_insets().0;
        let field = |input: &Entity<TextInput>| row().w_full().flex_none().h(px(self.writer_insets().2))
            .px(px(11.)).bg(rgb(c.card)).rounded(px(7.)).border_1().border_color(rgb(c.edge))
            .when(input.focus_handle(cx).is_focused(w), |n| n.shadow(crate::style::choice_ring(c, false, true)))
            .child(input.clone());
        let action = |text: &'static str| center().w_full().flex_none().min_h(px((interface::size(12.) * 1.43).round().max(18.) + 14.)).rounded(px(7.))
            .border_1().border_color(rgb(c.line)).child(label(text, 12., 400., c.ink).whitespace_normal());
        let filter = v.query.read(cx).content.to_lowercase();
        let side = 210.;
        let item_width = side - 16. - 1. - 10. - 22.;
        let face = Lettering::workspace(13., 400., c.ink);
        let mut list = col().id("css-choices").size_full().gap(px(5.)).pr(px(10.)).overflow_y_scroll();
        let mut empty = true;
        for (group, items) in [library.records.as_slice(), Sheet::defaults()].into_iter().enumerate() {
            if v.filter != 0 && v.filter != group + 1 { continue; }
            let builtin = group == 1;
            let localized = |s: &str| if builtin { interface::tr(s).to_owned() } else { s.to_owned() };
            for (i, item) in items.iter().enumerate() {
                let name = localized(&item.name);
                if !filter.is_empty() && !format!("{} {}", name, localized(&item.description)).to_lowercase().contains(&filter) {
                    continue;
                }
                empty = false;
                let pick = if builtin { Pick::Default(i) } else { Pick::User(i) };
                let selected = pick == v.selected;
                let kind = if builtin { "기본 제공" } else { "내 프리셋" };
                let choice = col().w_full().flex_none().p(px(10.)).gap(px(5.)).rounded(px(5.)).border_1()
                    .border_color(if selected { rgb(c.edge) } else { rgba(0) }).when(selected, |n| n.bg(rgb(c.tint)))
                    .child(shaped_paragraph(face.normal_lines(&name, px(item_width), None, w), item_width, (face.size * 1.45).round()))
                    .child(label(editor_label(kind), 10., 400., c.muted).line_height(px(interface::size(15.))));
                list = list.child(click(choice, ("css-pick", group * 101 + i), cx, move |d, w, cx| {
                    d.request_sheet(Action::Select(pick), w, cx);
                }).hover(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.edge))));
            }
        }
        if empty {
            list = list.child(label("해당하는 프리셋이 없습니다.", 11., 400., c.muted).whitespace_normal().w_full());
        }
        let sidebar = col().w(px(side)).h_full().flex_none().pr(px(16.)).py(px(7.)).gap(px(8.)).border_r_1().border_color(rgb(c.line))
            .child(field(&v.query)).child(self.writer_select(false, true, cx))
            .child(button(action("새 프리셋"), "css-new-item", c, cx, |d, w, cx| d.request_sheet(Action::Select(Pick::New), w, cx)))
            .child(self.scroll_region(list, &self.keys.inner, 57, cx).max_h(px(325.)))
            .child(button(action(editor_label("목록 새로고침")), "css-reload", c, cx, |d, w, cx| d.request_sheet(Action::Reload, w, cx)));
        let named = |name: &'static str, input| col().flex_1().min_w_0().gap(px(7.))
            .child(TextInput::label(input, label(name, 11., 400., c.muted).line_height(px(interface::size(17.))), cx)).child(field(input));
        let mut detail = col().flex_1().min_w_0().h_full().py(px(7.)).pr(px(7.)).gap(px(10.))
            .child(row().w_full().flex_none().items_start().gap(px(10.))
                .child(named("프리셋 이름", &v.name)).child(named("설명", &v.description)))
            .child(div().w_full().flex_1().min_h(px(68.)).bg(rgb(c.card)).border_1().border_color(rgb(c.edge))
                .rounded(px(5.)).overflow_hidden()
                .when(v.pane.focus_handle(cx).is_focused(w), |n| n.shadow(style::choice_ring(c, false, true)))
                .child(v.pane.clone()));
        if let Some(problem) = v.pane.read(cx).css_error() {
            detail = detail.child(label(problem.message(&v.pane.read(cx).text().to_string()), 11., 400., c.danger)
                .w_full().whitespace_normal().flex_none());
        }
        col().w_full().p(px(pad)).gap(px(12.)).min_h(px(296.))
            .child(label("내 프리셋은 이 컴퓨터의 앱에 저장되어 다른 책에서도 사용할 수 있습니다. 적용된 CSS는 책에 함께 저장됩니다.",
                11., 400., c.muted).line_height(px(interface::size(18.7))).w_full().whitespace_normal().flex_none())
            .child(row().w_full().flex_1().min_h_0().gap(px(18.)).items_start().child(sidebar).child(detail))
    }


    pub(in crate::work::tools::writer) fn sheet_footer(&self, local: bool, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let v = &t.sheets;
        let c = self.c;
        let pad = self.writer_insets().0;
        let item = |name: &'static str, glyph: Option<&'static str>, primary: bool, danger: bool| {
            let ink = if primary { c.button } else if danger { c.danger } else { c.ink };
            center().min_h(px(dialog_action_height())).flex_none().px(px(13.)).py(px(6.)).gap(px(7.))
                .rounded(px(9.)).border_1().border_color(rgb(if primary { c.accent } else { c.line }))
                .when(primary, |n| n.bg(rgb(c.accent))).children(glyph.map(|name| icon(name, 14., ink)))
                .child(label(name, 13., if primary { 650. } else { 400. }, ink))
        };
        let hint = |text: &str, color| label(interface::tr(text).to_owned(), 11., 400., color).min_w_0().whitespace_normal()
            .line_height(px(interface::size(18.7)));
        let mut actions = row().w_full().gap(px(8.)).flex_none().flex_wrap();
        let ready = v.confirm.is_none();
        if !v.locked() {
            let save = item("프리셋 저장", Some("ToolFloppyDisk"), true, false);
            actions = if ready && v.can_save(cx) {
                let save = click(save, "css-store", cx, |d, w, cx| d.store_sheet(false, w, cx))
                    .hover(|n| n.opacity(0.9)).active(|n| n.opacity(0.78));
                actions.child(explain(save, shortcuts::hint(shortcuts::Command::Save, "프리셋 저장"), c))
            } else { actions.child(save.opacity(0.42)) };
        }
        let copy = item("복제하여 편집", Some("ToolCopy"), false, false);
        actions = if ready { actions.child(button(copy, "css-copy", c, cx, Self::clone_sheet)) }
            else { actions.child(copy.opacity(0.42)) };
        if matches!(v.selected, Pick::User(_)) {
            let remove = item("프리셋 삭제", Some("ToolTrash"), false, true);
            actions = if ready {
                actions.child(button(remove, "css-delete", c, cx, |d, w, cx| d.request_sheet(Action::Delete, w, cx)))
            } else { actions.child(remove.opacity(0.42)) };
        }
        if v.locked() {
            actions = actions.child(hint("기본 프리셋은 복제한 뒤 수정할 수 있습니다.", c.muted));
        }
        let mut section = col().w_full().flex_none().gap(px(8.)).px(px(pad)).py(px(if pad == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line)).child(actions);
        if !v.notice.is_empty() { section = section.child(hint(v.notice, c.muted)); }
        if !v.warning.is_empty() { section = section.child(hint(&v.warning, c.danger)); }
        let mut controls = row().w_full().gap(px(10.)).flex_none();
        if let Some(action) = v.confirm {
            let (question, verb) = match action {
                Action::Delete => (format!("{} · {}", v.name.read(cx).content,
                    interface::tr("이 프리셋을 삭제할까요? 책에 적용한 CSS는 유지됩니다.")), "프리셋 삭제"),
                Action::Replace => (interface::tr("적용 대상의 기존 CSS 전체를 이 프리셋으로 교체합니다. 계속할까요? 적용 후 코드 편집기에서 실행 취소할 수 있습니다.").into(), "전체 CSS 교체"),
                _ => (interface::tr("저장하지 않은 프리셋 변경이 있습니다. 변경을 버리고 이동할까요?").into(), "변경 버리기"),
            };
            let no = keyboard::click_with_focus(item("취소", None, false, false), "css-no".into(), Some(&t.dialog_action), cx, Self::exit_sheet)
                .hover(move |n| n.bg(rgb(c.hover)));
            let yes = click(item(verb, None, true, false), "css-confirm", cx, move |d, w, cx| d.sheet_action(action, w, cx))
                .hover(|n| n.opacity(0.9)).active(|n| n.opacity(0.78));
            controls = controls.child(label(question, 12., 400., c.ink).whitespace_normal().flex_1().min_w_0())
                .child(no).child(yes);
            return section.child(controls.border_t_1().border_color(rgb(c.line)).pt(px(8.)));
        }
        let target = if local {
            let current = t.session.as_ref().unwrap().current();
            format!("{} · {}", interface::tr("현재 장 CSS"), current.title)
        } else { interface::tr("공통 CSS").to_owned() };
        let summary = row().w_full().gap(px(6.)).child(label(if v.expanded { "▼" } else { "▶" }, 9., 400., c.ink))
            .child(line(format!("{}: {target}", interface::tr("적용 대상")), 12., 400., c.ink).min_w_0());
        let mut apply = col().w_full().gap(px(9.)).border_t_1().border_color(rgb(c.line)).pt(px(8.))
            .child(click(summary, "css-hint", cx, |d, _, _| {
                let v = &mut d.studio_mut().sheets;
                v.expanded = !v.expanded;
            }));
        if v.expanded {
            apply = apply.child(hint("미리보기와 EPUB에 반영됩니다. 기존 프리셋을 수정해도 책의 CSS는 자동으로 바뀌지 않습니다.", c.muted));
        }
        let focus = self.studio().selects.controls[1].clone();
        controls = controls.child(label("적용 방식", 12., 400., c.ink).id("sheet-mode-label")
            .on_click(move |_, w, cx| focus.focus(w, cx)))
            .child(div().w(px(185.)).flex_none().child(self.writer_select(true, true, cx))).child(grow());
        let submit = item("적용", None, true, false);
        let dirty = v.dirty(cx);
        let error = v.apply_error();
        controls = if v.valid(cx) && !dirty && error.is_none() {
            controls.child(click(submit, "css-apply", cx, Self::apply_sheet)
                .hover(|n| n.opacity(0.9)).active(|n| n.opacity(0.78)))
        } else { controls.child(submit.opacity(0.42)) };
        if dirty { controls = controls.child(hint("이름과 CSS를 저장한 뒤 적용하세요.", c.muted)); }
        else if let Some(error) = error { controls = controls.child(hint(error, c.danger)); }
        section.child(apply.child(controls))
    }
}

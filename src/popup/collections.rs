use super::*;

impl Desk {
    fn collection_rows(&self, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let adding = !self.picker.entries.is_empty();
        if self.lib.collections.is_empty() {
            return row().w_full().h(px(30.)).flex_none()
                .child(line("등록된 컬렉션이 없습니다. 새 컬렉션을 만들어 보세요.", 12., 450., c.muted));
        }
        let mut list = col().w_full().h_full().gap(px(4.)).id("collection-rows")
            .track_scroll(&self.keys.inner).overflow_y_scroll();
        let scrolling = self.lib.collections.len() as f32 * 56. > height;
        for (i, entry) in self.lib.collections.iter().enumerate() {
            let selected = self.picker.selected == Some(i);
            let imported = entry.imported() && self.lib.shared.is_none();
            let mut node = row().w_full().flex_none().h(px(52.)).gap(px(6.)).p(px(10.)).rounded(c.round(4.))
                .bg(rgb(if selected { c.tint } else { c.panel })).border_1()
                .border_color(rgb(if selected { c.accent } else { c.line }));
            let name = row().flex_1().min_w_0().h_full().gap(px(8.))
                .when(adding, |n| n.child(center().size(px(14.)).flex_none().rounded_full().border_1()
                    .border_color(rgb(if selected { c.accent } else { c.edge }))
                    .when(selected, |n| n.child(dot(8., c.accent)))))
                .child(icon("Layers", 14., c.ink))
                .child(line(entry.name.clone(), 12., 500., c.ink).flex_1())
                .child(label(interface::translated!("{}개", number(entry.files.len() + entry.folders.len())), 11., 450., c.muted));
            node = if adding {
                node.child(click(name, ("pick-list", i), cx, move |s, _, _| {
                    s.picker.selected = Some(i);
                    s.form_error = None;
                }))
            } else { node.child(name) };
            let action = |name, color| center().w(px(36.)).h(px(30.)).rounded(c.round(4.)).border_1()
                .border_color(rgb(c.line)).bg(rgb(c.panel)).child(icon(name, 14., color));
            node = node.child(explain(button(action("Pencil", c.ink), ("rename-list", i), c, cx, move |s, w, cx| {
                s.edit_collection(Some(i), w, cx);
            }), "이름 변경", c));
            let remove = action(if imported { "RotateCcw" } else { "Trash2" }, c.danger);
            node = if imported && entry.original.is_none() {
                node.child(remove.opacity(0.4))
            } else {
                node.child(explain(button(remove, ("delete-list", i), c, cx, move |s, w, cx| {
                    s.prompt_collection_delete(i, w, cx);
                }), if imported { "가져온 상태로 복원" } else { "삭제" }, c))
            };
            list = list.child(node);
        }
        div().relative().w_full().flex_none().h(px(height))
            .child(list.when(scrolling, |n| n.pr(px(10.))))
            .when(scrolling, |n| n.child(self.scroll_thumb(&self.keys.inner, height, 12, cx)))
    }

    fn collection_form(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let adding = !self.picker.entries.is_empty();
        let editing = matches!(self.menu, Menu::RenameCollection(_));
        let deleting = matches!(self.menu, Menu::RemoveCollection(_));
        let available = self.height - 300. - if adding { 40. } else { 0. } - if deleting { 110. } else { 0. };
        let height = (self.lib.collections.len() as f32 * 56.).min(available.clamp(60., 300.));
        let mut body = col().w_full().flex_none().p(px(16.)).gap(px(14.));
        if adding {
            let count = interface::translated!("선택한 파일·폴더 {}개", number(self.picker.entries.len()));
            body = body.child(line(format!("{} · {}", count, interface::tr("선택한 파일과 폴더를 각각 항목으로 등록합니다.")), 12., 400., c.muted));
        }
        body = body.child(self.collection_rows(height, cx));
        let secondary = |text| center().min_w(px(50.)).px(px(10.)).h(px(32.)).rounded(c.round(5.))
            .bg(rgb(c.panel)).border_1().border_color(rgb(c.line)).child(label(text, 12., 500., c.ink));
        if let Menu::RemoveCollection(i) = self.menu && let Some(entry) = self.lib.collections.get(i) {
            let imported = entry.imported() && self.lib.shared.is_none();
            let message = if imported {
                interface::tr("이 컬렉션에서 변경한 이름과 구성만 지우고 최근에 가져온 상태로 복원합니다.").to_owned()
            } else {
                interface::translated!("“{}” 컬렉션을 삭제할까요? 원본 파일과 폴더는 삭제되지 않습니다.", entry.name)
            };
            let title = if imported { "가져온 상태로 복원" } else { "삭제" };
            body = body.child(col().w_full().p(px(12.)).rounded(c.round(6.)).gap(px(10.))
                .border_1().border_color(rgb(c.danger))
                .child(div().text_size(px(interface::size(12.))).text_color(rgb(c.ink)).child(message))
                .child(row().gap(px(8.))
                    .child(click(center().px(px(12.)).h(px(32.)).rounded(c.round(5.)).bg(rgb(c.danger))
                        .child(label(title, 12., 600., c.button)), "confirm-delete-list", cx, move |s, w, cx| s.clear_collection(i, w, cx)))
                    .child(button(secondary("취소"), "cancel-delete-list", c, cx, |s, w, cx| s.edit_collection(None, w, cx)))));
        }
        let title = if editing { "이름 변경" } else { "컬렉션 등록" };
        let submit = secondary(if editing { "저장" } else { "컬렉션 등록" });
        let mut form = row().w_full().h(px(32.)).gap(px(8.)).child(row().flex_1().min_w_0().h_full().px(px(10.))
            .rounded(c.round(4.)).border_1().border_color(rgb(c.line)).bg(rgb(c.panel)).child(self.editor.clone()));
        form = if self.editor.read(cx).content.trim().is_empty() || deleting {
            form.child(submit.opacity(0.45))
        } else { form.child(button(submit, "list-save", c, cx, Self::save_collection_name)) };
        if editing {
            form = form.child(button(secondary("취소"), "list-cancel", c, cx, |s, w, cx| s.edit_collection(None, w, cx)));
        }
        body.child(col().w_full().mt(px(12.)).gap(px(8.)).child(label(title, 12., 500., c.ink)).child(form))
            .when_some(self.form_error.as_ref(), |n, text| n.child(line(text.clone(), 12., 500., c.danger)))
    }

    pub(super) fn collection_window(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let adding = !self.picker.entries.is_empty();
        let close = |s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>| {
            if !s.saving_catalog { s.menu = Menu::None; s.focus.focus(w, cx); }
        };
        let heading = row().w_full().flex_none().h(px(57.)).px(px(20.)).border_b_1().border_color(rgb(c.line))
            .child(label(if adding { "컬렉션에 추가" } else { "컬렉션 관리" }, 17., 720., c.ink)).child(grow())
            .child(button(square("X", c), "close", c, cx, close));
        let form = self.collection_form(cx);
        let mut footer = row().w_full().flex_none().h(px(63.)).px(px(20.)).gap(px(8.)).border_t_1().border_color(rgb(c.line))
            .bg(rgb(c.panel)).child(grow())
            .child(button(center().min_w(px(80.)).h(px(34.)).rounded(c.round(6.)).border_1().border_color(rgb(c.line))
                .child(label("닫기", 12., 550., c.ink)), "close-list", c, cx, close));
        if adding {
            let add = center().min_w(px(80.)).h(px(34.)).rounded(c.round(6.)).bg(rgb(c.accent))
                .child(label("추가", 12., 550., c.button));
            footer = if self.picker.selected.is_none() || matches!(self.menu, Menu::RemoveCollection(_)) {
                footer.child(add.opacity(0.45))
            } else { footer.child(click(add, "add-members", cx, Self::add_members)) };
        }
        col().w(px(590f32.min(self.width - 36.))).bg(rgb(c.card)).rounded(c.round(14.)).occlude().overflow_hidden()
            .border_1().border_color(rgb(c.line)).shadow(shadow(0x10223222, 14., 54.)).child(heading)
            .child(col().w_full().max_h(px(self.height - 158.)).id("collections-form")
                .track_scroll(&self.keys.scroll).overflow_y_scroll().child(form))
            .child(footer)
    }
}

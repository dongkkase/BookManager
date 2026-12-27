use super::*;

impl Desk {
    pub(crate) fn layout_menu(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let row_item = |title| row().w_full().flex_none().h(px(interface::row_height(33.)))
            .px(px(9.)).rounded(c.round(7.)).child(label(title, 13., 450., c.ink));
        let mut list = col().w_full().flex_none()
            .child(popup::menu_heading("레이아웃 관리", c))
            .child(button(row_item("레이아웃 편집"), "edit-layout", c, cx, |s, w, cx| s.edit_layout(None, w, cx)))
            .child(button(row_item("현 레이아웃 저장"), "save-layout", c, cx, |s, w, cx| {
                s.begin_preset(None, w, cx);
            }));
        if !self.table.saved.named.is_empty() { list = list.child(hairline(c.line).my(px(6.))); }
        for (i, name) in self.table.saved.named.keys().enumerate() {
            let (apply, edit, remove) = (name.clone(), name.clone(), name.clone());
            list = list.child(row().w_full().flex_none().h(px(interface::row_height(33.))).gap(px(2.))
                .child(button(row().h_full().flex_1().min_w_0().px(px(9.)).rounded(c.round(7.))
                    .child(line(name.clone(), 13., 450., c.ink)), ("apply-preset", i), c, cx, move |s, w, cx| {
                        s.use_preset(&apply, w, cx);
                    }))
                .child(explain(button(square("Pencil", c), ("edit-preset", i), c, cx, move |s, w, cx| {
                    s.edit_layout(Some(&edit), w, cx);
                }), interface::translated!("{} 수정", name), c))
                .child(explain(button(square("Trash2", c), ("remove-preset", i), c, cx, move |s, w, cx| {
                    s.begin_preset(Some(remove.clone()), w, cx);
                }), interface::translated!("{} 삭제", name), c)));
        }
        list
    }

    pub(in crate::columns) fn begin_preset(&mut self, remove: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        self.form_error = None;
        self.table.removing = remove;
        self.layout_name.update(cx, |field, cx| field.reset(w, cx));
        if self.table.removing.is_some() {
            self.menu = Menu::RemoveLayout;
            self.focus.focus(w, cx);
        } else {
            self.menu = Menu::SaveLayout;
            self.layout_name.focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }

    pub(crate) fn finish_preset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let editing = self.keys.opened_by_layout_editor();
        match self.menu {
            Menu::RemoveLayout => {
                if let Some(name) = self.table.removing.take() {
                    self.table.saved.named.remove(&name);
                    if editing {
                        self.table.editor.named.remove(&name);
                        self.table.editor.target = None;
                        self.keys.inner.set_offset(Point::default());
                    }
                }
            }
            Menu::SaveLayout | Menu::ReplaceLayout => {
                let name = self.layout_name.read(cx).content.trim().nfc().collect::<String>();
                if !editing && self.menu == Menu::SaveLayout && self.table.saved.named.contains_key(&name) {
                    self.menu = Menu::ReplaceLayout;
                    self.focus.focus(w, cx);
                    cx.notify();
                    return;
                }
                let old = (self.menu == Menu::ReplaceLayout).then_some(name.as_str());
                let preset = if editing { self.table.editor.active().clone() } else { self.table.saved.preset(&self.browser) };
                if !preset.columns.iter().any(|col| col.visible) {
                    self.form_error = Some(interface::tr("표시할 열을 하나 이상 선택하세요.").to_owned());
                    cx.notify();
                    return;
                }
                if let Err(text) = self.table.saved.named_edit(old, &name, preset) {
                    self.form_error = Some(interface::tr(text).to_owned());
                    cx.notify();
                    return;
                }
                if editing {
                    self.table.editor.named.insert(name.clone(), self.table.saved.named[&name].clone());
                    self.table.editor.target = Some(name);
                }
            }
            _ => return,
        }
        self.persist_layout();
        self.form_error = None;
        if editing {
            self.restore_control(true, w, cx);
        } else {
            self.menu = Menu::None;
            self.focus.focus(w, cx);
        }
        cx.notify();
    }

    pub(crate) fn preset_prompt(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let save = self.menu == Menu::SaveLayout;
        let remove = self.menu == Menu::RemoveLayout;
        let message = if remove {
            interface::translated!("‘{}’ 레이아웃을 삭제하시겠습니까?", self.table.removing.as_deref().unwrap_or_default())
        } else if save {
            interface::tr("저장할 레이아웃 이름을 입력하세요:").to_owned()
        } else {
            interface::translated!("‘{}’ 레이아웃을 덮어쓰시겠습니까?", self.layout_name.read(cx).content.trim())
        };
        let btn = || center().min_w(px(80.)).h(px(34.)).rounded(c.round(6.)).px(px(12.));
        col().w_full().flex_none().p(px(8.)).gap(px(12.))
            .child(div().w_full().text_size(px(interface::size(13.))).text_color(rgb(c.ink)).child(message))
            .when(save, |n| n.child(row().w_full().h(px(36.)).px(px(10.)).rounded(c.round(6.)).bg(rgb(c.panel))
                .border_1().border_color(rgb(c.accent)).child(self.layout_name.clone())))
            .when_some(self.form_error.as_ref(), |n, error| n.child(line(error.clone(), 12., 500., c.danger)))
            .child(hairline(c.line).mt(px(4.)))
            .child(row().w_full().gap(px(8.)).child(grow())
                .child(button(btn().bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                    .child(label(if save { "취소" } else { "아니요" }, 12., 600., c.ink)),
                    "cancel-layout", c, cx, |s, w, cx| {
                        if s.keys.opened_by_layout_editor() { s.restore_control(true, w, cx); }
                        else { s.menu = Menu::None; s.focus.focus(w, cx); }
                    }))
                .child(click(btn().bg(rgb(if remove { c.danger } else { c.accent }))
                    .child(label(if save { "확인" } else { "예" }, 12., 600., c.button)),
                    "confirm-layout", cx, Self::finish_preset)))
    }
}

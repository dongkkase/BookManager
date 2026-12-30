use super::*;

impl Desk {
    pub(crate) fn layout_menu(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let text = |title: &str| popup::menu_face(13., 450., c.ink)
            .ellipsis(title.to_owned(), 1.4 * interface::size(13.)).flex_1().min_w_0();
        let row_item = |title| row().w_full().flex_none().h(popup::list_item_height())
            .px(px(9.)).rounded(px(7.)).child(text(interface::tr(title)));
        let mut list = col().w_full().flex_none()
            .child(popup::menu_heading("레이아웃 관리", c))
            .child(button(row_item("레이아웃 편집"), "edit-layout", c, cx, |s, w, cx| s.edit_layout(None, w, cx)))
            .child(button(row_item("현 레이아웃 저장"), "save-layout", c, cx, |s, w, cx| {
                s.begin_preset(None, w, cx);
            }));
        if !self.table.saved.named.is_empty() { list = list.child(hairline(c.line).my(px(6.))); }
        for (i, name) in self.table.saved.named.keys().enumerate() {
            let (apply, edit, remove) = (name.clone(), name.clone(), name.clone());
            let tool = |symbol, ink| center().w(px(26.)).h_full().flex_none().rounded(px(7.))
                .child(icon(symbol, interface::size(11.), ink));
            let activate = button(row().h_full().flex_1().min_w_0().px(px(9.)).rounded(px(7.))
                .child(text(name)), ("apply-preset", i), c, cx, move |s, w, cx| s.use_preset(&apply, w, cx));
            let edit = button(tool("ToolPen", c.muted), ("edit-preset", i), c, cx, move |s, w, cx| {
                s.edit_layout(Some(&edit), w, cx);
            });
            let remove = click(tool("ContextTrash", c.danger), ("remove-preset", i), cx, move |s, w, cx| {
                s.begin_preset(Some(remove.clone()), w, cx);
            }).hover(move |n| n.bg(rgb(mix(c.card, c.danger, 0.11))));
            let delete_label = match interface::current() {
                1 => format!("Delete {name}"),
                2 => format!("{name}を削除"),
                _ => format!("{name} 삭제"),
            };
            list = list.child(row().w_full().flex_none().h(popup::list_item_height()).gap(px(3.))
                .child(title_hint(activate, name.clone(), c))
                .child(title_hint(edit, interface::translated!("{} 수정", name), c))
                .child(title_hint(remove, delete_label, c)));
        }
        list
    }

    pub(in crate::columns) fn begin_preset(&mut self, remove: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        self.form_error = None;
        self.table.removing = remove;
        self.layout_name.update(cx, |field, cx| field.reset(w, cx));
        if self.table.removing.is_some() {
            self.menu = Menu::RemoveLayout;
            self.ask_preset(w, cx);
        } else {
            self.menu = Menu::SaveLayout;
            self.layout_name.focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }

    fn preset_message(&self, cx: &App) -> String {
        if self.menu == Menu::RemoveLayout {
            interface::translated!("‘{}’ 레이아웃을 삭제하시겠습니까?", self.table.removing.as_deref().unwrap_or_default())
        } else {
            format!("{}\n{}", self.layout_name.read(cx).content.trim(),
                interface::tr("이동할 경로에 이미 같은 이름의 파일이 존재합니다. 작업을 선택하세요."))
        }
    }

    fn ask_preset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(w, cx);
        let menu = self.menu;
        let title = if menu == Menu::RemoveLayout { "레이아웃 삭제" } else { "경고" };
        if self.automated { return; }
        let message = self.preset_message(cx);
        let Some(reply) = popup::yes_no(w, interface::tr(title), &message, cx) else { return; };
        let saved = self.table.saved.clone();
        self.table.confirming = true;
        cx.spawn_in(w, async move |desk, cx| {
            let confirmed = reply.await;
            let _ = desk.update_in(cx, |s,w,cx| {
                s.table.confirming = false;
                cx.notify();
                if s.menu != menu { return; }
                if confirmed && s.table.saved == saved && s.preset_message(cx) == message {
                    s.finish_preset(w, cx);
                } else {
                    s.close_folder_dialog(w, cx);
                }
            });
        }).detach();
    }

    pub(crate) fn finish_preset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.table.confirming || self.layout_name.read(cx).marked_range.is_some() { return; }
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
                if name.is_empty() && !editing {
                    self.close_folder_dialog(w, cx);
                    return;
                }
                if editing && (name.is_empty() || self.table.saved.named.contains_key(&name)) {
                    let error = if name.is_empty() { "저장할 레이아웃 이름을 입력하세요:" }
                        else { "같은 이름의 레이아웃이 있습니다. 다른 이름을 입력하세요." };
                    self.form_error = Some(interface::tr(error).to_owned());
                    self.layout_name.focus_handle(cx).focus(w, cx);
                    cx.notify();
                    return;
                }
                if !editing && self.menu == Menu::SaveLayout && self.table.saved.named.contains_key(&name) {
                    self.menu = Menu::ReplaceLayout;
                    self.ask_preset(w, cx);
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
                    self.layout_name.focus_handle(cx).focus(w, cx);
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
        let remove = self.menu == Menu::RemoveLayout;
        let message = self.preset_message(cx);
        let btn = || center().min_w(px(80.)).h(px(34.)).rounded(c.round(6.)).px(px(12.));
        col().w_full().flex_none().p(px(8.)).gap(px(12.))
            .child(div().w_full().text_size(px(interface::size(13.))).text_color(rgb(c.ink)).child(message))
            .when_some(self.form_error.as_ref(), |n, error| n.child(line(error.clone(), 12., 500., c.danger)))
            .child(hairline(c.line).mt(px(4.)))
            .child(row().w_full().gap(px(8.)).child(grow())
                .child(button(btn().bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                    .child(label("아니요", 12., 600., c.ink)),
                    "cancel-layout", c, cx, |s, w, cx| {
                        if s.keys.opened_by_layout_editor() { s.restore_control(true, w, cx); }
                        else { s.menu = Menu::None; s.focus.focus(w, cx); }
                    }))
                .child(click(btn().bg(rgb(if remove { c.danger } else { c.accent }))
                    .child(label("예", 12., 600., c.button)),
                    "confirm-layout", cx, Self::finish_preset)))
    }
}

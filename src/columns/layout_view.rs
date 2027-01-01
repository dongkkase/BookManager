use super::*;

pub(super) fn column_height() -> f32 {
    (footer_hit() + 9.).max(38.)
}

fn picker_height() -> f32 {
    (leading(interface::size(12.), 1.5).ceil() + 12.).max(34.)
}

impl LayoutField {
    fn title(self) -> &'static str {
        match self {
            Self::Target => "편집 대상",
            Self::Group => "그룹화",
            Self::Sort => "정렬 기준",
            Self::Order => "방향",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Target => "layout-target",
            Self::Group => "layout-group",
            Self::Sort => "layout-sort",
            Self::Order => "layout-order",
        }
    }
}

impl Editor {
    fn target_label(&self, name: Option<&str>, saved: &Layouts) -> String {
        let changed = match name {
            Some(name) => self.named.get(name) != saved.named.get(name),
            None => self.current != self.original,
        };
        let label = name.unwrap_or_else(|| interface::tr("현재 레이아웃"));
        if changed { format!("{label} *") } else { label.to_owned() }
    }

    fn choices(&self, field: LayoutField, saved: &Layouts) -> Vec<(String, String, bool)> {
        let p = self.active();
        let option = |key: &str, caption: &'static str, current: &str| {
            (key.to_owned(), interface::tr(caption).to_owned(), key == current)
        };
        match field {
            LayoutField::Target => std::iter::once(None)
                .chain(self.named.keys().map(|name| Some(name.as_str())))
                .map(|key| (key.unwrap_or_default().to_owned(), self.target_label(key, saved), self.target.as_deref() == key))
                .collect(),
            LayoutField::Group => Group::OPTIONS.into_iter().map(|(group, key)| {
                option(key, if group == Group::Off { "없음" } else { group.label() }, &p.group_key)
            }).collect(),
            LayoutField::Sort => p.columns.iter().filter(|col| col.sort().is_some()).map(|col| {
                option(&col.key, columns::table::heading(col.index()), &p.sort_key)
            }).collect(),
            LayoutField::Order => vec![option("asc", "오름차순", &p.sort_order), option("desc", "내림차순", &p.sort_order)],
        }
    }
}

impl Desk {
    fn layout_picker(&self, field: LayoutField, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let editor = &self.table.editor;
        let current = if field == LayoutField::Target {
            editor.target_label(editor.target.as_deref(), &self.table.saved)
        } else {
            editor.choices(field, &self.table.saved).into_iter().find(|v| v.2)
                .map_or_else(|| interface::tr(self.browser.sort_label()).to_owned(), |v| v.1)
        };
        let caption = Lettering::listing(11., 400., c.muted);
        let body = row().min_w_0().h(px(picker_height())).gap(px(8.)).pl(px(10.)).pr(px(2.))
            .when_else(field == LayoutField::Target, |n| n.w_full().flex_none(), |n| n.flex_1().flex_basis(px(0.)))
            .rounded(px(4.)).border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .child(shaped_caption(caption.shape(interface::tr(field.title()), w), leading(caption.size, 1.5)))
            .child(Lettering::listing(12., 400., c.ink).ellipsis(current, leading(interface::size(12.), 1.5)).flex_1().min_w_0())
            .child(icon("ToolAngleDown", 12., c.ink));
        button(body, field.id(), c, cx, move |s, w, cx| s.pop(Menu::LayoutChoice(field), w, cx))
    }

    pub(crate) fn layout_choices(&self, field: LayoutField, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().w_full().flex_none();
        for (i, (key, text, active)) in self.table.editor.choices(field, &self.table.saved).into_iter().enumerate() {
            let row = row().w_full().flex_none().h(px(interface::row_height(31.))).px(px(9.)).gap(px(8.))
                .rounded(c.round(6.)).when(active, |n| n.bg(rgb(c.tint)))
                .child(line(text, 12., 500., if active { c.accent } else { c.ink }).flex_1())
                .when(active, |n| n.child(icon("Check", 14., c.accent)));
            body = body.child(button(row, ("layout-choice", i), c, cx, move |s, w, cx| {
                s.table.editor.update(field, &key);
                if field == LayoutField::Target { s.keys.inner.set_offset(Point::default()); }
                s.form_error = None;
                s.restore_control(true, w, cx);
            }));
            keyboard::checked(active);
        }
        body
    }

    pub(crate) fn layout_column_preview(&self) -> Option<Div> {
        let Drag::LayoutColumn { from, position: Some(at), .. } = self.drag? else { return None; };
        let column = self.table.editor.active().columns.get(from)?;
        let id = column.index();
        let c = self.c;
        let height = column_height();
        let width = self.keys.inner.bounds().size.width - px(10.);
        let color = if column.visible { c.ink } else { c.muted };
        // Match the row drag image and its 12px horizontal pointer offset.
        Some(row().absolute().left(at.x - px(12.)).top(at.y - self.titlebar - px(height * 0.5))
            .w(width).h(px(height)).pl(px(6.)).pr(px(10.)).gap(px(10.))
            .bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line)).opacity(0.75).cursor_grabbing()
            .child(center().w(px(24.)).child(icon("HandleDots", interface::size(12.), c.ink)))
            .child(line(columns::table::heading(id), 12., 400., color).flex_1())
            .child(self.menu_switch(id, column.visible, true)))
    }

    fn layout_columns(&self, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut list = col().w_full().id("layout-fields").smooth_scroll(&self.keys.inner)
            .h_full().pr(px(10.)).overflow_y_scroll();
        let columns = &self.table.editor.active().columns;
        let drag = match self.drag {
            Some(Drag::LayoutColumn { from, position: Some(at), .. }) => Some((from, self.column_drop(at))),
            _ => None,
        };
        for (i, column) in columns.iter().enumerate() {
            let id = column.index();
            let key = shell::BarButton::Context(Menu::Columns, "column-move", id);
            let grip_color = mix(c.muted, c.ink, self.bar_hover.amount(key));
            let grip = click(center().w(px(24.)).h(px(footer_hit().max(28.))).rounded(px(4.))
                .child(icon("HandleDots", interface::size(12.), grip_color)), ("column-move", id), cx, |_, _, _| {}).cursor_grab()
                .hover(|n| n.bg(rgba(0x96b9d21f))).active(|n| n.cursor_grabbing())
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    s.focus_popup_option(("column-move", id), w, cx);
                    s.drag = Some(Drag::LayoutColumn { from: i, start: e.position, position: None, scroll: None });
                    cx.stop_propagation();
                    cx.notify();
                }));
            let toggle = self.menu_switch(id, column.visible, true);
            let last = i + 1 == columns.len();
            let height = if last { (footer_hit() + 8.).max(38.) } else { column_height() };
            let mut field = row().relative().w_full().flex_none().h(px(height)).pl(px(6.)).pr(px(10.)).gap(px(10.))
                .when(!last, |n| n.border_b_1().border_color(rgb(c.line)))
                .when(drag.is_some_and(|(from, _)| from == i), |n| n.opacity(0.45))
                .child(title_hint(self.bar_button(grip, key, cx), "드래그하거나 ↑/↓ 키로 순서를 변경하세요.", c))
                .child(Lettering::listing(12., 400., if column.visible { c.ink } else { c.muted })
                    .ellipsis(interface::tr(columns::table::heading(id)).to_owned(), leading(interface::size(12.), 1.5)).flex_1())
                .child(click(toggle, ("toggle-column", id), cx, move |s, _, _| {
                    let col = &mut s.table.editor.active_mut().columns[i];
                    col.visible = !col.visible;
                    s.form_error = None;
                }));
            if let Some((from, Some(to))) = drag && to != from && to != from + 1 && to.min(columns.len() - 1) == i {
                let marker = div().absolute().left_0().right_0().h(px(2.)).bg(rgb(0x72c3f7));
                field = field.child(if to == columns.len() { marker.bottom_0() } else { marker.top_0() });
            }
            list = list.child(field.id(("layout-field", id)).hover(|n| n.bg(rgba(0x96b9d20f))));
        }
        div().relative().w_full().h(px(height)).flex_none().rounded(px(4.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.panel)).overflow_hidden()
            .child(list).child(self.scroll_thumb(&self.keys.inner, height - 2., 12, cx))
    }

    pub(crate) fn layout_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let height = self.height - 40.;
        let error = self.form_error.as_ref().filter(|_| self.menu == Menu::Columns);
        let header = 29. + leading(interface::size(17.), 1.5).max(28.);
        let hint = Lettering::listing(11., 400., c.ink);
        let hint_height = leading(hint.size, 1.5);
        // Body padding, gaps and footer stay fixed as the controls grow.
        let list_height = (height - 2. - header - 63. - 32. - 30. - 2. * picker_height()
            - hint_height - if error.is_some() { 28. } else { 0. }).max(48.);
        let card = self.folder_card("레이아웃 편집", 680., cx).h(px(height));
        let options = col().w_full().flex_1().min_h_0().p(px(16.)).gap(px(10.))
            .child(self.layout_picker(LayoutField::Target, w, cx))
            .child(row().w_full().flex_none().gap(px(8.))
                .child(self.layout_picker(LayoutField::Group, w, cx)).child(self.layout_picker(LayoutField::Sort, w, cx))
                .child(self.layout_picker(LayoutField::Order, w, cx)))
            .child(hint.ellipsis(interface::tr("왼쪽 핸들로 순서를 바꾸고, 오른쪽 스위치로 표시 여부를 설정하세요.").to_owned(),
                hint_height).w_full().flex_none())
            .child(self.layout_columns(list_height, cx))
            .when_some(error, |n, text| n.child(line(text.clone(), 12., 500., c.danger)));
        use crate::popup::FolderAction;
        let mut footer = row().w_full().h(px(63.)).flex_none().rounded_b(px(13.)).bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line)).px(px(20.)).gap(px(8.))
            .child(grow())
            .child(self.folder_action(("cancel-layout", "취소"), FolderAction::Normal, true, w, cx, Self::close_folder_dialog))
            .child(self.folder_action(("add-preset", "추가"), FolderAction::Normal, true, w, cx, |s, w, cx| s.begin_preset(None, w, cx)));
        if let Some(name) = self.table.editor.target.clone() {
            footer = footer.child(self.folder_action(("delete-preset", "삭제"), FolderAction::Danger, true, w, cx, move |s, w, cx| {
                s.begin_preset(Some(name.clone()), w, cx);
            }));
        }
        let changed = self.table.editor.changed(&self.table.saved);
        footer = footer.child(self.folder_action(("apply-layout", "적용"), FolderAction::Primary, changed, w, cx, Self::apply_layout));
        card.child(options).child(footer)
    }
}

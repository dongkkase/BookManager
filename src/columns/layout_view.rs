use super::*;

pub(super) fn column_height() -> f32 {
    interface::row_height(38.)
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
    fn layout_picker(&self, field: LayoutField, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let editor = &self.table.editor;
        let current = if field == LayoutField::Target {
            editor.target_label(editor.target.as_deref(), &self.table.saved)
        } else {
            editor.choices(field, &self.table.saved).into_iter().find(|v| v.2)
                .map_or_else(|| interface::tr(self.browser.sort_label()).to_owned(), |v| v.1)
        };
        let body = row().min_w_0().h(px(interface::row_height(34.))).gap(px(10.)).pl(px(10.)).pr(px(4.))
            .when_else(field == LayoutField::Target, |n| n.w_full().flex_none(), |n| n.flex_1())
            .rounded(c.round(4.)).border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .child(label(field.title(), 11., 550., c.muted))
            .child(line(current, 12., 500., c.ink).flex_1()).child(icon("ChevronDown", 14., c.ink));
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

    fn layout_columns(&self, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut list = col().w_full().id("layout-fields").track_scroll(&self.keys.inner)
            .h_full().pr(px(10.)).overflow_y_scroll();
        let columns = &self.table.editor.active().columns;
        let drag = match self.drag { Some(Drag::LayoutColumn(from, to)) => Some((from, to)), _ => None };
        for (i, column) in columns.iter().enumerate() {
            let id = column.index();
            let grip = button(center().w(px(24.)).h(px(28.)).rounded(c.round(4.))
                .child(icon("HandleDots", 12., c.muted)), ("column-move", id), c, cx, |_, _, _| {})
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, _, cx| {
                    s.drag = Some(Drag::LayoutColumn(i, None));
                    cx.stop_propagation();
                    cx.notify();
                }));
            let toggle = self.menu_switch(id, column.visible, true);
            let mut field = row().relative().w_full().flex_none().h(px(column_height())).pl(px(6.)).pr(px(10.)).gap(px(10.))
                .border_b_1().border_color(rgb(c.line))
                .when(drag.is_some_and(|(from, _)| from == i), |n| n.opacity(0.45))
                .child(explain(grip, "끌어서 순서 변경", c))
                .child(line(columns::table::heading(id), 12., 400., if column.visible { c.ink } else { c.muted }).flex_1())
                .child(click(toggle, ("toggle-column", id), cx, move |s, _, _| {
                    let col = &mut s.table.editor.active_mut().columns[i];
                    col.visible = !col.visible;
                    s.form_error = None;
                }));
            if let Some((from, Some(to))) = drag && to != from && to != from + 1 && to.min(columns.len() - 1) == i {
                let marker = div().absolute().left_0().right_0().h(px(2.)).bg(rgb(c.accent));
                field = field.child(if to == columns.len() { marker.bottom_0() } else { marker.top_0() });
            }
            list = list.child(field.id(("layout-field", id)).hover(move |n| n.bg(rgb(c.hover))));
        }
        div().relative().w_full().h(px(height)).flex_none().rounded(c.round(4.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.panel)).overflow_hidden()
            .child(list).child(self.scroll_thumb(&self.keys.inner, height - 2., 12, cx))
    }

    pub(crate) fn layout_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let width = 680f32.min(self.width - 36.);
        let height = self.height - 40.;
        let list_height = (height - 268. - (interface::row_height(34.) - 34.) * 2.
            - if self.form_error.is_some() { 28. } else { 0. }).max(48.);
        let mut shadows = shadow(0x10223222, 14., 54.);
        shadows.extend(shadow(0x1022320a, 2., 10.));
        let heading = row().w_full().flex_none().h(px(57.)).pl(px(20.)).pr(px(18.)).border_b_1().border_color(rgb(c.line))
            .child(label("레이아웃 편집", 17., 720., c.ink)).child(grow())
            .child(button(square("X", c), "close", c, cx, |s, w, cx| {
                s.menu = Menu::None;
                s.focus.focus(w, cx);
            }));
        let options = col().w_full().flex_1().min_h_0().p(px(16.)).gap(px(10.))
            .child(self.layout_picker(LayoutField::Target, cx))
            .child(row().w_full().flex_none().gap(px(8.))
                .child(self.layout_picker(LayoutField::Group, cx)).child(self.layout_picker(LayoutField::Sort, cx))
                .child(self.layout_picker(LayoutField::Order, cx)))
            .child(row().w_full().h(px(17.)).flex_none()
                .child(line("왼쪽 핸들로 순서를 바꾸고, 오른쪽 스위치로 표시 여부를 설정하세요.", 11., 400., c.ink)))
            .child(self.layout_columns(list_height, cx))
            .when_some(self.form_error.as_ref(), |n, text| n.child(line(text.clone(), 12., 500., c.danger)));
        let action = |name, ink| center().min_w(px(80.)).px(px(12.)).h(px(33.)).bg(rgb(c.panel))
            .rounded(c.round(6.)).border_1().border_color(rgb(c.line)).child(label(name, 12., 500., ink));
        let mut footer = row().w_full().h(px(63.)).flex_none().border_t_1().border_color(rgb(c.line)).px(px(20.)).gap(px(8.))
            .child(grow()).child(button(action("취소", c.ink), "cancel-layout", c, cx, |s, w, cx| {
                s.menu = Menu::None;
                s.focus.focus(w, cx);
            }))
            .child(button(action("추가", c.ink), "add-preset", c, cx, |s, w, cx| s.begin_preset(None, w, cx)));
        if let Some(name) = self.table.editor.target.clone() {
            footer = footer.child(button(action("삭제", c.danger), "delete-preset", c, cx, move |s, w, cx| {
                s.begin_preset(Some(name.clone()), w, cx);
            }));
        }
        let apply = action("적용", c.button).bg(rgb(c.accent)).border_color(rgb(c.accent));
        footer = if self.table.editor.changed(&self.table.saved) {
            footer.child(click(apply, "apply-layout", cx, Self::apply_layout))
        } else { footer.child(apply.opacity(0.45)) };
        col().occlude().w(px(width)).h(px(height)).rounded(c.round(14.)).overflow_hidden().border_1()
            .border_color(rgb(c.line)).bg(rgb(c.card)).shadow(shadows).child(heading).child(options).child(footer)
    }
}

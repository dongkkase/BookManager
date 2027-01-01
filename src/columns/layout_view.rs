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

    // Rendering the four fields only needs the active labels. Borrow the rows
    // so a hover or menu animation doesn't rebuild every saved layout name.
    fn choices(&self, field: LayoutField) -> impl Iterator<Item = (&str, &str, bool)> {
        let p = self.active();
        let count = match field {
            LayoutField::Target => self.named.len() + 1,
            LayoutField::Group => Group::OPTIONS.len(),
            LayoutField::Sort => p.columns.len(),
            LayoutField::Order => 2,
        };
        (0..count).filter_map(move |i| Some(match field {
            LayoutField::Target => {
                let name = i.checked_sub(1).and_then(|i| self.named.get_index(i)).map(|(k, _)| k.as_str());
                (name.unwrap_or_default(), name.unwrap_or("현재 레이아웃"), name == self.target.as_deref())
            }
            LayoutField::Group => {
                let (group, key) = Group::OPTIONS[i];
                (key, if group == Group::Off { "없음" } else { group.label() }, key == p.group_key)
            }
            LayoutField::Sort => {
                let col = &p.columns[i];
                col.sort()?;
                (col.key.as_str(), columns::table::heading(col.index()), col.key == p.sort_key)
            }
            LayoutField::Order => {
                let (key, caption) = [("asc", "오름차순"), ("desc", "내림차순")][i];
                (key, caption, key == p.sort_order)
            }
        }))
    }

    fn labels(&self, field: LayoutField, saved: &Layouts) -> Vec<String> {
        self.choices(field).map(|(key, caption, _)| match field {
            LayoutField::Target => self.target_label((!key.is_empty()).then_some(key), saved),
            _ => interface::tr(caption).to_owned(),
        }).collect()
    }
}

impl Desk {
    fn layout_picker(&self, field: LayoutField, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let editor = &self.table.editor;
        let current = if field == LayoutField::Target {
            editor.target_label(editor.target.as_deref(), &self.table.saved)
        } else {
            let label = editor.choices(field).find(|v| v.2).map_or_else(|| self.browser.sort_label(), |v| v.1);
            interface::tr(label).to_owned()
        };
        let value = row().flex_1().min_w_0().h_full().pr(px(2.)).id(("layout-value", field as usize))
            .child(Lettering::listing(12., 400., c.ink).ellipsis(current, leading(interface::size(12.), 1.5)).flex_1().min_w_0())
            .child(icon("ToolAngleDown", 12., c.ink))
            .when(!keyboard::is_passive(), |n| n
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    s.toggle_layout_select(field, w, cx);
                }))
                .on_click(|_, _, cx| cx.stop_propagation()));
        let caption = Lettering::listing(11., 400., c.muted);
        let body = row().min_w_0().h(px(picker_height())).gap(px(8.)).pl(px(10.))
            .when_else(field == LayoutField::Target, |n| n.w_full().flex_none(), |n| n.flex_1().flex_basis(px(0.)))
            .rounded(px(4.)).border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .child(shaped_caption(caption.shape(interface::tr(field.title()), w), leading(caption.size, 1.5)))
            .child(value);
        keyboard::focusable(body, field.id(), cx).when(!keyboard::is_passive(), |n| n
            .on_click(cx.listener(move |s, e, w, cx| {
                if matches!(e, ClickEvent::Mouse(_)) { s.toggle_layout_select(field, w, cx); }
                cx.stop_propagation();
            })))
    }

    fn layout_select_anchor(&self, field: LayoutField, w: &Window) -> Option<(FocusHandle, Bounds<Pixels>)> {
        let (focus, mut bounds) = self.keys.option_target(field.id())?;
        // The outline belongs to the label, but the list starts at the select inside it.
        let face = Lettering::listing(11., 400., self.c.muted);
        let offset = face.shape(interface::tr(field.title()), w).width + px(18.);
        bounds.origin.x += offset;
        bounds.size.width = (bounds.size.width - offset).max(px(2.));
        Some((focus, bounds.inset(px(1.))))
    }

    fn toggle_layout_select(&mut self, field: LayoutField, w: &mut Window, cx: &mut Context<Self>) {
        let Some((focus, anchor)) = self.layout_select_anchor(field, w) else { return; };
        focus.focus(w, cx);
        self.keys.select_search = Default::default();
        let editor = &mut self.table.editor;
        if let Some(menu) = editor.picker.as_mut().filter(|p| !p.motion.closing && p.field == field) {
            menu.motion.advance(false, Instant::now());
        } else {
            let labels = editor.labels(field, &self.table.saved);
            if labels.is_empty() { return; }
            let checked = editor.choices(field).position(|v| v.2).unwrap_or(0);
            editor.picker = Some(SelectPopup::workspace(field, anchor, labels, checked, vec![], w, cx));
        }
        cx.notify();
    }

    fn update_layout_choice(&mut self, field: LayoutField, index: usize) {
        let option = self.table.editor.choices(field).nth(index).and_then(|(key, _, active)| (!active).then(|| key.to_owned()));
        let Some(key) = option else { return; };
        self.table.editor.update(field, &key);
        if field == LayoutField::Target { self.keys.inner.set_offset(Point::default()); }
        self.form_error = None;
    }

    fn choose_layout_option(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.table.editor.picker.as_mut().filter(|p| !p.motion.closing) else { return; };
        let field = menu.field;
        menu.motion.advance(false, Instant::now());
        self.update_layout_choice(field, index);
        if let Some((focus, _)) = self.keys.option_target(field.id()) { focus.focus(w, cx); }
        cx.notify();
    }

    pub(crate) fn layout_select_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let mods = e.keystroke.modifiers;
        if mods.control || mods.platform || e.prefer_character_input { return false; }
        let key = e.keystroke.key.as_str();
        if let Some(menu) = self.table.editor.picker.as_mut().filter(|p| !p.motion.closing) {
            if key == "tab" {
                menu.motion.advance(false, Instant::now());
                return false;
            }
            match key {
                "escape" | "f4" => menu.motion.advance(false, Instant::now()),
                "up" if mods.alt => menu.motion.advance(false, Instant::now()),
                "space" | "enter" => if !e.is_held {
                    let i = menu.cursor;
                    self.choose_layout_option(i, w, cx);
                },
                _ => menu.navigate(key, w, cx),
            }
            return true;
        }
        let active = self.option_target(w).map(|(name, _)| name);
        use LayoutField::*;
        let Some(field) = [Target, Group, Sort, Order].into_iter().find(|f| Some(f.id()) == active) else {
            return false;
        };
        if matches!(key, "space" | "enter" | "f4" | "up" | "down") {
            if !e.is_held { self.toggle_layout_select(field, w, cx); }
            return true;
        }
        if let Some(prefix) = self.keys.select_search.typed(e, w, cx) {
            let labels = self.table.editor.labels(field, &self.table.saved);
            let selected = self.table.editor.choices(field).position(|v| v.2);
            if let Some(i) = prefix.find(labels.len(), selected, |i| &labels[i]) {
                self.update_layout_choice(field, i);
            }
            return true;
        }
        false
    }

    pub(crate) fn layout_select_view(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let mut menu = self.table.editor.picker.take()?;
        if self.menu != Menu::Columns { return None; }
        let (focus, anchor) = self.layout_select_anchor(menu.field, w)?;
        let closing = menu.motion.closing;
        if !menu.anchored(Some(anchor), w) || !closing && (!focus.is_focused(w) || !self.automated && !w.is_window_active()) {
            return None;
        }
        let (_, label) = self.keys.option_target(menu.field.id())?;
        let selected = self.table.editor.choices(menu.field).position(|v| v.2).unwrap_or(0);
        let list = menu.workspace_view(selected, self, w, cx, Self::choose_layout_option)?;
        self.table.editor.picker = Some(menu);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if !label.inset(px(-1.)).contains(&e.position) && let Some(menu) = &mut s.table.editor.picker {
                menu.motion.advance(false, Instant::now());
                cx.notify();
            }
        })))
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn layout_select_point(&self, part: &str, w: &Window) -> Point<Pixels> {
        assert_eq!(self.menu, Menu::Columns);
        match part {
            "group-label" => {
                let (_, r) = self.keys.option_target("layout-group").unwrap();
                point(r.left() + px(16.), r.center().y)
            }
            "sort" => self.layout_select_anchor(LayoutField::Sort, w).unwrap().1.center(),
            "last" => self.table.editor.picker.as_ref().unwrap().option_point(w, true),
            _ => panic!("unknown layout control"),
        }
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn layout_choice_moving(&self) -> bool {
        self.table.editor.picker.as_ref().is_some_and(|p| p.motion.running())
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn probe_layout_choices(&self, controls: &mut serde_json::Value, w: &Window) {
        if let Some(menu) = self.table.editor.picker.as_ref().filter(|p| !p.motion.closing) {
            let editor = &self.table.editor;
            controls["menu"] = "layout-choice".into();
            controls["count"] = editor.choices(menu.field).count().into();
            controls["cursor"] = menu.cursor.into();
            controls["checked"] = editor.choices(menu.field).position(|v| v.2).into();
            controls["layoutBounds"] = serde_json::json!(menu.position(w));
        }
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
            let name = interface::tr(columns::table::heading(id));
            let label = Lettering::listing(12., 400., if column.visible { c.ink } else { c.muted })
                .ellipsis(name.to_owned(), leading(interface::size(12.), 1.5)).flex_1().id(("layout-name", id));
            let last = i + 1 == columns.len();
            let height = if last { (footer_hit() + 8.).max(38.) } else { column_height() };
            let mut field = row().relative().w_full().flex_none().h(px(height)).pl(px(6.)).pr(px(10.)).gap(px(10.))
                .when(!last, |n| n.border_b_1().border_color(rgb(c.line)))
                .when(drag.is_some_and(|(from, _)| from == i), |n| n.opacity(0.45))
                .child(title_hint(self.bar_button(grip, key, cx), "드래그하거나 ↑/↓ 키로 순서를 변경하세요.", c))
                .child(title_hint(label, name.to_owned(), c))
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

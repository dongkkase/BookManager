use super::*;

impl Editor {
    fn field(&self, slot: Option<usize>, c: Colors, w: &Window, cx: &Context<Desk>) -> Div {
        let field = slot.map_or(&self.query, |i| &self.inputs[i]);
        let focus = field.focus_handle(cx);
        let focused = focus.is_focused(w);
        let height = match slot {
            Some(4) => self.biography_height,
            Some(_) => 22. + button_line(),
            None => 26. + button_line(),
        };
        let multiline = slot == Some(4);
        let mut area = row().w_full().min_w_0().h(px(height)).px(px(12.)).relative()
            .text_size(px(interface::size(if multiline { 13. } else { 12. })))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(px(7.))
            .text_color(rgb(if slot.is_some() && !multiline { c.muted } else { c.ink })).cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| {
                focus.focus(w, cx);
                cx.notify();
            }));
        let input = row().min_w_0().flex_1().overflow_hidden();
        area = area.child(if multiline { input.child(field.clone()) }
            else { TextInput::padded(field, input.h_full()) });
        if focused {
            let outset = if multiline { 4. } else { 5. };
            area = area.child(div().absolute().inset(px(-outset)).rounded(px(7. + outset)).border_2().border_color(rgb(c.accent)));
        }
        if multiline && !self.busy {
            area = area.child(crate::controls::textarea_grip(c, move |y| crate::Drag::AuthorBiography(y, height), cx));
        }
        let Some(i) = slot else { return area; };
        let caption = Lettering::workspace(12., 400., c.muted).shape(field_label(i), w);
        let line = shaped_height(&caption, w);
        let bounds = self.positions[i].clone();
        let title = row().w_full().pb(px(8.)).child(shaped_caption(caption, line));
        col().w_full().min_w_0().flex_1().relative()
            .child(canvas(move |r, _, _| bounds.set(r), |_, _, _, _| {}).absolute().inset_0())
            .child(TextInput::label(field, title, cx))
            .child(area)
    }
}

impl Desk {
    pub(super) fn author_form(&self, edit: &Editor, pad: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let field = |i| edit.field(Some(i), c, w, cx);
        let gap = if pad < 20. { 16. } else { 18. };
        let p = &edit.draft;
        let content = col().gap(px(gap)).w_full().flex_none().p(px(pad))
            .when(edit.scroll.max_offset().y > px(0.), |n| n.pr(px(pad + 10.)))
            .child(field(0).flex_none())
            .child(row().gap(px(gap)).w_full().flex_none().child(field(1)).child(field(2)))
            .child(field(3).flex_none()).child(field(4).flex_none())
            .when(search::profile_reference(p), |n| n.child(row().gap(px(12.))
                .child(label("프로필 출처", 12., 400., c.muted))
                .child(link(c, "author-source-link", search::label(&p.provider), p.source_url.clone(), cx))));
        let body = col().size_full().id("author-form").overflow_y_scroll().child(content);
        self.scroll_region(body, &edit.scroll, 65, cx)
    }

    pub(super) fn author_search_bar(&self, edit: &Editor, pad: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let source = edit.source;
        let web = source == "namuwiki" || (edit.tab == Tab::Find && source == "google");
        let enabled = !edit.busy && !edit.query.read(cx).content.trim().is_empty();
        let select = row().flex_none().w(px(if pad < 20. { 128. } else { 170. })).h(px(26. + button_line()))
            .px(px(12.)).pr(px(4.)).rounded(px(7.)).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .child(line(Editor::source_title(source), 13., 400., c.ink).flex_1()).child(icon("ChevronDown", 14., c.ink));
        let bar = row().w_full().flex_none().px(px(pad)).pt(px(if pad < 20. { 16. } else { 20. })).gap(px(9.));
        let bar = if edit.busy { bar.child(select.opacity(0.55)) }
        else { bar.child(crate::keyboard::focusable(select, "author-source", cx).cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                s.toggle_author_sources(w, cx);
            }))) };
        bar.child(edit.field(None, c, w, cx).flex_1())
            .child(control(self, w, "author-search", (if edit.searching { "검색 중…" } else { "검색" }, "ToolMagnifyingGlass"),
                enabled, cx, |s, _, cx| s.author_search(cx)))
            .when(web, |n| n.child(control(self, w, "author-web", ("검색 창에서 선택", "ToolArrowUpRightFromSquare"), enabled, cx,
                |s, _, cx| s.lookup_author(None, true, cx))))
    }

    pub(crate) fn author_source_view(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let edit = self.portraits.editor.as_mut()?;
        let mut menu = edit.source_picker.take()?;
        let closing = menu.motion.closing;
        let target = self.keys.option_target("author-source");
        if !matches!(self.menu, Menu::AuthorEdit(_)) || !menu.anchored(target.as_ref().map(|(_, bounds)| *bounds), w)
            || !closing && (!self.automated && !w.is_window_active() || !target.is_some_and(|(focus, _)| focus.is_focused(w))) {
            return None;
        }
        let anchor = menu.anchor;
        let selected = edit.source_index();
        let list = menu.workspace_view(selected, self, w, cx, Self::choose_author_source)?;
        self.portraits.editor.as_mut()?.source_picker = Some(menu);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) && let Some(edit) = &mut s.portraits.editor {
                edit.close_sources();
                cx.notify();
            }
        })))
    }
}


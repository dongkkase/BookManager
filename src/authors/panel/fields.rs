use super::*;

impl Editor {
    fn field(&self, slot: Option<usize>, c: Colors, w: &Window, cx: &Context<Desk>) -> Div {
        let field = slot.map_or(&self.query, |i| &self.inputs[i]);
        let focus = field.focus_handle(cx);
        let focused = focus.is_focused(w) && (w.last_input_was_keyboard() || self.initial_focus);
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
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                if let Some(e) = &mut s.portraits.editor { e.initial_focus = false; }
                focus.focus(w, cx);
                cx.notify();
            }));
        let input = row().min_w_0().flex_1().overflow_hidden();
        area = area.child(if multiline { input.child(field.clone()) }
            else { TextInput::padded(field, input.h_full()) });
        if focused {
            area = area.child(div().absolute().inset(px(-5.)).rounded(px(11.)).border_2().border_color(rgb(c.accent)));
        }
        if multiline && !self.busy {
            area = area.child(crate::controls::textarea_grip(c, move |y| crate::Drag::AuthorBiography(y, height), cx));
        }
        let Some(i) = slot else { return area; };
        let caption = Lettering::workspace(12., 400., c.muted).shape(field_label(i), w);
        let line = shaped_height(&caption, w);
        let bounds = self.positions[i].clone();
        let focus = field.focus_handle(cx);
        col().w_full().min_w_0().flex_1().gap(px(8.)).relative()
            .child(canvas(move |r, _, _| bounds.set(r), |_, _, _, _| {}).absolute().inset_0())
            .child(shaped_caption(caption, line).cursor_text()
                .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| {
                    focus.focus(w, cx);
                    cx.notify();
                })))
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
            .child(line(search::label(source), 12., 400., c.ink).flex_1()).child(icon("ChevronDown", 14., c.ink));
        let bar = row().w_full().flex_none().px(px(pad)).pt(px(if pad < 20. { 16. } else { 20. })).gap(px(9.));
        let bar = if edit.busy { bar.child(select.opacity(0.55)) }
            else { bar.child(click(select, "author-source", cx, |s, w, cx| s.author_source(None, w, cx))) };
        bar.child(edit.field(None, c, w, cx).flex_1())
            .child(control(self, w, "author-search", (if edit.searching { "검색 중…" } else { "검색" }, "ToolMagnifyingGlass"),
                enabled, cx, |s, _, cx| s.author_search(cx)))
            .when(web, |n| n.child(control(self, w, "author-web", ("검색 창에서 선택", "ToolArrowUpRightFromSquare"), enabled, cx,
                |s, _, cx| s.lookup_author(None, true, cx))))
    }

    pub(super) fn author_sources(&self, edit: &Editor, cursor: usize, pad: f32, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let step = interface::size(17.) + 10.;
        let total = step * edit.sources().len() as f32 + 10.;
        let target = if pad < 20. { 168. } else { 184. };
        let top = (target + 34. * (interface::scale() - 1.)).min(height - total - 8.).max(8.);
        let mut list = col().w(px(interface::size(185.).max(176.))).p(px(4.)).rounded(px(9.))
            .absolute().top(px(top)).left(px(pad)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.card)).shadow(c.floating_shadow()).occlude();
        for (i, &(key, title)) in edit.sources().iter().enumerate() {
            let active = i == cursor;
            let color = if active { c.button } else { c.ink };
            let cell = row().w_full().h(px(step)).px(px(6.)).gap(px(5.)).rounded(px(5.))
                .when(active, |n| n.bg(rgb(c.accent)))
                .child(center().size(px(14.)).when(edit.source == key, |n| n.child(icon("Check", 12., color))))
                .child(line(title, 12., 420., color)).id(("author-provider", i)).cursor_pointer()
                .on_mouse_move(cx.listener(move |s, _, _, cx| {
                    if let Some(e) = &mut s.portraits.editor && e.source_picker != Some(i) {
                        e.source_picker = Some(i);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    s.author_source(Some(i), w, cx);
                }));
            list = list.child(cell);
        }
        div().absolute().inset_0().child(div().absolute().inset_0().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                if let Some(edit) = &mut s.portraits.editor { edit.source_picker = None; }
                cx.stop_propagation();
                cx.notify();
            }))).child(list)
    }
}


use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn writer_inline_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let t=self.studio();
        let k=&e.keystroke;
        let key=k.key.as_str();
        let m=k.modifiers;
        let cmd=m.platform || m.control;
        if self.menu==Menu::Writer && matches!(t.dialog,Dialog::Link|Dialog::Footnote) {
            let f=&t.inline;
            if [&f.note,&f.address].iter().any(|v|v.read(cx).marked_range.is_some()) {return true;}
            if t.dialog == Dialog::Footnote && f.note.focus_handle(cx).is_focused(w) && !cmd && matches!(key, "up" | "down") {
                f.note.update(cx, |v, cx| v.vertical(key == "down", m.shift, w, cx));
            } else if key=="enter" && t.dialog==Dialog::Footnote && f.note.focus_handle(cx).is_focused(w) && !cmd {
                f.note.update(cx,|v,cx|v.newline(w,cx));
            } else if t.dialog == Dialog::Link {
                return self.author_link_key(e, w, cx);
            } else {return false;}
        } else if self.menu==Menu::None && cmd && !e.is_held && t.session.is_some() && t.body.focus_handle(cx).is_focused(w) && !t.body.read(cx).composing() {
            match (m.alt,m.shift,key) {
                (true,false,"h")=>self.writer_prompt(Dialog::Divider,w,cx),
                (false,false,"k")=>self.author_link(w,cx),
                (true,false,"n")=>self.author_note(w,cx),
                _=>return false,
            }
        } else {return false;}
        cx.stop_propagation();
        true
    }

    pub(in crate::work::tools::writer) fn inline_footer(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (padding, _, _) = self.writer_insets();
        let divider = self.studio().dialog == Dialog::Divider;
        let title = if divider && !self.studio().inline.redesign { "삽입" } else { "적용" };
        let cancel = center().h(px(dialog_action_height())).px(px(13.)).rounded(px(9.))
            .border_1().border_color(rgb(c.line)).child(label("취소", 13., 450., c.ink));
        let apply = center().h(px(dialog_action_height())).px(px(13.)).rounded(px(9.)).bg(rgb(c.accent))
            .child(label(title, 13., interface::list_weight(650.), c.button));
        let apply = click(apply, "inline-apply", cx, Self::apply_writer_prompt)
            .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12)))).active(|n| n.opacity(0.83));
        row().w_full().flex_none().gap(px(8.)).px(px(padding)).py(px(if padding == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line)).child(grow())
            .when(divider, |n| n.child(button(cancel, "inline-x", c, cx, Self::close_writer_prompt))).child(apply)
    }

    pub(in crate::work::tools::writer) fn element_dialog(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t=self.studio();
        let c=self.c;
        let f=&t.inline;
        match t.dialog {
            Dialog::Footnote => {
                let focused = f.note.focus_handle(cx).is_focused(w);
                let height = f.note_height;
                let input = row().relative().w_full().h(px(height)).px(px(11.)).bg(rgb(c.card))
                    .rounded(px(7.)).border_1().border_color(rgb(c.edge))
                    .when(focused, |n| n.shadow(crate::style::choice_ring(c, false, true)))
                    .text_size(px(interface::size(13.))).child(f.note.clone())
                    .child(crate::controls::textarea_grip(c, move |y| crate::Drag::WriterNote(y, height), cx));
                col().w_full().gap(px(13.)).p(px(self.writer_insets().0))
                    .child(label("본문 위치에 번호가 붙고 장 끝에 각주가 모입니다. 번호를 선택하면 수정할 수 있습니다.", 11., 460., c.muted)
                        .whitespace_normal().line_height(px(interface::size(18.7))))
                .child(col().w_full().gap(px(7.)).child(TextInput::label(&f.note, label("각주 내용", 12., 550., c.muted), cx)).child(input))
            }
            Dialog::Divider => self.divider_designs(cx),
            _ => div(),
        }
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn select_divider(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.studio_mut().inline.divider = i;
        self.focus_popup_option(("separator", i), w, cx);
        cx.notify();
    }

    fn divider_designs(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let f = &self.studio().inline;
        let padding = self.writer_insets().0;
        let width = self.width.min(652.) - 40. - 2. * padding;
        let columns = ((width + 10.) / 150.).floor().clamp(1., 3.) as usize;
        let hint = if f.redesign { "선택한 구분선에 적용할 디자인을 고르세요." } else { "디자인을 골라 현재 위치에 삽입하세요. 삽입한 구분선을 선택하면 디자인을 바꿀 수 있습니다." };
        let mut grid = col().w_full().p(px(3.)).gap(px(10.));
        for chunk in (0..elements::DIVIDERS.len()).step_by(columns) {
            let mut cards = row().w_full().gap(px(10.)).flex_none();
            for i in chunk..(chunk + columns).min(elements::DIVIDERS.len()) {
                let name = elements::DIVIDERS[i];
                let active = f.divider == i;
                let symbol = elements::decoration(name);
                let ink = mix(c.card, c.ink, 0.65);
                let preview = center().w_full().h(px(44.)).px(px(5.))
                    .when(!symbol.is_empty(), |v| {
                        let em = interface::size(18.) * 1.1;
                        v.gap(px(em * 0.65)).children(symbol.split_whitespace().map(|glyph|
                            label(glyph, 18., 400., ink).font_family("Georgia").text_size(px(em))))
                    })
                    .when(symbol.is_empty(), |v| v.child(canvas(|_, _, _| {}, move |b, _, w, _| {
                        crate::manuscript::divider(b, name, ink, w);
                    }).size_full()));
                let card = col().min_w_0().flex_1().items_center().pt(px(14.)).pb(px(10.)).px(px(12.)).gap(px(10.))
                    .border_1().rounded(px(7.)).border_color(rgb(if active { c.accent } else { c.line }))
                    .relative().bg(rgb(if active { c.tint } else { c.card }))
                    .when(active, |n| n.child(div().absolute().inset_0().rounded(px(6.)).border_1().border_color(rgb(c.accent))))
                    .child(preview)
                    .child(label(editor_label(elements::SEPARATORS[i]), 12., 400., c.ink)
                        .line_height(px(interface::size(12.) * 1.5)).w_full().whitespace_normal().text_center());
                let card = keyboard::click_with_focus(card, ("separator", i).into(), Some(&f.divider_focus[i]), cx,
                    move |s, w, cx| s.select_divider(i, w, cx))
                    .hover(move |v| v.border_color(rgb(c.accent))).active(|v| v.opacity(0.85));
                keyboard::checked(active);
                cards = cards.child(card);
            }
            grid = grid.child(cards);
        }
        col().w_full().p(px(padding)).pt(px(padding + 12.)).gap(px(13.))
            .child(label(hint, 11., 470., c.muted).w_full().line_height(px(interface::size(18.7))).whitespace_normal())
            .child(grid)
    }
}

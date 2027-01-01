use super::*;
use dialogs::DialogButton;

fn paragraph(text: impl interface::Caption, face: Lettering, width: f32, ratio: f32, w: &Window) -> Div {
    let lines = face.normal_lines(&text.caption(), px(width), None, w);
    shaped_paragraph(lines, width, leading(face.size, ratio))
}

fn heading(text: impl interface::Caption, c: Colors, w: &Window) -> Div {
    let text = text.caption();
    let weight = interface::list_weight(700.);
    let line = Lettering::workspace(13., weight, c.ink).shape(&text, w);
    label(text, 13., weight, c.ink).line_height(px(style::shaped_height(&line, w))).min_w_0().whitespace_normal()
}

fn caption_height(text: &str, w: &Window) -> f32 {
    let line = Lettering::workspace(12., 550., 0).shape(text, w);
    style::shaped_height(&line, w)
}

fn caption(text: impl interface::Caption, height: f32, c: Colors) -> Div {
    label(text, 12., 550., c.muted).line_height(px(height)).w_full().whitespace_normal()
}

fn small(text: &'static str, active: bool, c: Colors, w: &Window) -> Div {
    let ink = if active { c.accent } else { c.ink };
    let line = Lettering::workspace(12., 400., ink).shape(editor_label(text), w);
    let height = style::shaped_height(&line, w);
    center().min_h(px(32.)).py(px(6.)).px(px(11.)).rounded(px(7.)).flex_none()
        .border_1().border_color(rgb(if active { c.accent } else { c.line }))
        .child(style::shaped_caption(line, height))
}

fn input(field: &Entity<TextInput>, c: Colors, w: &Window, cx: &App) -> Div {
    row().w_full().h(px(38.)).px(px(11.)).bg(rgb(c.card))
        .rounded(px(7.)).border_1().border_color(rgb(c.edge))
        .when(field.focus_handle(cx).is_focused(w), |n| n.shadow(crate::style::choice_ring(c, false, true)))
        .child(field.clone())
}

impl Desk {
    pub(crate) fn resize_writer_voice(&mut self, index: usize, height: f32, cx: &mut Context<Self>) {
        if self.menu != Menu::Writer || self.studio().dialog != Dialog::Pronunciation { return; }
        let minimum = if index == 2 { self.writer_insets().2 } else { 140. };
        let height = height.clamp(minimum, self.height);
        let voice = &mut self.studio_mut().voice;
        voice.heights[index] = Some(height);
        if index == 2 {
            voice.replacement.update(cx, |f, cx| f.textarea(height - 2., interface::size(13.) * 1.55, cx));
        }
        cx.notify();
    }

    fn voice_width(&self) -> f32 {
        self.writer_modal().1.min(self.width - 32.) - 2. - self.writer_insets().0 * 2.
    }

    fn voice_hint(&self, w: &Window, text: impl interface::Caption, ink: u32) -> Div {
        let width = self.voice_width() - self.writer_body_gutter();
        paragraph(text, Lettering::workspace(11., 400., ink), width, 1.7, w)
    }

    fn voice_selection(&self, span: &Span, w: &Window, cx: &Context<Self>) -> Div {
        let v = &self.studio().voice;
        let c = self.c;
        let mut part = col().flex_none().w_full().child(heading("선택 영역 읽기 방식", c, w));
        if !span.allowed {
            let message = if span.range.is_empty() { "본문을 선택하고 이 창을 열면 해당 부분의 읽기 방식을 지정할 수 있습니다." }
                else { "읽기 방식은 한 문단 안의 텍스트에 지정할 수 있습니다. 여러 문단, 각주 또는 코드가 포함된 선택은 미리보기만 제공합니다." };
            return part.child(self.voice_hint(w, message, c.muted).my(px(12.)));
        }
        let mixed = span.mixed && !v.modified;
        if span.expanded { part = part.child(self.voice_hint(w, "기존 읽기 설정을 나누지 않도록 해당 설정의 전체 범위를 선택했습니다.", c.muted).mt(px(12.))); }
        if mixed { part = part.child(self.voice_hint(w, "선택 영역에 여러 읽기 설정이 있습니다. 방식을 선택하면 전체 선택 영역에 적용합니다.", c.muted).mt(px(12.))); }
        let mut modes = row().w_full().gap(px(8.)).flex_wrap().when(mixed || span.expanded, |n| n.mt(px(12.)));
        for (i, (key, title)) in [("auto", "자동"), ("read", "원문대로 읽기"), ("replace", "대체 문장 읽기"), ("skip", "읽지 않기")].into_iter().enumerate() {
            let active = !mixed && key == v.mode;
            let item = click(small(title, active, c, w), ("voice-mode", i), cx, move |s, _, cx| s.voice_mode(key, cx));
            let kind = if active { DialogButton::Selected } else { DialogButton::Plain };
            modes = modes.child(self.writer_dialog_button(item, "voice-mode", i, kind, cx));
        }
        let message = match v.mode {
            "read" => "발음 사전과 괄호·기호 정리를 적용하지 않고 원문을 음성에 전달합니다.",
            "replace" => "선택 영역 대신 입력한 문장을 한 번 읽습니다.",
            "skip" => "선택 영역은 화면에 남겨두고 낭독에서 생략합니다.",
            _ => "선택 영역의 별도 설정을 해제합니다. 발음 사전과 기본 괄호·기호 정리를 적용합니다.",
        };
        part = part.child(modes).child(self.voice_hint(w, message, c.muted).mt(px(12.)));
        if v.mode == "replace" {
            let height = v.heights[2].unwrap_or(interface::size(13.) * 1.55 * 3. + 2.);
            let title = caption("대체할 낭독 문장", caption_height(interface::tr("대체할 낭독 문장"), w), c);
            part = part.child(col().w_full().my(px(13.)).gap(px(7.)).child(TextInput::label(&v.replacement, title, cx))
                .child(input(&v.replacement, c, w, cx).relative().h(px(height))
                    .child(crate::controls::textarea_grip(c, move |y| crate::Drag::WriterVoice(2, y, height), cx))));
        } else {
            part = part.pb(px(12.));
        }
        part
    }

    fn voice_preview(&self, span: &Span, w: &Window, cx: &Context<Self>) -> Div {
        let v = &self.studio().voice;
        let c = self.c;
        let selected = if span.range.is_empty() { "현재 장 본문" } else { "선택 영역" };
        let title = format!("{} · {}", interface::tr("미리보기 범위"), editor_label(selected));
        let default_height = (self.height * 0.24).clamp(140., 175.);
        let pane = |text: &'static str, editor: &Entity<Manuscript>, placeholder: bool| {
            let index = usize::from(placeholder);
            let height = v.heights[index].unwrap_or(default_height);
            let field = div().relative().w_full().h(px(height)).rounded(px(7.)).bg(rgb(c.card)).overflow_hidden()
                .border_1().border_color(rgb(c.edge))
                .when(editor.focus_handle(cx).is_focused(w), |n| n.shadow(crate::style::choice_ring(c, false, true)))
                .when(placeholder && editor.read(cx).text().len_bytes() == 0, |n| n.child(
                    div().absolute().left(px(11.)).top(px(4.)).child(label("읽을 내용이 없습니다.", 13., 400., c.muted))))
                .child(editor.clone())
                .child(crate::controls::textarea_grip(c, move |y| crate::Drag::WriterVoice(index, y, height), cx));
            let title = caption(editor_label(text), caption_height(editor_label(text), w), c);
            col().min_w_0().flex_1().gap(px(7.)).child(TextInput::label(editor, title, cx)).child(field)
        };
        let fields = row().w_full().items_start().gap(px(12.))
            .child(pane("원문", &v.original, false)).child(pane("실제 낭독할 내용", &v.spoken, true));
        let mut part = col().w_full().flex_none().child(heading(title, c, w)).child(fields);
        if v.limit {
            part = part.child(self.voice_hint(w, interface::tr("화면에는 처음 {count}자까지 표시합니다.").replace("{count}", "12,000"), c.muted).mt(px(12.)));
        }
        let listen = small(if v.speaking { "미리 듣기 정지" } else { "시스템 음성으로 미리 듣기" }, false, c, w);
        let mut line = row().w_full().mt(px(10.)).gap(px(8.)).flex_wrap();
        line = if !v.busy() && v.invalid.is_none() && !v.spoken_text.is_empty() {
            let listen = click(listen, "voice-listen", cx, |s, _, cx| s.listen_voice(cx));
            line.child(self.writer_dialog_button(listen, "voice-listen", 0, DialogButton::Plain, cx))
        } else { line.child(listen.opacity(0.38)) };
        if v.speaking { line = line.child(label("시스템 음성으로 읽는 중", 11., 400., c.muted)); }
        part = part.child(line).child(self.voice_hint(w, "이 미리 듣기는 시스템 음성을 사용합니다. 다른 TTS 음성은 설정 적용 후 북매니저 뷰어에서 확인하세요.", c.muted).mt(px(12.)));
        if v.speech_limit {
            part = part.child(self.voice_hint(w, interface::tr("미리 듣기는 처음 {count}자까지 재생합니다.").replace("{count}", "4,000"), c.muted).mt(px(12.)));
        }
        if v.speech_error { part = part.child(self.voice_hint(w, "시스템 음성을 재생하지 못했습니다. 음성 설정을 확인하거나 북매니저 뷰어에서 확인하세요.", c.danger).mt(px(12.))); }
        part
    }

    fn voice_dictionary(&self, w: &Window, cx: &Context<Self>) -> Div {
        let v = &self.studio().voice;
        let c = self.c;
        let title = row().w_full().gap(px(4.)).child(heading("이 책의 발음 사전", c, w))
            .child(label(format!("{} / 500", v.entries.len()), 11., 400., c.muted)).child(grow());
        let add = small("발음 추가", false, c, w);
        let title = if v.entries.len() < 500 {
            let add = click(add, "voice-add", cx, Self::add_voice_word);
            title.child(self.writer_dialog_button(add, "voice-add", 0, DialogButton::Plain, cx))
        } else { title.child(add.opacity(0.38)) };
        let part = col().w_full().flex_none().pt(px(16.)).border_t_1().border_color(rgb(c.line))
            .child(title).child(self.voice_hint(w, "일치하는 원문을 낭독할 때만 바꿉니다. 대소문자를 구분하며 긴 항목부터 적용합니다. 선택 영역의 읽기 설정이 사전보다 우선합니다.", c.muted).my(px(12.)));
        if v.entries.is_empty() {
            // The empty dictionary still occupies its paragraph margin and list padding.
            return part.pb(px(12. + 2. * 7.)).child(col().w_full().rounded(px(6.)).p(px(12.)).bg(rgb(c.bg))
                .child(paragraph("등록한 발음이 없습니다. 자주 나오는 이름이나 약어를 추가하세요.",
                    Lettering::workspace(11., 400., c.muted), self.voice_width() - self.writer_body_gutter() - 24., 1.7, w)));
        }
        // A newly added word needs the new list height and the validation footer
        // before either scroll handle can reveal its source field.
        if v.reveal_new && !v.pending {
            let desk = cx.entity();
            w.on_next_frame(move |w, cx| desk.update(cx, |s, cx| {
                if s.menu != Menu::Writer || s.studio().dialog != Dialog::Pronunciation { return; }
                let voice = &mut s.studio_mut().voice;
                if !voice.pending && std::mem::take(&mut voice.reveal_new) {
                    s.reveal_voice_input(w, cx);
                    cx.notify();
                }
            }));
        }
        let label_height = ["원문 단어·문구", "읽을 발음"].map(|name| {
            caption_height(&format!("{} 1", interface::tr(name)), w)
        }).into_iter().fold(0., f32::max);
        let row_height = label_height + 38. + 21.;
        let content = v.entries.len() as f32 * row_height + 14.;
        let mut list = col().id("voice-words").h_full().overflow_y_scroll().ml(px(-7.)).p(px(7.))
            .when(content > 250., |n| n.pr(px(17.)));
        for (i, entry) in v.entries.iter().enumerate() {
            let field = |name: &'static str, edit: &Entity<TextInput>| col().flex_1().min_w_0().gap(px(7.))
                .child(TextInput::label(edit, caption(format!("{} {}", interface::tr(name), i + 1), label_height, c), cx))
                .child(input(edit, c, w, cx));
            let remove = small("삭제", false, c, w).mb(px(1.));
            let remove = click(remove, ("voice-remove", i), cx, move |s, w, cx| s.remove_voice_word(i, w, cx));
            list = list.child(row().w_full().flex_none().items_end().py(px(7.)).gap(px(10.))
                .child(field("원문 단어·문구", &entry.source))
                .child(field("읽을 발음", &entry.reading))
                .child(self.writer_dialog_button(remove, "voice-remove", i, DialogButton::Plain, cx)));
        }
        part.child(self.scroll_region(list, &self.keys.inner, 57, cx).flex_none().h(px(content.min(250.)))
            .on_scroll(|_, _, cx| cx.stop_propagation()))
    }

    pub(in crate::work::tools::writer) fn voice_panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        let Some(span) = &self.studio().voice.span else { return div(); };
        col().w_full().p(px(self.writer_insets().0))
            .child(self.voice_hint(w, "책의 표시 문장은 유지하고 낭독할 내용을 설정합니다. 이 설정은 북매니저 뷰어에서 적용됩니다.", self.c.muted).mb(px(12.)))
            .child(self.voice_selection(span, w, cx))
            .child(self.voice_preview(span, w, cx).mt(px(18.)))
            .child(self.voice_dictionary(w, cx).mt(px(18. + 12.)))
    }

    pub(in crate::work::tools::writer) fn voice_footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let pad = self.writer_insets().0;
        let v = &self.studio().voice;
        let dirty = v.dirty(cx);
        let action = |text: &'static str, primary: bool| {
            let weight = if primary { interface::list_weight(650.) } else { 400. };
            let color = |value| if v.invalid.is_some() { mix(c.card, value, 0.38) } else { value };
            let face = Lettering::workspace(13., weight, if primary { color(c.button) } else { c.ink });
            center().min_h(px(dialog_action_height())).px(px(13.)).py(px(6.))
                .rounded(px(9.)).border_1().border_color(rgb(if primary { color(c.accent) } else { c.line }))
                .when(primary, |n| n.bg(rgb(color(c.accent))))
                .child(shaped_caption(face.shape(interface::tr(text), w), leading(face.size, 1.4)))
        };
        let mut bar = row().w_full().flex_wrap().gap(px(8.));
        let viewer = action("북매니저 뷰어에서 확인", false);
        bar = if dirty { bar.child(viewer.opacity(0.38)) } else {
            let viewer = click(viewer, "voice-view", cx, Self::view_voice);
            bar.child(self.writer_dialog_button(viewer, "voice-view", 0, DialogButton::Plain, cx))
        };
        let cancel = click(action("취소", false), "voice-cancel", cx, Self::close_writer_prompt);
        bar = bar.child(grow()).child(self.writer_dialog_button(cancel, "voice-cancel", 0, DialogButton::Plain, cx));
        let apply = action("적용", true);
        bar = if v.invalid.is_some() { bar.child(apply) } else {
            let apply = click(apply, "voice-apply", cx, Self::apply_voice);
            bar.child(self.writer_dialog_button(apply, "voice-apply", 0, DialogButton::Primary, cx))
        };
        let mut footer = col().w_full().flex_none().px(px(pad)).py(px(if pad == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line));
        let width = self.voice_width();
        if let Some(alert) = v.invalid.or_else(|| (!v.warning.is_empty()).then_some(v.warning.as_str())) {
            footer = footer.child(paragraph(interface::tr(alert).to_owned(),
                Lettering::workspace(12., 400., c.danger), width, 1.6, w));
        }
        footer.child(bar).when(dirty, |n| n.child(paragraph("변경한 설정을 적용한 뒤 뷰어에서 확인할 수 있습니다.",
            Lettering::workspace(11., 400., c.muted), width, 1.5, w).my(px(6.))))
    }
}

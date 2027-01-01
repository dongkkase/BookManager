use super::*;
use crate::work::panel::archive_check;

fn provider(url: &str) -> &'static str {
    if url.starts_with("https://vimeo.com/") { "Vimeo" } else { "YouTube" }
}

fn note(text: impl interface::Caption, color: u32) -> Div {
    label(text, 11., 450., color).w_full().whitespace_normal()
        .text_size(px(interface::size(11.) - interface::size(13.) * 0.018)).line_height(px(interface::size(11.) * 1.7))
}

impl Desk {
    pub(in crate::work::tools::writer) fn sync_media(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.studio_mut().media;
        let placeholder = if matches!(m.mode, Mode::Video(_)) {
            crate::writer::video(&m.url.read(cx).content).as_deref().map_or("미디어 삽입", provider)
        } else { "" };
        if m.title.read(cx).placeholder.as_ref() != placeholder {
            m.title.update(cx, |t, _| t.placeholder = placeholder.into());
        }
    }

    pub(in crate::work::tools::writer) fn reveal_media_input(&mut self, w: &Window, cx: &App) {
        self.studio_mut().selects.close();
        let m = &self.studio().media;
        for field in [&m.title, &m.url] {
            if field.focus_handle(cx).is_focused(w) && let Some(rect) = field.read(cx).rendered_bounds() {
                keyboard::reveal(&self.keys.scroll, rect.dilate(px(7.)));
                break;
            }
        }
    }

    pub(in crate::work::tools::writer) fn media_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let form = &self.studio().media;
        if form.composing(cx) { return true; }
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers.modified() { return false; }
        if key == "enter" && [&form.title, &form.url].iter().any(|f| f.focus_handle(cx).is_focused(w)) {
            if !e.is_held { self.save_media(false, w, cx); }
        } else if !self.track_slider_key(key, w, cx) { return false; }
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn media_field(&self, field: &Entity<TextInput>, name: &'static str, invalid: bool, enabled: bool, w: &Window, cx: &App) -> Div {
        let c = self.c;
        let input = row().w_full().h(px(self.writer_insets().2.max(interface::size(13.) * 1.4 + 2.))).px(px(11.)).text_size(px(interface::size(13.)))
            .border_1().border_color(rgb(if invalid { c.danger } else { c.edge })).rounded(px(7.)).bg(rgb(if enabled { c.card } else { c.soft }))
            .when(field.focus_handle(cx).is_focused(w), |n| n.shadow(crate::style::choice_ring(c, false, true)));
        let input = if enabled { TextInput::padded(field, input) }
            else { input.child(line(field.read(cx).content.clone(), 13., 440., c.muted).w_full()) };
        let title = label(name, 12., 550., c.muted);
        let title = if enabled { TextInput::label(field, title, cx) } else { title.id(("disabled-media", field.entity_id())) };
        col().w_full().gap(px(7.)).child(title).child(input)
    }

    pub(in crate::work::tools::writer) fn media_dialog(&self, w: &Window, cx: &Context<Self>) -> Div {
        let form = &self.studio().media;
        let c = self.c;
        let pad = self.writer_insets().0;
        let mut pane = col().w_full().p(px(pad)).gap(px(13.));
        if let Mode::Attach(a) = &form.mode {
            let mut text = a.excerpt.chars().take(600).collect::<String>();
            if text.is_empty() { text = interface::tr("오디오를 연결할 텍스트를 먼저 드래그하여 선택하세요.").to_owned(); }
            else if text.len() < a.excerpt.len() { text.push('…'); }
            pane = pane.when(self.height <= 752., |n| n.pr(px(pad + 10.))).child(note("연결한 텍스트가 화면에 보이면 재생하고 범위를 벗어나면 멈춥니다. 범위 안에서 계속 재생하려면 반복 재생을 켜세요. 편집 화면의 강조와 음표 표시는 미리보기·뷰어에 나타나지 않습니다. 뷰어에서는 자동 재생 설정을 따릅니다.", c.muted))
                .child(col().w_full().p(px(12.)).gap(px(9.)).border_1().border_color(rgb(c.line)).rounded(px(6.))
                    .child(label("연결할 텍스트", 12., 650., c.ink).line_height(px(interface::size(17.5))))
                    .child(label(text, 13., 460., c.ink).line_height(px(interface::size(19.5))).w_full().whitespace_normal()))
                .when_some(a.warning, |n, warning| n.child(note(warning, c.danger)))
                .child(self.audio_fields(a.warning.is_none(), w, cx));
        } else {
            let raw = &form.url.read(cx).content;
            let url = crate::writer::video(raw);
            let invalid = !raw.is_empty() && url.is_none();
            pane = pane.child(note("YouTube·Vimeo 주소를 입력하세요. 본문에 주소만 붙여넣어도 미디어로 삽입됩니다.", c.muted))
                .child(self.media_field(&form.url, "미디어 URL", invalid, true, w, cx))
                .when(invalid, |n| n.child(note("지원하는 YouTube 또는 Vimeo 영상 주소를 입력하세요.", c.danger)))
                .child(self.media_field(&form.title, "미디어 제목", false, true, w, cx))
                .when_some(url, |n, url| n.child(col().w_full().gap(px(9.)).p(px(12.)).border_1()
                    .border_color(rgb(c.line)).rounded(px(6.)).child(label(provider(&url), 13., 650., c.ink))
                    .child(label(url, 13., 450., c.ink).w_full().whitespace_normal())))
                .child(note("편집기에서 재생할 수 있습니다. EPUB·미리보기에는 제목과 원본 링크가 표시되며, 영상은 인터넷에 연결해 브라우저에서 봅니다.", c.muted));
        }
        pane
    }

    fn audio_fields(&self, enabled: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let m = &self.studio().media;
        let mut fields = col().w_full().items_start().gap(px(13.))
            .child(self.writer_select(false, enabled, cx));
        let add = center().h(px(interface::row_height(32.))).px(px(12.)).border_1().border_color(rgb(c.line)).rounded(px(7.))
            .child(label("오디오 파일 가져오기", 12., 480., c.ink));
        fields = if enabled { fields.child(button(add, "writer-new-audio", c, cx, Self::import_track)) } else { fields.child(add.opacity(0.42)) };
        fields = fields.when(m.source.is_some(), |n| n.child(note("적용하면 기존 플레이어를 제거하고 해당 오디오의 설정을 선택한 텍스트에 연결합니다.", c.muted)))
            .child(self.media_field(&m.title, "오디오 설명", false, enabled, w, cx))
            .child(self.writer_select(true, enabled, cx));
        for (i, (title, checked)) in [("미리보기·뷰어에서 플레이어 표시", m.controls), ("반복 재생", m.repeat)].into_iter().enumerate() {
            let toggle = row().gap(px(7.)).rounded(px(4.)).child(archive_check(usize::from(checked), 1, c))
                .child(label(title, 11., 470., c.ink));
            fields = if enabled { fields.child(button(toggle, ("range-check", i), c, cx, move |d, _, _| {
                let f = &mut d.studio_mut().media;
                if i == 0 { f.controls = !f.controls; }
                else {
                    f.repeat = !f.repeat;
                    if let Some(track) = &f.track { track.control(Action::Repeat(f.repeat)); }
                }
            })) } else { fields.child(toggle.opacity(0.58)) };
        }
        let percent = format!("{}%", m.volume);
        if enabled {
            fields = fields.child(self.inspector_range(8, "소리 크기", f32::from(m.volume) / 100., Some(percent), cx));
        } else {
            fields = fields.child(col().gap(px(6.)).w_full().child(label("소리 크기", 11., 470., c.muted))
                .child(row().w_full().gap(px(10.)).h(px(32.)).child(div().flex_1().h(px(6.)).rounded_full().bg(rgb(c.edge)))
                    .child(label(percent, 11., 470., c.muted))));
        }
        fields.child(self.track_player(enabled && !m.asset.is_empty(), cx))
    }

    pub(in crate::work::tools::writer) fn media_footer(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let form = &self.studio().media;
        let pad = self.writer_insets().0;
        let item = || center().h(px(dialog_action_height())).px(px(13.)).rounded(px(9.)).border_1().border_color(rgb(c.line));
        let mut foot = row().w_full().flex_none().gap(px(8.)).px(px(pad)).py(px(if pad == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line));
        if form.warning.is_empty() { foot = foot.child(grow()); }
        else { foot = foot.child(note(form.warning.clone(), c.danger).flex_1().min_w_0()); }
        if let Mode::Attach(a) = &form.mode {
            if a.current.is_some() {
                foot = foot.child(button(item().child(label("오디오 연결 해제", 13., 500., c.danger)), "unlink", c, cx,
                    |s, w, cx| s.save_media(true, w, cx)));
            }
            foot = foot.child(button(item().child(label("취소", 13., 470., c.ink)), "write-dismiss", c, cx, Self::close_writer_prompt));
        }
        let title = if matches!(form.mode, Mode::Video(false)) { "삽입" } else { "적용" };
        let enabled = form.enabled(cx);
        let fill = if enabled { c.accent } else { mix(c.card, c.accent, 0.4) };
        let accept = item().bg(rgb(fill)).border_color(rgb(fill)).child(label(title, 13., interface::list_weight(650.), c.button));
        if enabled {
            foot.child(click(accept, "write-accept", cx, Self::apply_writer_prompt)
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.12)))).active(|n| n.opacity(0.83)))
        } else { foot.child(accept) }
    }
}


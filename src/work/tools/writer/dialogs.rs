use super::*;

pub(super) enum DialogButton {
    Plain,
    Selected,
    Primary,
    Danger,
}

impl Desk {
    pub(super) fn writer_dialog_button(&self, node: Stateful<Div>, name: &'static str, index: usize,
        kind: DialogButton, cx: &Context<Self>) -> Stateful<Div> {
        let key = shell::BarButton::Context(Menu::Writer, name, index);
        let over = self.bar_hover.amount(key);
        let c = self.c;
        let bg = match kind {
            DialogButton::Plain => mix(c.card, c.tint, over),
            DialogButton::Selected => c.tint,
            DialogButton::Primary => mix(c.accent, c.ink, 0.14 * over),
            DialogButton::Danger => mix(c.card, c.danger, 0.1 * over),
        };
        self.bar_button(node.bg(rgb(bg)), key, cx)
    }

    pub(super) fn writer_prompt(&mut self,dialog:Dialog,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        t.selects.reset();
        if dialog == Dialog::Imported { t.expanded_warnings.clear(); }
        if let Some(s)=&t.session {
            match dialog {
                Dialog::Divider => {
                    let node = &s.flow.row(t.body.read(cx).range().start).node;
                    t.inline.redesign = node.kind == "horizontalRule";
                    t.inline.divider = crate::writer::elements::DIVIDERS.iter()
                        .position(|&name| node.attr("dividerStyle") == name).unwrap_or_default();
                }
                Dialog::Shortcuts => {
                    t.toolbar.tab_help = true;
                    t.toolbar.query.update(cx, |f, cx| f.set("", w, cx));
                }
                Dialog::Merge => {
                    if s.project().chapters.len() < 2 {
                        self.message("책 순서대로 두 개 이상의 장을 선택하세요.", cx);
                        return;
                    }
                    t.prepare_merge(w, cx);
                }
                _=>{}
            }
        }
        if self.menu!=Menu::Writer {self.studio_mut().toolbar.save(w,cx);}
        self.studio_mut().dialog=dialog;
        if self.menu!=Menu::Writer {self.pop(Menu::Writer,w,cx);}
        let t=self.studio();
        match dialog {
            Dialog::ImageAlt | Dialog::ImageSize => t.illustration.attributes.focus(dialog, w, cx),
            Dialog::Table(_) => t.matrix.fields[0].focus_handle(cx).focus(w, cx),
            Dialog::Shortcuts => t.toolbar.query.focus_handle(cx).focus(w, cx),
            Dialog::Divider => {
                t.inline.divider_focus[t.inline.divider].focus(w, cx);
                cx.on_next_frame(w, |d, w, cx| {
                    if d.menu == Menu::Writer && d.studio().dialog == Dialog::Divider {
                        d.focus_popup_option(("separator", d.studio().inline.divider), w, cx);
                    }
                });
            }
            Dialog::Remove(_) | Dialog::Delete | Dialog::Leave | Dialog::Overwrite | Dialog::OverwriteEpub | Dialog::Imported | Dialog::Asset => {
                t.dialog_action.focus(w, cx);
            }
            Dialog::Plain if t.import.file.is_none() => t.import_pick.focus(w, cx),
            Dialog::Merge | Dialog::Plain | Dialog::Blank => t.selects.controls[0].focus(w, cx),
            _=>self.focus.focus(w,cx),
        }
        cx.notify();
    }

    pub(crate) fn close_writer_window(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.menu!=Menu::Writer && !(self.work.tools.current==Tool::Writer && matches!(self.menu,Menu::TxtSymbols(_))) {return false;}
        self.close_writer_prompt(w,cx);
        true
    }

    pub(in crate::work::tools) fn quote_shortcuts(&self) -> String {
        use shortcuts::Command::{DoubleQuotes, SingleQuotes};
        crate::interface::translated!("본문 단축키: 작은따옴표 {}, 큰따옴표 {}. 선택한 글을 감싸거나 쌍을 넣으며, 자동으로 넣은 닫는 따옴표 앞에서 다시 누르면 밖으로 이동합니다.",
            shortcuts::shortcut(SingleQuotes).unwrap_or_default(), shortcuts::shortcut(DoubleQuotes).unwrap_or_default())
    }

    pub(in crate::work::tools) fn writer_symbol_selection(&self, cx: &App) -> (bool, u64) {
        let body = self.studio().body.read(cx);
        (!body.range().is_empty(), body.revision())
    }

    pub(in crate::work::tools) fn writer_insert_pair(&mut self, pair: (char, char), w: &mut Window, cx: &mut Context<Self>) {
        self.studio().body.update(cx, |m, cx| m.wrap(pair, false, w, cx));
    }

    pub(in crate::work::tools) fn writer_insert_symbol(&mut self,value:&str,w:&mut Window,cx:&mut Context<Self>) {
        self.studio().body.update(cx,|m,cx|m.insert(value,w,cx));
    }

    pub(super) fn close_writer_prompt(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Css(_)) {
            self.exit_sheet(w,cx);
            return;
        }
        if self.menu==Menu::Writer && self.studio().dialog==Dialog::Pronunciation {
            self.cancel_voice(w, cx);
            return;
        }
        if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Presets(_)) {
            self.preset_request(presets::Action::Close,w,cx);
            return;
        }
        self.dismiss_tool_menu(w,cx);
        let t=self.studio_mut();
        if matches!(t.dialog, Dialog::ImageAlt | Dialog::ImageSize) {
            t.illustration.attributes.clear();
            t.toolbar.take();
            t.body.focus_handle(cx).focus(w, cx);
            return;
        }
        t.media.clear();
        t.resources.close(w,cx);
        t.target=None;
        t.exit=None;
        if t.session.is_some() {
            if let Some(previous)=t.toolbar.take() {previous.focus(w,cx);}
            else {self.restore_writer_focus(w,cx);}
        }
        else if let Dialog::Remove(i) = t.dialog {
            self.focus_tool_without_scrolling(("writer-remove", i).into(), w, cx);
        }
        else if !t.records.is_empty() {
            let index = t.active_record;
            self.focus_writer_record(index, w, cx);
        }
    }

    pub(super) fn apply_writer_prompt(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        match self.studio().dialog {
            Dialog::OverwriteEpub=>{
                if let Some(target)=self.studio_mut().target.take() {self.output_publication(target,w,cx);}
            }
            Dialog::Pronunciation=>self.apply_voice(w,cx),
            Dialog::Media=>self.save_media(false,w,cx),
            Dialog::Asset=>self.insert_writer_preview(w,cx),
            Dialog::Presets(_)=>self.apply_preset(w,cx),
            Dialog::Typography(tab)=>self.apply_typeface(tab,w,cx),
            Dialog::Table(false)=>self.add_table(None,w,cx),
            Dialog::Table(true)=>self.select_table_cells(w,cx),
            Dialog::Divider=>self.element_action(crate::writer::elements::Change::Separator(self.studio().inline.divider), w, cx),
            Dialog::Footnote=>self.save_note(false,w,cx),
            Dialog::ImageAlt | Dialog::ImageSize => self.apply_image_attributes(w, cx),
            Dialog::Link=>self.save_link(false,w,cx),
            Dialog::Blank=>self.apply_blank(w,cx),
            Dialog::Plain=>self.apply_writer_text(w,cx),
            Dialog::Leave=>self.accept_writer_exit(w,cx),
            Dialog::Remove(i)=>{self.close_writer_prompt(w,cx);self.manage_writer(i,false,w,cx);}
            Dialog::Delete=>self.writer_chapter(chapters::Change::Remove,w,cx),
            Dialog::Merge => {
                let t = self.studio();
                if t.can_merge(cx) {
                    self.writer_chapter(chapters::Change::Merge(t.merge.first, t.merge.last), w, cx);
                }
            }
            Dialog::Css(_) => self.apply_sheet(w, cx),
            Dialog::Imported|Dialog::Shortcuts=>self.close_writer_prompt(w,cx),
            Dialog::Overwrite=>{
                let Some(target)=self.studio_mut().target.take() else {return;};
                self.close_writer_prompt(w,cx);
                self.write_manuscript(target,w,cx);
            }
        }
    }

    pub(super) fn writer_modal(&self) -> (&'static str, f32) {
        match self.studio().dialog {
            Dialog::Imported => ("EPUB 가져오기 결과", 620.),
            Dialog::Blank => ("빈 줄 삭제", 620.),
            Dialog::OverwriteEpub => ("EPUB 교체", 620.),
            Dialog::Pronunciation => ("TTS 읽기 설정", 900.),
            Dialog::Asset => ("자료 미리보기", 620.),
            Dialog::Media => (self.studio().media.heading(), 620.),
            Dialog::Presets(presets::Page::Formats) => ("문단 형식 관리", 940.),
            Dialog::Presets(_) => ("템플릿", 1040.),
            Dialog::Typography(page) => (page.title(), 410.),
            Dialog::Table(false) => ("표 삽입", 460.),
            Dialog::Table(true) => ("셀 범위 선택", 620.),
            Dialog::Divider => (if self.studio().inline.redesign { "구분선 디자인 변경" } else { "구분선" }, 620.),
            Dialog::Link => ("링크", 620.),
            Dialog::Footnote => ("각주", 620.),
            Dialog::ImageAlt => ("대체 텍스트 삽입", 440.),
            Dialog::ImageSize => ("이미지 크기 변경", 440.),
            Dialog::Plain => ("TXT 파일 불러오기", 620.),
            Dialog::Leave => ("프로젝트 닫기", 620.),
            Dialog::Remove(i) if self.studio().records.get(i).is_some_and(|item| item.origin == Origin::Legacy) => ("숨기기", 480.),
            Dialog::Remove(_) => ("작업 삭제", 480.),
            Dialog::Delete => ("장 삭제", 480.),
            Dialog::Merge => ("장 합치기", 620.),
            Dialog::Shortcuts => ("단축키·명령", 620.),
            Dialog::Overwrite => ("기존 파일 확인", 620.),
            Dialog::Css(_) => ("CSS 프리셋", 940.),
        }
    }

    pub(super) fn writer_body_gutter(&self) -> f32 {
        if matches!(self.studio().dialog, Dialog::Merge | Dialog::Blank | Dialog::Pronunciation) && self.keys.scroll.max_offset().y > px(0.) { 10. } else { 0. }
    }

    pub(super) fn writer_insets(&self) -> (f32, f32, f32) {
        let title = (interface::size(18.) * 1.4).max(32.);
        if self.width <= 700. || self.height <= 650. { (14., title + 21., 34.) } else { (22., title + 33., 38.) }
    }

    pub(crate) fn reveal_writer_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.studio().dialog == Dialog::Pronunciation { self.reveal_voice_input(w, cx); }
        if self.studio().dialog == Dialog::Table(false) { self.focus_table_grid(w, cx); }
        self.studio_mut().selects.close();
        if self.studio().dialog == Dialog::Media { self.reveal_media_input(w, cx); }
        if matches!(self.studio().dialog, Dialog::Presets(_)) { self.reveal_preset_input(w, cx); }
        if matches!(self.studio().dialog, Dialog::Merge | Dialog::Plain | Dialog::Blank) {
            if let Some(sample) = &self.studio().import.sample && sample.focus_handle(cx).is_focused(w) {
                keyboard::reveal(&self.keys.scroll, sample.read(cx).viewport().dilate(px(8.)));
            }
            let input = &self.studio().input;
            if input.focus_handle(cx).is_focused(w) && let Some(rect) = input.read(cx).rendered_bounds() {
                keyboard::reveal(&self.keys.scroll, rect.dilate(px(8.)));
            }
        }
        let field = &self.studio().typography.field;
        if matches!(self.studio().dialog, Dialog::Typography(_)) && field.focus_handle(cx).is_focused(w)
            && let Some(rect) = field.read(cx).rendered_bounds() {
            keyboard::reveal(&self.keys.inner, rect);
        }
        let field = &self.studio().inline.note;
        if self.studio().dialog == Dialog::Footnote && field.focus_handle(cx).is_focused(w)
            && let Some(rect) = field.read(cx).rendered_bounds() { keyboard::reveal(&self.keys.scroll, rect); }
    }

    pub(crate) fn writer_tab_dialog(&self) -> bool {
        self.menu == Menu::Writer
    }

    pub(crate) fn writer_window(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        if self.studio().dialog == Dialog::Link {
            return self.controls(keyboard::Area::Options, |s| s.link_window(w, cx));
        }
        let (title, width) = self.writer_modal();
        let (padding, header, _) = self.writer_insets();
        let recent = matches!(self.studio().dialog, Dialog::Remove(_));
        let title_height = leading(interface::size(18.), 1.4);
        // The recent projects section also contributes its heading margin inside the dialog.
        let header = if recent { title_height + if padding == 22. { 43. } else { 31. } } else { header };
        let c = self.c;
        let (bar, body, footer) = self.controls(keyboard::Area::Options, |s| {
            let key = shell::BarButton::Context(Menu::Writer, "close", 0);
            let over = s.bar_hover.amount(key);
            let close = center().w(px(32.)).h(px(interface::size(24.).max(32.))).flex_none()
                .rounded(px(7.)).bg(rgb(mix(c.card, c.hover, over)))
                .child(label("×", 20., 400., mix(c.muted, c.ink, over)).line_height(px(interface::size(20.))));
            let close = s.bar_button(click(close, "close", cx, Self::close_writer_prompt), key, cx);
            let heading = Lettering { spacing: -0.02, ..Lettering::listing(18., 680., c.ink) };
            let available = width.min(s.width - 32.) - 2. * padding - 49.;
            let bar = row().w_full().h(px(header)).flex_none().px(px(padding)).gap(px(15.))
                .border_b_1().border_color(rgb(c.line))
                .child(div().flex_1().when(recent, |d| d.mb(px(10.)))
                    .child(shaped_caption(heading.truncate(interface::tr(title), px(available), w), title_height)))
                .child(explain(close, format!("{} (Esc)", interface::tr("닫기")), c));
            let body = s.writer_dialog(w, cx);
            let footer = match s.studio().dialog {
                Dialog::Typography(page) => Some(s.typeface_footer(page, w, cx)),
                Dialog::Footnote | Dialog::Divider => Some(s.inline_footer(cx)),
                Dialog::ImageAlt | Dialog::ImageSize => Some(s.writer_form_footer(w, "적용", None, s.image_attributes_valid(cx), cx)),
                Dialog::Table(false) => Some(s.table_picker_footer(w, cx)),
                Dialog::Table(true) => Some(s.range_footer(cx)),
                Dialog::Media => Some(s.media_footer(cx)),
                Dialog::Css(local) => Some(s.sheet_footer(local, cx)),
                Dialog::Presets(_) => Some(s.preset_footer(cx)),
                Dialog::Pronunciation => Some(s.voice_footer(w, cx)),
                Dialog::Remove(_) | Dialog::Delete => Some(s.writer_remove_footer(cx)),
                Dialog::Asset => {
                    let font = s.preview_is_font();
                    Some(s.writer_form_footer(w, if font { "책에 적용" } else { editor_label("본문에 삽입") }, None, true, cx))
                }
                Dialog::Imported => Some(s.writer_form_footer(w, "닫기", None, true, cx)),
                Dialog::Leave => Some(s.writer_form_footer(w, "기록 후 닫기", None, true, cx)),
                Dialog::OverwriteEpub => Some(s.writer_form_footer(w, "교체", None, true, cx)),
                Dialog::Overwrite => Some(s.writer_form_footer(w, "덮어쓰기", None, true, cx)),
                Dialog::Merge => Some(s.writer_form_footer(w, "선택한 장 합치기", Some("ToolLayerGroup"), s.studio().can_merge(cx), cx)),
                Dialog::Plain => Some(s.writer_form_footer(w, "본문으로 가져오기", None, s.studio().can_import_text(cx), cx)),
                Dialog::Blank => Some(s.writer_form_footer(w, "빈 줄 삭제", None, s.studio().blank.as_ref().is_some_and(|p| p.removed > 0), cx)),
                _ => None,
            };
            (bar, body, footer)
        });
        let scroll = self.keys.scroll.clone();
        let geometry = |h: &ScrollHandle| (h.bounds().size.height, h.max_offset().y, h.offset().y);
        let measured = geometry(&scroll);
        let entity = cx.entity_id();
        let management = matches!(self.studio().dialog, Dialog::Css(_) | Dialog::Presets(_));
        let content = col().id("author-dialog-content").w_full().max_h(px((self.height - 34. - header).max(40.)))
            .overflow_y_scroll().smooth_scroll(&scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .pr(px(self.writer_body_gutter()))
            .when(management, |n| n.h_full()).child(body.flex_none().when(management, |n| n.h_full()));
        let frame = col().relative().w_full().min_h_0().when(management, |n| n.flex_1()).child(content)
            .child(self.scroll_thumb(&scroll, f32::from(measured.0), 56, cx))
            .on_children_prepainted(move |_, w, _| {
                if geometry(&scroll) != measured { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            });
        let shadows = crate::style::dialog_shadow();
        let panel = col().w(px(width.min(self.width - 32.))).max_h(px(self.height - 32.)).overflow_hidden().rounded(px(16.))
            .when(management, |n| n.h(px((self.height - 48.).min(820.))))
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(shadows).occlude().child(bar).child(frame).children(footer);
        center().absolute().left_0().top_0().size_full().occlude()
            .child(crate::style::backdrop(rgba(0), 3.)).child(self.keys.wrap_dialog(panel))
            .when(matches!(self.studio().dialog, Dialog::Media | Dialog::Merge | Dialog::Plain | Dialog::Blank | Dialog::Css(_) | Dialog::Presets(_) | Dialog::ImageSize), |n| n.children(self.writer_options_menu(w, cx)))
    }

    fn writer_form_footer(&self, w: &Window, title: &'static str, glyph: Option<&'static str>, enabled: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let pad = self.writer_insets().0;
        let caption = |text: &'static str, weight, ink| {
            let face = Lettering::workspace(13., weight, ink);
            shaped_caption(face.shape(interface::tr(text), w), leading(face.size, 1.4))
        };
        let action = || center().min_h(px(36.)).px(px(13.)).py(px(6.)).gap(px(7.)).rounded(px(9.))
            .border_1().border_color(rgb(c.line));
        let t = self.studio();
        let mut buttons = row().w_full().flex_none().gap(px(8.)).px(px(pad)).py(px(if pad == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line)).child(grow());
        if !matches!(t.dialog, Dialog::Blank | Dialog::Imported) {
            let focus = matches!(t.dialog, Dialog::Leave | Dialog::Overwrite | Dialog::OverwriteEpub | Dialog::Asset).then_some(&t.dialog_action);
            let cancel = action().child(caption(if t.dialog == Dialog::Asset { "닫기" } else { "취소" }, 400., c.ink));
            let cancel = keyboard::click_with_focus(cancel, "write-dismiss".into(), focus, cx, Self::close_writer_prompt);
            buttons = buttons.child(self.writer_dialog_button(cancel, "write-dismiss", 0, DialogButton::Plain, cx));
        }
        let color = |value| if enabled { value } else { mix(c.card, value, 0.38) };
        let submit = action().bg(rgb(color(c.accent))).border_color(rgb(color(c.accent)))
            .children(glyph.map(|name| icon(name, interface::size(14.), color(c.button)))).child(caption(title, 650., color(c.button)));
        if !enabled { return buttons.child(submit); }
        let focus = (t.dialog == Dialog::Imported && t.report.as_ref().is_none_or(|r| r.issues.is_empty()))
            .then_some(&t.dialog_action);
        let submit = keyboard::click_with_focus(submit, "write-accept".into(), focus, cx, Self::apply_writer_prompt);
        buttons.child(self.writer_dialog_button(submit, "write-accept", 0, DialogButton::Primary, cx))
    }

    fn writer_remove_footer(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let pad = self.writer_insets().0;
        let t = self.studio();
        let legacy = matches!(t.dialog, Dialog::Remove(i) if t.records.get(i).is_some_and(|r| r.origin == Origin::Legacy));
        let item = |text: &'static str, ink, border| center().min_h(px(36.)).px(px(13.)).py(px(6.))
            .rounded(px(9.)).border_1().border_color(rgb(border))
            .child(label(editor_label(text), 13., 400., ink).line_height(px(leading(interface::size(13.), 1.4))));
        let cancel = keyboard::click_with_focus(item("취소", c.ink, c.line), "write-dismiss".into(),
            Some(&t.dialog_action), cx, Self::close_writer_prompt);
        let remove = click(item(if legacy { "숨기기" } else { "삭제" }, c.danger, mix(c.card, c.danger, 0.3)),
            "write-accept", cx, Self::apply_writer_prompt);
        row().w_full().flex_none().border_t_1().border_color(rgb(c.line)).gap(px(8.))
            .px(px(pad)).py(px(if pad == 22. { 14. } else { 10. })).child(grow())
            .child(self.writer_dialog_button(cancel, "write-dismiss", 0, DialogButton::Plain, cx))
            .child(self.writer_dialog_button(remove, "write-accept", 0, DialogButton::Danger, cx))
    }

    fn writer_import_result(&self, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        let mut body = col().w_full().p(px(self.writer_insets().0));
        let (Some(s), Some(report)) = (&t.session, &t.report) else { return body; };
        let project = s.project();
        let count = interface::tr("{chapters}개 장, 자료 {assets}개를 가져왔습니다.")
            .replace("{chapters}", &project.chapters.len().to_string())
            .replace("{assets}", &project.assets.len().to_string());
        let para = |text: String| label(text, 13., 400., c.ink).min_w_0().w_full().whitespace_normal();
        body = body.child(para(interface::tr("원본 파일은 유지됩니다. 편집 내용은 프로젝트 저장(.bmepub)으로 보관하고, EPUB 내보내기로 새 책을 저장하세요. 원본 CSS와 고정 배치는 에디터 서식으로 바뀌므로 내보내기 전에 미리보기를 확인하세요.").into()))
            .child(para(count));
        for (i, (kind, items)) in report.samples.iter().enumerate() {
            let issue = *kind;
            let expanded = t.expanded_warnings.contains(&issue);
            let summary = row().w_full().gap(px(4.))
                .child(label(if expanded { "▼" } else { "▶" }, 9., 500., c.ink).flex_none())
                .child(para(format!("{} ({})", interface::tr(issue.label()), report.issues[kind].len())));
            let focus = (i == 0).then_some(&t.dialog_action);
            body = body.child(keyboard::click_with_focus(summary, ("import-issue", i).into(), focus, cx, move |d, _, _| {
                let open = &mut d.studio_mut().expanded_warnings;
                if !open.remove(&issue) { open.insert(issue); }
            }));
            if expanded {
                for name in items {
                    body = body.child(row().relative().w_full().items_start()
                        .child(label("•", 13., 400., c.ink).absolute().left(px(-16.))).child(para(name.clone())));
                }
            }
        }
        body
    }

    fn writer_dialog(&self,w:&Window,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let mut form = col().w_full().gap(px(12.)).p(px(self.writer_insets().0));
        match t.dialog {
            Dialog::OverwriteEpub => {
                if let Some(target) = &t.target {
                    form = form.child(label("같은 이름의 EPUB이 있습니다. 교체할까요?", 14., 630., c.ink))
                        .child(muted(target.path.to_string_lossy().to_string(), c))
                        .child(muted("교체하면 원래 파일의 내용이 사라집니다. 편집 중인 프로젝트는 그대로 유지됩니다.", c));
                }
            }
            Dialog::Pronunciation=>return self.voice_panel(w, cx),
            Dialog::Media=>return self.media_dialog(w,cx),
            Dialog::Asset=>return self.writer_asset_preview(w, cx),
            Dialog::Presets(_)=>return self.preset_panel(w, cx),
            Dialog::Typography(tab)=>return self.typeface_dialog(tab,cx),
            Dialog::Table(false) => return self.table_picker(cx),
            Dialog::Table(true) => return self.range_dialog(w, cx),
            Dialog::Link|Dialog::Divider|Dialog::Footnote=>return self.element_dialog(w, cx),
            Dialog::ImageAlt | Dialog::ImageSize => return self.image_attributes_dialog(w, cx),
            Dialog::Imported => return self.writer_import_result(cx),
            Dialog::Blank => return self.blank_dialog(cx),
            Dialog::Plain => return self.writer_text_body(w, cx),
            Dialog::Leave=>{
                form=form.child(muted("마지막 편집을 자동 복구 기록에 남기고 닫습니다. 저장된 프로젝트 파일은 그대로 유지됩니다.",c));
            }
            Dialog::Remove(_) | Dialog::Delete => {
                let (name, date, hint) = if let Dialog::Remove(i) = t.dialog {
                    let Some(item) = t.records.get(i) else { return form; };
                    let hint = if item.origin == Origin::Legacy {
                        "이 앱의 목록에서만 숨깁니다. 기존 북매니저에서 계속 열 수 있습니다."
                    } else {
                        "이 작업의 복구 기록과 자료를 삭제할까요? 삭제 후에는 되돌릴 수 없습니다. 별도로 저장한 .bmepub 프로젝트와 내보낸 EPUB 파일은 유지됩니다."
                    };
                    (&item.title, Some(home::when(&item.updated_at)), hint)
                } else {
                    let Some(s) = &t.session else { return form; };
                    (&s.current().title, None, "이 장을 삭제할까요? 책 구성 되돌리기로 복원할 수 있습니다.")
                };
                let padding = self.writer_insets().0;
                let inner = 480_f32.min(self.width - 32.) - 2. - 2. * padding;
                let paragraph = |text: &str, face: Lettering| {
                    shaped_paragraph(face.normal_lines(text, px(inner), None, w), inner, leading(face.size, 1.8))
                };
                return col().w_full().gap(px(if date.is_some() { 24. } else { 12. })).p(px(padding))
                    .child(paragraph(name, Lettering::listing(13., 600., c.ink)))
                    .when_some(date, |n, text| n.child(label(text, 11., 400., c.muted).line_height(px(leading(interface::size(11.), 1.7)))))
                    .child(paragraph(interface::tr(hint), Lettering::workspace(13., 400., c.ink)));
            }
            Dialog::Merge => return self.merge_options(self.writer_modal().1.min(self.width - 32.) - 2. - self.writer_body_gutter(), w, cx),
            Dialog::Overwrite=>{
                if let Some(target)=&t.target {form=form.child(line(crate::files::engine::label(&target.path),14.,650.,c.ink).w_full());}
                form=form.child(muted("이 위치의 기존 프로젝트를 현재 원고로 교체합니다.",c));
            }
            Dialog::Css(_) => return self.sheet_panel(w, cx),
            Dialog::Shortcuts => return self.author_help(w, cx),
        }
        form
    }
}

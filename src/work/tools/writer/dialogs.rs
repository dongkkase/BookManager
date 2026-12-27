use super::*;

impl Desk {
    pub(super) fn writer_prompt(&mut self,dialog:Dialog,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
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
                Dialog::Merge=>{
                    if s.i+1>=s.project().chapters.len() {return;}
                    t.merge_end=s.i+1;
                    t.headings=true;
                    t.input.update(cx,|v,cx|v.set(s.current().name(),w,cx));
                }
                Dialog::Css(local)=>{
                    t.sheets.clear();
                    let text=if local {&s.current().css} else {&s.project().common_css};
                    t.css.update(cx,|m,cx|m.load(ropey::Rope::from_str(text),0..0,w,cx));
                }
                _=>{}
            }
        }
        if self.menu!=Menu::Writer {self.studio_mut().toolbar.save(w,cx);}
        self.studio_mut().dialog=dialog;
        if self.menu!=Menu::Writer {self.pop(Menu::Writer,w,cx);}
        let t=self.studio();
        match dialog {
            Dialog::Css(_)=>t.css.focus_handle(cx).focus(w,cx),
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
            Dialog::Merge=>t.input.focus_handle(cx).focus(w,cx),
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
            self.cancel_voice(false,w,cx);
            return;
        }
        if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Presets(_)) {
            self.preset_request(presets::Action::Close,w,cx);
            return;
        }
        self.dismiss_tool_menu(w,cx);
        let t=self.studio_mut();
        t.media.clear();
        t.resources.close(w,cx);
        t.target=None;
        t.exit=None;
        if t.session.is_some() {
            if let Some(previous)=t.toolbar.take() {previous.focus(w,cx);}
            else {self.restore_writer_focus(w,cx);}
        }
        else if !t.records.is_empty() {
            let index = t.active_record;
            self.focus_writer_record(index, w, cx);
        }
    }

    pub(super) fn writer_css(&mut self,local:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.studio().sheets.prompt() {return;}
        if self.studio().sheets.open() {self.use_sheet(false,w,cx);return;}
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        let css=t.css.read(cx).text();
        if css.len_chars()>100000 || css.len_utf16_cu()>100000 {
            self.message("CSS는 100,000자까지 사용할 수 있습니다.",cx);return;
        }
        let css=css.to_string();
        let prev=if local {&s.current().css} else {&s.project().common_css};
        if prev!=&css {
            let range=t.body.read(cx).range();
            let scope=Scope::Css(local.then(||s.current().id.clone()));
            let before=SavedPoint::capture(&scope,s.project(),s.i,range.clone());
            if local {s.update().css=css;} else {s.work.book.project.common_css=css;}
            s.bump();
            let after=SavedPoint::capture(&scope,s.project(),s.i,range);
            s.history.push(scope,before,after,false);
            s.last_type=None;
            t.changed();
        }
        self.dismiss_tool_menu(w,cx);
        self.restore_writer_focus(w,cx);
    }

    pub(super) fn apply_writer_prompt(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        match self.studio().dialog {
            Dialog::Export(_)=>self.pick_publication(w,cx),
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
            Dialog::Link=>self.save_link(false,w,cx),
            Dialog::Blank=>self.apply_blank(w,cx),
            Dialog::Plain=>self.apply_writer_text(w,cx),
            Dialog::Leave=>self.accept_writer_exit(w,cx),
            Dialog::Remove(i)=>{self.close_writer_prompt(w,cx);self.manage_writer(i,false,w,cx);}
            Dialog::Delete=>self.writer_chapter(chapters::Change::Remove,w,cx),
            Dialog::Merge=>self.writer_chapter(chapters::Change::Merge(self.studio().merge_end),w,cx),
            Dialog::Css(local)=>self.writer_css(local,w,cx),
            Dialog::Imported|Dialog::Shortcuts=>self.close_writer_prompt(w,cx),
            Dialog::Overwrite=>{
                let Some(target)=self.studio_mut().target.take() else {return;};
                self.close_writer_prompt(w,cx);
                self.write_manuscript(target,w,cx);
            }
        }
    }

    fn writer_modal(&self) -> (&'static str, f32) {
        match self.studio().dialog {
            Dialog::Imported => ("EPUB 가져오기 결과", 620.),
            Dialog::Blank => ("빈 줄 삭제", 620.),
            Dialog::Export(export) => (if export { "EPUB 내보내기" } else { "검사" }, 720.),
            Dialog::OverwriteEpub => ("EPUB 교체", 620.),
            Dialog::Pronunciation => ("TTS 교정", 900.),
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
            Dialog::Plain => ("TXT 파일 불러오기", 710.),
            Dialog::Leave => ("프로젝트 닫기", 620.),
            Dialog::Remove(_) => ("작업 삭제", 480.),
            Dialog::Delete => ("장 삭제", 480.),
            Dialog::Merge => ("장 합치기", 620.),
            Dialog::Shortcuts => ("단축키·명령", 620.),
            Dialog::Overwrite => ("기존 파일 확인", 620.),
            Dialog::Css(_) if self.studio().sheets.open() => ("CSS 프리셋", 940.),
            Dialog::Css(local) => (if local { "현재 장 CSS" } else { "공통 CSS" }, 840.),
        }
    }

    pub(super) fn writer_insets(&self) -> (f32, f32, f32) {
        if self.width <= 700. || self.height <= 650. { (14., 53., 34.) } else { (22., 65., 38.) }
    }

    pub(crate) fn reveal_writer_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.studio().dialog == Dialog::Table(false) { self.focus_table_grid(w, cx); }
        if self.studio().dialog == Dialog::Media { self.reveal_media_input(w, cx); }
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
        self.menu == Menu::Writer && !matches!(self.studio().dialog, Dialog::Css(_))
    }

    pub(crate) fn writer_window(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        if self.studio().dialog == Dialog::Link {
            return self.controls(keyboard::Area::Options, |s| s.link_window(w, cx));
        }
        let (title, width) = self.writer_modal();
        let (padding, header, _) = self.writer_insets();
        let c = self.c;
        let (bar, body, footer) = self.controls(keyboard::Area::Options, |s| {
            let close = center().size(px(32.)).flex_none().rounded(px(7.)).child(icon("X", 16., c.muted));
            let close = button(close, "close", c, cx, Self::close_writer_prompt);
            let bar = row().w_full().h(px(header)).flex_none().px(px(padding)).gap(px(15.))
                .border_b_1().border_color(rgb(c.line)).child(line(title, 17., 680., c.ink).flex_1())
                .child(explain(close, format!("{} (Esc)", interface::tr("닫기")), c));
            let body = s.writer_dialog(w, cx);
            let footer = match s.studio().dialog {
                Dialog::Typography(page) => Some(s.typeface_footer(page, w, cx)),
                Dialog::Footnote | Dialog::Divider => Some(s.inline_footer(cx)),
                Dialog::Table(false) => Some(s.table_picker_footer(w, cx)),
                Dialog::Table(true) => Some(s.range_footer(cx)),
                Dialog::Media => Some(s.media_footer(cx)),
                _ => None,
            };
            (bar, body, footer)
        });
        let scroll = self.keys.scroll.clone();
        let geometry = |h: &ScrollHandle| (h.bounds().size.height, h.max_offset().y, h.offset().y);
        let measured = geometry(&scroll);
        let entity = cx.entity_id();
        let content = col().id("author-dialog-content").w_full().max_h(px((self.height - 34. - header).max(40.)))
            .overflow_y_scroll().track_scroll(&scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(body.flex_none());
        let frame = col().relative().w_full().min_h_0().child(content)
            .child(self.scroll_thumb(&scroll, f32::from(measured.0), 56, cx))
            .on_children_prepainted(move |_, w, _| {
                if geometry(&scroll) != measured { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            });
        let mut shadows = shadow(0x08152c26, 16., 60.);
        shadows.extend(shadow(0x08152c12, 3., 12.));
        let panel = col().w(px(width.min(self.width - 32.))).max_h(px(self.height - 32.)).overflow_hidden().rounded(px(16.))
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(shadows).occlude().child(bar).child(frame).children(footer);
        center().absolute().left_0().top_0().size_full().occlude()
            .child(crate::style::backdrop(rgba(0), 3.)).child(self.keys.wrap_dialog(panel))
            .when(self.studio().dialog == Dialog::Media, |n| n.children(self.media_options(cx)))
    }

    fn merge_options(&self,s:&Session,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let last=t.merge_end;
        let max=s.project().chapters.len()-1;
        let min=s.i+1;
        let to=&s.project().chapters[last];
        col().w_full().gap(px(10.))
            .child(line(crate::interface::translated!("{}장 {}부터 {}개 장을 합칩니다.",s.i+1,s.current().name(),last-s.i+1),13.,630.,c.ink).w_full())
            .child(row().w_full().gap(px(6.)).child(muted("마지막 장",c))
                .child(button(toggle(false,"−",c),"merge-prev",c,cx,move|s,_,_|s.studio_mut().merge_end=last.saturating_sub(1).max(min)))
                .child(line(crate::interface::translated!("{}장  {}",last+1,to.name()),13.,570.,c.ink).flex_1().min_w_0())
                .child(button(toggle(false,"+",c),"merge-next",c,cx,move|s,_,_|s.studio_mut().merge_end=(last+1).min(max)))
                .child(button(toggle(false,"끝까지",c),"merge-end",c,cx,move|s,_,_|s.studio_mut().merge_end=max)))
            .child(muted("합친 장의 제목",c)).child(outline(c).w_full().child(t.input.clone()))
            .child(row().child(button(toggle(t.headings,"각 장 제목을 본문에 남기기",c),"merge-head",c,cx,|s,_,_|s.studio_mut().headings = !s.studio().headings)))
    }

    fn writer_dialog(&self,w:&Window,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let mut form=col().w_full().gap(px(12.)).p(px(12.));
        let mut confirm="확인";
        let mut cancel=true;
        match t.dialog {
            Dialog::Export(_)|Dialog::OverwriteEpub=>return self.publication_dialog(cx),
            Dialog::Pronunciation=>return self.voice_panel(cx),
            Dialog::Media=>return self.media_dialog(w,cx),
            Dialog::Asset=>return self.writer_asset_preview(cx),
            Dialog::Presets(_)=>return self.preset_panel(cx),
            Dialog::Typography(tab)=>return self.typeface_dialog(tab,cx),
            Dialog::Table(false) => return self.table_picker(cx),
            Dialog::Table(true) => return self.range_dialog(w, cx),
            Dialog::Link|Dialog::Divider|Dialog::Footnote=>return self.element_dialog(w, cx),
            Dialog::Imported=>{
                cancel=false;
                confirm="편집 시작";
                if let (Some(s),Some(report))=(&t.session,&t.report) {
                    let p=s.project();
                    form=form.child(line(p.meta("title").to_owned(),17.,660.,c.ink).w_full())
                        .child(label(crate::interface::translated!("{}장   ·   자료 {}개",number(p.chapters.len()),number(p.assets.len())),13.5,590.,c.good))
                        .child(muted("원본은 유지하고 새 프로젝트로 가져왔습니다. 원본 CSS와 고정 배치는 달라질 수 있습니다.",c));
                    if report.issues.is_empty() {form=form.child(muted("누락된 자료나 연결이 없습니다.",c));}
                    let mut list=col().id("write-epub-warnings").w_full().gap(px(9.)).overflow_y_scroll().max_h(px((self.height-368.).clamp(120.,360.)));
                    for (issue,items) in &report.issues {
                        let names=items.iter().take(20).cloned().collect::<Vec<_>>().join(", ");
                        let count=number(items.len());
                        let detail=card(c).w_full().p(px(11.)).gap(px(4.))
                            .child(label(crate::interface::translated!("{} · {}건",crate::interface::tr(issue.label()),count),13.,610.,c.ink)).child(muted(names,c));
                        list=list.child(detail);
                    }
                    form=form.child(list);
                }
            }
            Dialog::Blank=>{
                form=form.child(self.blank_dialog(cx));
                if t.blank.as_ref().is_some_and(|p|p.removed>0) {confirm="삭제";} else {cancel=false;}
            }
            Dialog::Plain=>{
                form=form.child(self.writer_text_body(cx));
                confirm="본문으로 가져오기";
            }
            Dialog::Leave=>{
                form=form.child(muted("마지막 편집을 자동 복구 기록에 남기고 닫습니다. 저장된 프로젝트 파일은 그대로 유지됩니다.",c));
                confirm="기록 후 닫기";
            }
            Dialog::Remove(i)=>{
                let Some(item)=t.records.get(i) else {return form;};
                form=form.child(line(item.title.clone(),14.,650.,c.ink).w_full());
                if item.origin==Origin::Legacy {
                    form=form.child(muted("이 앱의 목록에서만 숨깁니다. 기존 북매니저에서 계속 열 수 있습니다.",c));
                    confirm="숨기기";
                } else {
                    form=form.child(muted("자동 복구 기록을 삭제하면 저장하지 않은 내용이 사라집니다. 별도로 저장한 프로젝트 파일은 유지됩니다.",c));
                    confirm="기록 삭제";
                }
            }
            Dialog::Merge=>{
                if let Some(s)=&t.session {form=form.child(self.merge_options(s,cx));}
                confirm="합치기";
            }
            Dialog::Delete=>{
                if let Some(s)=&t.session {form=form.child(line(s.current().name().to_owned(),14.,650.,c.ink).w_full());}
                form=form.child(muted("이 장과 본문을 삭제합니다. 편집 중에는 책 구성에서 되돌릴 수 있습니다.",c));
                confirm="삭제";
            }
            Dialog::Overwrite=>{
                if let Some(target)=&t.target {form=form.child(line(crate::files::engine::label(&target.path),14.,650.,c.ink).w_full());}
                form=form.child(muted("이 위치의 기존 프로젝트를 현재 원고로 교체합니다.",c));
                confirm="덮어쓰기";
            }
            Dialog::Css(local)=>return self.sheet_panel(local,cx),
            Dialog::Shortcuts => return self.author_help(w, cx),
        }
        let mut footer=row().w_full().gap(px(7.)).mt(px(6.)).child(grow());
        if cancel {
            footer=footer.child(button(toggle(false,"취소",c),"write-dismiss",c,cx,Self::close_writer_prompt));
        }
        form.child(footer.child(click(center().h(px(29.)).px(px(14.)).rounded(px(7.)).bg(rgb(0x19704e))
            .child(label(confirm,12.5,650.,0xffffff)),"write-accept",cx,Self::apply_writer_prompt).hover(|d|d.bg(rgb(0x12553b)))))
    }
}

use super::*;

impl Desk {
    pub(super) fn writer_prompt(&mut self,dialog:Dialog,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        if let Some(s)=&t.session {
            match dialog {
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
        t.dialog=dialog;
        if self.menu!=Menu::Writer {self.pop(Menu::Writer,w,cx);}
        let t=self.studio();
        match dialog {
            Dialog::Css(_)=>t.css.focus_handle(cx).focus(w,cx),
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
        t.target=None;
        t.exit=None;
        if t.session.is_some() {self.restore_writer_focus(w,cx);}
        else if !t.records.is_empty() {t.recent_focus[t.active_record].focus(w,cx);}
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
            Dialog::Media{..}=>self.save_media(false,w,cx),
            Dialog::Presets(_)=>self.apply_preset(w,cx),
            Dialog::Typography(tab)=>self.apply_typeface(tab,w,cx),
            Dialog::Table(false)=>self.add_table(None,w,cx),
            Dialog::Table(true)=>self.edit_table(table::Operation::Style,w,cx),
            Dialog::Divider=>self.close_writer_prompt(w,cx),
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

    pub(crate) fn writer_modal(&self)->(&'static str,f32,bool,f32) {
        match self.studio().dialog {
            Dialog::Imported=>("EPUB 가져오기 결과",606.,true,468.),
            Dialog::Blank=>("빈 줄 삭제",502.,true,281.),
            Dialog::Export(export)=>(if export {"EPUB 내보내기"} else {"원고 검사"},720f32.min(self.width-36.),true,570.),
            Dialog::OverwriteEpub=>("EPUB 교체",529.,true,268.),
            Dialog::Pronunciation=>("TTS 교정",955f32.min(self.width-36.),true,640.),
            Dialog::Media{video,attach}=>(if video {"미디어"} else if attach {"텍스트에 오디오 연결"} else {"오디오"},534.,true,if video {310.} else {570.}),
            Dialog::Presets(page)=>(if page==presets::Page::Formats {"문단 형식 관리"} else {"본문 템플릿"},1030f32.min(self.width-36.),true,725.),
            Dialog::Typography(_)=>("본문 서식",576.,true,480.),
            Dialog::Table(false)=>("표 삽입",513.,true,357.),
            Dialog::Table(true)=>("표와 셀 편집",543.,true,503.),
            Dialog::Divider=>("구분선 디자인",556.,true,428.),
            Dialog::Link=>("링크",604.,true,462.),
            Dialog::Footnote=>("각주",510.,true,323.),
            Dialog::Plain=>("TXT 파일 불러오기",710.,true,600.),
            Dialog::Leave=>("프로젝트 닫기",465.,true,240.),
            Dialog::Remove(_)=>("최근 작업 정리",460.,true,210.),
            Dialog::Delete=>("장 삭제",440.,true,220.),
            Dialog::Merge=>("장 합치기",518.,true,345.),
            Dialog::Shortcuts=>("EPUB 제작 단축키",498.,true,491.),
            Dialog::Overwrite=>("기존 파일 확인",488.,true,216.),
            Dialog::Css(_) if self.studio().sheets.open()=>("CSS 프리셋",943f32.min(self.width-36.),true,650.),
            Dialog::Css(local)=>(if local {"현재 장 CSS"} else {"책 공통 CSS"},840f32.min(self.width-36.),true,613.),
        }
    }

    fn merge_options(&self,s:&Session,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let last=t.merge_end;
        let max=s.project().chapters.len()-1;
        let min=s.i+1;
        let to=&s.project().chapters[last];
        col().w_full().gap(px(10.))
            .child(line(format!("{}장 {}부터 {}개 장을 합칩니다.",s.i+1,s.current().name(),last-s.i+1),13.,630.,c.ink).w_full())
            .child(row().w_full().gap(px(6.)).child(muted("마지막 장",c))
                .child(button(toggle(false,"−",c),"merge-prev",c,cx,move|s,_,_|s.studio_mut().merge_end=last.saturating_sub(1).max(min)))
                .child(line(format!("{}장  {}",last+1,to.name()),13.,570.,c.ink).flex_1().min_w_0())
                .child(button(toggle(false,"+",c),"merge-next",c,cx,move|s,_,_|s.studio_mut().merge_end=(last+1).min(max)))
                .child(button(toggle(false,"끝까지",c),"merge-end",c,cx,move|s,_,_|s.studio_mut().merge_end=max)))
            .child(muted("합친 장의 제목",c)).child(outline(c).w_full().child(t.input.clone()))
            .child(row().child(button(toggle(t.headings,"각 장 제목을 본문에 남기기",c),"merge-head",c,cx,|s,_,_|s.studio_mut().headings = !s.studio().headings)))
    }

    pub(crate) fn writer_dialog(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let mut form=col().w_full().gap(px(12.)).p(px(12.));
        let mut confirm="확인";
        let mut cancel=true;
        match t.dialog {
            Dialog::Export(_)|Dialog::OverwriteEpub=>return self.publication_dialog(cx),
            Dialog::Pronunciation=>return self.voice_panel(cx),
            Dialog::Media{..}=>return self.media_dialog(cx),
            Dialog::Presets(_)=>return self.preset_panel(cx),
            Dialog::Typography(tab)=>return self.typeface_dialog(tab,cx),
            Dialog::Table(edit)=>return self.table_dialog(edit,cx),
            Dialog::Link|Dialog::Divider|Dialog::Footnote=>return self.element_dialog(cx),
            Dialog::Imported=>{
                cancel=false;
                confirm="편집 시작";
                if let (Some(s),Some(report))=(&t.session,&t.report) {
                    let p=s.project();
                    form=form.child(line(p.meta("title").to_owned(),17.,660.,c.ink).w_full())
                        .child(label(format!("{}장   ·   자료 {}개",number(p.chapters.len()),number(p.assets.len())),13.5,590.,c.good))
                        .child(muted("원본은 유지하고 새 프로젝트로 가져왔습니다. 원본 CSS와 고정 배치는 달라질 수 있습니다.",c));
                    if report.issues.is_empty() {form=form.child(muted("누락된 자료나 연결이 없습니다.",c));}
                    let mut list=col().id("write-epub-warnings").w_full().gap(px(9.)).overflow_y_scroll().max_h(px((self.height-368.).clamp(120.,360.)));
                    for (issue,items) in &report.issues {
                        let names=items.iter().take(20).cloned().collect::<Vec<_>>().join(", ");
                        let count=number(items.len());
                        let detail=card(c).w_full().p(px(11.)).gap(px(4.))
                            .child(label(format!("{} · {count}건",issue.label()),13.,610.,c.ink)).child(muted(names,c));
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
            Dialog::Shortcuts=>{
                cancel=false;
                let cmd=if cfg!(target_os="macos") {"⌘"} else {"Ctrl"};
                for (name,keys) in [("프로젝트 열기","Mod + O"),("TXT 불러오기","Mod + Alt + O"),("장 나누기 / 합치기","Mod + Enter / Mod + Alt + Shift + M"),("저장 / 다른 이름으로","Mod + S / Mod + Shift + S"),
                    ("실행 취소 / 다시 실행","Mod + Z / Mod + Shift + Z"),("굵게 · 기울임 · 밑줄","Mod + B / I / U"),
                    ("이전 장 / 다음 장","Alt + ↑ / ↓"),("집중 모드","Mod + Shift + F"),("단축키 안내","Alt + 0"),("본문 찾기 / 바꾸기","Mod + F / Mod + H"),("이전 / 다음 결과","Shift + Enter / Enter"),
                    ("문단 형식 관리 / 템플릿","Mod + Alt + Shift + G / L"),
                    ("뷰어로 열기","Mod + Alt + Shift + W"),
                    ("원고 검사 / EPUB 내보내기","Mod + Alt + V / E"),("XHTML 소스","Mod + Alt + U"),
                    ("공통 / 장 CSS","Mod + Alt + S / Mod + Alt + Shift + S"),("CSS 적용","Mod + Enter"),("창 닫기 / 집중 모드 해제","Esc")] {
                    form=form.child(row().w_full().child(label(name,13.,560.,c.ink)).child(grow()).child(muted(keys.replace("Mod",cmd),c)));
                }
            }
        }
        let mut footer=row().w_full().gap(px(7.)).mt(px(6.)).child(grow());
        if cancel {
            footer=footer.child(button(toggle(false,"취소",c),"write-dismiss",c,cx,Self::close_writer_prompt));
        }
        form.child(footer.child(click(center().h(px(29.)).px(px(14.)).rounded(px(7.)).bg(rgb(0x19704e))
            .child(label(confirm,12.5,650.,0xffffff)),"write-accept",cx,Self::apply_writer_prompt).hover(|d|d.bg(rgb(0x12553b)))))
    }
}

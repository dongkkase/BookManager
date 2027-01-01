use super::*;
use crate::writer::plain::{Input,ENCODINGS};

#[derive(Default)]
pub(super) struct Import {
    pub file:Option<Input>,
    pub cursor:bool,
    pub pos:usize,
    pub problem:String,
    pub sample:Option<Entity<Manuscript>>,
}

impl Import {
    pub(super) fn multiple(&self) -> bool {
        self.file.as_ref().is_some_and(|f| f.preview.as_ref().is_ok_and(|p| p.count() > 1))
    }

    pub(super) fn option(&self, placement: bool, index: usize) -> String {
        let text = if !placement { ENCODINGS[index] }
            else if index == 1 { "현재 커서 위치에 삽입" }
            else if self.multiple() { "여러 장으로 나누어 가져오기" }
            else { "새 장으로 가져오기 · 빈 책은 첫 장에" };
        interface::tr(text).to_owned()
    }
}

impl Editor {
    pub(super) fn can_import_text(&self, cx: &App) -> bool {
        let field = self.input.read(cx);
        field.marked_range.is_none() && self.import.file.as_ref().is_some_and(|f| f.preview.as_ref()
            .is_ok_and(|p| if self.import.cursor { p.count() == 1 } else { p.title_fits(&field.content) }))
    }
}

enum Data {
    New(Box<Session>),
    Changed(u64,Box<Project>,usize),
}

impl Desk {
    pub(super) fn begin_writer_text(&mut self,path:Option<PathBuf>,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        let t=self.studio_mut();
        if t.body.read(cx).composing() {self.message("글자 입력을 마친 뒤 불러오세요.",cx);return;}
        t.import=Import{pos:t.body.read(cx).range().start,..Default::default()};
        t.input.update(cx,|f,cx|f.set("",w,cx));
        if let Some(file)=path {self.writer_text_read(Some(file),0,w,cx);}
        else {self.writer_prompt(Dialog::Plain,w,cx);}
    }

    pub(crate) fn drop_writer_text(&mut self,paths:&[PathBuf],w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.menu!=Menu::Writer || self.studio().dialog!=Dialog::Plain {return false;}
        if paths.len()!=1 || intake::ext(&paths[0])!="txt" {
            self.studio_mut().import.problem = if paths.len() > 1 { "TXT 파일을 한 번에 하나씩 불러오세요." }
                else { "TXT 파일 한 개를 선택하세요." }.into();
            cx.notify();
        } else if !self.work_busy() {
            let mode = self.studio().import.file.as_ref().map_or(0, |f| f.encoding);
            self.writer_text_read(Some(paths[0].clone()), mode, w, cx);
        }
        true
    }

    fn pick_writer_text(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let choose=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,prompt:Some("TXT 파일 선택".into())});
        cx.spawn_in(w,async move|view,cx|{
            if let Ok(Ok(Some(paths)))=choose.await {let _=view.update_in(cx,|s,w,cx|s.drop_writer_text(&paths,w,cx));}
        }).detach();
    }

    pub(super) fn writer_text_read(&mut self,path:Option<PathBuf>,encoding:usize,w:&mut Window,cx:&mut Context<Self>) {
        let previous=self.studio().import.file.clone();
        let new_file=path.is_some();
        self.run_job("원고를 해석하고 있습니다",w,cx,move |p|{
            let stop=||p.stopped();
            let read=if let Some(path)=path {Input::read(path,encoding,&stop)} else {
                previous.context("먼저 TXT를 선택하세요.")?.decode(encoding,&stop)
            };
            Ok(read)
        },move|s,result,w,cx|{
            let t=s.studio_mut();
            match result {
                Ok(data)=>{
                    if new_file {
                        let title=data.path.file_stem().and_then(|v|v.to_str()).unwrap_or("원고");
                        t.input.update(cx,|f,cx|f.set(title,w,cx));
                    }
                    if !data.preview.as_ref().is_ok_and(|v|v.count()==1) {t.import.cursor=false;}
                    t.import.problem.clear();
                    t.import.sample=data.preview.as_ref().ok().map(|text|cx.new(|cx|
                        Manuscript::text_preview(ropey::Rope::from_str(&text.first), cx)));
                    t.import.file=Some(data);
                }
                Err(e)=>t.import.problem=e.to_string(),
            }
            s.writer_prompt(Dialog::Plain,w,cx);
        });
    }

    pub(super) fn apply_writer_text(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(preview)=t.import.file.as_ref().and_then(|f|f.preview.as_ref().ok()).cloned() else {
            self.message("내용을 확인할 TXT를 선택하세요.",cx);
            return;
        };
        if !t.can_import_text(cx) { return; }
        let title=t.input.read(cx).content.trim().to_owned();
        let cursor=t.import.cursor.then_some(t.import.pos);
        let values=t.session.as_ref().map(|s|(s.project().clone(),s.i));
        let store=self.writer_store();
        let lang=interface::LANGUAGES[interface::current()].0;
        self.run_job("본문에 원고를 추가하고 있습니다",w,cx,move|p|{
            let stop=||p.stopped();
            let build=||->Result<Data>{
                if let Some((mut project,i))=values {
                    let j=preview.apply(&mut project,i,&title,cursor,&stop)?;
                    project.validate()?;
                    ensure!(p.finish(),"중단했습니다.");
                    Ok(Data::Changed(project.revision,Box::new(project),j))
                } else {
                    let mut work=Recovery::new(Book::new("blank",lang));
                    preview.apply(&mut work.book.project,0,&title,None,&stop)?;
                    work.book.project.metadata["title"]=json!(title.trim());
                    ensure!(p.finish(),"중단했습니다.");
                    store.persist(&mut work,&||false)?;
                    Ok(Data::New(Box::new(Session::new(work))))
                }
            };
            Ok(build())
        },|d,result,w,cx|{
            let t=d.studio_mut();
            match result {
                Ok(Data::Changed(revision,next,j))=>{
                    let Some(s)=&mut t.session else {return;};
                    if revision!=s.project().revision {d.message("원고가 변경됐습니다. 다시 시도하세요.",cx);return;}
                    let range=t.body.read(cx).range();
                    if let Err(e)=s.structure(range,true,move|p,_,_|{*p = *next;Ok(j)}) {
                        d.message(e.to_string(),cx);return;
                    }
                    s.select = 0..0;
                    if t.device.open { t.device.close(w, cx); }
                    if t.press.source.is_some() { t.press.close(w, cx); }
                    t.left = Some(Panel::Chapters);
                    t.changed();
                    t.status = "TXT 파일을 가져왔습니다. 책 구성 되돌리기로 취소할 수 있습니다.".into();
                }
                Ok(Data::New(s))=>{
                    t.status.clear();
                    t.session=Some(*s);
                    t.left=Some(Panel::Chapters);
                    t.right=Some(Panel::Properties);
                    t.focus=false;
                }
                Err(e)=>{
                    t.import.problem=e.to_string();
                    d.writer_prompt(Dialog::Plain,w,cx);
                    return;
                }
            }
            t.import=Import::default();
            t.filter.update(cx,|f,cx|f.set("",w,cx));
            t.body.focus_handle(cx).focus(w,cx);
            d.writer_sync(w,cx);
            cx.notify();
        });
    }

    pub(super) fn writer_text_body(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let data = &t.import;
        let pad = self.writer_insets().0;
        let hint = |text: &'static str| label(text, 11., 400., c.muted).w_full().whitespace_normal()
            .line_height(px(interface::size(11.) * 1.7));
        let field = || col().w_full().gap(px(7.)).flex_none();
        let caption = |text: &'static str| label(text, 12., 550., c.muted).line_height(px((interface::size(12.) * 1.44).round()));
        let error = |text: &str| label(interface::tr(text).to_owned(), 12., 400., c.danger)
            .w_full().whitespace_normal().mt(px(12.));
        let pick = center().min_h(px(32.)).rounded(px(7.)).border_1().border_color(rgb(c.line))
            .px(px(11.)).py(px(6.)).gap(px(7.)).child(icon("ToolFileImport", 16., c.ink))
            .child(label("TXT 파일 선택", 12., 400., c.ink).line_height(px((interface::size(12.) * 1.44).round())));
        let drop = col().w_full().items_center().rounded(px(6.)).border_1().border_dashed().border_color(rgb(c.line))
            .when(cx.has_active_drag(), |d| d.border_color(rgb(c.accent)).bg(rgb(c.tint)))
            .gap(px(12.)).py(px(20.)).px(px(12.))
            .child(label("TXT 파일 하나를 이 창에 끌어다 놓거나 아래 버튼으로 선택하세요.", 12., 400., c.ink)
                .whitespace_normal().text_center().line_height(px((interface::size(12.) * 1.44).round())))
            .child(keyboard::click_with_focus(pick, "writer-import-pick".into(), Some(&t.import_pick), cx, Self::pick_writer_text)
                .hover(move |d| d.bg(rgb(c.tint))));
        let mut form = col().w_full().p(px(pad))
            .child(hint("TXT 파일의 줄바꿈과 빈 줄을 문단으로 가져옵니다. 최대 50MB, 5,000만 자, 100만 문단까지 지원합니다. 큰 파일은 여러 장으로 나누어 가져옵니다. 글자가 깨지면 인코딩을 변경하세요.").mb(px(12.)))
            .child(drop);
        if let Some(file) = &data.file {
            let mut fields = col().w_full().gap(px(13.)).mb(px(13.))
                .child(label(crate::files::engine::label(&file.path), 13., 400., c.ink).w_full().whitespace_normal().line_height(px((interface::size(13.) * 1.44).round())))
                .child(self.writer_select(false, true, cx));
            match &file.preview {
                Err(e) => fields = fields.child(error(e)),
                Ok(text) => {
                    let summary = format!("{} · {} {} · {} {}", text.charset.to_ascii_lowercase(),
                        number(text.characters), interface::tr("자"), number(text.paragraphs), editor_label("문단"));
                    fields = fields.child(label(summary, 11., 400., c.muted).line_height(px(interface::size(11.) * 1.7)));
                    if data.multiple() {
                        let message = interface::tr("편집 속도를 위해 문단 경계에서 {count}개의 새 장으로 나눕니다. 줄과 빈 줄은 유지하며, 큰 파일은 커서 위치에 직접 삽입하지 않습니다.");
                        fields = fields.child(label(message.replace("{count}", &number(text.count())), 11., 400., c.muted)
                            .whitespace_normal().line_height(px(interface::size(11.) * 1.7)));
                    }
                    if let Some(sample) = &data.sample {
                        fields = fields.child(field().child(TextInput::label(sample, caption("내용 미리보기 · 처음 4,000자"), cx))
                            .child(div().w_full().h(px(interface::size(13.) * 1.55 * 8. + 2.)).rounded(px(7.)).overflow_hidden()
                                .when(sample.focus_handle(cx).is_focused(w), |n| n.shadow(style::choice_ring(c, false, true)))
                                .border_1().border_color(rgb(c.edge)).bg(rgb(c.card)).child(sample.clone())));
                    }
                    if t.session.is_some() { fields = fields.child(self.writer_select(true, true, cx)); }
                    if !data.cursor {
                        let title = outline(c).w_full().h(px(self.writer_insets().2)).rounded(px(7.)).border_color(rgb(c.edge))
                            .when(t.input.focus_handle(cx).is_focused(w), |n| n.shadow(style::choice_ring(c, false, true)));
                        fields = fields.child(field().child(TextInput::label(&t.input, caption(editor_label("장 제목")), cx))
                            .child(TextInput::padded(&t.input, title)));
                    }
                }
            }
            form = form.child(fields);
        }
        if !data.problem.is_empty() { form = form.child(error(&data.problem)); }
        form
    }
}

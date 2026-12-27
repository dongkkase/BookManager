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

enum Data {
    New(Box<Session>),
    Changed(u64,Box<Project>,usize),
}

impl Desk {
    pub(super) fn begin_writer_text(&mut self,path:Option<PathBuf>,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        if t.body.read(cx).composing() {self.message("글자 입력을 마친 뒤 불러오세요.",cx);return;}
        t.import=Import{pos:t.body.read(cx).head(),..Default::default()};
        t.input.update(cx,|f,cx|f.set("",w,cx));
        if let Some(file)=path {self.writer_text_read(Some(file),0,w,cx);}
        else {self.writer_prompt(Dialog::Plain,w,cx);}
    }

    pub(crate) fn drop_writer_text(&mut self,paths:&[PathBuf],w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.menu!=Menu::Writer || self.studio().dialog!=Dialog::Plain {return false;}
        if paths.len()!=1 || intake::ext(&paths[0])!="txt" {
            self.studio_mut().import.problem=crate::interface::tr("TXT 파일 한 개만 놓아 주세요.").into();
            cx.notify();
        } else if !self.work_busy() {self.writer_text_read(Some(paths[0].clone()),0,w,cx);}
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
            let read=if let Some(path)=path {Input::read(path,&stop)} else {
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
                        t.import.cursor=false;
                    }
                    if !data.preview.as_ref().is_ok_and(|v|v.count()==1) {t.import.cursor=false;}
                    t.import.problem.clear();
                    t.import.sample=data.preview.as_ref().ok().map(|text|cx.new(|cx|
                        Manuscript::new(ropey::Rope::from_str(&text.first),true,false,cx)));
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
        let title=t.input.read(cx).content.to_string();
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
                    let cursor=t.import.cursor;
                    let pos=t.import.pos;
                    if let Err(e)=s.structure(range,true,move|p,_,_|{*p = *next;Ok(j)}) {
                        d.message(e.to_string(),cx);return;
                    }
                    s.select=if cursor {pos..pos} else {0..0};
                    t.changed();
                }
                Ok(Data::New(s))=>{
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

    pub(super) fn writer_text_body(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let data=&t.import;
        let label_text=data.file.as_ref().map_or_else(||crate::interface::tr("TXT 파일 한 개를 여기에 놓으세요").into(),|v|crate::files::engine::label(&v.path));
        let mut form=col().w_full().gap(px(10.)).child(row().w_full().gap(px(9.)).rounded(px(9.)).p(px(11.)).bg(rgb(c.soft))
            .child(icon("FileText",18.,c.accent)).child(line(label_text,13.,640.,c.ink).flex_1().min_w_0())
            .child(button(toggle(false,"파일 선택",c),"writer-import-pick",c,cx,Self::pick_writer_text)));
        if !data.problem.is_empty() {form=form.child(muted(crate::interface::tr(&data.problem).to_owned(),c).text_color(rgb(0xcf6651)));}
        let Some(file)=&data.file else {return form.child(muted("최대 50 MiB · 5천만 자 · 100만 문단 · 한 문단 200만 자",c));};
        let mut modes=row().gap(px(5.)).w_full().flex_wrap().child(muted("인코딩",c));
        for (n,name) in ENCODINGS.iter().copied().enumerate() {
            modes=modes.child(button(toggle(file.encoding==n,name,c),("writer-import-mode",n),c,cx,
                move|s,w,cx|s.writer_text_read(None,n,w,cx)));
        }
        form=form.child(modes);
        let preview=match &file.preview {
            Ok(preview)=>preview,
            Err(e)=>return form.child(muted(crate::interface::tr(e).to_owned(),c).text_color(rgb(0xcd684d))),
        };
        let n=preview.count();
        let summary=crate::interface::translated!("{}  ·  {}자  ·  {}문단  ·  {}장",preview.charset,number(preview.characters),number(preview.paragraphs),number(n));
        form=form.child(row().w_full().child(label(summary,13.,630.,c.ink)).child(grow()).child(muted("처음 4,000자",c)));
        if let Some(sample)=&data.sample {
            form=form.child(card(c).w_full().h(px((self.height-492.).clamp(90.,238.))).overflow_hidden().child(sample.clone()));
        }
        if let Some(s)=&t.session {
            let fill=s.project().chapters.len()==1 && !s.current().content.has_content();
            form=form.child(row().w_full().gap(px(6.)).flex_wrap()
                .child(button(toggle(!data.cursor,if fill {"첫 장 채우기"} else {"현재 장 뒤에 추가"},c),"writer-import-after",c,cx,
                    |s,_,_|s.studio_mut().import.cursor=false))
                .child(button(toggle(data.cursor,"현재 커서 위치에 삽입",c).when(n>1,|d|d.opacity(0.46)),"writer-import-cursor",c,cx,
                    move|s,_,_|if n==1 {s.studio_mut().import.cursor=true;})));
        }
        if !data.cursor {
            form=form.child(row().w_full().gap(px(7.)).child(muted("장 제목",c)).child(outline(c).flex_1().child(t.input.clone())));
        }
        form.child(muted(if n>1 {"문단을 유지하며 10만 자 또는 1,000문단마다 장을 나눕니다. 여러 장은 커서에 넣을 수 없습니다."}
            else {"빈 줄과 문단을 유지합니다. 선택한 기존 내용은 삭제되지 않습니다."},c))
    }
}

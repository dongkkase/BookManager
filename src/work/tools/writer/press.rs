//! Publishing a reading copy never marks the editable project as saved.
use super::*;
use crate::writer::{css::Code,output::{self,Report,Spot}};

mod panel;
mod reader;
#[cfg(feature="visual-checks")]
mod probe;

pub(super) struct Press {
    report:Report,
    checked:Option<(String,u64)>,
    pub source:Option<(usize,u64)>,
    pane:Entity<Manuscript>,
    proof: Entity<Manuscript>,
    compare: bool,
    published:bool,
}

impl Press {
    pub fn new(cx:&mut Context<Desk>)->Self {
        Self{report:Report::default(),checked:None,source:None,
            proof: cx.new(|cx| Manuscript::new(Default::default(), true, false, cx)), compare: true,
            pane:cx.new(|cx|Manuscript::new(Default::default(),true,false,cx)),published:false}
    }

    pub fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.report=Report::default();
        self.source=None;
        self.checked=None;
        self.published=false;
        self.proof.update(cx, |m, cx| {
            m.clear_paper(w, cx);
            m.load(Default::default(), 0..0, w, cx);
        });
        self.pane.update(cx,|m,cx|m.markup(Default::default(),Default::default(),w,cx));
    }

    fn ready(&self,s:&Session)->bool {
        self.report.errors==0 && self.checked.as_ref().is_some_and(|(id,rev)|id==&s.work.id && *rev==s.project().revision)
    }
}

impl Desk {
    pub(super) fn writer_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.studio().device.open {self.studio_mut().device.close(w,cx);}
        if self.studio().press.source.is_some() {
            self.studio_mut().press.reset(w,cx);
            self.studio().body.focus_handle(cx).focus(w,cx);
            cx.notify();
            return;
        }
        self.load_source(w,cx);
    }

    pub(super) fn source_tick(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        let t=self.studio();
        if let Some(s)=&t.session && let Some(key)=t.press.source && !t.leaving && self.menu==Menu::None
            && key!=(s.i,s.project().revision) {
            self.load_source(w,cx);
            return true;
        }
        false
    }

    fn load_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        if s.composing {return;}
        t.press.source=None;
        let i=s.i;
        let project=s.project().clone();
        let revision=project.revision;
        self.run_job("장 XHTML 준비",w,cx,move|p|{
            let html=output::source(&project,i)?;
            let code=Code::markup(&html);
            let doc=ropey::Rope::from_str(&html);
            ensure!(p.finish(),"중단");
            Ok((doc,code))
        },move|d,(doc,code),w,cx|{
            let t=d.studio_mut();
            if t.session.as_ref().is_none_or(|s|s.i!=i || s.project().revision!=revision) {return;}
            t.press.source=Some((i,revision));
            t.press.pane.update(cx,|m,cx|m.markup(doc,code,w,cx));
            if let Some(s) = &t.session {
                t.press.proof.update(cx, |m, cx| {
                    m.load(s.flow.text.clone(), 0..0, w, cx);
                    m.paper(&s.work.book, s.i, s.flow.clone(), cx);
                    m.scroll_to(0., cx);
                });
            }
            t.press.pane.focus_handle(cx).focus(w,cx);
        });
    }

    pub(in crate::work) fn resume_writer(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.tools.current == Tool::Writer && self.studio().active() {
            self.restore_writer_focus(w, cx);
        }
    }

    pub(super) fn restore_writer_focus(&self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        if t.device.open {self.focus.focus(w,cx);}
        else if t.press.source.is_some() {t.press.pane.focus_handle(cx).focus(w,cx);}
        else {t.body.focus_handle(cx).focus(w,cx);}
    }

    pub(super) fn check_publication(&mut self,export:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if !t.inspector.valid() {self.message("책 정보와 스타일의 잘못된 값을 먼저 수정하세요.",cx);return;}
        if s.composing {return;}
        let book=s.work.book.clone();
        let owner=(s.work.id.clone(),book.project.revision);
        self.run_job("원고 검사",w,cx,move|p|{
            let report=book.inspect(&p)?;
            ensure!(p.finish(),"중단");
            Ok(report)
        },move|d,report,w,cx|{
            let v=&mut d.studio_mut().press;
            v.checked=Some(owner);
            v.report=report;
            v.published=false;
            d.writer_prompt(Dialog::Export(export),w,cx);
        });
    }

    pub(super) fn pick_publication(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if !t.press.ready(s) || self.automated {return;}
        let home=s.work.saved_path.as_deref().and_then(Path::parent).map(Path::to_path_buf)
            .or_else(std::env::home_dir).unwrap_or_else(std::env::temp_dir);
        let name=persistence::safe_name(s.project().meta("title"));
        let choice=cx.prompt_for_new_path(&home,Some(&format!("{name}.epub")));
        cx.spawn_in(w,async move|view,cx|{
            if let Ok(Ok(Some(mut path)))=choice.await {
                if intake::ext(&path)!="epub" {path.as_mut_os_string().push(".epub");}
                let _=view.update_in(cx,|s,w,cx|{
                    if s.menu==Menu::Writer && matches!(s.studio().dialog,Dialog::Export(_)) {s.publication_target(path,w,cx);}
                });
            }
        }).detach();
    }

    fn publication_target(&mut self,path:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated && !self.work_output_allowed([&path].into_iter(),cx) {return;}
        if self.audio.is_some() || self.opening_book || self.tracking_reader {
            self.message("열어 둔 책과 오디오 플레이어를 닫아 주세요.",cx);
            return;
        }
        let t=self.studio();
        if !t.session.as_ref().is_some_and(|s|t.press.ready(s)) {self.message("최신 원고를 다시 검사하세요.",cx);return;}
        self.run_job("EPUB 저장 위치 확인",w,cx,move|p|{
            let target=Target::read(&path,&||p.stopped())?;
            ensure!(p.finish(),"중단");
            Ok(target)
        },|s,target,w,cx|{
            if target.stamp.is_some() {
                s.studio_mut().target=Some(target);
                s.writer_prompt(Dialog::OverwriteEpub,w,cx);
            } else {s.output_publication(target,w,cx);}
        });
    }

    pub(super) fn output_publication(&mut self,target:Target,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if !t.press.ready(s) {self.message("원고를 다시 검사하세요.",cx);return;}
        let book=s.work.book.clone();
        let link=self.lib.shared.clone();
        self.run_job("EPUB 3 내보내기",w,cx,move|p|{
            crate::telemetry::Activity::start(crate::telemetry::Feature::Export,Some(crate::telemetry::Format::Epub))
                .result(book.export(&target,&p),p.stopped())?;
            let update=if let Some(link)=link {
                let path=crate::snapshot::key(&target.path);
                let belongs=link.registrations().map(|roots|roots.iter().any(|r|path.starts_with(crate::snapshot::key(&r.path))));
                match belongs {
                    Ok(false)=>None,
                    Ok(true)=>Some(crate::work::refresh_outputs(&link,vec![target.path],&p).is_ok()),
                    Err(_)=>Some(false),
                }
            } else {None};
            Ok(update)
        },|d,update,w,cx|{
            let t=d.studio_mut();
            t.press.published=true;
            t.status=match update {
                Some(false)=>"EPUB은 내보냈습니다. 서재 갱신을 다시 실행하세요.",
                Some(true)=>"EPUB을 내보내고 서재에 반영했습니다.",
                None=>"EPUB을 내보냈습니다.",
            }.into();
            d.work_sound();
            d.restore_writer_focus(w,cx);
            if update==Some(true) {d.rescan(w,cx);}
        });
    }

    fn visit_issue(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(issue)=self.studio().press.report.issues.get(index) else {return;};
        let spot=issue.spot.clone();
        self.dismiss_tool_menu(w,cx);
        if self.studio().device.open {self.writer_device(w,cx);}
        if self.studio().press.source.is_some() {self.writer_source(w,cx);}
        if let Some(i)=spot.chapter() {self.writer_choose(i,w,cx);}
        let narrow=self.width<980.;
        let t=self.studio_mut();
        t.focus=false;
        if narrow {t.left=None;}
        match spot {
            Spot::Css(local,at)=>{
                self.writer_prompt(Dialog::Css(local.is_some()),w,cx);
                self.studio().css.update(cx,|m,cx|m.show(at..at,true,w,cx));
            }
            Spot::Body(_,path)=>{
                if let Some(s)=&t.session && let Some(row)=s.flow.rows.iter().find(|r|r.path.starts_with(&path) || path.starts_with(&r.path)) {
                    t.body.update(cx,|m,cx|m.show(row.start..row.end,true,w,cx));
                    t.body.focus_handle(cx).focus(w,cx);
                }
            }
            Spot::Title(_)=>{t.right=Some(Panel::Properties);t.title.focus_handle(cx).focus(w,cx);}
            Spot::Style=>t.right=Some(Panel::Styles),
            Spot::Assets=>{t.left=Some(Panel::Assets);if narrow {t.right=None;}}
            Spot::Cover|Spot::Book=>t.right=Some(Panel::Book),
        }
        cx.notify();
    }
}

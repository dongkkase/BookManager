//! Publishing a reading copy never marks the editable project as saved.
use super::*;
use crate::writer::{css::Code,output::{self,Report,Spot}};

mod panel;
mod checks;
mod source;
mod reader;
#[cfg(feature="visual-checks")]
mod probe;

pub(super) struct Press {
    report:Report,
    checked:Option<(String,u64)>,
    pub source:Option<(usize,u64)>,
    pub(super) refresh: Option<gpui::Task<()>>,
    pub(super) pane:Entity<Manuscript>,
    pub(super) proof: device::Device,
    styles: source::Styles,
    pub(super) proof_focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    tabs: [FocusHandle; 6],
    compare: bool,
    results: checks::Results,
    pub(super) export_origin: FocusHandle,
    export_from_header: bool,
    exported: Option<PathBuf>,
}

impl Press {
    pub fn new(cx:&mut Context<Desk>)->Self {
        Self{report:Report::default(),checked:None,source:None, refresh: None,
            proof: device::Device::new(cx), styles: Default::default(), scroll: ScrollHandle::new(), compare: true,
            tabs: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            proof_focus: cx.focus_handle().tab_stop(true), pane: cx.new(Manuscript::source_view),
            results: checks::Results::new(cx), export_origin: cx.focus_handle().tab_stop(false),
            export_from_header: false, exported: None}
    }

    pub fn reset(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.report = Report::default();
        self.checked = None;
        self.export_from_header = false;
        self.exported = None;
        self.results.clear();
        self.scroll = ScrollHandle::new();
        self.compare = true;
        self.styles = Default::default();
        self.proof.reset(w, cx);
        self.source = None;
        self.refresh = None;
        self.pane.update(cx, |m, cx| m.markup(Default::default(), Default::default(), w, cx));
    }

    pub(super) fn close(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.source = None;
        self.refresh = None;
        self.scroll.set_offset(Point::default());
        self.proof.close(w, cx);
        self.pane.update(cx,|m,cx|m.markup(Default::default(),Default::default(),w,cx));
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn source_focused(&self, w: &Window, cx: &App) -> bool {
        self.pane.focus_handle(cx).is_focused(w) || self.proof_focus.is_focused(w)
    }

    fn ready(&self,s:&Session)->bool {
        self.report.errors == 0 && self.current(s)
    }

    fn current(&self, s: &Session) -> bool {
        self.checked.as_ref().is_some_and(|(id, rev)| id == &s.work.id && *rev == s.project().revision)
    }
}

impl Desk {
    pub(super) fn writer_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        if self.studio().press.source.is_some() {
            self.studio_mut().press.close(w,cx);
            self.studio().body.focus_handle(cx).focus(w,cx);
            cx.notify();
            return;
        }
        self.source_tab(self.studio().press.styles.local, w, cx);
    }

    fn toggle_source_proof(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.studio_mut().press;
        p.compare = !p.compare;
        if !p.compare { p.proof.close(w, cx); }
        cx.notify();
    }

    pub(super) fn source_tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio_mut();
        let Some(previous) = t.press.source else { return; };
        let Some(s) = &t.session else { return; };
        let current = (s.i, s.project().revision);
        if !t.leaving && previous != current {
            if let Some(local) = t.press.styles.local {
                if !t.css.read(cx).composing() { t.load_style(local, w, cx); }
            } else if !s.composing && t.press.refresh.is_none() {
                // Keep the source view mounted while typing into the inspector.
                // A newer revision will be picked up on the next tick.
                let project = s.project().clone();
                let old = t.press.pane.read(cx).text().clone();
                let prepare = cx.background_spawn(async move {
                    let html = output::source(&project, current.0)?;
                    Ok::<_, anyhow::Error>((old != html.as_str()).then(|| (ropey::Rope::from_str(&html), Code::markup(&html))))
                });
                t.press.refresh = Some(cx.spawn_in(w, async move |view, cx| {
                    let result = prepare.await;
                    let _ = view.update_in(cx, |desk, w, cx| {
                        let t = desk.studio_mut();
                        t.press.refresh = None;
                        cx.notify();
                        if t.leaving || t.press.source != Some(previous) || t.press.styles.local.is_some()
                            || t.session.as_ref().is_none_or(|s| (s.i, s.project().revision) != current) {
                            return;
                        }
                        t.press.source = Some(current);
                        let (doc, code) = match result {
                            Ok(None) => return,
                            Ok(Some(markup)) => markup,
                            Err(error) => (ropey::Rope::from_str(&error.to_string()), Code::default()),
                        };
                        t.press.pane.update(cx, |pane, cx| pane.markup(doc, code, w, cx));
                    });
                }));
            }
        }
        if self.studio().press.compare { self.comparison_tick(w, cx); }
    }

    fn load_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let trigger = self.keys.page_focus(w).filter(|id| matches!(id,
            ElementId::NamedInteger(name, _) if name == "writer-mode" || name == "writer-source"));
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
            if let Some(id) = trigger {
                // Keep the initiating tab across the temporary removal of the source pane.
                if let ElementId::NamedInteger(name, index) = &id && name == "writer-source"
                    && let Some(tab) = t.press.tabs.get(*index as usize) {
                    tab.focus(w, cx);
                } else {
                    d.focus_tool_control(id, w, cx);
                }
            } else {
                t.press.pane.focus_handle(cx).focus(w,cx);
            }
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
        else if t.writer_css_tab().is_some() { t.css.focus_handle(cx).focus(w, cx); }
        else if t.press.source.is_some() {t.press.pane.focus_handle(cx).focus(w,cx);}
        else {t.body.focus_handle(cx).focus(w,cx);}
    }

    pub(super) fn check_publication(&mut self,export:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if !t.inspector.valid() {self.message("책 정보와 스타일의 잘못된 값을 먼저 수정하세요.",cx);return;}
        if s.composing {return;}
        let book=s.work.book.clone();
        let owner=(s.work.id.clone(),book.project.revision);
        let from_export = export && self.keys.page_focus(w) == Some(("writer-head", 5usize).into());
        // Save dialogs and the export job can run back to back. Restore the same Tab
        // position even when the header button disappears during the operation.
        if from_export { t.notice_origin.focus(w, cx); }
        let task = if export { WriterTask::Output } else { WriterTask::Check };
        self.run_writer_job(task, w, cx, move|p|{
            let report=book.inspect(&p)?;
            ensure!(p.finish(),"중단");
            Ok(report)
        },move|d,report,w,cx|{
            let errors = report.errors;
            if !d.show_writer_checks(owner, report, export, cx) { return; }
            d.studio_mut().press.export_from_header = from_export;
            if export && errors == 0 { d.pick_publication(w, cx); }
        });
    }

    fn pick_publication(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if !t.press.ready(s) || self.automated {return;}
        let owner = t.press.checked.clone();
        let home=s.work.saved_path.as_deref().and_then(Path::parent).map(Path::to_path_buf)
            .or_else(std::env::home_dir).unwrap_or_else(std::env::temp_dir);
        let name=persistence::safe_name(s.project().meta("title"));
        self.writer_output_path(home, format!("{name}.epub"), w, cx, move |s, mut path, w, cx| {
            if intake::ext(&path) != "epub" { path.as_mut_os_string().push(".epub"); }
            if s.in_studio() && s.studio().press.checked == owner {
                s.publication_target(path, w, cx);
            }
        });
    }

    fn publication_target(&mut self,path:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated && !self.work_output_allowed([&path].into_iter(),cx) {return;}
        if self.audio.is_some() || self.opening_book || self.tracking_reader {
            self.message("열어 둔 책과 오디오 플레이어를 닫아 주세요.",cx);
            return;
        }
        let t=self.studio();
        if !t.session.as_ref().is_some_and(|s|t.press.ready(s)) {self.message("최신 원고를 다시 검사하세요.",cx);return;}
        self.run_writer_job(WriterTask::Output, w, cx, move|p|{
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
        let path = target.path.clone();
        self.run_writer_job(WriterTask::Output, w, cx, move|p|{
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
        },move|d,update,w,cx|{
            let t=d.studio_mut();
            t.press.exported = Some(path);
            t.status=match update {
                Some(false)=>"EPUB은 내보냈습니다. 서재 갱신을 다시 실행하세요.",
                Some(true)=>"EPUB을 내보내고 서재에 반영했습니다.",
                None=>"EPUB을 내보냈습니다.",
            }.into();
            let from_header = t.press.export_from_header;
            d.work_sound();
            if from_header { d.studio().notice_origin.focus(w, cx); }
            else { d.restore_writer_focus(w,cx); }
            if update==Some(true) {d.rescan(w,cx);}
        });
    }

    fn visit_issue(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>) {
        let t = self.studio();
        if !t.session.as_ref().is_some_and(|s| t.press.current(s)) { return; }
        let Some(issue) = t.press.report.issues.get(index) else { return; };
        let spot = issue.spot.clone();
        let code = issue.code;
        if self.studio().device.open {self.writer_device(w,cx);}
        if self.studio().press.source.is_some() {self.writer_source(w,cx);}
        if let Some(i) = spot.chapter() && self.studio().session.as_ref().is_some_and(|s| s.i != i) {
            self.writer_choose(i, w, cx);
            if !self.studio().session.as_ref().is_some_and(|s| s.i == i) { return; }
        }
        let panel = match spot {
            Spot::Css(local, at) => {
                self.source_tab(Some(local.is_some()), w, cx);
                self.studio().css.update(cx, |m, cx| m.show(at..at, true, w, cx));
                return;
            }
            Spot::Body(_, path) => {
                let t = self.studio();
                if !path.is_empty() && let Some(s) = &t.session
                    && let Some(row) = s.flow.rows.iter().find(|r| r.path.starts_with(&path) || path.starts_with(&r.path)) {
                    t.body.update(cx, |m, cx| m.show(row.start..row.end, true, w, cx));
                }
                if code == "FONT_MISSING" { Panel::Styles } else { Panel::Properties }
            }
            Spot::Title(_) => Panel::Properties,
            Spot::Toc => {
                self.show_writer_panel(Panel::Chapters, w, cx);
                Panel::Properties
            }
            Spot::Style => Panel::Styles,
            Spot::Assets => Panel::Assets,
            Spot::Cover | Spot::Book => Panel::Book,
        };
        self.show_writer_panel(panel, w, cx);
    }
}

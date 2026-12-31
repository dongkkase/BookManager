use super::*;

enum Source {
    Blank(&'static str),
    File(PathBuf),
    Epub(PathBuf),
    Resume(Record),
}

impl Desk {
    pub(in crate::work::tools) fn writer_intake(&mut self,mut paths:Vec<PathBuf>,w:&mut Window,cx:&mut Context<Self>) {
        if paths.is_empty() {
            self.refresh_manuscripts(w,cx);
        } else if paths.len()==1 && intake::ext(&paths[0])=="epub" {
            self.open_manuscript(Source::Epub(paths.remove(0)),w,cx);
        } else if paths.len()==1 && intake::ext(&paths[0])=="txt" {
            self.begin_writer_text(Some(paths.remove(0)),w,cx);
        } else if paths.len()==1 && intake::ext(&paths[0])=="bmepub" {
            self.open_manuscript(Source::File(paths.remove(0)),w,cx);
        } else {self.message("북매니저 프로젝트(.bmepub), EPUB 또는 TXT 한 개를 선택하세요.",cx);}
    }

    pub(super) fn refresh_manuscripts(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let store=self.writer_store();
        self.studio_mut().loaded=true;
        self.run_atomic("이어 쓸 작업을 확인하고 있습니다",w,cx,move||store.list(),|s,(records,missing),_,cx|{
            let t=s.studio_mut();
            t.records=records;
            t.missing=missing;
            t.active_record=0;
            cx.notify();
        });
    }

    pub(super) fn pick_project(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.choose_writer_file(false,w,cx);
    }

    pub(super) fn choose_writer_file(&mut self,epub:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let choose=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,prompt:Some(if epub {"EPUB 불러와 편집"} else {"프로젝트 열기"}.into())});
        cx.spawn_in(w,async move |view,cx|{
            if let Ok(Ok(Some(paths)))=choose.await {
                let _=view.update_in(cx,|s,w,cx|{
                    if s.work.tools.current==Tool::Writer && s.menu==Menu::None && !s.work_busy() {
                        if epub && !paths.first().is_some_and(|p|intake::ext(p)=="epub") {
                            s.message("EPUB 파일을 선택하세요.",cx);return;
                        }
                        s.active_tool_files(paths,false,w,cx);
                    }
                });
            }
        }).detach();
    }

    pub(super) fn writer_new(&mut self,template:&'static str,w:&mut Window,cx:&mut Context<Self>) {
        self.open_manuscript(Source::Blank(template),w,cx);
    }
    pub(super) fn writer_resume(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(record)=self.studio().records.get(i) {self.open_manuscript(Source::Resume(record.clone()),w,cx);}
    }

    fn open_manuscript(&mut self,source:Source,w:&mut Window,cx:&mut Context<Self>) {
        if self.studio().active() || self.work_busy() {return;}
        let store=self.writer_store();
        let from_start_page = matches!(source, Source::Blank(_) | Source::Resume(_));
        let lang=interface::LANGUAGES[interface::current()].0;
        self.run_job("EPUB 제작 프로젝트를 준비하고 있습니다",w,cx,move|p|{
            let stop=||p.stopped();
            let mut report=None;
            let mut work=match source {
                Source::Epub(path)=>{
                    let (book,issues)=crate::telemetry::Activity::start(crate::telemetry::Feature::Import,Some(crate::telemetry::Format::Epub))
                        .result(crate::writer::incoming::read(&path,lang,&p),p.stopped())?;
                    report=Some(issues);
                    Recovery::new(book)
                }
                Source::Blank(template)=>Recovery::new(Book::new(template,lang)),
                Source::File(path)=>Recovery::opened(&path,&stop)?,
                Source::Resume(record)=>store.resume(&record,&stop)?,
            };
            p.mark("프로젝트 검증과 복구 기록","",1,2);
            if work.pending() {store.persist(&mut work,&stop)?;}
            let formats = crate::writer::presets::Library::load(&store).ok();
            Ok((Session::new(work), report, formats))
        }, move |s, (session, report, formats), w, cx| {
            let narrow=s.width<980.;
            let t=s.studio_mut();
            t.status.clear();
            t.session=Some(session);
            t.report=report;
            t.presets.formats = formats;
            t.scroll=UniformListScrollHandle::new();
            t.compact = narrow;
            t.last_left = Panel::Chapters;
            t.last_right = Panel::Properties;
            t.left=(!narrow).then_some(Panel::Chapters);
            t.right=(!narrow).then_some(Panel::Properties);
            t.focus=false;
            if from_start_page { t.project_origin.focus(w, cx); }
            else { t.body.focus_handle(cx).focus(w, cx); }
            s.writer_sync(w,cx);
            if s.studio().report.is_some() {s.writer_prompt(Dialog::Imported,w,cx);}
            cx.notify();
        });
    }

    pub(super) fn manage_writer(&mut self,i:usize,duplicate:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(record)=self.studio().records.get(i).cloned() else {return;};
        if self.studio().active() || self.work_busy() {return;}
        let store=self.writer_store();
        let title=if duplicate {"복구 작업을 복제하고 있습니다"} else {"복구 작업을 정리하고 있습니다"};
        let legacy = record.origin == Origin::Legacy;
        let lang = interface::LANGUAGES[interface::current()].0;
        self.run_job(title,w,cx,move|p|{
            let id=if duplicate {Some(store.duplicate(&record, lang, &||p.stopped())?)} else {
                ensure!(p.finish(),"중단했습니다.");
                store.remove(&record)?;
                None
            };
            Ok((store.list()?,id))
        },move|s,((records,missing),focus),w,cx|{
            let t=s.studio_mut();
            t.records=records;
            t.missing=missing;
            t.active_record=focus.and_then(|id|t.records.iter().position(|v|v.id==id)).unwrap_or_else(||i.min(t.records.len().saturating_sub(1)));
            t.status = if duplicate { "복사본을 작업 이어하기에 추가했습니다." }
                else if legacy { "작업을 목록에서 숨겼습니다." }
                else { "작업의 복구 기록을 삭제했습니다." }.into();
            let index = t.active_record;
            cx.on_next_frame(w, move |s, w, cx| {
                if s.work.tools.current == Tool::Writer && s.tool_welcome_open() && s.menu == Menu::None {
                    s.focus_writer_record(index, w, cx);
                }
            });
            cx.notify();
        });
    }

    pub(in crate::work::tools) fn writer_transfer(&mut self,launch:Launch,w:&mut Window,cx:&mut Context<Self>) {
        if launch.tool==Tool::Writer {
            if launch.paths.is_empty() {self.restore_writer_focus(w,cx);return;}
            let kind=Self::draft_drop_kind(&launch.paths);
            if kind==crate::work::transfer::DraftDrop::Text {
                if launch.paths.len()==1 {self.begin_writer_text(launch.paths.into_iter().next(),w,cx);}
                else {self.message("TXT 원고는 한 번에 한 개만 불러오세요.",cx);}
                return;
            }
            if !launch.paths.iter().any(|v|matches!(intake::ext(v).as_str(),"bmepub"|"epub")) {
                let at=if kind==crate::work::transfer::DraftDrop::Insert {self.draft_insertion(w.mouse_position(),cx)} else {None};
                self.register_writer_assets(launch.paths,at,w,cx);
                return;
            }
            if launch.paths.len()!=1 || !matches!(intake::ext(&launch.paths[0]).as_str(),"bmepub"|"epub") {
                self.message("작업 중에는 프로젝트를 한 개씩 열어 주세요.",cx);
                return;
            }
        }
        self.writer_leave(Exit::Transfer(launch),w,cx);
    }

    pub(super) fn writer_leave(&mut self,next:Exit,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        let navigating = matches!(&next, Exit::Home | Exit::Transfer(Launch { tool: Tool::Home, .. }));
        if navigating && !self.studio().inspector.valid() {
            self.message("책 정보와 스타일에서 잘못된 입력을 수정하세요.", cx);
            return;
        }
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        if t.leaving {return;}
        if s.composing {t.body.update(cx,|d,cx|d.unmark_text(w,cx));}
        t.exit=Some(next);
        // Back and Home wait for the recovery checkpoint in writer_tick.
        if (!navigating && s.work.dirty()) || !t.error.is_empty() {self.writer_prompt(Dialog::Leave,w,cx);}
        else {self.accept_writer_exit(w,cx);}
    }

    pub(super) fn accept_writer_exit(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.dismiss_tool_menu(w,cx);
        let t=self.studio_mut();
        t.leaving=true;
        t.error.clear();
        if let Some(s)=&t.session && s.work.pending() {t.due=Some(Instant::now());}
        cx.notify();
    }

    pub(super) fn writer_end(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        crate::reader::preview::close(cx);
        let next=self.studio_mut().exit.take();
        self.studio_mut().clear(w,cx);
        match next {
            Some(Exit::Quit)=>self.request_exit(w,cx),
            Some(Exit::Transfer(launch))=>self.enter_tool(launch,w,cx),
            _=>self.refresh_manuscripts(w,cx),
        }
    }

    pub(crate) fn confirm_writer_quit(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        if !self.studio().active() {return false;}
        if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Css(_)) {
            self.exit_sheet(w,cx);
            return true;
        }
        if self.menu==Menu::Writer && self.studio().dialog==Dialog::Pronunciation {
            self.cancel_voice(w, cx);
            return true;
        }
        if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Presets(_)) {
            self.preset_request(presets::Action::Close,w,cx);
            return true;
        }
        self.writer_leave(Exit::Quit,w,cx);
        true
    }
}

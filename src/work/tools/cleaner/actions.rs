use super::*;

struct Opened {
    file:txt::Source,
    original:Rope,
    result:Rope,
    dirty:bool,
    analysis:txt::Analysis,
    review:txt::Review,
}

fn analyze(file:txt::Source,text:String,options:txt::Options,p:&Progress)->Result<Opened> {
    let name=filename(&file.path);
    p.mark("공백 · 개행 정리",&name,1,4);
    let mut analysis=txt::clean(&text,options,&||p.stopped())?;
    let dirty=text!=analysis.text || file.encoding!="UTF-8 BOM";
    p.mark("따옴표 검사",&name,2,4);
    let review=txt::inspect(&analysis.text,&||p.stopped())?;
    p.mark("편집 준비",&name,3,4);
    let original=Rope::from_str(&text);
    drop(text);
    let result=if analysis.text==original {original.clone()} else {Rope::from_str(&analysis.text)};
    drop(std::mem::take(&mut analysis.text));
    ensure!(p.finish(),"정리를 중단했습니다.");
    Ok(Opened{file,original,result,dirty,analysis,review})
}

impl Desk {
    pub(super) fn load_cleaner_prefs(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let import=self.lib.local && !self.automated;
        self.txt_mut().loaded=true;
        self.run_atomic("최근 작업을 불러오고 있습니다",w,cx,move||txt::Preferences::load(&profile::root(),import),
            |s,prefs,_,cx|{s.txt_mut().prefs=prefs;cx.notify();});
    }

    pub(super) fn store_txt_prefs(&mut self,cx:&mut Context<Self>) {
        let editor = self.txt_mut();
        editor.settings_error = editor.prefs.persist(&profile::root()).is_err();
        cx.notify();
    }

    pub(in crate::work::tools) fn cleaner_intake(&mut self,paths:Vec<PathBuf>,w:&mut Window,cx:&mut Context<Self>) {
        if paths.is_empty() {cx.notify();return;}
        let Some(path)=paths.into_iter().find(|path|intake::ext(path)=="txt") else {
            let anchor = if self.tool_welcome_open() { self.recent_file_anchor() } else { None };
            self.txt_mut().recent_anchor = anchor;
            self.txt_mut().error = "TXT 파일만 선택할 수 있습니다.".into();
            cx.notify();
            return;
        };
        self.request_txt(Request::Open(path, None),w,cx);
    }

    pub(super) fn choose_txt(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        let request=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,prompt:Some("TXT 파일 열기".into())});
        cx.spawn_in(w,async move |view,cx|{
            if let Ok(Ok(Some(paths)))=request.await {
                let _=view.update_in(cx,|s,w,cx|{
                    if s.work.tools.current==Tool::Cleaner && s.menu==Menu::None && !s.work_busy() {
                        s.cleaner_intake(paths,w,cx);
                    }
                });
            }
        }).detach();
    }

    pub(super) fn request_txt(&mut self,request:Request,w:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy() || self.txt().asking { return; }
        let reanalyze = matches!(request, Request::Reanalyze(..));
        let confirm = if reanalyze {
            self.txt().session.as_ref().is_some_and(|s| s.manual)
        } else { self.txt().dirty(cx) };
        let message = if reanalyze { "직접 수정한 내용이 사라집니다. 원본을 다시 분석할까요?" }
            else { "저장하지 않은 정리 결과를 버릴까요?" };
        if confirm && !self.automated && self.menu == Menu::None && let Some(doc) = self.txt().doc(1)
            && let Some(answer) = crate::popup::yes_no(w, interface::tr("경고"), interface::tr(message), cx) {
            let revision = doc.read(cx).revision();
            self.txt_mut().asking = true;
            cx.spawn_in(w, async move |view, cx| {
                let confirmed = answer.await;
                let _ = view.update_in(cx, |s, w, cx| {
                    if s.txt().doc(1).as_ref() != Some(&doc) { return; }
                    s.txt_mut().asking = false;
                    if confirmed && s.menu == Menu::None && s.cleaning_text() && !s.work_busy()
                        && doc.read(cx).revision() == revision && !doc.read(cx).composing() {
                        s.txt_mut().pending = Some(request);
                        s.accept_txt(w, cx);
                    }
                    cx.notify();
                });
            }).detach();
            return;
        }
        self.txt_mut().pending=Some(request);
        if confirm {self.pop(Menu::TxtConfirm,w,cx);}
        else {self.accept_txt(w,cx);}
    }

    pub(super) fn accept_txt(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(next)=self.txt_mut().pending.take() else {return;};
        // Keep the initiating control for the job's focus restoration.
        if self.menu != Menu::None || !matches!(next, Request::Reanalyze(..)) {
            self.dismiss_tool_menu(w,cx);
        }
        match next {
            Request::Close=>{
                self.txt_mut().clear(w,cx);
                self.request_exit(w,cx);
            }
            Request::Home=>{
                self.txt_mut().clear(w,cx);
                self.tool_back(w,cx);
            }
            Request::Switch(launch) => self.enter_tool(launch, w, cx),
            Request::Open(path, recent)=>{
                let anchor = recent.and_then(|_| self.recent_file_anchor());
                let prefs=self.txt().loaded.then(||self.txt().prefs.clone());
                let import=self.lib.local && !self.automated;
                self.txt_mut().clear(w,cx);
                self.run_job("텍본을 열고 있습니다",w,cx,move |p|{
                    let prefs=match prefs {Some(v)=>v,None=>txt::Preferences::load(&profile::root(),import)?};
                    p.mark("인코딩 확인",&filename(&path),0,4);
                    let opened = txt::Source::open(&path).and_then(|(file, text)| analyze(file, text, prefs.options, &p));
                    ensure!(!p.stopped(), "정리를 중단했습니다.");
                    Ok((prefs, opened))
                }, move |s, (prefs, result), w, cx| {
                    s.txt_mut().prefs = prefs;
                    s.txt_mut().loaded = true;
                    match result {
                        Ok(opened) => {
                            s.txt_mut().prefs.remember(&opened.file.path);
                            s.install_txt(opened, w, cx);
                        }
                        Err(error) => {
                            s.txt_mut().error = error.to_string();
                            s.txt_mut().recent_anchor = anchor;
                            if let Some(i) = recent {
                                let position = cx.focus_handle().tab_stop(false);
                                position.focus(w, cx);
                                s.txt_mut().failed_recent = Some((i, position));
                            }
                        }
                    }
                });
            }
            Request::Reanalyze(options, preset)=>{
                let Some(session)=&self.txt().session else {return;};
                let file=session.file.clone();
                let source=session.docs[0].read(cx).text().clone();
                self.run_job("정리 규칙을 적용하고 있습니다",w,cx,move|p|analyze(file,source.to_string(),options,&p),
                    move |s,opened,w,cx|{
                        s.txt_mut().prefs.options=options;
                    s.finish_txt_preset(preset, w, cx);
                        s.install_txt(opened,w,cx);
                    });
            }
        }
    }

    fn install_txt(&mut self,opened:Opened,w:&mut Window,cx:&mut Context<Self>) {
        let Opened{file,original,result,dirty,analysis,review}=opened;
        let docs = [
            cx.new(|cx| Manuscript::cleaner(original, true, false, self.automated, cx)),
            cx.new(|cx| Manuscript::cleaner(result, false, dirty, self.automated, cx)),
        ];
        for (side,entity) in docs.iter().enumerate() {
            cx.subscribe(entity,move |s,doc,event,cx|{
                if s.txt().doc(side).as_ref()==Some(&doc) {s.txt_event(side,event,cx);}
            }).detach();
        }
        let samples = std::array::from_fn(|_| cx.new(TextInput::read_only));
        let session=Session{file,docs,samples,changes:analysis.changes,count:analysis.count,protected:analysis.protected,
            review,manual:false,cursor:[0; 2],quote:false};
        let t=self.txt_mut();
        stop(&mut t.review);
        t.inspect=false;
        for f in &mut t.searches {f.invalidate();}
        t.error.clear();
        t.session=Some(session);
        self.store_txt_prefs(cx);
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn txt_options(&mut self,options:txt::Options,w:&mut Window,cx:&mut Context<Self>) {
        self.apply_txt_options(options, PresetAction::Keep, w, cx);
    }

    pub(super) fn apply_txt_options(&mut self, options: txt::Options, preset: PresetAction, w: &mut Window, cx: &mut Context<Self>) {
        if options == self.txt().prefs.options {
            self.finish_txt_preset(preset, w, cx);
        } else {
            self.request_txt(Request::Reanalyze(options, preset), w, cx);
        }
    }

    fn finish_txt_preset(&mut self, action: PresetAction, w: &mut Window, cx: &mut Context<Self>) {
        match action {
            PresetAction::Keep => return,
            PresetAction::Load => {}
            PresetAction::Reset => self.select_txt_preset(None, w, cx),
        }
        self.txt_mut().preset_status = None;
    }

    pub(super) fn save_txt(&mut self, from_button: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session)=&self.txt().session else {return;};
        let doc=session.docs[1].clone();
        if doc.read(cx).composing() {doc.update(cx,|m,cx|m.unmark_text(w,cx));}
        if !doc.read(cx).dirty() || self.work_busy() {return;}
        let file=session.file.clone();
        let backup=self.txt().backup;
        let text=doc.read(cx).text().clone();
        let revision=doc.read(cx).revision();
        if !self.work_output_allowed([&file.path].into_iter(),cx) {return;}
        let link=self.lib.shared.clone().unwrap();
        self.txt_mut().error.clear();
        self.txt_mut().searches[1].abort();
        self.run_job("UTF-8 BOM으로 저장하고 있습니다",w,cx,move|p|{
            p.mark("원본과 결과 검증",&filename(&file.path),0,1);
            let saved = crate::telemetry::Activity::start(crate::telemetry::Feature::Cleaner,Some(crate::telemetry::Format::Text))
                .result(file.save(&text,backup,&link,&p),p.stopped());
            ensure!(!p.stopped(), "작업을 중단했습니다.");
            Ok(saved)
        }, move |s, result: Result<txt::Saved>, w, cx| {
            // The disabled Save button is no longer a tab stop. Keep the
            // keyboard at its old position unless the editor invoked Save.
            if from_button { s.txt().after_save.focus(w, cx); }
            let saved = match result {
                Ok(saved) => saved,
                Err(error) => {
                    s.txt_mut().error = error.to_string();
                    cx.notify();
                    return;
                }
            };
            let t = s.txt_mut();
            let Some(session) = &mut t.session else { return; };
            t.prefs.remember(&saved.source.path);
            debug_assert!(saved.rotated.is_none() || saved.backup.is_some());
            let message = match saved.backup {
                Some(path) => interface::translated!("UTF-8로 저장했습니다. 원본 백업: {}", path.display()),
                None => interface::tr("UTF-8로 저장했습니다.").to_owned(),
            };
            session.file=saved.source;
            if doc.read(cx).revision()==revision {doc.update(cx,|m,_|m.mark_saved());}
            s.store_txt_prefs(cx);
            s.rescan(w,cx);
            s.message(message, cx);
            s.work_sound();
            cx.notify();
        });
    }

    pub(super) fn txt_insert(&mut self,value:&str,pair:Option<(char,char)>,w:&mut Window,cx:&mut Context<Self>) {
        let Some(doc)=self.txt().doc(1) else {return;};
        if self.menu==Menu::None {doc.focus_handle(cx).focus(w,cx);}
        doc.update(cx,|m,cx|{
            if let Some(pair)=pair {m.wrap(pair,false,w,cx);} else {m.insert(value,w,cx);}
        });
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn txt_history(&mut self,redo:bool,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(doc)=self.txt().doc(1) {
            doc.focus_handle(cx).focus(w,cx);
            doc.update(cx,|m,cx|m.history(redo,w,cx));
        }
    }
}

use super::*;

pub(super) fn safe_name(title:&str)->String {
    let s=title.trim().chars().take(60).map(|c|if c.is_control() || "\\/:*?\"<>|".contains(c) {'_'} else {c}).collect::<String>();
    if s.is_empty() {"새 책".into()} else {s}
}

impl Desk {
    pub(in crate::work::tools) fn writer_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.studio().body.read(cx).video_playing() {
            let active = self.in_studio() && self.studio().mode() == header::View::Edit && !self.recovery.failed;
            let visible = self.menu == Menu::None && !self.work_busy() && !self.pending;
            if !active || !self.studio().body.read(cx).update_video(visible, w) {
                self.studio().body.update(cx, |body, cx| { body.stop_video(); cx.notify(); });
                if active { self.video_unavailable(cx); }
            }
        }
        if self.studio().device.open { self.play_device_audio(w, cx); }
        if self.work.tools.current!=Tool::Writer || self.work_busy() {return;}
        let compact = self.width < 980.;
        let t = self.studio_mut();
        if t.session.is_none() && let Some(book) = t.records.first() {
            t.cover.update(&book.title, &book.author, w, cx);
        } else {
            t.cover.clear(w, cx);
        }
        t.press.invalidate_checks(t.session.as_ref());
        if let Some(panel) = t.left { t.last_left = panel; }
        if let Some(panel) = t.right { t.last_right = panel; }
        if compact && !t.compact {
            t.left = None;
            t.right = None;
        }
        t.compact = compact;
        if self.menu!=Menu::Writer || self.studio().dialog!=Dialog::Table(true) {self.studio_mut().matrix.layout=None;}
        if self.menu!=Menu::Writer {
            let t=self.studio_mut();
            if !t.leaving {t.exit=None;}
            t.target=None;
            t.blank=None;
            t.import=plain::Import::default();
        }
        if self.saving_catalog || self.pending || self.find.index.busy() {return;}
        if !self.studio().active() {
            if !self.studio().loaded {self.refresh_manuscripts(w,cx);}
            if let Some(index) = self.active_writer_record(w) && index < self.studio().records.len() {
                self.studio_mut().active_record = index;
            }
            return;
        }
        self.writer_sync(w,cx);
        if self.menu == Menu::Writer && self.studio().dialog == Dialog::Link { self.sync_link(w, cx); }
        if self.menu == Menu::Writer && self.studio().dialog == Dialog::Media { self.sync_media(cx); }
        if self.studio().selects.cursor.is_some() && (self.menu != Menu::Writer || !self.studio().selects.focused(w)) {
            self.studio_mut().selects.cursor = None;
        }
        self.sync_chapter_tools(w, cx);
        #[cfg(feature="visual-checks")]
        {
            let t=self.studio_mut();
            t.toolbar.state=(t.toolbar.active(w),t.body.focus_handle(cx).is_focused(w));
        }
        if self.source_tick(w,cx) {return;}
        self.device_tick(w,cx);
        self.chapter_tick(w,cx);
        self.voice_tick(w,cx);
        self.writer_inspect_tick(w,cx);
        let t=self.studio_mut();
        if let Some(s)=&t.session {t.illustration.sync(s,t.body.read(cx).range().start,w,cx);}
        if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Presets(_)) {self.studio_mut().presets.sync(w,cx);}
        if let Some(q)=self.studio_mut().quick.take() && self.menu==Menu::None {self.quick_format(q,w,cx);}
        self.writer_search_tick(w,cx);
        let t=self.studio_mut();
        let Some(s)=&t.session else {return;};
        if t.writing || s.composing {return;}
        if t.leaving && !s.work.pending() {self.writer_end(w,cx);return;}
        let Some(at)=t.due else {return;};
        let delay=at.saturating_duration_since(Instant::now());
        if !delay.is_zero() && !t.leaving {
            if t.timer {return;}
            t.timer=true;
            cx.spawn(async move |view,cx|{
                cx.background_executor().timer(delay).await;
                let _=view.update(cx,|s,cx|{s.studio_mut().timer=false;cx.notify();});
            }).detach();
            return;
        }
        t.writing=true;
        t.due=None;
        let mut work=s.work.clone();
        let store=self.writer_store();
        cx.spawn(async move|view,cx|{
            let result=cx.background_spawn(async move {store.persist(&mut work,&||false).map(|_|work)}).await;
            let _=view.update(cx,|s,cx|{
                let t=s.studio_mut();
                t.writing=false;
                if let Some(session)=&mut t.session {
                    match result {
                        Ok(done)=>{
                            session.work.accept_checkpoint(done);
                            t.error.clear();
                            if session.work.pending() && t.due.is_none() {t.due=Some(Instant::now());}
                        }
                        Err(e)=>{
                            t.error_hidden = false;
                            t.error=crate::interface::translated!("자동 복구 기록 실패 · {}", crate::interface::tr(&e.to_string()));
                            t.leaving=false;
                            t.due=None;
                            s.message("복구 기록을 남기지 못했습니다. 작업을 유지합니다. 프로젝트를 다른 이름으로 저장해 주세요.",cx);
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn writer_save(&mut self,save_as:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        if !self.studio().inspector.valid() {self.message("책 정보와 스타일에서 잘못된 입력을 수정하세요.",cx);return;}
        let Some(s)=&self.studio().session else {return;};
        if let Some(path)=&s.work.saved_path && !save_as && s.work.saved_hash.is_some() {
            self.writer_target(path.clone(),false,w,cx);
            return;
        }
        if self.automated {return;}
        let home=s.work.saved_path.as_deref().and_then(Path::parent).map(Path::to_path_buf)
            .or_else(std::env::home_dir).unwrap_or_else(std::env::temp_dir);
        let name=safe_name(s.project().meta("title"));
        let owner=s.work.id.clone();
        self.writer_output_path(home, format!("{name}.bmepub"), w, cx, move |s, mut path, w, cx| {
            if intake::ext(&path) != "bmepub" { path.as_mut_os_string().push(".bmepub"); }
            if s.studio().session.as_ref().is_some_and(|x| x.work.id == owner) {
                s.writer_target(path, true, w, cx);
            }
        });
    }

    pub(super) fn writer_target(&mut self,path:PathBuf,explicit:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated && !self.work_output_allowed([&path].into_iter(),cx) {return;}
        let Some(s)=&self.studio().session else {return;};
        let saved=if s.work.saved_path.as_deref()==Some(&path) {s.work.saved_hash.clone()} else {None};
        self.run_writer_job(WriterTask::Output, w, cx, move|p|{
            let target=Target::read(&path,&||p.stopped())?;
            if let Some(expected)=saved {
                ensure!(target.hash.as_ref()==Some(&expected),"저장 후 파일이 달라졌습니다. 다른 이름으로 저장하세요.");
            } else {ensure!(explicit,"다른 이름으로 저장하세요.");}
            Ok(target)
        },move|s,target,w,cx|{
            if explicit && target.stamp.is_some() {
                s.studio_mut().target=Some(target);
                s.writer_prompt(Dialog::Overwrite,w,cx);
            } else {s.write_manuscript(target,w,cx);}
        });
    }

    pub(super) fn write_manuscript(&mut self,target:Target,w:&mut Window,cx:&mut Context<Self>) {
        let Some(s)=&self.studio().session else {return;};
        let book=s.work.book.clone();
        let revision=book.project.revision;
        self.run_writer_job(WriterTask::Output, w, cx, move|p|{
            let hash=crate::telemetry::Activity::start(crate::telemetry::Feature::Save,None)
                .result(book.save(&target,&p),p.stopped())?;
            Ok((target.path,hash))
        },move|s,(path,hash),_,cx|{
            let t=s.studio_mut();
            if let Some(session)=&mut t.session {
                session.work.saved(path,hash);
                session.work.saved_revision=revision as i64;
                t.due=Some(Instant::now());
                t.status="프로젝트를 저장했습니다.".into();
                s.work_sound();
            }
            cx.notify();
        });
    }
}

use super::*;

pub fn supported(path: &std::path::Path) -> bool {
    reader::kind(path).is_some() || audio::supports(path)
}

enum Prepared {
    Reader(Box<reader::Opened>),
    Audio(Box<audio::Prepared>),
    External{shared:bool,recorded:bool},
}

mod history;
pub(crate) use history::{History, CONFIRM};

impl Desk {
    pub fn preview_annotations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.importing_notes {
            self.message("이미 주석을 확인하고 있습니다.", cx);
            return;
        }
        self.importing_notes = true;
        self.annotation_batch = None;
        self.pop(Menu::ImportNotes, window, cx);
        let generation = self.generation;
        let task = cx.background_spawn(async move { reader::legacy::scan() });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation { return; }
                s.importing_notes = false;
                if s.menu != Menu::ImportNotes { return; }
                match result {
                    Ok(records) => s.annotation_batch = Some(records.for_library(&s.lib)),
                    Err(error) => {
                        s.menu = Menu::None;
                        s.message(error.to_string(), cx);
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn import_annotations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(batch) = self.annotation_batch.take() else { return };
        self.importing_notes = true;
        let generation = self.generation;
        let task = cx.background_spawn(async move { batch.save() });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.generation != generation { return; }
                s.importing_notes = false;
                match result {
                    Ok(stats) => {
                        if reader::storage::refresh(&mut s.lib).is_err() {
                            s.message("저장 후 주석을 표시할 수 없습니다. 서재를 새로 고쳐 주세요.", cx);
                            return;
                        }
                        s.notebook.invalidate();
                        s.go(Route::Notes, w, cx);
                        s.message(crate::interface::translated!("새 주석 {}개를 추가했습니다.", stats.inserted), cx);
                    }
                    Err(error) => s.message(error.to_string(), cx),
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn read(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.read_from(id,None,false,w,cx);
    }

    pub(crate) fn read_internal(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>){
        self.read_from(id,None,true,w,cx);
    }

    pub fn read_note(&mut self, ix: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some((id, note)) = self.lib.notes.get(ix) else { return };
        if self.lib.local {
            self.read_from(*id,Some(note.clone()),true,w,cx);
        } else {
            self.pop(Menu::Note(ix), w, cx);
        }
    }

    fn read_from(&mut self, id: usize, note: Option<library::Note>, internal: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.lib.path(id).filter(|p| supported(p)) else {
            self.pop(Menu::Book(id), w, cx);
            return;
        };
        let folder = &self.lib.folders[self.lib.books[id].folder];
        let queue = folder.direct.iter().filter_map(|&i| {
            let file = self.lib.books[i].file.as_deref()?;
            supported(file).then(|| folder.path.join(file))
        }).collect();
        self.open_at(path,queue,note,internal,w,cx);
    }

    pub fn pick_book(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("책 열기".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await && let Some(path) = paths.first() {
                let _ = view.update_in(cx, |s, w, cx| s.open_file(path.clone(), vec![], w, cx));
            }
        }).detach();
    }

    pub fn open_file(&mut self, path: PathBuf, queue: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        self.open_at(path,queue,None,false,w,cx);
    }

    pub(crate) fn open_internal_file(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        self.open_at(path, vec![], None, true, w, cx);
    }

    fn open_at(&mut self, path: PathBuf, queue: Vec<PathBuf>, note: Option<library::Note>, internal: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        if audio::supports(&path) && self.audio.is_some() {
            if self.mini_visible() && self.audio.as_ref().is_some_and(|a| snapshot::key(a.path()) == snapshot::key(&path)) {
                if let Err(e) = self.show_audio_window(w,cx) { self.message(e.to_string(),cx); }
                return;
            }
            self.select_track(path,false,cx);
            return;
        }
        let external=if internal {None}else{self.external_viewer(&path)};
        let dispatch=external.is_some();
        let event=(!dispatch).then(||crate::telemetry::Activity::start(crate::telemetry::Feature::Viewer,
            Some(crate::telemetry::Format::book(&path))));
        if dispatch && (self.saving_catalog || self.pending) {
            self.message("서재 작업이 끝난 뒤 다시 열어 주세요.",cx);
            return;
        }
        if dispatch {self.saving_catalog=true;}
        let already_open=reader::open_path(cx).is_some_and(|p|snapshot::key(&p)==snapshot::key(&path));
        let simulate=self.automated;
        let snapshot = self.lib.snapshot.as_ref().map(|s| s.root.clone());
        let shared = self.lib.shared.clone();
        let request=self.open_request.begin();
        self.preparing_book=true;
        let background=request.clone();
        let loading=request.clone();
        let candidate = self.lib.checked.as_ref().and_then(|r| r.candidate(self.lib.lookup(&path)?));
        let file = cx.background_spawn(async move {
            if let Some(viewer)=external && let Some(book)=launch::viewer::open(&viewer,&path,simulate)? {
                let tracked=shared.is_some() && !already_open;
                let recorded=already_open || shared.as_ref().is_none_or(|db|db.record_external_open(&book).is_ok());
                return Ok(Prepared::External{shared:tracked,recorded});
            }
            if audio::supports(&path) {
                audio::prepare(path, queue, snapshot, shared).map(|a| Prepared::Audio(Box::new(a)))
            } else {
                reader::prepare(path, queue, snapshot, shared,&background).and_then(|mut book| {
                    if let Some(note) = note { book.go_to_note(&note)?; }
                    Ok(Prepared::Reader(Box::new(book)))
                })
            }
        });
        cx.spawn_in(w, async move |view, cx| {
            cx.background_executor().timer(Duration::from_millis(550)).await;
            let _ = view.update(cx, |s, cx| {
                if !dispatch && !loading.cancelled() {
                    s.opening_book = true;
                    cx.notify();
                }
            });
        }).detach();
        cx.spawn_in(w, async move |view, cx| {
            let result = file.await;
            let _ = view.update_in(cx, |s, w, cx| {
                if dispatch {s.saving_catalog=false;cx.notify();}
                if request.cancelled() {
                    if let Some(event)=event {event.end(crate::telemetry::Outcome::Cancelled,None);}
                    return;
                }
                s.open_request.cancel();
                s.preparing_book=false;
                s.opening_book = false;
                let result=result.and_then(|session| match session {
                    Prepared::Reader(book) => reader::show(*book, s.automated, cx).map(|()| s.track_reader(w, cx)),
                    Prepared::Audio(audio) => s.start_audio(*audio, w, cx),
                    Prepared::External{shared,recorded}=>{
                        let notice=interface::tr("외부 뷰어에서 열었습니다.");
                        if !recorded {s.message(interface::tr("외부 뷰어로 열었지만 읽기 기록은 저장하지 못했습니다.").to_owned(),cx);}
                        else if shared {s.progress_changed(false,notice.to_owned(),w,cx);}
                        else {s.message(notice.to_owned(),cx);}
                        Ok(())
                    }
                });
                match if let Some(event)=event{event.result(result,false)}else{result} {
                    Ok(()) => {},
                    Err(err) => {
                        if s.automated && !dispatch {
                            println!("BM {{\"stage\":\"failed\",\"step\":\"open\"}}");
                        }
                        if candidate.is_some() && err.downcast_ref::<std::io::Error>()
                            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
                            s.message("등록 경로에 파일이 없습니다. 책을 우클릭해 다른 서재의 일치 후보를 확인하세요.", cx);
                        } else {
                            s.message(interface::tr(&err.to_string()).to_owned(), cx);
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn track_reader(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut version = reader::version();
        if self.tracking_reader || self.automated {
            return;
        }
        self.tracking_reader = true;
        cx.spawn_in(w, async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(400)).await;
                if version == reader::version() && reader::active() {
                    continue;
                }
                let keep = view.update_in(cx, |s, w, cx| {
                    // Defer the catalog update until the desk regains focus or
                    // the reader closes. Never scan the library during a turn.
                    if reader::active() && !w.is_window_active() {
                        return true;
                    }
                    version = reader::version();
                    if reader::storage::refresh(&mut s.lib).is_err() {
                        s.message("독서 기록을 반영할 수 없습니다.", cx);
                    }
                    s.hero = 0;
                    s.notebook.invalidate();
                    if matches!(s.menu, Menu::Note(_) | Menu::DeleteNote(_)) { s.menu = Menu::None; }
                    s.tracking_reader = reader::active();
                    if matches!(s.browser.route, Route::Recent | Route::Reading | Route::Finished | Route::Notes) {
                        s.refresh(w, cx);
                    }
                    cx.notify();
                    s.tracking_reader
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        }).detach();
    }
}

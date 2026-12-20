use super::*;

pub fn supported(path: &std::path::Path) -> bool {
    reader::kind(path).is_some() || audio::supports(path)
}

enum Prepared {
    Reader(Box<reader::Opened>),
    Audio(Box<audio::Prepared>),
}

impl Desk {
    pub fn read(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.lib.path(id).filter(|p| supported(p)) else {
            self.pop(Menu::Book(id), w, cx);
            return;
        };
        let folder = &self.lib.folders[self.lib.books[id].folder];
        let queue = folder.direct.iter().filter_map(|&i| {
            let file = self.lib.books[i].file.as_deref()?;
            supported(file).then(|| folder.path.join(file))
        }).collect();
        self.open_file(path, queue, w, cx);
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
        self.menu = Menu::None;
        let snapshot = self.lib.snapshot.as_ref().map(|s| s.root.clone());
        self.open_request += 1;
        let request = self.open_request;
        let file = cx.background_spawn(async move {
            if audio::supports(&path) {
                audio::prepare(path, queue, snapshot).map(|a| Prepared::Audio(Box::new(a)))
            } else {
                reader::prepare(path, queue, snapshot).map(|s| Prepared::Reader(Box::new(s)))
            }
        });
        cx.spawn_in(w, async move |view, cx| {
            cx.background_executor().timer(Duration::from_millis(550)).await;
            let _ = view.update(cx, |s, cx| {
                if s.open_request == request {
                    s.opening_book = true;
                    cx.notify();
                }
            });
        }).detach();
        cx.spawn_in(w, async move |view, cx| {
            let result = file.await;
            let _ = view.update_in(cx, |s, w, cx| {
                if request != s.open_request {
                    return;
                }
                s.open_request += 1;
                s.opening_book = false;
                match result.and_then(|session| match session {
                    Prepared::Reader(book) => reader::show(*book, s.automated, cx).map(|()| s.track_reader(w, cx)),
                    Prepared::Audio(audio) => s.start_audio(*audio, w, cx),
                }) {
                    Ok(()) => {},
                    Err(err) => {
                        if s.automated {
                            println!("BM {{\"stage\":\"failed\",\"step\":\"open\"}}");
                        }
                        s.message(err.to_string(), cx);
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
                    if reader::storage::apply(&mut s.lib).is_err() {
                        s.message("독서 기록을 반영할 수 없습니다.", cx);
                    }
                    s.hero = 0;
                    s.quote = 0;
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

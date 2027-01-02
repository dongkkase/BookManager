//! A job owns the window lock until the worker has returned, including after cancellation.
use super::*;
use crate::import::Identity;
use std::sync::Mutex;

mod rail;
mod tags;
mod view;
pub(super) use tags::{TagJob, TagProgress};
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Clone, Copy)]
pub(crate) enum FileJob {
    Named(&'static str),
    LoadQueue(Tab),
    SaveCovers(usize),
}

impl From<&'static str> for FileJob {
    fn from(title: &'static str) -> Self { Self::Named(title) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WriterTask {
    Output,
    Preview,
    Check,
}

impl WriterTask {
    fn caption(self) -> &'static str {
        let labels = match self {
            Self::Preview => ["북매니저 뷰어 미리보기 준비 중…", "Preparing BookManager viewer preview…", "BookManagerビューアーのプレビューを準備中…"],
            _ => ["처리 중…", "Working…", "処理中…"],
        };
        labels[interface::current()]
    }
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum Scan {
    Searching { searched: usize, seconds: u64 },
    Indexing,
    Metadata,
}

#[derive(Clone, PartialEq, Eq)]
struct LibraryMove {
    name: Arc<str>,
    count: usize,
    copied: usize,
}

#[derive(Default,Clone,PartialEq,Eq)]
struct Notice {
    scan:Option<Scan>,
    movement: Option<LibraryMove>,
    archive_index: Option<usize>,
    mode: rail::Mode,
    phase:String,
    current:String,
    done:usize,
    total:usize,
    stopped:bool,
    finishing:bool,
    bytes:bool,
}

impl Notice {
    fn fraction(&self)->Option<f32>{
        if let Some(target) = &self.movement {
            let part = self.done.min(self.total) as f32 / self.total.max(1) as f32;
            return Some(match self.phase.as_str() {
                "변경 전 확인" => 0.08 + 0.04 * part,
                "다른 디스크로 복사" | "복사 내용 확인" => {
                    // Each cross-volume file is written and read back before the paths change.
                    let verified = if self.phase == "복사 내용 확인" { 1. } else { 0. };
                    let files = target.copied as f32 + (verified + part) * 0.5;
                    0.12 + 0.13 * (files / target.count.max(1) as f32).min(1.)
                }
                "연결된 기록 확인" | "기존 이름 보관" => 0.25,
                "새 경로 적용" => 0.25 + 0.45 * part,
                "이력 및 서재 저장" => 0.78,
                "목록 갱신 중..." => 0.94,
                _ => 0.02,
            });
        }
        (self.total > 0 && self.scan != Some(Scan::Indexing)).then(|| {
            let fraction = self.done.min(self.total) as f32 / self.total as f32;
            // Finishing the last archive still leaves file installation and the catalog commit.
            if self.archive_index.is_some() { fraction.min(0.99) } else { fraction }
        })
    }
}

type RestoredArchives = HashMap<PathBuf, (Identity, Identity)>;

#[derive(Clone,Default)]
pub(crate) struct Progress {
    notice:Arc<Mutex<Notice>>,
    cancelled:Arc<AtomicBool>,
    feed:Option<Arc<Mutex<rail::Rail>>>,
    start:Option<Instant>,
    restored: Arc<Mutex<RestoredArchives>>,
}

impl Progress {
    pub(crate) const MOVE_COVERS: usize = rail::PICTURES;

    pub(crate) fn for_window(reduced:bool)->Self{
        Self{feed:(!reduced).then(Default::default),start:Some(Instant::now()),..Default::default()}
    }

    fn elapsed(&self)->Duration{self.start.map_or(Duration::ZERO,|t|t.elapsed())}

    #[cfg(test)]
    pub(crate) fn first_cover(&self)->Option<Arc<Vec<u8>>>{
        let feed=self.feed.as_ref()?;
        let (phase,cards)=feed.lock().ok()?.visible(self.elapsed());
        assert_eq!(phase,rail::Mode::Metadata);
        cards.into_iter().find_map(|item| match item.image {
            Some(rail::Thumbnail::Encoded(bytes)) => Some(bytes),
            _ => None,
        })
    }

    // Finishing one cover must not finish the batch or turn an ordinary
    // file operation into a library slide show.
    pub(in crate::work) fn file_progress(&self)->Self{
        Self{restored:self.restored.clone(),..Default::default()}
    }

    pub(crate) fn restored_archive(&self, path: &Path, before: &Identity, after: Identity) {
        self.restored.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_owned(), (before.clone(), after));
    }

    fn update_restored_archives(&self, queues: &mut [Queue]) {
        let restored = std::mem::take(&mut *self.restored.lock().unwrap_or_else(|e| e.into_inner()));
        if restored.is_empty() { return; }
        for file in queues.iter_mut().flat_map(|q| &mut q.files) {
            if let Some((before, after)) = restored.get(&file.path) && &file.stamp == before {
                file.stamp = after.clone();
            }
        }
    }

    fn snapshot(&self)->Notice{self.notice.lock().unwrap_or_else(|e|e.into_inner()).clone()}

    pub(crate) fn library_stage(&self,metadata:bool){
        self.slide_stage(if metadata { rail::Mode::Metadata } else { rail::Mode::Index });
    }

    fn slide_stage(&self, mode: rail::Mode) {
        if let Some(feed) = &self.feed {
            feed.lock().unwrap_or_else(|e| e.into_inner()).begin(mode);
        } else {
            self.notice.lock().unwrap_or_else(|e| e.into_inner()).mode = mode;
        }
    }

    pub(crate) fn needs_library_sample(&self) -> bool {
        self.feed.as_ref().is_some_and(|feed| !self.stopped()
            && feed.lock().unwrap_or_else(|e| e.into_inner()).needs_sample())
    }

    pub(crate) fn previews_enabled(&self) -> bool {
        !self.stopped() && self.feed.as_ref().is_some_and(|feed|
            feed.lock().unwrap_or_else(|e| e.into_inner()).enabled())
    }

    pub(crate) fn preview(&self, path: &Path, thumb: Option<Vec<u8>>) {
        if let Some(feed) = &self.feed && self.previews_enabled() {
            // A large PNG or WebP thumbnail need not become a blank card. Do
            // the conversion on the producer, never while holding the rail lock.
            let thumb = thumb.and_then(|bytes| {
                if bytes.len() <= rail::BYTE_LIMIT { return Some(bytes); }
                if bytes.len() > 8 << 20 { return None; }
                art::thumbnail_jpeg(&art::decode_cover(bytes, false)?, 72)
            });
            feed.lock().unwrap_or_else(|e| e.into_inner()).push(path, thumb, self.elapsed());
        }
    }

    pub(crate) fn searching(&self, path: &Path, searched: usize, found: usize) {
        let scan = Scan::Searching { searched, seconds: self.elapsed().as_secs() };
        self.report(Some(scan), "", &path.to_string_lossy(), found, 0);
    }

    pub(crate) fn indexing(&self, path: &str, done: usize, total: usize) {
        self.report(Some(Scan::Indexing), "", path, done, total);
    }

    pub(crate) fn optimizing(&self, path: &str, done: usize, total: usize) {
        self.report(Some(Scan::Metadata), "", path, done, total);
    }

    pub fn mark(&self,phase:&str,current:&str,done:usize,total:usize) {
        self.report(None, phase, current, done, total);
    }

    pub(crate) fn library_move(&self, name: String, count: usize) {
        self.slide_stage(rail::Mode::Move);
        let mut state = self.notice.lock().unwrap_or_else(|e| e.into_inner());
        state.movement = Some(LibraryMove { name: name.into(), count, copied: 0 });
    }

    pub(crate) fn move_preview(&self, book: &Path, image: Option<art::Picture>) -> bool {
        let Some(feed) = &self.feed else { return false; };
        if self.stopped() { return false; }
        let image = image.and_then(art::slide_picture);
        feed.lock().unwrap_or_else(|e| e.into_inner()).moving(book, image, self.elapsed())
    }

    pub(crate) fn cached_preview(&self, book: &Path, cached: Option<&Path>) {
        if !self.needs_library_sample() { return; }
        let image = cached.and_then(|path| {
            use std::io::Read;
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_file() || meta.len() > 8 << 20 { return None; }
            let mut bytes = Vec::with_capacity(meta.len() as usize);
            std::fs::File::open(path).ok()?.take(meta.len() + 1).read_to_end(&mut bytes).ok()?;
            Some(bytes)
        });
        self.preview(book, image);
    }

    pub(crate) fn move_copy(&self, copied: usize) {
        let mut state = self.notice.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(target) = &mut state.movement {
            target.copied = copied;
            state.phase = "다른 디스크로 복사".into();
            state.done = 0;
        }
    }

    // A parallel batch can finish a different archive from the one it started last.
    // Keep the input position separate from the completed count on the meter.
    pub(crate) fn archive_file(&self, current: &str, index: usize, total: usize, completed: bool) {
        let mut state = self.notice.lock().unwrap_or_else(|e| e.into_inner());
        if state.archive_index.is_none() {
            state.phase.clear();
            state.done = 0;
        }
        state.archive_index = Some(index + 1);
        state.current.clear();
        state.current.extend(current.chars().take(256));
        state.done += usize::from(completed);
        state.total = total;
    }

    pub(super) fn archive_saving(&self) {
        let mut state = self.notice.lock().unwrap_or_else(|e| e.into_inner());
        state.phase = "저장 중…".into();
        state.current.clear();
    }

    fn report(&self, scan: Option<Scan>, phase: &str, current: &str, done: usize, total: usize) {
        let mut state=self.notice.lock().unwrap_or_else(|e|e.into_inner());
        // Per-volume and image progress must not replace the archive being processed.
        if state.archive_index.is_some() && scan.is_none() && !state.finishing {
            return;
        }
        state.archive_index = None;
        state.scan=scan;
        state.bytes=false;
        state.phase.clear();
        state.phase.push_str(phase);
        state.current.clear();
        if scan.is_some() {
            state.current.push_str(current);
        } else {
            state.current.extend(current.chars().take(256));
        }
        state.done=done;
        state.total=total;
    }

    pub(super) fn download(&self,received:usize,total:usize) {
        let mut state=self.notice.lock().unwrap_or_else(|e|e.into_inner());
        state.scan = None;
        state.phase="업데이트 다운로드".into();
        state.current=format!("{:.1} / {:.1} MiB",received as f64/1048576.,total as f64/1048576.);
        state.bytes=true;
        state.done=received;
        state.total=total;
    }

    pub(super) fn flag(&self)->&AtomicBool {&self.cancelled}

    pub fn stopped(&self)->bool {self.cancelled.load(Ordering::Acquire)}

    pub fn cancel(&self) {
        let mut state=self.notice.lock().unwrap_or_else(|e|e.into_inner());
        if !state.finishing && !state.stopped {
            state.stopped=true;
            self.cancelled.store(true,Ordering::Release);
        }
    }

    pub fn finish(&self)->bool {
        let mut state=self.notice.lock().unwrap_or_else(|e|e.into_inner());
        if state.stopped {return false;}
        state.finishing=true;
        true
    }
}

pub struct Job {
    pub(super) accepts_more:bool,
    panel:Entity<view::Panel>,
    signal:Progress,
    previous:Option<FocusHandle>,
    tab:Tab,
}

impl Drop for Job {
    fn drop(&mut self) {self.signal.cancel();}
}

impl Desk {
    pub(crate) fn work_busy(&self)->bool {self.work.job.is_some()}

    pub(crate) fn stop_work(&self) {
        if let Some(job)=&self.work.job {job.signal.cancel();}
    }

    pub(crate) fn job_keys(&mut self,event:&KeyDownEvent,_:&mut Window,cx:&mut Context<Self>){
        let Some(job)=&self.work.job else{return;};
        if self.exit.active(){return;}
        cx.stop_propagation();
        if event.prefer_character_input || event.is_held{return;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        if mods.platform || mods.control || mods.alt{return;}
        job.panel.update(cx,|panel,cx|{
            let state=job.signal.snapshot();
            if panel.preparing_install() {
                panel.show_dialog_focus(cx);
                return;
            }
            if state.stopped || state.finishing{return;}
            match key{
                "tab" => panel.tab(cx),
                "space"|"enter" if panel.focused=>panel.cancel(cx),
                _ if panel.focused => panel.show_dialog_focus(cx),
                _=>{}
            }
        });
    }

    pub(crate) fn run_job<T:Send+'static>(&mut self,task:impl Into<FileJob>,w:&mut Window,cx:&mut Context<Self>,
        operation:impl FnOnce(Progress)->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
        let task = task.into();
        // Cover writes can only stop between files. Queue analysis stays cancellable.
        let cancellable = !matches!(task, FileJob::SaveCovers(0 | 1));
        self.start_job(view::Kind::Files(task),w,cx,cancellable,operation,done);
    }

    pub(in crate::work) fn run_atomic<T:Send+'static>(&mut self,title:&'static str,w:&mut Window,cx:&mut Context<Self>,
        operation:impl FnOnce()->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
        self.start_job(view::Kind::Files(title.into()),w,cx,false,move |_|operation(),done);
    }

    pub(crate) fn run_update_job<T: Send + 'static>(&mut self, version: String, w: &mut Window, cx: &mut Context<Self>,
        operation: impl FnOnce(Progress) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Desk, T, &mut Window, &mut Context<Self>) + 'static) {
        let dialog = releases::UpdateDialog { c: self.c, version: Some(version) };
        self.start_job(view::Kind::Update(dialog), w, cx, true, operation, done);
    }

    pub(super) fn run_writer_job<T: Send + 'static>(&mut self, task: WriterTask, w: &mut Window, cx: &mut Context<Self>,
        operation: impl FnOnce(Progress) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Desk, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let kind = view::Kind::Writer(task, self.footer_height());
        self.start_job(kind, w, cx, true, operation, done);
    }

    pub(super) fn writer_output_path(&mut self, home: PathBuf, name: String, w: &mut Window, cx: &mut Context<Self>,
        done: impl FnOnce(&mut Desk, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let kind = view::Kind::Writer(WriterTask::Output, self.footer_height());
        self.drive_job(kind, w, cx, true, move |progress, cx| {
            let choice = cx.prompt_for_new_path(&home, Some(&name));
            cx.spawn(async move |_, _| {
                let choice = choice.await?;
                if progress.stopped() { return Ok(None); }
                choice
            })
        }, Self::on_success(move |desk, path, w, cx| {
            if let Some(path) = path { done(desk, path, w, cx); }
        }));
    }

    fn start_job<T:Send+'static>(&mut self,kind:view::Kind,w:&mut Window,cx:&mut Context<Self>,cancellable:bool,
        operation:impl FnOnce(Progress)->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
        self.drive_job(kind, w, cx, cancellable, Self::worker(operation), Self::on_success(done));
    }

    pub(super) fn run_reported_job<T: Send + 'static>(&mut self, title: &'static str, w: &mut Window, cx: &mut Context<Self>,
        operation: impl FnOnce(Progress) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Desk, anyhow::Result<T>, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.drive_job(view::Kind::Files(title.into()), w, cx, true, Self::worker(operation), done);
    }

    fn on_success<T>(done: impl FnOnce(&mut Desk, T, &mut Window, &mut Context<Self>))
        -> impl FnOnce(&mut Desk, anyhow::Result<T>, bool, &mut Window, &mut Context<Self>) {
        move |desk, result, cancelled, w, cx| match result {
            Ok(value) => done(desk, value, w, cx),
            Err(_) if cancelled => desk.message("작업을 중단했습니다.", cx),
            Err(err) => desk.message(err.to_string(), cx),
        }
    }

    fn worker<T: Send + 'static>(operation: impl FnOnce(Progress) -> anyhow::Result<T> + Send + 'static)
        -> impl FnOnce(Progress, &mut Context<Self>) -> gpui::Task<anyhow::Result<T>> {
        move |signal, cx| {
            let language=crate::interface::current();
            cx.background_spawn(async move {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(||crate::interface::with_language(language,||operation(signal))))
                    .unwrap_or_else(|_|{
                        crate::telemetry::fault(crate::telemetry::Area::Main,crate::telemetry::Fault::Worker,None);
                        Err(anyhow::anyhow!("작업을 완료하지 못했습니다. 파일 상태를 확인하세요."))
                    })
            })
        }
    }

    // Native save panels await the platform response without occupying a worker thread.
    fn drive_job<T: Send + 'static>(&mut self, kind: view::Kind, w: &mut Window, cx: &mut Context<Self>, cancellable: bool,
        begin: impl FnOnce(Progress, &mut Context<Self>) -> gpui::Task<anyhow::Result<T>>,
        done: impl FnOnce(&mut Desk, anyhow::Result<T>, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.exit.draining() || self.work_busy() || self.saving_catalog || self.pending || self.find.index.busy() {
            self.message("진행 중인 작업이 끝난 뒤 다시 시도하세요.",cx);
            return;
        }
        // The task dismisses the menu. Its focus handles belong to the old
        // dispatch tree and must not be restored after the catalog reload.
        let previous=if self.menu==Menu::None {w.focused(cx)} else {None};
        self.cancel_lift(w,cx);
        self.focus.focus(w,cx);
        self.menu=Menu::None;
        self.drag=None;
        self.status=None;
        let signal=Progress::for_window(cx.global::<settings::Motion>().reduced(cx));
        if !cancellable{signal.finish();}
        let placeholder = if matches!(kind, view::Kind::Files(_) | view::Kind::Tags(_)) && signal.feed.is_some() {
            self.placeholders.update(self.c, w, cx);
            self.placeholders.picture(false)
        } else { None };
        let panel=cx.new(|cx|view::Panel::new(kind,signal.clone(),self.c,placeholder,w,cx));
        self.work.job=Some(Job {panel,accepts_more:false,signal:signal.clone(),previous,tab:self.work.tab});
        let marker=signal.cancelled.clone();
        let worker = begin(signal, cx);
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                let Some(mut job)=s.work.job.take_if(|j|Arc::ptr_eq(&marker,&j.signal.cancelled)) else{return;};
                let cancelled=job.signal.stopped();
                job.signal.update_restored_archives(&mut s.work.queues);
                job.panel.update(cx,|p,cx|p.close(w,cx));
                let previous=job.previous.take();
                let tab=job.tab;
                drop(job);
                done(s, result, cancelled, w, cx);
                if let Some(next)=&mut s.work.job {
                    next.previous=previous;
                    next.tab=tab;
                }else if let Some(previous)=previous && s.menu==Menu::None && s.work.tab==tab
                    && !s.exit.active() && s.focus.is_focused(w){
                    // The callback may retire the focused input or open another
                    // task. Inspect the next dispatch tree before restoring.
                    let view=cx.weak_entity();
                    w.on_next_frame(move|w,cx|{
                        let _=view.update(cx,|s,cx|{
                            if s.menu==Menu::None && s.work.tab==tab && !s.work_busy() && !s.exit.active()
                                && s.focus.is_focused(w) && previous.is_rendered(w){
                                previous.focus(w,cx);
                            }
                        });
                    });
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn preparing_update(&self, cx: &App) -> bool {
        self.work.job.as_ref().is_some_and(|job| job.panel.read(cx).preparing_install())
    }

    pub(crate) fn job_footer(&self, cx: &App) -> Option<(String, f32)> {
        self.work.job.as_ref()?.panel.read(cx).footer()
    }

    pub fn job_overlay(&self)->Option<impl IntoElement+use<>> {
        self.work.job.as_ref().map(|job|job.panel.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::Progress;

    #[test]
    fn adding_files_keeps_the_working_animation_in_all_queues() -> anyhow::Result<()> {
        use crate::work::{Tab, intake};
        use std::io::Write;
        let dir = tempfile::tempdir()?;
        let path = dir.path().canonicalize()?.join("모험.cbz");
        let mut archive = zip::ZipWriter::new(std::fs::File::create(&path)?);
        archive.start_file("Page/01.png", zip::write::SimpleFileOptions::default())?;
        archive.write_all(include_bytes!("../../assets/app.png"))?;
        archive.finish()?;
        for tab in [Tab::Organizer, Tab::Renamer, Tab::Metadata, Tab::Tools] {
            let signal = Progress::for_window(false);
            let batch = intake::collect(tab, vec![path.clone()], Default::default(), signal.clone(), 1, None)?;
            assert_eq!(batch.items.len(), 1);
            let mut rail = signal.feed.as_ref().unwrap().lock().unwrap();
            assert!(rail.visible(std::time::Duration::from_secs(5)).1.is_empty());
        }
        Ok(())
    }

    #[test]
    fn catalog_lookup_counts_each_input_once_across_chunks_and_rejected_files() -> anyhow::Result<()> {
        use crate::work::{Tab, intake};
        let dir = tempfile::tempdir()?;
        let base = dir.path().canonicalize()?;
        let paths = ["01.txt", "손상.cbz", "03.txt", "04.txt", "05.txt"].map(|name| base.join(name));
        for (i, path) in paths.iter().enumerate() {
            std::fs::write(path, format!("원고 {i}"))?;
        }
        for tab in [Tab::Metadata, Tab::Tools] {
            let signal = Progress::default();
            let batch = intake::collect(tab, paths.to_vec(), Default::default(), signal.clone(), 2, None)?;
            assert_eq!(batch.items.len(), 4);
            assert!(batch.items.iter().all(|source| source.meta.is_some()));
            assert_eq!(batch.omitted.len(), 1);
            assert_eq!(batch.omitted[0].0, paths[1]);
            let end = signal.snapshot();
            assert_eq!((end.done, end.total, end.current.as_str()), (5, 5, "05.txt"));
            assert!(end.finishing);
        }
        Ok(())
    }

    #[test]
    fn moving_uses_shelf_pixels_without_reencoding_and_filters_other_jobs() {
        use super::rail::{Mode, Thumbnail};
        use std::{path::Path, sync::Arc, time::Duration};
        let file = Path::new("한 권.cbz");
        let picture = crate::art::texture(image::RgbaImage::from_pixel(500, 751, image::Rgba([1, 2, 3, 255])));
        let progress = Progress::for_window(false);
        progress.move_preview(file, Some(picture.clone()));
        progress.preview(file, Some(vec![1]));
        let feed = progress.feed.as_ref().unwrap();
        assert!(feed.lock().unwrap().visible(Duration::ZERO).1.is_empty());
        progress.library_move("서재".into(), 1);
        progress.move_preview(file, Some(picture.clone()));
        let (mode, cards) = feed.lock().unwrap().visible(Duration::ZERO);
        assert_eq!(mode, Mode::Move);
        let Some(Thumbnail::Ready(moved)) = &cards[0].image else { panic!("missing move preview"); };
        assert!(Arc::ptr_eq(moved, &picture));
        let tall = crate::art::texture(image::RgbaImage::new(500, 1800));
        let bounded = crate::art::slide_picture(tall).unwrap();
        assert_eq!((bounded.size(0).width.0, bounded.size(0).height.0), (200, 720));
        assert!(!progress.file_progress().previews_enabled());

        let reduced = Progress::for_window(true);
        reduced.library_move("서재".into(), 1);
        assert!(!reduced.previews_enabled());
        progress.cancel();
        assert!(!progress.previews_enabled());
    }

    #[test]
    fn large_preview_is_downsized_outside_the_queue() -> anyhow::Result<()> {
        use super::rail;
        let file = std::path::Path::new("커버.cbz");
        let progress = Progress::for_window(false);
        progress.library_stage(true);
        let raw = std::fs::read("assets/books.png")?;
        assert!(raw.len() > rail::BYTE_LIMIT);
        progress.preview(file, Some(raw));
        let encoded = progress.first_cover().expect("large cover");
        assert!(encoded.len() <= rail::BYTE_LIMIT);
        let image = image::load_from_memory(&encoded)?;
        assert!(image.width() <= 360 && image.height() <= 540);
        Ok(())
    }

    #[test]
    fn cancellation_cannot_cross_the_commit_boundary() {
        let before=Progress::default();
        before.cancel();
        assert!(before.stopped() && !before.finish());
        let after=Progress::default();
        assert!(after.finish());
        after.cancel();
        assert!(!after.stopped());
    }

    #[test]
    fn nested_progress_preserves_archive_order_and_counts_completed_files() {
        let p = Progress::default();
        p.archive_file("a.zip", 0, 3, false);
        p.archive_file("b.zip", 1, 3, false);
        p.mark("이미지 최적화", "page.jpg", 19, 20);
        let second = p.snapshot();
        assert_eq!((second.current.as_str(), second.archive_index, second.fraction()), ("b.zip", Some(2), Some(0.)));
        p.archive_file("b.zip", 1, 3, true);
        p.mark("권별 압축을 확인하는 중", "a01.cbz", 1, 7);
        let first_done = p.snapshot();
        assert_eq!((first_done.archive_index, first_done.done, first_done.total), (Some(2), 1, 3));
        p.archive_file("a.zip", 0, 3, true);
        let next = p.snapshot();
        assert_eq!((next.current.as_str(), next.archive_index, next.done), ("a.zip", Some(1), 2));
        p.archive_file("c.zip", 2, 3, true);
        assert_eq!(p.snapshot().fraction(), Some(0.99));
        p.archive_saving();
        p.mark("저장 위치 확인", "c.cbz", 0, 3);
        let saving = p.snapshot();
        assert!(saving.current.is_empty());
        assert_eq!((saving.phase.as_str(), saving.fraction()), ("저장 중…", Some(0.99)));
        p.cancel();
        assert!(p.stopped() && !p.finish());
    }

    #[test]
    fn progress_is_clamped_and_coalesced_and_reduced_mode_keeps_no_covers(){
        let p=Progress::for_window(true);
        assert!(p.feed.is_none());
        p.library_stage(true);
        p.preview(std::path::Path::new("first.cbz"),Some(vec![0;2000]));
        p.mark("파일 수집","",34,0);
        assert!(p.snapshot().fraction().is_none());
        for i in 0..100_000 {p.mark("검사","sample",i,300);}
        let n=p.snapshot();
        assert_eq!((n.done,n.total,n.fraction()),(99999,300,Some(1.)));
        assert_eq!(n.current,"sample");
        p.cancel();
        p.cancel();
        assert!(p.snapshot().stopped && !p.finish());
    }
}

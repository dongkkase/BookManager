//! A job owns the window lock until the worker has returned, including after cancellation.
use super::*;
use std::sync::Mutex;

mod rail;
mod view;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Clone,Copy,PartialEq,Eq)]
enum Scan {
    Searching { searched: usize, seconds: u64 },
    Indexing,
    Metadata,
}

#[derive(Default,Clone,PartialEq,Eq)]
struct Notice {
    scan:Option<Scan>,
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
        (self.total > 0 && self.scan != Some(Scan::Indexing))
            .then(||self.done.min(self.total) as f32/self.total as f32)
    }
}

#[derive(Clone,Default)]
pub(crate) struct Progress {
    notice:Arc<Mutex<Notice>>,
    cancelled:Arc<AtomicBool>,
    feed:Option<Arc<Mutex<rail::Rail>>>,
    start:Option<Instant>,
}

impl Progress {
    pub(crate) fn for_window(reduced:bool)->Self{
        Self{feed:(!reduced).then(Default::default),start:Some(Instant::now()),..Default::default()}
    }

    fn elapsed(&self)->Duration{self.start.map_or(Duration::ZERO,|t|t.elapsed())}

    #[cfg(test)]
    pub(crate) fn first_cover(&self)->Option<Arc<Vec<u8>>>{
        let feed=self.feed.as_ref()?;
        let (phase,cards)=feed.lock().ok()?.visible(self.elapsed());
        assert_eq!(phase,rail::Mode::Metadata);
        cards.into_iter().find_map(|item|item.image)
    }

    // A cover save can finish the current file even after the user stops
    // the batch. Only its preview belongs to the parent progress feed.
    pub(in crate::work) fn file_progress(&self)->Self{
        Self{feed:self.feed.clone(),start:self.start,..Default::default()}
    }

    fn snapshot(&self)->Notice{self.notice.lock().unwrap_or_else(|e|e.into_inner()).clone()}

    pub(crate) fn library_stage(&self,metadata:bool){
        let mode = if metadata { rail::Mode::Metadata } else { rail::Mode::Index };
        if let Some(feed) = &self.feed {
            feed.lock().unwrap_or_else(|e| e.into_inner()).begin(mode);
        } else {
            self.notice.lock().unwrap_or_else(|e| e.into_inner()).mode = mode;
        }
    }

    pub(crate) fn preview(&self,path:&Path,thumb:Option<Vec<u8>>){
        if let Some(feed)=&self.feed && !self.stopped(){
            feed.lock().unwrap_or_else(|e|e.into_inner()).push(path,thumb,self.elapsed());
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

    fn report(&self, scan: Option<Scan>, phase: &str, current: &str, done: usize, total: usize) {
        let mut state=self.notice.lock().unwrap_or_else(|e|e.into_inner());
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
            if state.stopped || state.finishing{return;}
            match key{
                "tab" => panel.tab(cx),
                "escape" if panel.preparing_install() => panel.cancel(cx),
                "space"|"enter" if panel.focused=>panel.cancel(cx),
                _=>{}
            }
        });
    }

    pub(crate) fn run_job<T:Send+'static>(&mut self,title:&'static str,w:&mut Window,cx:&mut Context<Self>,
        operation:impl FnOnce(Progress)->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
        self.start_job(view::Kind::Files(title),w,cx,true,operation,done);
    }

    pub(in crate::work) fn run_atomic<T:Send+'static>(&mut self,title:&'static str,w:&mut Window,cx:&mut Context<Self>,
        operation:impl FnOnce()->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
        self.start_job(view::Kind::Files(title),w,cx,false,move |_|operation(),done);
    }

    pub(crate) fn run_update_job<T: Send + 'static>(&mut self, version: String, w: &mut Window, cx: &mut Context<Self>,
        operation: impl FnOnce(Progress) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Desk, T, &mut Window, &mut Context<Self>) + 'static) {
        let dialog = releases::UpdateDialog { c: self.c, version: Some(version) };
        self.start_job(view::Kind::Update(dialog), w, cx, true, operation, done);
    }

    fn start_job<T:Send+'static>(&mut self,kind:view::Kind,w:&mut Window,cx:&mut Context<Self>,cancellable:bool,
        operation:impl FnOnce(Progress)->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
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
        let placeholder = if matches!(kind, view::Kind::Files(_)) && signal.feed.is_some() {
            self.placeholders.update(self.c, w, cx);
            self.placeholders.picture(false)
        } else { None };
        let panel=cx.new(|cx|view::Panel::new(kind,signal.clone(),self.c,placeholder,w,cx));
        self.work.job=Some(Job {panel,accepts_more:false,signal:signal.clone(),previous,tab:self.work.tab});
        let marker=signal.cancelled.clone();
        let language=crate::interface::current();
        let worker=cx.background_spawn(async move {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||crate::interface::with_language(language,||operation(signal))))
                .unwrap_or_else(|_|{
                    crate::telemetry::fault(crate::telemetry::Area::Main,crate::telemetry::Fault::Worker,None);
                    Err(anyhow::anyhow!("작업을 완료하지 못했습니다. 파일 상태를 확인하세요."))
                })
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                let Some(mut job)=s.work.job.take_if(|j|Arc::ptr_eq(&marker,&j.signal.cancelled)) else{return;};
                let cancelled=job.signal.stopped();
                job.panel.update(cx,|p,cx|p.close(w,cx));
                let previous=job.previous.take();
                let tab=job.tab;
                drop(job);
                match result {
                    Ok(value)=>done(s,value,w,cx),
                    Err(_) if cancelled=>s.message("작업을 중단했습니다.",cx),
                    Err(err)=>s.message(err.to_string(),cx),
                }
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
        Some(self.work.job.as_ref()?.panel.read(cx).footer())
    }

    pub fn job_overlay(&self)->Option<impl IntoElement+use<>> {
        self.work.job.as_ref().map(|job|job.panel.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::Progress;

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

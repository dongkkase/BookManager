//! A job owns the window lock until the worker has returned, including after cancellation.
use super::*;
use std::sync::Mutex;

#[derive(Default,Clone)]
struct Notice {
    phase:String,
    current:String,
    done:usize,
    total:usize,
    stopped:bool,
    finishing:bool,
    bytes:bool,
}

#[derive(Clone,Default)]
pub(crate) struct Progress {
    notice:Arc<Mutex<Notice>>,
    cancelled:Arc<AtomicBool>,
}

impl Progress {
    pub fn mark(&self,phase:&str,current:&str,done:usize,total:usize) {
        let mut state=self.notice.lock().unwrap_or_else(|e|e.into_inner());
        state.bytes=false;
        state.phase.clear();
        state.phase.push_str(phase);
        state.current.clear();
        state.current.extend(current.chars().take(256));
        state.done=done;
        state.total=total;
    }

    pub(super) fn download(&self,received:usize,total:usize) {
        let mut state=self.notice.lock().unwrap_or_else(|e|e.into_inner());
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
        if !state.finishing {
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
    title:&'static str,
    signal:Progress,
    started:Instant,
}

impl Drop for Job {
    fn drop(&mut self) {self.signal.cancel();}
}

impl Desk {
    pub(crate) fn work_busy(&self)->bool {self.work.job.is_some()}

    pub(crate) fn stop_work(&self) {
        if let Some(job)=&self.work.job {job.signal.cancel();}
    }

    pub(crate) fn run_job<T:Send+'static>(&mut self,title:&'static str,w:&mut Window,cx:&mut Context<Self>,
        operation:impl FnOnce(Progress)->anyhow::Result<T>+Send+'static,
        done:impl FnOnce(&mut Desk,T,&mut Window,&mut Context<Self>)+'static) {
        if self.exit.draining() || self.work_busy() || self.saving_catalog || self.pending || self.find.index.busy() {
            self.message("진행 중인 작업이 끝난 뒤 다시 시도하세요.",cx);
            return;
        }
        self.focus.focus(w,cx);
        self.menu=Menu::None;
        self.drag=None;
        self.status=None;
        let signal=Progress::default();
        self.work.job=Some(Job {title,accepts_more:false,signal:signal.clone(),started:Instant::now()});
        let marker=signal.cancelled.clone();
        cx.spawn(async move |view,cx|loop {
            cx.background_executor().timer(Duration::from_millis(80)).await;
            let active=view.update(cx,|s,cx|{
                let active=s.work.job.as_ref().is_some_and(|j|Arc::ptr_eq(&marker,&j.signal.cancelled));
                if active {cx.notify();}
                active
            }).unwrap_or(false);
            if !active {break;}
        }).detach();
        let worker=cx.background_spawn(async move {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||operation(signal)))
                .unwrap_or_else(|_|{
                    crate::telemetry::fault(crate::telemetry::Area::Main,crate::telemetry::Fault::Worker,None);
                    Err(anyhow::anyhow!("작업을 완료하지 못했습니다. 파일 상태를 확인하세요."))
                })
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=worker.await;
            let _=view.update_in(cx,|s,w,cx|{
                let Some(job)=s.work.job.take() else {return;};
                let cancelled=job.signal.stopped();
                drop(job);
                match result {
                    Ok(value)=>done(s,value,w,cx),
                    Err(_) if cancelled=>s.message("작업을 중단했습니다.",cx),
                    Err(err)=>s.message(err.to_string(),cx),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn job_overlay(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let job=self.work.job.as_ref().unwrap();
        let status=job.signal.notice.lock().unwrap_or_else(|e|e.into_inner()).clone();
        let fraction=if status.total==0 {0.} else {(status.done as f32/status.total as f32).min(1.)};
        let detail=if status.stopped {"중단을 기다리고 있습니다…".into()}
            else if status.bytes {format!("{:.0}%",fraction*100.)}
            else if status.total>0 {format!("{} / {}  ·  {:.0}%",number(status.done),number(status.total),fraction*100.)}
            else if status.done>0 {format!("{}개 확인",number(status.done))} else {"준비 중…".into()};
        let mut track=div().relative().w(px(350.)).h(px(7.)).bg(rgb(c.soft)).rounded_full().overflow_hidden();
        let bar=div().bg(rgb(c.accent)).rounded_full().h_full();
        if status.total>0 {
            track=track.child(bar.w(px(fraction*350.)));
        } else {
            let elapsed=job.started.elapsed().as_secs_f32();
            let x=if cx.global::<settings::Motion>().reduced(cx) {130.} else {(elapsed*270.)%440.-90.};
            track=track.child(bar.absolute().left(px(x)).w(px(90.)));
        }
        let mut body=card(c).w(px(428.)).flex().flex_col().items_center().gap(px(14.)).p(px(26.))
            .shadow(shadow(0x00000036,10.,36.)).child(icon("FolderSync",30.,c.accent))
            .child(label(job.title,17.,710.,c.ink))
            .child(row().w(px(350.)).gap(px(6.)).child(line(interface::tr(&status.phase).to_owned(),12.,580.,c.muted))
                .child(grow()).child(label(detail,12.,600.,c.accent))).child(track)
            .child(line(status.current,12.,520.,c.muted).w(px(350.)).text_center());
        if !status.finishing && !status.stopped {
            body=body.child(button(chip("X","중단",c),"stop-work",c,cx,|s,_,_|s.stop_work()));
        }
        center().absolute().size_full().bg(rgba(0x111c304d)).occlude().child(body)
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
}

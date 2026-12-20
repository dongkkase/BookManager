//! A proofreading window uses the full reader with its own lifetime. The
//! manuscript lives in memory and is never a library item or storage key.
use super::*;

pub(super) type Handle=Option<(u64,WindowHandle<Reader>)>;

thread_local! {
    static PROOF:Cell<Handle>=const {Cell::new(None)};
    static PENDING:Cell<Option<Instant>>=const {Cell::new(None)};
}

static NEXT_PROOF:AtomicU64=AtomicU64::new(1);

pub(super) fn slot(proof:bool)->&'static std::thread::LocalKey<Cell<Handle>> {
    if proof {&PROOF} else {&ACTIVE}
}

pub(super) fn serial(proof:bool)->&'static AtomicU64 {if proof {&NEXT_PROOF} else {&NEXT_ID}}

pub(super) fn pending(value:bool) {PENDING.set(value.then(Instant::now));}

pub(super) fn close_slot(proof:bool,cx:&mut App) {
    serial(proof).fetch_add(1,Ordering::Relaxed);
    if proof {pending(false);}
    if let Some((_,window))=slot(proof).take() {
        let _=window.update(cx,|r,w,_|{
            r.finish();
            w.remove_window();
        });
    }
}

pub(crate) fn close(cx:&mut App) {close_slot(true,cx);}

fn session(title:&str,motion:String)->Session {
    let path=PathBuf::from(format!("교정 미리보기 · {title}.epub"));
    Session{paths:Arc::from([path]),index:0,kind:"epub",proof:true,
        snapshot:None,_snapshot_lock:None,shared:None,progress:None,
        resume:Value::Null,prefs:Preferences::default(),marks:vec![],highlights:vec![],
        requested_mark:None,_reading_lock:None,motion}
}

pub(crate) fn show(bytes:leaf::BookBytes,title:&str,motion:String,automated:bool,cx:&mut App)->Result<()> {
    super::show(Opened(session(title,motion),BookData::Epub(bytes)),automated,cx)
}

pub(crate) fn waiting(cx:&App)->bool {
    if PENDING.get().is_some_and(|at|at.elapsed()<Duration::from_secs(20)) {return true;}
    let Some((_,window))=PROOF.get() else {return false;};
    window.read(cx).is_ok_and(|r|!r.fatal && r.last_active.elapsed()<Duration::from_secs(60) && (r.reflowing || !r.ready(r.page)))
}

#[cfg(feature="visual-checks")]
pub(crate) fn report(cx:&App)->Value {
    let Some((id,window))=PROOF.get() else {return Value::Null;};
    let Ok(r)=window.read(cx) else {return Value::Null;};
    json!({"generation":id,"ready":!r.fatal && r.ready(r.page),"pages":r.count(),"page":r.page,
        "chapters":r.meta.toc.len(),"regular":active(),"saved":r.session.shared.is_some() || r.session.progress.is_some()})
}

#[cfg(feature="visual-checks")]
pub(crate) fn last(cx:&mut App) {
    if let Some((_,window))=PROOF.get() {
        let _=window.update(cx,|r,w,cx|r.jump_at(r.count().saturating_sub(1),0.,w,cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manuscript_does_not_start_progress_or_open_a_storage_worker() {
        let s=session("교정",String::from("reduced"));
        assert!(s.proof && s.snapshot.is_none() && s.shared.is_none() && s.progress.is_none());
        assert!(!storage::Writer::new(&s).connected());
    }
}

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
    Session{singles:Default::default(),paths:Arc::from([path]),index:0,kind:"epub",proof:true,
        snapshot:None,_snapshot_lock:None,shared:None,progress:None,
        resume:Value::Null,prefs:Preferences::default(),marks:vec![],highlights:vec![],
        requested_mark:None,_reading_lock:None,motion}
}

pub(crate) fn show(bytes:leaf::BookBytes,title:&str,motion:String,automated:bool,cx:&mut App)->Result<()> {
    super::show(Opened(session(title,motion),BookData::Epub(bytes)),automated,cx)
}

pub(crate) fn waiting(cx:&mut App)->bool {
    if PENDING.get().is_some_and(|at|at.elapsed()<Duration::from_secs(20)) {return true;}
    let Some((_,window))=PROOF.get() else {return false;};
    window.update(cx,|r,w,cx|{
        // After switching audio sources the new request can start on the
        // next reader frame, independently of the library's refresh.
        if r.automated && r.soundtrack.enabled {r.sound_tick(w,cx);}
        !r.fatal && r.last_active.elapsed()<Duration::from_secs(60) && (r.initial_render.is_some() || r.reflowing
            || r.soundtrack.state==crate::audio::embedded::State::Loading
            || r.interaction.photo.as_ref().is_some_and(|p|p.picture.is_none())
            || !r.ready(r.page) || r.voice.state()==(true,false,true) || r.voice.changed.is_some())
    }).unwrap_or(false)
}

#[cfg(feature="visual-checks")]
pub(crate) fn report(cx:&App)->Value {
    let Some((id,window))=PROOF.get() else {return Value::Null;};
    let Ok(r)=window.read(cx) else {return Value::Null;};
    json!({"generation":id,"ready":!r.fatal && r.ready(r.page),"pages":r.count(),"page":r.page,
        "sound":r.soundtrack.report(r.prefs.audio.unwrap_or_default()),
        "interaction":{"back":r.interaction.back(),"photo":r.interaction.photo.as_ref().map(|p|p.zoom),
            "alt":r.interaction.photo.as_ref().is_some_and(|p|!p.alt.is_empty()),
            "site":r.interaction.site.is_some(),"turning":r.animation.is_some() || !r.pending.is_empty()},
        "voice":{"open":r.voice.open,"panel":r.panel==Panel::Speech,"state":r.voice.state(),"motion":r.voice.changed.is_some(),
            "auto":r.voice.settings.auto_advance,"engine":r.voice.settings.engine,"height":r.stage().h,
            "layout":r.generation,"advanced":r.voice.advanced,"steps":r.voice.settings.supertonic_reading.total_step,
            "rate":r.voice.settings.rate,"choice":r.voice.settings.supertonic_voice,"from":r.first_of(r.page),"to":r.end_of(r.page)},
        "chapters":r.meta.toc.len(),"regular":active(),"saved":r.session.shared.is_some() || r.session.progress.is_some()})
}

#[cfg(feature="visual-checks")]
pub(crate) fn last(cx:&mut App) {
    if let Some((_,window))=PROOF.get() {
        let _=window.update(cx,|r,w,cx|r.jump_at(r.count().saturating_sub(1),0.,w,cx));
    }
}

#[cfg(feature="visual-checks")]
pub(crate) fn voice_probe(op:&str,cx:&mut App) {
    use voice::{Cmd,Sheet};
    use crate::narration::options::Engine;
    let Some((_,window))=PROOF.get() else {return;};
    let _=window.update(cx,|r,w,cx|{
        if !r.automated || !r.session.proof {return;}
        let press=|key:&'static str,held:bool,w:&mut Window,cx:&mut Context<Reader>,r:&mut Reader|{
            r.key(&gpui::KeyDownEvent{keystroke:gpui::Keystroke::parse(key).unwrap(),is_held:held,prefer_character_input:false},w,cx);
        };
        let cmd=match op {
            "open"=>Cmd::Open,"voices"=>Cmd::Sheet(Sheet::Voices),
            "local"=>Cmd::Pick(Engine::Supertonic,5),"styles"=>Cmd::Sheet(Sheet::Style),
            "advanced"=>{r.voice_cmd(Cmd::Adjust(voice::StyleRange::Steps, r.voice.settings.supertonic_reading.total_step as i32 + 1),w,cx);Cmd::Advanced(1)}
            "auto"=>Cmd::Auto,"rate"=>Cmd::Sheet(Sheet::Rate),"faster"=>Cmd::Value((r.voice.settings.rate * 10.).round() as i32 * 10 + 10),
            "previous"=>Cmd::Move(-1),"next"=>Cmd::Move(1),"stop"=>Cmd::Stop,"demo"=>Cmd::Preview(Some(1)),
            "escape"|"space"|"held"=>{press(if op=="escape" {"escape"}else{"space"},op=="held",w,cx,r);return;}
            "cancel"=>{r.voice_cmd(Cmd::Play,w,cx);r.jump(0,w,cx);return;}
            "first"=>{r.jump(0,w,cx);return;}
            "spread"=>{r.action(input::Action::Mode(Flow::Spread),w,cx);return;}
            "sentence"=>{
                let focus = r.text_at(r.page).map_or(0, |t| t.letters.len().min(13));
                r.selection = Some(Selection { page: r.page, anchor: 0, focus });
                Cmd::Play
            }
            _=>return,
        };
        r.voice_cmd(cmd,w,cx);
    });
}

#[cfg(feature="visual-checks")]
pub(crate) fn capture(path:&Path,cx:&mut App) {
    if let Some((_,window))=PROOF.get() && window.read(cx).is_ok_and(|r|r.automated && r.session.proof) {
        let _=cx.update_window(window.into(),|_,w,cx|{
            w.draw(cx).clear(cx);
            w.render_to_image().expect("proof surface").save(path).expect("proof capture");
        });
    }
}

#[cfg(feature="visual-checks")]
pub(crate) fn page_probe(op:&str,cx:&mut App) {
    let Some((_,window))=PROOF.get() else {return;};
    let _=window.update(cx,|r,w,cx|{
        if !r.automated || !r.session.proof {return;}
        match op {
            "cue-open"=>r.sound_cmd(sound::Cmd::Menu,w,cx),
            "cue-list"=>r.sound_cmd(sound::Cmd::Choices,w,cx),
            "cue-play"=>r.sound_cmd(sound::Cmd::Play,w,cx),
            "cue-mute"=>r.sound_cmd(sound::Cmd::Mute,w,cx),
            "cue-auto"=>r.sound_cmd(sound::Cmd::Auto,w,cx),
            "cue-volume"=>r.sound_volume(35.,0.,100.,w,cx),
            "cue-first"=>r.jump(0,w,cx),
            "cue-next"=>r.jump(r.page+1,w,cx),
            "single"=>r.action(input::Action::Mode(Flow::Single),w,cx),
            "font"=>{
                let field=typesetting::Range::Scale;
                r.action(input::Action::Adjust(field,field.read(&r.prefs)+5),w,cx);
            }
            "zoom"=>r.interaction_cmd(interactions::Cmd::Zoom(1),w,cx),
            "escape"|"backspace"|"right"|"alt-left"=>{
                let key=match op {"escape"=>"escape","right"=>"right","alt-left"=>"alt-left",_=>"backspace"};
                r.key(&gpui::KeyDownEvent{keystroke:gpui::Keystroke::parse(key).unwrap(),is_held:false,
                    prefer_character_input:false},w,cx);
            }
            _=>{
                let place=r.places(r.page)[0];
                let text=r.text_at(place.index).unwrap();
                let rect=match op {
                    "reveal"|"collapse"=>text.toggles[0].0,
                    "cue"=>text.cues.iter().find(|c|c.button).unwrap().rect,
                    "picture"=>text.illustrations[0].0,
                    "link"=>text.links[0].0,
                    "site"=>text.sites[0].0,
                    _=>panic!("unexpected page test"),
                };
                let page=r.meta.sizes[place.index];
                let position=point(px(place.rect.x+(rect.x+rect.w*0.5)*place.rect.w/page.w),
                    px(r.page_top_in_window()+place.rect.y+(rect.y+rect.h*0.5)*place.rect.h/page.h));
                r.mouse_down(&gpui::MouseDownEvent{button:gpui::MouseButton::Left,position,click_count:1,..Default::default()},w,cx);
                r.mouse_up(&gpui::MouseUpEvent{button:gpui::MouseButton::Left,position,click_count:1,..Default::default()},w,cx);
            }
        }
    });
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

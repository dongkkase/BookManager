//! Independent GPUI reader. Shared progress is written on the storage worker.
pub mod storage;
mod worker;
mod opening;
pub(crate) use opening::OpenRequests;
pub(crate) use worker::texture;
#[cfg(target_os = "macos")]
pub(crate) mod speech;
#[cfg(windows)]
#[path = "speech_windows.rs"]
pub(crate) mod speech;
#[cfg(not(any(windows,target_os = "macos")))]
pub(crate) mod speech {
    #[derive(Default)]
    pub(crate) struct Speech;
    pub fn voices()->Vec<crate::narration::options::Voice> {vec![]}
    impl Speech {
        pub fn start(&mut self, _: &str, _: i32, _: &str) -> bool { false }
        pub fn toggle(&self) {}
        pub fn status(&self) -> (bool, bool) { (false, false) }
        pub fn stop(&mut self) {}
    }
}
mod layout;
mod toolbar;
mod controls;
mod menus;
mod ambient;
mod motion;
mod adjacent;
mod voice;
mod scroll;
mod annotations;
mod sides;
mod bookmarks;
pub(crate) mod legacy;
mod relocate;
mod input;
mod interactions;
mod positions;
mod position_bar;
mod tray;
mod preferences;
mod typefaces;
mod search;
mod snippets;
mod typesetting;
mod facing;
mod strips;
mod sound;
mod lookup;
use lookup::Lookup;
use crate::notice::{Notice, Surface as ToastSurface, Tone, VIEWER_DURATION};
mod view;
mod probe;
pub(crate) mod preview;

use crate::{input::{NumberStepper, TextInput},snapshot::Snapshot,style::*};
use anyhow::{Context as _,Result};
use gpui::{prelude::*,App,Context,Window,WindowHandle,WindowOptions,WindowBounds,Bounds,Entity,
    FocusHandle,RenderImage,ScrollHandle,Render,point,size,px};
use leaf::{Meta,Rect,Size,Text,epub::Layout,curl};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::{cell::Cell,collections::{HashMap,HashSet,VecDeque},path::{Path,PathBuf},
    sync::{Arc,atomic::{AtomicU64,Ordering}},time::{Duration,Instant}};
use unicode_normalization::UnicodeNormalization;
use worker::{Event,Hit,Key,Task};
use layout::Place;
use motion::{Animation,Drag};

type Picture=Arc<RenderImage>;
static VERSION:AtomicU64=AtomicU64::new(0);
static NEXT_ID:AtomicU64=AtomicU64::new(1);
thread_local! {
    static ACTIVE:Cell<Option<(u64,WindowHandle<Reader>)>>=const {Cell::new(None)};
    static OPENING:Cell<Option<u64>>=const {Cell::new(None)};
}

pub fn version()->u64 {VERSION.load(Ordering::Acquire)}
#[cfg(feature="visual-checks")]
pub(crate) fn exercise_quit(cx:&mut App){
    let window=ACTIVE.get().unwrap().1;
    let key=if cfg!(target_os="macos"){"cmd-q"}else{"ctrl-q"};
    cx.update_window(window.into(),|_,w,cx|{
        w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(),cx);
    }).unwrap();
}

pub(crate) fn focused_format(cx:&mut App)->Option<crate::telemetry::Format>{
    let (_,reader)=ACTIVE.get()?;
    reader.update(cx,|s,w,_|w.is_window_active().then(||crate::telemetry::Format::book(s.session.path()))).ok()?
}

pub fn active()->bool {ACTIVE.get().is_some()}
#[cfg(feature="visual-checks")]
pub(crate) fn failed_surface(cx:&App)->Option<(bool,usize)>{
    let reader=ACTIVE.get()?.1.read(cx).ok()?;
    Some((reader.recovery.failed,reader.page))
}

#[cfg(feature="visual-checks")]
pub(crate) fn exercise_failure(retry:bool,cx:&mut App){
    let window=ACTIVE.get().unwrap().1;
    if retry{
        cx.update_window(window.into(),|_,w,cx|{
            w.dispatch_keystroke(gpui::Keystroke::parse("enter").unwrap(),cx);
        }).unwrap();
    }else{
        window.update(cx,|s,_,cx|{
            assert!(s.automated);
            s.recovery.inject=true;
            cx.notify();
        }).unwrap();
    }
}
pub(crate) fn opening()->bool {OPENING.get().is_some()}
pub(crate) fn raise(cx:&mut App,automated:bool)->bool{
    ACTIVE.get().is_some_and(|(_,handle)|handle.update(cx,|_,w,cx|{
        if !automated {cx.activate(true);w.activate_window();}
    }).is_ok())
}

pub fn open_path(cx: &App) -> Option<PathBuf> {
    Some(ACTIVE.get()?.1.read(cx).ok()?.session.path().to_owned())
}

pub fn update_motion(cx: &mut App) {
    if let Some((_, window)) = ACTIVE.get() {
        let _ = window.update(cx, |reader, w, cx| {
            if reader.reduce(cx) && reader.animation.as_ref().is_some_and(|a| a.holding) {
                reader.cancel_motion(w, cx);
            }
            cx.notify();
        });
    }
}

pub fn kind(path:&Path)->Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "pdf"=>Some("pdf"),
        "epub"=>Some("epub"),
        "zip" | "cbz" | "7z" | "cb7" | "rar" | "cbr" => Some("comic"),
        "txt" | "text" | "md" | "log" => Some("text"),
        _=>None,
    }
}

#[derive(Default,Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
enum Flow {Auto,#[default] Single,Spread,Scroll}
#[derive(Default,Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
enum Fit {Width,Height,#[default] Full,Actual}
#[derive(Default,Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
enum Effect {#[default] None,Slide,Fade,Page}

#[derive(Clone,Serialize,Deserialize)]
#[serde(default)]
struct Preferences {
    mode:Flow,
    fit:Fit,
    effect:Effect,
    #[serde(serialize_with = "preferences::serialize_zoom")]
    zoom:f64,
    rtl:bool,
    arrows_ltr:bool,
    cover_alone:bool,
    alternate:Option<preferences::Sheet>,
    text:preferences::TextStyle,
    tray:bool,
    optimized:bool,
    theme:usize,
    paper:usize,
    font:i32,
    leading:i32,
    pad_x:i32,
    pad_y:i32,
    sans:bool,
    background:usize,
    immersive:bool,
    speech_rate:i32,
    speed:i32,
    smooth:bool,
    wheel:usize,
    keyboard:usize,
    auto_seconds:u32,
    audio:Option<sound::Options>,
}

impl Default for Preferences {
    fn default()->Self {
        Self{mode:Flow::Single,fit:Fit::Full,effect:Effect::None,zoom:100.,rtl:false,
            arrows_ltr:false,alternate:None,text:Default::default(),
            cover_alone:false,tray:true,optimized:false,theme:0,paper:0,font:16,leading:140,
            pad_x:40,pad_y:40,sans:true,background:0,immersive:false,speech_rate:100,speed:600,
            smooth:false,wheel:0,keyboard:85,auto_seconds:20,audio:None}
    }
}

#[derive(Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
struct Mark {
    page_index:usize,
    loc:Option<(usize,usize)>,
    text:String,
    start:usize,
    end:usize,
    color:usize,
    created_at:String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    imported: Option<relocate::Hint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    marker_color: Option<usize>,
    #[serde(flatten)]
    extra: serde_json::Map<String,Value>,
}

pub struct Session {
    paths:Arc<[PathBuf]>,
    proof:bool,
    index:usize,
    kind:&'static str,
    snapshot:Option<PathBuf>,
    _snapshot_lock: Option<std::fs::File>,
    shared: Option<crate::shared::Shared>,
    progress: Option<crate::shared::Progress>,
    resume:Value,
    prefs:Preferences,
    marks:Vec<Mark>,
    singles:Arc<HashSet<String>>,
    highlights:Vec<Mark>,
    requested_mark: Option<usize>,
    _reading_lock: Option<storage::access::Reading>,
    motion:String,
}

impl Session {
    fn path(&self)->&Path {&self.paths[self.index]}
    fn key(&self)->String {self.path().to_string_lossy().nfd().collect()}
    fn name(&self)->String {
        self.path().file_name().unwrap_or_default().to_string_lossy().nfc().collect()
    }
    fn reflowable(&self) -> bool { matches!(self.kind, "epub" | "text") }

    // Earlier builds numbered sections directly from the OPF spine. Translate
    // their saved offsets once when the reader inserts a metadata-only cover.
    fn map_cover(&mut self, added:bool) {
        if self.kind != "epub" || self.resume["nativeAddedCover"].as_bool().unwrap_or(false)==added {
            return;
        }
        let shift=|(part,byte):(usize,usize)| {
            if added {(part.saturating_add(1),byte)}
            else if part==0 {(0,0)}
            else {(part-1,byte)}
        };
        if let Ok(loc)=serde_json::from_value(self.resume["nativeAnchor"].clone()) {
            self.resume["nativeAnchor"]=json!(shift(loc));
        }
        for mark in self.marks.iter_mut().chain(&mut self.highlights) {
            mark.loc=mark.loc.map(shift);
        }
        if !self.resume.is_object() {self.resume=json!({});}
        self.resume["nativeAddedCover"]=json!(added);
    }
}

pub(super) enum BookData {
    Pdf(leaf::BookBytes),
    Epub(leaf::BookBytes),
    Text(Vec<u8>),
    Comic(Box<leaf::comic::Document>),
}

pub struct Opened(Session, BookData);

impl Opened {
    pub fn go_to_note(&mut self, note: &crate::library::Note) -> Result<()> {
        let s = &mut self.0;
        let (marks, base) = if note.bookmark { (&s.marks, 0) } else { (&s.highlights, s.marks.len()) };
        let index = marks.iter().enumerate()
            .filter(|(_, m)| m.text == note.text && m.created_at == note.created_at && m.color == note.color && m.marker_color == note.marker_color)
            .min_by_key(|(_, m)| m.page_index.abs_diff(note.page.saturating_sub(1) as usize))
            .map(|(i, _)| base + i)
            .context("주석이 변경되었습니다. 서재를 새로 고쳐 주세요.")?;
        s.requested_mark = Some(index);
        Ok(())
    }
}

pub(crate) fn prepare(path:PathBuf, mut paths:Vec<PathBuf>, snapshot:Option<PathBuf>,
    shared: Option<crate::shared::Shared>,request:&opening::Request) -> Result<Opened> {
    anyhow::ensure!(!request.cancelled(),"책 열기가 취소됐습니다.");
    let mut kind=kind(&path).context("지원하는 책 파일을 선택하세요.")?;
    // Only page insertions can invalidate the viewer's live anchors.
    let book = matches!(kind, "comic" | "epub").then(|| storage::access::Book::reading(&path)).transpose()?;
    paths.retain(|p|self::kind(p).is_some() && p.parent()==path.parent());
    if !paths.contains(&path){paths.push(path.clone());}
    paths.sort_by(|a, b| leaf::comic::natural(&a.to_string_lossy(), &b.to_string_lossy()).then(a.cmp(b)));
    paths.dedup();
    let index=paths.iter().position(|p| p == &path).expect("active file");
    let bytes = match kind {
        "comic" => match leaf::comic::Document::open_book_while(&path,&||request.cancelled())? {
            leaf::comic::Content::Images(doc) => BookData::Comic(doc),
            leaf::comic::Content::Text(bytes) => {
                kind = "text";
                BookData::Text(bytes)
            }
        },
        "epub" => BookData::Epub(leaf::load_book(&path)?),
        "text" => BookData::Text(leaf::load_text(&path)?),
        _ => BookData::Pdf(leaf::load_book(&path)?),
    };
    anyhow::ensure!(!request.cancelled(),"책 열기가 취소됐습니다.");
    let lock = storage::annotation_lock()?;
    lock.try_lock_shared().context("주석을 가져오는 중입니다. 잠시 후 다시 시도하세요.")?;
    let lease = snapshot.as_deref().map(crate::import::hold).transpose()?.flatten();
    let mut session=Session{proof:false,singles:Default::default(),paths:paths.into(),index,kind,snapshot,resume:Value::Null, _snapshot_lock: lease, shared, progress:None,
        requested_mark: None, _reading_lock: Some((lock, book)),
        prefs:Preferences::for_kind(kind),marks:vec![],highlights:vec![],motion:"full".into()};
    if let Some(root)=session.snapshot.as_deref() {
        if session.shared.is_none() {
            session.resume=Snapshot::reading_state(root,&path)?.unwrap_or_default();
        }
        let config:Value=serde_json::from_slice(&std::fs::read(root.join("preferences.json"))?)?;
        if let Some(mode)=config["motion_preference"].as_str(){session.motion=mode.to_owned();}
    }
    let (archived,pending)=storage::restore(&mut session)?;
    if let Some(link) = &session.shared
        && let Some((mut progress, state)) = crate::shared::Progress::begin(link, &path)? {
        session.resume = pending.as_deref().and_then(|raw|progress.recover(kind,raw)).unwrap_or(state);
        session.progress = Some(progress);
    }
    let allow_missing=session.progress.as_ref().is_some_and(crate::shared::Progress::no_record);
    positions::merge(&mut session.resume,archived,allow_missing);
    if kind == "text" { session.prefs.optimized = true; }
    Ok(Opened(session,bytes))
}

pub fn delete_in_viewer(note: &crate::library::Note, cx: &mut App) -> Result<()> {
    let (_,window) = ACTIVE.get().context("열린 뷰어가 없습니다.")?;
    let origin = note.stored.clone().context("저장된 주석이 아닙니다.")?;
    window.update(cx,|reader,_,cx| {
        let affected = reader.session.key() == *origin.book;
        let items = if note.bookmark { &mut reader.session.marks } else { &mut reader.session.highlights };
        let index = origin.index;
        if affected {
            anyhow::ensure!(!reader.reflowing && reader.animation.is_none()
                && items.get(index).is_some_and(|m| m.text==note.text && m.created_at==note.created_at
                    && m.color==note.color && m.marker_color==note.marker_color),
                "뷰어의 주석이 변경되었습니다. 다시 불러온 뒤 확인하세요.");
        }
        reader.writer.remove(origin,note.bookmark)?;
        if affected {
            items.remove(index);
            if !note.bookmark { reader.notes_version += 1; }
            cx.notify();
        }
        Ok::<_,anyhow::Error>(())
    })?
}

pub fn close(cx:&mut App) {
    preview::close_slot(false,cx);
    preview::close(cx);
}

pub fn command(operation:&str,cx:&mut App) {
    if let Some((_,window))=ACTIVE.get() {
        let _=window.update(cx,|r,w,cx|r.probe_command(operation,w,cx));
    } else {
        probe::notify(json!({"stage":operation,"error":true}));
    }
}

pub fn show(Opened(session,bytes):Opened,automated:bool,cx:&mut App)->Result<()> {
    let proof=session.proof;
    preview::close_slot(proof,cx);
    let screen=cx.primary_display().context("사용 가능한 화면이 없습니다.")?.visible_bounds().size;
    let [min_w, min_h] = crate::placement::VIEWER_MINIMUM.map(|i| i as f32);
    let width=if automated {1280.}else{(f32::from(screen.width)-54.).clamp(min_w,1280.)};
    let height=if automated {900.}else{(f32::from(screen.height)-76.).clamp(min_h,900.)};
    #[cfg(feature = "visual-checks")]
    let (width, height) = if automated {
        std::env::var("BM_READER_SIZE").ok().and_then(|value| {
            let (w, h) = value.split_once('x')?;
            Some((f32::from(w.parse::<u16>().ok()?).max(min_w), f32::from(h.parse::<u16>().ok()?).max(min_h)))
        }).unwrap_or((width, height))
    } else { (width, height) };
    let mut bounds=Bounds::centered(None,size(px(width),px(height)),cx);
    bounds.origin=point(px(f32::from(bounds.origin.x).floor()),px(f32::from(bounds.origin.y).floor()));
    let id=preview::serial(proof).fetch_add(1,Ordering::Relaxed);
    if proof {preview::pending(true);}else{OPENING.set(Some(id));}
    let options=WindowOptions {
        window_bounds:Some(WindowBounds::Windowed(bounds)),
        window_min_size:Some(size(px(min_w),px(min_h))),
        focus:!automated,
        inactive_frame_interval:if automated {None}else{WindowOptions::default().inactive_frame_interval},
        ..WindowOptions::default()
    };
    let options=if proof{options}else{crate::placement::apply(crate::placement::Role::Reader,options,cx)};
    let win=cx.open_window(crate::titlebar::options(options),move |w,cx|{
        crate::titlebar::init(w, &session.name());
        cx.new(move |cx|Reader::new(id,session,bytes,automated,w,cx))
    });
    cx.spawn(async move |cx|{
        let handle=win.await;
        cx.update(|cx|{
            let current=preview::serial(proof).load(Ordering::Relaxed)==id+1;
            if proof && current {preview::pending(false);}
            if !proof && OPENING.get()==Some(id) {OPENING.set(None);}
            if let Ok(window)=handle {
                if !current {
                    let _=window.update(cx,|_,w,_|w.remove_window());
                    return;
                }
                preview::slot(proof).set(Some((id,window)));
                let _=window.update(cx,|_,w,cx|{
                    #[cfg(target_os="macos")]
                    if automated {crate::runcheck::prepare_probe(w);}
                    if !automated {w.activate_window();cx.activate(true);}
                });
            } else if automated && !proof {probe::notify(json!({"stage":"failed","error":true}));}
        });
    }).detach();
    Ok(())
}

#[derive(Clone,Copy,Default,PartialEq,Eq)]
enum Panel {#[default] None,Settings,Contents,Find,Bookmarks,BookmarkMenu,BookmarkEditor,Highlights,Help,Zoom,Selection(Lookup),Speech}

struct Tile {
    image:Picture,
    ambient:Option<crate::cover::Halo>,
    text:Arc<Text>,
    painted_marks:usize,
    used:u64,
}

#[derive(Clone,Copy,PartialEq,Eq)]
struct Selection {
    page: usize,
    // Boundaries between letters, in drag order. The end can be letters.len().
    anchor: usize,
    focus: usize,
}

struct Reader {
    session:Session,
    adjacent:adjacent::State,
    initial_render: Option<opening::InitialRender>,
    page_events:async_channel::Receiver<Event>,
    prefs:Preferences,
    writer:storage::Writer,
    families:Vec<String>,
    typefaces:typefaces::Menu,
    facing:facing::State,
    voice:voice::Bar,
    soundtrack:sound::Playlist,
    interaction:interactions::State,
    saved:bool,
    last_active:Instant,
    automated:bool,
    focus:FocusHandle,
    body_origin: FocusHandle,
    controls: crate::keyboard::Controls,
    search:Entity<TextInput>,
    page_input:Entity<TextInput>,
    scroll_input: Entity<TextInput>,
    position_focused:bool,
    panel:Panel,
    paper_open:bool,
    panel_scroll:ScrollHandle,
    editor_scroll: Option<ScrollHandle>,
    removed_bookmark: Option<usize>,
    sides:sides::Sides,
    settings_focus: FocusHandle,
    paper_scroll:ScrollHandle,
    toolbar:bool,
    peek:bool,
    chrome_motion: toolbar::ChromeMotion,
    author: String,
    navigation_art: Option<Picture>,
    navigation_placeholder: crate::shelves::placeholder::Cache,
    art_requested: bool,
    help_topic:usize,
    lookup:lookup::Sheet,
    viewport:Size,
    titlebar: f32,
    scale:f32,
    page:usize,
    selected_leaf: Option<usize>,
    meta:Meta,
    positions:leaf::Positions,
    sender:crossbeam_channel::Sender<Task>,
    layout:Layout,
    generation:u64,
    anchor:Option<(usize,usize)>,
    reflowing:bool,
    cache:HashMap<Key,Tile>,
    backdrop:ambient::Backdrop,
    invalid:HashSet<Key>,
    desired:Vec<Key>,
    tick:u64,
    fatal:bool,
    empty_epub:bool,
    original_only:bool,
    recovery:crate::recovery::Screen,
    scroll:f32,
    scroller:scroll::State,
    restore_fraction:Option<f32>,
    pan:(f32,f32),
    strip:tray::Strip,
    drag:Option<Drag>,
    animation:Option<Animation>,
    pending:VecDeque<i32>,
    old_frames:VecDeque<Picture>,
    selection:Option<Selection>,
    selection_point:(f32,f32),
    original_selection: std::cell::OnceCell<Option<(u32, u32)>>,
    notes_version:u64,
    query_id:u64,
    submitted:String,
    follow_hit:Option<usize>,
    finding:bool,
    results:Vec<Hit>,
    found:Option<usize>,
    notice: Option<String>,
    notice_state: Notice,
    check:Option<probe::Check>,
    frames:Vec<Instant>,
    wheel_buttons: input::WheelButtons,
    last_wheel:Option<Instant>,
    last_turn_ms:f32,
    anim_start:Option<Instant>,
}

impl Reader {
    fn new(id:u64,session:Session,bytes:BookData,automated:bool,w:&mut Window,cx:&mut Context<Self>)->Self {
        let _fonts = crate::interface::window_fonts();
        if !session.proof {crate::placement::track(crate::placement::Role::Reader,w,cx);}
        crate::keyboard::Hints::watch(w, cx, |s| s.controls.hints());
        let focus=cx.focus_handle();
        let search=cx.new(|cx|TextInput::single_line("책에서 찾기",cx));
        let mut empty = true;
        cx.observe(&search, move |s, field, cx| {
            let next = field.read(cx).content.is_empty();
            if empty != next && s.panel.navigation() { cx.notify(); }
            empty = next;
        }).detach();
        let page_input=cx.new(|cx|TextInput::new("1",cx).centered());
        Self::attach_position_bar(&page_input,w,cx);
        let scroll_input = Self::create_scroll_input(w, cx);
        w.focus(&focus,cx);
        let dims=crate::titlebar::viewport(w);
        let viewport=Size{w:dims.width.into(),h:dims.height.into()};
        let prefs=session.prefs.clone();
        let layout=prefs.layout(viewport,true,session.kind=="epub");
        let facing=facing::State::new(&bytes);
        let (sender,events)=worker::start(bytes,layout,relocate::queries(&session),
            if automated {Some(Default::default())}else{prefs.audio});
        let writer=storage::Writer::new(&session);
        let changes=writer.changes.clone();
        cx.spawn_in(w,async move |view,cx|{
            while changes.recv().await.is_ok() {
                if view.update_in(cx,|_,_,cx|cx.notify()).is_err() {break;}
            }
        }).detach();
        let initial=session.kind;
        let proof=session.proof;
        let page_events=events.clone();
        cx.spawn_in(w,async move |view,cx|{
            while let Ok(event)=events.recv().await {
                if view.update_in(cx,|s,w,cx|s.receive(event,w,cx)).is_err() {break;}
            }
        }).detach();
        cx.spawn_in(w,async move |view,cx|{
            loop {
                cx.background_executor().timer(Duration::from_secs(20)).await;
                if view.update_in(cx,|s,w,_|{
                    if w.is_window_active(){s.save();}else{s.last_active=Instant::now();}
                }).is_err(){break;}
            }
        }).detach();
        cx.observe_window_activation(w,|s,w,cx|{
            if s.soundtrack.enabled {cx.notify();}
            if !w.is_window_active() {
                s.stop_number_repeat(cx);
                if !s.automated && s.voice.active_style().is_some() { s.close_style_menu(cx); }
                s.wheel_buttons = Default::default();
                if !s.automated && (s.scroller.auto || s.scroller.menu.is_some()) {
                    s.scroller.stop();
                    s.scroller.menu=None;
                    cx.notify();
                }
                if s.position_focused {s.reset_position_bar(w,cx);}
                if s.drag.is_some() {
                    s.cancel_motion(w,cx);
                    cx.notify();
                }
                if !s.automated {s.save();}
            }
            s.last_active=Instant::now();
        }).detach();
        cx.on_release(move |s,_|{
            s.finish();
            let slot=preview::slot(proof);
            if slot.get().is_some_and(|(current,_)|current==id){slot.take();}
        }).detach();
        Self{session,adjacent:Default::default(),page_events,prefs,writer,families:vec![],typefaces:Default::default(),facing,voice:voice::Bar::default(),interaction:interactions::State::default(),
            initial_render: Some(Default::default()),
            soundtrack:sound::Playlist::default(),saved:false,last_active:Instant::now(),automated,focus,search,page_input,scroll_input,position_focused:false,
            body_origin: cx.focus_handle().tab_stop(false),
            editor_scroll: None,
            removed_bookmark: None,
            controls: Default::default(),
            panel:Panel::None,sides:Default::default(),settings_focus:cx.focus_handle(),paper_open:false,paper_scroll:ScrollHandle::new(),panel_scroll:ScrollHandle::new(),toolbar:true,peek:false,chrome_motion:toolbar::ChromeMotion::default(),author:String::new(),
            navigation_art: None, navigation_placeholder: Default::default(), art_requested: false, help_topic:0,lookup:Default::default(),viewport,scale:w.scale_factor(),
            titlebar: crate::titlebar::height(w).into(),
            page:0,selected_leaf:None,positions:Default::default(),meta:Meta{sizes:Arc::from([]),locators:Arc::from([]),added_cover:false,toc:Arc::from([])},sender,
            layout,generation:0,anchor:None,reflowing:true,cache:HashMap::new(),backdrop:Default::default(),invalid:HashSet::new(),desired:vec![],
            tick:0,fatal:false,empty_epub:false,original_only:false,recovery:Default::default(),scroll:0.,scroller:scroll::State::default(),restore_fraction:None,
            pan:(0.,0.),strip:Default::default(),drag:None,animation:None,
            pending:VecDeque::new(),old_frames:VecDeque::new(),selection:None,selection_point:(0.,0.),
            original_selection: Default::default(),
            notes_version:1,query_id:0,submitted:String::new(),follow_hit:None,finding:false,results:vec![],found:None,notice:None,notice_state:Notice::default(),
            check:(automated && !proof).then(||probe::Check::new(initial)),frames:vec![],wheel_buttons:Default::default(),last_wheel:None,last_turn_ms:0.,anim_start:None}
    }

    fn count(&self)->usize {self.meta.sizes.len()}
    fn loc(&self,index:usize)->Option<(usize,usize)> {self.meta.locators.get(index).copied()}

    fn receive(&mut self,event:Event,w:&mut Window,cx:&mut Context<Self>) {
        match event {
            Event::Located(cover, matches) => {
                self.session.map_cover(cover);
                relocate::install(&mut self.session, matches);
            }
            Event::Captions(generation,captions) if generation==self.generation=>{
                for (page,text) in captions {
                    if self.strip.requested.contains(&page) {self.strip.captions.insert(page,text);}
                }
            }
            Event::Author(name) => self.author = name,
            Event::NavigationArt(image) => self.navigation_art = image,
            Event::Families(names)=>self.families=names,
            Event::OnlyOriginal(id) if id==self.generation && self.prefs.optimized=>{
                let opening=self.count()==0;
                self.original_only=true;
                self.prefs.style(false);
                self.relayout(w,cx);
                if opening {self.restore_fraction=None;}
                self.message("이 책은 원본 스타일로만 볼 수 있습니다.",cx);
            }
            Event::Ready(id, meta, locations, links) if id == self.generation => {
                self.meta=meta;
                self.interaction.links = links;
                self.interaction.frame = None;
                self.positions=locations;
                self.reflowing=false;
                self.session.map_cover(self.meta.added_cover);
                let resume=&self.session.resume;
                let anchor=self.anchor.take().or_else(||serde_json::from_value(resume["nativeAnchor"].clone()).ok());
                let global_scroll=(self.scrolling() && anchor.is_none() && self.restore_fraction.is_none()
                    && resume["nativeScrollFraction"].is_null() && resume["locator"]["comicScrollPosition"].is_null())
                    .then(||positions::scroll(resume,self.session.reflowable())).flatten();
                let i=if let Some(loc)=anchor.filter(|_|self.session.reflowable()) {
                    self.meta.resolve(loc)
                } else if let Some(page)=positions::resolve(&self.meta,&self.positions,&resume["locator"]) {
                    page
                } else if let Some(page)=positions::chapter(&self.meta,&self.positions,&resume["epubPosition"]) {
                    page
                } else if let Some(f)=positions::ratio(resume)
                    && (self.session.reflowable() || !positions::has_page(resume)) {
                    (f*self.count().saturating_sub(1) as f64) as usize
                } else {resume["pageIndex"].as_u64().unwrap_or(0) as usize};
                for m in self.session.marks.iter_mut().chain(&mut self.session.highlights) {
                    if let Some(loc)=m.loc {m.page_index=self.meta.resolve(loc);}
                }
                let fraction=self.restore_fraction.take().unwrap_or_else(||
                    resume["nativeScrollFraction"].as_f64()
                        .or_else(|| resume["locator"]["comicScrollPosition"]["offsetRatio"].as_f64())
                        .unwrap_or(0.) as f32);
                let resume_auto = self.scroller.auto;
                self.index_pairs();
                self.index_scroll();
                if self.prefs.mode==Flow::Auto && self.facing.decided.is_none() && self.session.kind=="comic" {
                    self.facing.resume=Some((i,fraction));
                }
                if let Some(index) = self.session.requested_mark.take() && self.follow_mark(index, w, cx) { return; }
                if let Some(percent)=global_scroll {
                    let (page,local)=self.scroll_target(percent);
                    self.jump_at(page,local,w,cx);
                } else { self.jump_at(i,fraction,w,cx); }
                if resume_auto { self.auto_scroll(cx); }
            }
            Event::Measured(index, size, tiled) if index < self.count() => {
                self.facing.known.insert(index);
                if tiled {self.facing.tiled.insert(index);}
                let checkpoint = self.scroll_checkpoint();
                Arc::make_mut(&mut self.meta.sizes)[index] = size;
                self.facing.measured(size);
                if self.scrolling() {
                    self.update_scroll_metrics(checkpoint);
                    if let Some((target, destination)) = self.facing.deferred && index == target {
                        self.jump_to(target, destination, w, cx);
                    }
                } else if self.spread() && size.w>size.h {
                    let follow=self.tray_pages().contains(&self.first_of(self.page));
                    self.index_pairs();
                    self.select_page(self.selected_page());
                    if follow {self.follow_tray();}else{self.move_strip(0.,0.);}
                    if !gpui::Focusable::focus_handle(&self.page_input,cx).is_focused(w) {self.reset_position_bar(w,cx);}
                    if let Some(a)=&self.animation && self.first_of(a.target)!=a.target {
                        self.cancel_motion(w,cx);
                    }
                }
                self.desired.clear();
            }
            Event::Painted(key,image,text,painted_marks) if key.generation==self.generation=>{
                // The viewport may change twice while a worker is finishing a page.
                // Keep an existing GPU texture if that second request was redundant.
                self.cache.entry(key).or_insert(Tile{image,text,painted_marks,ambient:None,used:self.tick});
                if !key.small && key.selection.is_none() {self.reveal_hit(key.index,w,cx);}
            }
            Event::Sound(settings)=>{
                self.prefs.audio=Some(settings);
                self.soundtrack.enabled=true;
            }
            Event::Cue(token,epoch,bytes)=>self.embedded_audio(token,epoch,bytes,w,cx),
            Event::Artwork(id,picture)=>self.artwork_ready(id,picture,w,cx),
            Event::Failed(key) if key.generation==self.generation=>{
                if self.follow_hit==Some(key.index) && !key.small && key.selection.is_none() {self.follow_hit=None;}
                if self.facing.deferred.is_some_and(|(target,_)|target==key.index) {self.facing.deferred=None;}
                self.invalid.insert(key);
            }
            Event::Found(id,hits,done) if id==self.query_id=>{
                self.results.extend(hits);
                self.finding = !done;
                if done && self.found.is_some_and(|i|i>=self.results.len()) {self.found=None;}
            }
            Event::Transcript(id,layout,page,text) if layout==self.generation=>self.transcript(id,page,text,w,cx),
            Event::Error|Event::EmptyPublication=>{
                self.empty_epub=matches!(event,Event::EmptyPublication);
                if !self.empty_epub && !self.fatal && !self.session.proof{
                    use crate::telemetry::{self,Area,Fault,Format};
                    telemetry::fault(Area::Viewer,Fault::Open,Some(Format::book(self.session.path())));
                }
                self.stop_reading();self.fatal=true;self.reflowing=false;
            }
            _=>return,
        }
        cx.notify();
    }

    fn save(&mut self) {
        if self.session.proof || self.count()==0 || self.saved || self.reflowing || self.fatal {return;}
        if self.facing.deferred.is_some() || (self.session.kind=="comic" && self.prefs.mode==Flow::Auto
            && self.facing.decided.is_none()) {return;}
        let (origin, fraction) = self.scroll_checkpoint();
        // Comic resume reads the page index directly. Text and EPUB use the
        // native anchor, so their displayed page can stay on the active chapter.
        let page = if self.session.kind == "comic" { origin } else { self.page };
        let complete=if self.scrolling() {self.scroll_position()+1.>=self.scroll_limit()}
            else {self.end_of(page)+1==self.count()};
        let mut state=json!({"pageIndex":page,"pageCount":self.count(),"completed":complete,
            "nativeAddedCover":self.meta.added_cover,"nativeAnchor":self.loc(origin),"nativeScrollFraction":fraction,
            "updatedAt":chrono::Local::now().timestamp_millis()});
        if self.scrolling() {
            state["scrollPercent"] = json!(self.scroll_percent() * 100.);
            // A PDF can become active before its top reaches the viewport.
            // Save the global percentage in that case, never a negative fraction.
            if self.session.kind == "pdf" && origin != page { state["nativeScrollFraction"] = Value::Null; }
        }
        if let Some(loc)=positions::portable(&self.meta,&self.positions,origin) {state["locator"]=loc;}
        let elapsed=self.last_active.elapsed().as_secs_f64();
        self.last_active=Instant::now();
        let mut prefs=self.prefs.clone();
        // A book-specific fallback must not change the preferred mode for the next EPUB.
        if self.original_only {prefs.style(self.session.prefs.optimized);}
        self.writer.save(storage::Record{state,prefs,singles:self.session.singles.clone(),marks:self.session.marks.clone(),
            highlights:self.session.highlights.clone(),elapsed});
    }

    fn finish(&mut self) {
        if self.saved {return;}
        self.adjacent.request.cancel();
        self.page_events.close();
        self.save();
        self.stop_reading();
        self.facing.pending=None;
        self.soundtrack=Default::default();
        self.writer.finish();
        self.saved=true;
        if !self.session.proof {VERSION.fetch_add(1,Ordering::Relaxed);}
    }

    fn message(&mut self,s:impl Into<String>,cx:&mut Context<Self>) {
        self.notify_message(Tone::Info, s, cx);
    }

    fn notify_message(&mut self, tone: Tone, text: impl Into<String>, cx: &mut Context<Self>) {
        self.notice_state.accept(tone, false, Instant::now());
        self.notice = Some(text.into());
        self.notice_state.schedule(VIEWER_DURATION, cx, |s| (&s.notice_state, &mut s.notice));
        cx.notify();
    }
}

#[cfg(test)]
mod cover_tests {
    use super::*;

    #[test]
    fn old_bookmarks_and_highlights_follow_the_spine_only_once() {
        let mark=Mark{page_index:5,loc:Some((3,51)),text:"본문".into(),start:1,end:7,color:0,
            created_at:String::new(),imported:None,source_id:None,marker_color:None,extra:Default::default()};
        let mut session=Session{proof:false,singles:Default::default(),paths:Arc::from([]),index:0,kind:"epub",snapshot:None, _snapshot_lock: None, shared:None, progress:None,
            requested_mark:None,_reading_lock:None,
            resume:json!({"nativeAnchor":[3,50]}),prefs:Preferences::default(),
            marks:vec![mark.clone()],highlights:vec![mark],motion:"full".into()};
        for _ in 0..2 {
            session.map_cover(true);
            assert_eq!(session.resume["nativeAnchor"],json!([4,50]));
            assert_eq!(session.marks[0].loc,Some((4,51)));
            assert_eq!(session.highlights[0].loc,Some((4,51)));
        }
        session.map_cover(false);
        assert_eq!(session.resume["nativeAnchor"],json!([3,50]));
        assert_eq!(session.marks[0].loc,Some((3,51)));
        session.resume=json!({"locator":{"normalizedPosition":0.57}});
        session.map_cover(true);
        assert_eq!(session.resume["locator"]["normalizedPosition"],0.57);
        assert!(session.resume["nativeAnchor"].is_null());
    }
}

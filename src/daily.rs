//! Daily recommendations are keyed by the original path. IDs are valid for one catalog only.
use crate::*;
use crate::style::Visibility;
use std::{cell::Cell,rc::Rc};
mod volume;
mod state;
mod picker;
mod preferences;
mod shuffle;

pub use state::{Saved,PREFERENCES,RECORD};
use state::Preferences;

const LIMIT:usize=8;
const INTERVAL:Duration=Duration::from_secs(7);

fn today()->String { chrono::Local::now().date_naive().to_string() }
fn seed()->u32 { uuid::Uuid::new_v4().as_u128() as u32 }

#[derive(PartialEq,Eq,Clone,Copy)]
enum Request { Today, Shuffle, Apply }

pub struct Daily {
    saved:Saved,
    initialized:bool,
    stamp:String,
    options:picker::Options,
    draft:Preferences,
    query:Entity<TextInput>,
    lists: [ScrollHandle; 4],
    exclusion_focus: [FocusHandle; 2],
    group_highlight: [Visibility; 3],
    search_focus: Visibility,
    error:Option<String>,
    job:Option<Request>,
    ticket:u64,
    motion:Option<shuffle::Motion>,
    last_column: Option<usize>,
    anchor:Rc<Cell<Option<Bounds<Pixels>>>>,
    pub focus:FocusHandle,
    hover:bool,
    previous_book: Option<usize>,
    backwards: bool,
    reveal: Visibility,
    pub(crate) jacket: dashboard::JacketCache,
    cover_motion: Visibility,
    pub(crate) cover_hover: bool,
    due:Option<Instant>,
}

impl Daily {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let query=cx.new(|cx|TextInput::folder_field("장르 검색",cx));
        cx.observe(&query,|_,_,cx|cx.notify()).detach();
        Self {
            saved:Saved::default(),initialized:false,stamp:String::new(),options:Default::default(),
            draft:Default::default(),query,error:None,lists: Default::default(),
            exclusion_focus: std::array::from_fn(|_| cx.focus_handle()),
            group_highlight: Default::default(), search_focus: Default::default(),
            job:None,ticket:0,motion:None,last_column:None,anchor:Rc::default(),focus:cx.focus_handle(),
            hover:false,due:None,
            previous_book: None, backwards: false, reveal: Visibility::new(false),
            jacket: dashboard::JacketCache::default(),
            cover_motion: Visibility::new(false), cover_hover: false,
        }
    }

    pub(crate) fn slide(&mut self, id: usize, focused: bool, reduced: bool, w: &mut Window) -> (f32, f32, f32) {
        if self.previous_book != Some(id) {
            self.previous_book = Some(id);
            self.reveal = Visibility::new(false);
        }
        let fraction = self.reveal.ease_out(true, 280., reduced, w);
        let offset = (1. - fraction) * if self.backwards { -16. } else { 16. };
        let hover = self.cover_motion.ease_out(!reduced && (self.cover_hover || focused), 300., reduced, w);
        (offset, 0.35 + 0.65 * fraction, hover)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn moving(&self) -> bool { self.reveal.running() || self.cover_motion.running() }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn preferences_moving(&self) -> bool {
        self.search_focus.running() || self.group_highlight.iter().any(Visibility::running)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn jacket_probe(&self) -> serde_json::Value {
        let b = self.anchor.get().map(|b| [b.left(), b.top(), b.size.width, b.size.height].map(f32::from));
        serde_json::json!({ "bounds": b, "frame": self.jacket.frame(), "hover": self.cover_hover })
    }

    pub fn filtered(&self)->bool {self.saved.preferences.active()}

    pub fn loading(&self)->bool { self.job.is_some() || self.motion.as_ref().is_some_and(shuffle::Motion::exiting) }

    pub fn ready(&self)->bool { self.initialized && !self.loading() }

    pub fn hover(&mut self,hover:bool) {
        self.hover=hover;
        self.due=None;
    }

    pub fn anchor(&self)->impl IntoElement {
        let anchor=self.anchor.clone();
        canvas(move |bounds,_,_|anchor.set(Some(bounds)),|_,_,_,_|{}).absolute().size_full()
    }

    fn tick(&mut self,enabled:bool,now:Instant)->bool {
        let active=enabled && !self.hover && !self.loading();
        advance(&mut self.due,active,now)
    }
}

fn advance(deadline:&mut Option<Instant>,enabled:bool,now:Instant)->bool {
    if !enabled {*deadline=None;return false;}
    let due=deadline.get_or_insert(now+INTERVAL);
    if now<*due {return false;}
    *due=now+INTERVAL;
    true
}

#[cfg(test)]
pub(crate) fn audit(lib:&Library) {
    use picker::{Picker,Source};
    let day=today();
    let start=Instant::now();
    let mut p=Picker::new(&Saved::default(),day.clone(),124456,false);
    let mut max=Duration::ZERO;
    let checked=Cell::new(0usize);
    let n=lib.registered().len();
    for from in (0..n).step_by(1024) {
        let begin=Instant::now();
        let batch=Source::batch(lib,from,(from+1024).min(n));
        max=max.max(begin.elapsed());
        p.feed(batch,|path|{checked.set(checked.get()+1);path.is_file()});
    }
    let first=p.finish();
    assert_eq!(first.options.formats.iter().sum::<usize>(),n);
    assert!(first.ids.len()<=LIMIT);
    for &i in &first.ids {
        assert_eq!(lib.books[i].percent,0);
        assert!(lib.path(i).is_some_and(|p|p.is_file()));
    }
    eprintln!("daily total={} selected={} genres={} file checks={} elapsed={:?} slowest batch={:?}",
        n,first.ids.len(),first.options.genres.len(),checked.get(),start.elapsed(),max);
    let retry=Saved {record:Some(first.record),..Default::default()};
    let mut p=Picker::new(&retry,day,124456,false);
    for from in (0..n).step_by(1024).rev() {
        p.feed(Source::batch(lib,from,(from+1024).min(n)),|path|path.is_file());
    }
    assert_eq!(p.finish().ids,first.ids);
}

impl Desk {
    fn daily_index(&self)->usize { usize::from(self.lib.snapshot.is_some()) }

    pub fn prepare_daily(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.daily.initialized && !self.pending && !self.lib.roots.is_empty() {
            self.daily.initialized=true;
            let initial=&self.lib.initial_daily;
            let saved=self.workspace.daily[self.daily_index()].as_ref()
                .filter(|v|v.custom || v.preferences==initial.preferences || self.lib.annotations_deferred)
                .unwrap_or(initial).clone();
            if let Some(record)=saved.record.as_ref().filter(|r|r.day==today() && r.paths.len()<=LIMIT) {
                let lookup=|p:&str|self.lib.lookup(std::path::Path::new(p));
                let active=lookup(&record.path);
                self.lib.suggestions=record.paths.iter().filter_map(|p|lookup(p)).collect();
                self.suggestion=active.and_then(|id|self.lib.suggestions.iter().position(|i|*i==id)).unwrap_or(0);
            }
            self.daily.saved=saved;
            if self.lib.local {
                self.start_daily(Request::Today,w,cx);
            } else {
                self.daily.stamp=today();
                self.lib.suggestions.truncate(LIMIT);
            }
        }
    }

    pub fn validate_daily(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.browser.route!=Route::Dashboard || !self.lib.local || !self.daily.initialized || self.pending
            || self.daily.loading() || self.menu!=Menu::None || !w.is_window_active() {return;}
        let ticket=self.daily.ticket;
        let generation=self.generation;
        let paths=self.lib.suggestions.iter().filter_map(|&id|self.lib.path(id)).collect::<Vec<_>>();
        let work=cx.background_spawn(async move {
            paths.iter().any(|p|matches!(p.try_exists(),Ok(false)))
        });
        cx.spawn_in(w,async move |desk,cx|{
            if !work.await {return;}
            let _=desk.update_in(cx,|s,w,cx|{
                if s.generation==generation && s.daily.ticket==ticket && !s.daily.loading() && s.menu==Menu::None {
                    s.start_daily(Request::Today,w,cx);
                }
            });
        }).detach();
    }

    pub fn watch_daily(w:&mut Window,cx:&mut Context<Self>) {
        cx.spawn_in(w,async move |desk,cx|{
            loop {
                cx.background_executor().timer(Duration::from_millis(350)).await;
                if desk.update_in(cx,|s,w,cx|{
                    let home=s.work.folder() && s.browser.route==Route::Dashboard && w.is_window_active()
                        && s.menu==Menu::None && !s.pending && !s.saving_catalog && !s.opening_book;
                    if home && s.daily.initialized && s.lib.local && !s.daily.loading() && s.daily.stamp!=today() {
                        s.start_daily(Request::Today,w,cx);
                        cx.notify();
                    }
                    let visible=s.daily.anchor.get().is_some_and(|a|f32::from(a.origin.y+a.size.height)>62.
                        && f32::from(a.origin.y)<s.height-34.);
                    let enabled=home && visible && s.autoplay && s.lib.suggestions.len()>1
                        && !cx.global::<settings::Motion>().reduced(cx)
                        && !s.daily.focus.contains_focused(w, cx);
                    if s.daily.tick(enabled,Instant::now()) {
                        s.change_daily((s.suggestion+1)%s.lib.suggestions.len(), false, cx);
                    }
                }).is_err() {break;}
            }
        }).detach();
    }

    pub fn change_daily(&mut self, index: usize, backwards: bool, cx: &mut Context<Self>) {
        if index >= self.lib.suggestions.len() || index == self.suggestion { return; }
        self.daily.backwards = backwards;
        self.suggestion=index;
        self.daily.due=None;
        if let Some(record)=&mut self.daily.saved.record && let Some(path)=record.paths.get(index) {
            record.path=path.clone();
            if self.lib.local {
                self.workspace.daily[self.daily_index()]=Some(self.daily.saved.clone());
                self.workspace.changed=true;
            }
        }
        cx.notify();
    }

    pub fn reset_closed_daily(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Redraw { self.clear_shuffle(w, cx); }
        if self.browser.route != Route::Dashboard || !self.work.folder() {
            self.daily.jacket.clear(w, cx);
            self.daily.hover=false;
            self.daily.cover_hover = false;
            self.daily.previous_book = None;
            self.daily.due=None;
        }
        if matches!(self.daily.job,Some(Request::Shuffle)) && self.menu!=Menu::Redraw
            || matches!(self.daily.job,Some(Request::Apply)) && self.menu!=Menu::Recommendations {
            self.daily.ticket+=1;
            self.daily.job=None;
        }
    }

    pub fn close_daily(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let settings = self.menu == Menu::Recommendations;
        if settings && self.daily.loading() { return; }
        self.menu=Menu::None;
        self.reset_closed_daily(w, cx);
        self.daily.focus.focus(w,cx);
        self.focus_tool_control(if settings { "rec-settings" } else { "shuffle" }.into(), w, cx);
        self.daily.due=None;
        cx.notify();
    }

    pub fn shuffle_daily(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.daily.loading() || self.pending || self.saving_catalog {return;}
        self.menu=Menu::Redraw;
        self.focus.focus(w,cx);
        self.placeholders.update(self.c, w, cx);
        self.daily.motion = Some(shuffle::Motion::new(self, cx.global::<settings::Motion>().reduced(cx)));
        crate::telemetry::recommendation();
        self.start_daily(Request::Shuffle,w,cx);
    }

    fn accepts_daily(&self,generation:usize,ticket:u64,kind:Request)->bool {
        generation==self.generation && ticket==self.daily.ticket && self.daily.job==Some(kind)
            && match kind {
                Request::Shuffle=>self.menu==Menu::Redraw,
                Request::Apply=>self.menu==Menu::Recommendations,
                Request::Today=>true,
            }
    }

    fn start_daily(&mut self,kind:Request,w:&mut Window,cx:&mut Context<Self>) {
        let day=today();
        let mut saved=self.daily.saved.clone();
        if kind==Request::Apply {
            saved.preferences=self.daily.draft.clone();
            saved.preferences.revision=format!("{}-{}",chrono::Local::now().timestamp_millis(),seed());
            saved.custom=true;
            saved.record=None;
        }
        let old=saved.record.as_ref().map(|v|v.seed);
        let random=if kind==Request::Shuffle {
            let v=seed();
            if old==Some(v) {v.wrapping_add(1)} else {v}
        } else {old.unwrap_or_else(seed)};
        self.daily.job=Some(kind);
        self.daily.ticket+=1;
        self.daily.error=None;
        self.daily.due=None;
        let ticket=self.daily.ticket;
        let generation=self.generation;
        let local=self.lib.local;
        let count=self.lib.registered().len();
        let mut picker=picker::Picker::new(&saved,day,random,kind==Request::Shuffle);
        cx.spawn_in(w,async move |desk,cx|{
            for from in (0..count).step_by(1024) {
                let Ok(Some(batch))=desk.update(cx,|s,_|{
                    s.accepts_daily(generation,ticket,kind).then(||
                        picker::Source::batch(&s.lib,from,(from+1024).min(count)))
                }) else {return};
                picker=cx.background_executor().spawn(async move {
                    picker.feed(batch,|path|!local || path.is_file());
                    picker
                }).await;
            }
            let result=cx.background_executor().spawn(async move {picker.finish()}).await;
            let _=desk.update_in(cx,|s,w,cx|{
                if !s.accepts_daily(generation,ticket,kind) {return;}
                if kind == Request::Shuffle {
                    s.prepare_shuffle_result(saved, result);
                    cx.notify();
                } else {
                    s.apply_daily(kind,saved,result,w,cx);
                }
            });
        }).detach();
        cx.notify();
    }

    fn apply_daily(&mut self,kind:Request,mut saved:Saved,result:picker::Selection,w:&mut Window,cx:&mut Context<Self>) {
        if self.daily.job!=Some(kind) {return;}
        self.daily.job=None;
        self.daily.stamp=result.record.day.clone();
        saved.record=Some(result.record);
        let index=self.daily_index();
        if self.lib.local {
            if kind==Request::Today {
                if self.workspace.daily[index].as_ref()!=Some(&saved) {
                    self.workspace.daily[index]=Some(saved.clone());
                    self.workspace.changed=true;
                }
            } else if self.workspace.save_daily(index,saved.clone(),self.automated).is_err() {
                if kind==Request::Apply {
                    self.daily.error=Some("추천 취향을 저장하지 못했습니다. 다시 시도해 주세요.".into());
                } else {
                    self.shuffle_failed();
                }
                cx.notify();
                return;
            }
        }
        self.daily.options=result.options;
        self.daily.saved=saved;
        self.lib.suggestions=result.ids;
        self.suggestion=result.at;
        self.daily.backwards = false;
        match kind {
            Request::Apply => self.close_daily(w, cx),
            Request::Shuffle => self.finish_shuffle(w, cx),
            Request::Today => {}
        }
        cx.notify();
    }

    pub fn probe_daily(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        match op {
            "organize-daily"=>self.go(Route::Dashboard,w,cx),
            #[cfg(feature = "visual-checks")]
            op if op.starts_with("organize-daily-jacket-") => {
                assert!(self.automated && self.lib.shared.is_none() && self.browser.route == Route::Dashboard);
                self.autoplay = false;
                let action = op.trim_start_matches("organize-daily-jacket-");
                cx.set_global(if action == "reduced" { settings::Motion::Reduced } else { settings::Motion::Full });
                if matches!(action, "photo" | "text") {
                    let id = self.lib.suggestions[self.suggestion];
                    self.lib.books[id].cover = None;
                    let image = (action == "photo").then(|| {
                        art::texture(image::RgbaImage::from_pixel(320, 240, image::Rgba([28, 62, 170, 255])))
                    });
                    if let Some(Some(old)) = self.pictures.insert(id, image) { cx.drop_image(old, Some(w)); }
                }
                let position = if matches!(action, "hover" | "reduced") {
                    self.daily.anchor.get().expect("recommendation").center()
                } else { point(px(4.), px(4.)) };
                w.on_next_frame(move |w, cx| {
                    w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                });
            }
            "organize-daily-settings"=>self.open_preferences(w,cx),
            "organize-daily-filter"=>self.daily.draft.formats=vec!["epub".into()],
            "organize-daily-apply"=>self.start_daily(Request::Apply,w,cx),
            "organize-daily-exclude"=>self.exclude_current(false),
            "organize-daily-restore"=>self.daily.draft.excluded_books.clear(),
            "organize-daily-reset"=>self.daily.draft=Preferences::default(),
            "organize-daily-cancel"=>self.close_daily(w,cx),
            "organize-daily-stop"=>{
                self.shuffle_daily(w,cx);
                self.close_daily(w,cx);
            }
            #[cfg(feature = "visual-checks")]
            op if op.starts_with("organize-daily-stage-") => {
                assert!(self.automated && self.lib.shared.is_none());
                if self.menu != Menu::Redraw { self.shuffle_daily(w, cx); }
                self.daily.capture_shuffle(op.trim_start_matches("organize-daily-stage-"));
            }
            "organize-daily-shuffle"=>self.shuffle_daily(w,cx),
            "organize-daily-next"=>{
                self.daily.focus.focus(w,cx);
                self.daily_key("right",w,cx);
            }
            "organize-daily-reduced"=>cx.set_global(settings::Motion::Reduced),
            _=>unreachable!(),
        }
        cx.notify();
    }

    pub fn daily_key(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>)->bool {
        if matches!(self.menu,Menu::Recommendations|Menu::Redraw) {
            if self.daily.query.read(cx).marked_range.is_some() {return true;}
            match key {
                "escape"=>self.close_daily(w,cx),
                "enter" if self.menu == Menu::Recommendations && !self.daily.loading()
                    && (self.daily.query.focus_handle(cx).is_focused(w) || self.keys.recommendation_checkbox(w)) => {
                    self.start_daily(Request::Apply, w, cx);
                }
                _=>{}
            }
            return true;
        }
        if self.browser.route!=Route::Dashboard || self.menu!=Menu::None || !self.daily.focus.is_focused(w) {return false;}
        let n=self.lib.suggestions.len();
        match key {
            "left" if n>0=>self.change_daily((self.suggestion+n-1)%n, true, cx),
            "right" if n>0=>self.change_daily((self.suggestion+1)%n, false, cx),
            "enter" if n>0=>self.read(self.lib.suggestions[self.suggestion],w,cx),
            "space" if n > 1 && !cx.global::<settings::Motion>().reduced(cx) => self.autoplay = !self.autoplay,
            "escape"=>self.focus.focus(w,cx),
            _=>return false,
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{advance,Instant,Duration};
    #[test]
    fn paused_time_does_not_stack_or_skip_books_on_return() {
        let base=Instant::now();
        let mut due=None;
        let mut tick=|enabled,t|advance(&mut due,enabled,base+Duration::from_millis(t));
        assert!(!tick(true,0));
        assert!(!tick(true,6999));
        assert!(tick(true,7000));
        assert!(!tick(false,13999));
        assert!(!tick(true,40000));
        assert!(!tick(true,46999));
        assert!(tick(true,47000));
        assert!(tick(true,107000));
        assert!(!tick(true,107001));
    }
}

//! EPUB playlists follow the visible text, including both sides of a spread.
//! Keep pause and completion independent from the currently rendered tiles.
use super::*;
use crate::audio::embedded::{Playback,State};
use leaf::epub::Track;

#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
#[serde(default)]
pub(super) struct Options {
    pub autoplay:bool,
    pub muted:bool,
    pub volume:f32,
}

impl Default for Options {
    fn default()->Self {Self{autoplay:true,muted:false,volume:0.8}}
}

impl Options {
    pub fn legacy()->Self {
        let [j]=legacy::named_preferences(["bookmanager-epub-audio"]).unwrap_or_default();
        Self{autoplay:j["autoplay"]!=false,muted:j["muted"]==true,
            volume:j["volume"].as_f64().unwrap_or(0.8).clamp(0.,1.) as f32}
    }

    pub fn gain(self)->f32 {if self.muted {0.}else{self.volume.clamp(0.,1.)}}
}

#[derive(Clone)]
pub(super) struct Entry {
    pub page:usize,
    pub track:Arc<Track>,
    active:bool,
}

#[derive(Default)]
pub(super) struct Playlist {
    pub enabled:bool,
    pub menu:bool,
    pub(super) choices: Option<SelectPopup<()>>,
    pub(super) surface: Option<MenuMotion>,
    pub(super) hovered: bool,
    pub(super) opacity: Visibility,
    pub(super) playing_since: Option<Instant>,
    search: SelectSearch,
    pub suspended:bool,
    pub items:Vec<Entry>,
    pub current:Option<u64>,
    pub state:State,
    finished:HashSet<u64>,
    paused:bool,
    explicit:bool,
    request:u64,
    source:usize,
    waiting:Option<u64>,
    player:Playback,
    watch:bool,
    controls:Option<(bool,bool,f32)>,
}

impl Playlist {
    #[cfg(feature="visual-checks")]
    pub fn report(&self,o:Options)->Value {
        json!({"enabled":self.enabled,"menu":self.menu,"choices":self.cursor().is_some(),"count":self.items.len(),
            "index":self.selected(),"cursor":self.cursor(),"animated":self.playing_since.is_some(),
            "playing":self.state==State::Playing,"state":format!("{:?}",self.state),"source":self.source,
            "request":self.request,"opts":o,"manual":self.paused,"suspended":self.suspended})
    }

    pub fn entry(&self)->Option<&Entry> {
        self.items.iter().find(|it|Some(it.track.id)==self.current)
    }

    pub(super) fn selected(&self) -> usize {
        self.items.iter().position(|it| Some(it.track.id) == self.current).unwrap_or(0)
    }

    pub(super) fn cursor(&self) -> Option<usize> {
        self.choices.as_ref().filter(|p| !p.motion.closing).map(|p| p.cursor)
    }

    fn close_choices(&mut self) {
        if let Some(menu) = &mut self.choices { menu.motion.advance(false, Instant::now()); }
    }

    pub(super) fn dismiss(&mut self) {
        self.menu = false;
        self.choices = None;
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn transitioning(&self) -> bool {
        self.surface.as_ref().is_some_and(|p| p.running()) || self.opacity.running()
            || self.choices.as_ref().is_some_and(|p| p.motion.running())
    }

    fn reconcile(&mut self,list:Vec<Entry>,autoplay:bool) {
        if self.choices.is_some() && !self.items.iter().map(|it| it.track.id).eq(list.iter().map(|it| it.track.id)) {
            self.choices = None;
        }
        let ids:HashSet<_>=list.iter().map(|it|it.track.id).collect();
        self.finished.retain(|id|ids.contains(id));
        self.items=list;
        if self.current.is_none() && self.items.is_empty() {return;}
        let pending=self.items.iter().any(|it|it.active && !self.finished.contains(&it.track.id));
        if self.current.is_some_and(|id|ids.contains(&id))
            && !(self.state==State::Ended && pending)
            && (self.explicit || self.entry().is_some_and(|it|it.active) || !pending) {return;}
        self.clear();
        self.explicit=false;
        self.next(autoplay);
    }

    fn next(&mut self,autoplay:bool) {
        let next=self.items.iter().find(|it|it.active && !self.finished.contains(&it.track.id));
        if let Some(it)=next {
            self.current=Some(it.track.id);
            self.state=if autoplay && !self.paused {State::Idle}else{State::Paused};
        } else if !self.items.is_empty() {
            self.current=self.items.last().map(|it|it.track.id);
            self.state=if self.finished.is_empty(){State::Paused}else{State::Ended};
        }
    }

    fn clear(&mut self) {
        if self.current.is_some() {self.player.stop();}
        self.request+=1;
        self.source=0;
        self.waiting=None;
        self.current=None;
        self.state=State::Idle;
        self.controls=None;
    }

    fn choose(&mut self,id:u64) {
        if self.current!=Some(id) || matches!(self.state,State::Failed|State::Ended) {
            self.clear();
            self.current=Some(id);
            let mut skip=true;
            for it in &self.items {
                if it.track.id==id {skip=false;}
                if skip {self.finished.insert(it.track.id);}else{self.finished.remove(&it.track.id);}
            }
        }
        self.paused=false;
        self.explicit=true;
        self.state=State::Idle;
    }

    fn complete(&mut self,autoplay:bool) {
        if let Some(id)=self.current {self.finished.insert(id);}
        let resume=autoplay || self.explicit;
        self.clear();
        self.next(resume);
    }

    fn fallback(&mut self) {
        self.source+=1;
        self.player.stop();
        self.state=if self.entry().is_some_and(|it|self.source<it.track.sources.len()) {State::Idle}else{State::Failed};
    }

    pub fn active(&self,id:u64)->bool {
        self.current==Some(id) && matches!(self.state,State::Loading|State::Playing)
    }

    fn start_or_pause(&mut self,id:u64) {
        if self.active(id) {
            self.paused=true;
            self.explicit=false;
            self.state=State::Paused;
        } else {self.choose(id);}
    }
}

#[derive(Clone,Copy)]
pub(super) enum Cmd {Menu,Close,Choices,Select(u64),Play,Auto,Mute,Volume(i32)}

impl Reader {
    pub(super) fn close_tracks(&mut self, cx: &mut Context<Self>) {
        self.soundtrack.close_choices();
        cx.notify();
    }

    pub(super) fn choose_track(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.soundtrack;
        if !s.menu || s.suspended { return; }
        if index != s.selected() && let Some(entry) = s.items.get(index) {
            s.choose(entry.track.id);
        }
        s.close_choices();
        self.controls.focus("cue-pick", w, cx);
        cx.notify();
    }

    fn toggle_tracks(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.soundtrack;
        if !s.menu || s.suspended || s.items.is_empty() { return; }
        let Some(anchor) = self.controls.bounds("cue-pick") else { return; };
        self.controls.focus("cue-pick", w, cx);
        if s.cursor().is_some() {
            s.close_choices();
        } else {
            s.search = Default::default();
            let labels = s.items.iter().map(|it| it.track.title.clone()).collect();
            s.choices = Some(SelectPopup::new((), anchor, labels, s.selected(), s.items.len() - 1, w, cx));
        }
        cx.notify();
    }

    pub(super) fn sound_key(&mut self, e: &gpui::KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((name, _)) = self.controls.current(w) else { return false; };
        if !matches!(name, "epub-audio" | "audio-close" | "cue-play" | "cue-pick" | "cue-auto" | "cue-mute" | "cue-volume") {
            return false;
        }
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if key == "tab" && !mods.alt && !mods.platform && !mods.control {
            self.soundtrack.close_choices();
            if mods.shift { w.focus_prev(cx); } else { w.focus_next(cx); }
            self.reveal_control(w, cx);
        } else if self.soundtrack.cursor().is_some() {
            match key {
                "escape" | "f4" => self.soundtrack.close_choices(),
                "up" if mods.alt => self.soundtrack.close_choices(),
                // The select receives Enter and Space on key-up.
                "space" | "enter" => {}
                _ if !mods.platform && !mods.control => {
                    if let Some(menu) = &mut self.soundtrack.choices { menu.navigate(key, w, cx); }
                }
                _ => {}
            }
        } else if key == "escape" {
            self.soundtrack.dismiss();
            if name != "epub-audio" { w.focus(&self.focus, cx); }
        } else if name == "cue-pick" && !mods.platform && !mods.control {
            if matches!(key, "f4" | "up" | "down") {
                if !e.is_held { self.toggle_tracks(w, cx); }
            } else if let Some(prefix) = self.soundtrack.search.typed(e, w, cx) {
                let s = &self.soundtrack;
                if let Some(i) = prefix.find(s.items.len(), Some(s.selected()), |i| &s.items[i].track.title) {
                    self.choose_track(i, w, cx);
                }
            }
        } else if name == "cue-volume" && let Some(o) = self.prefs.audio {
            let current = (o.volume * 100.).round() as i32;
            let next = match key {
                "left" | "down" => current - 1,
                "right" | "up" => current + 1,
                "home" => 0,
                "end" => 100,
                "pageup" => current + 10,
                "pagedown" => current - 10,
                _ => return true,
            }.clamp(0, 100);
            if current != next { self.sound_cmd(Cmd::Volume(next), w, cx); }
        }
        cx.notify();
        true
    }

    pub(super) fn sound_cmd(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>) {
        if matches!(cmd, Cmd::Choices) { return self.toggle_tracks(w, cx); }
        let Some(o)=&mut self.prefs.audio else {return;};
        let s=&mut self.soundtrack;
        if !s.enabled {return;}
        s.close_choices();
        match cmd {
            Cmd::Menu if !s.menu => s.menu = true,
            Cmd::Menu | Cmd::Close => s.dismiss(),
            Cmd::Select(id) if !s.suspended && s.items.iter().any(|it|it.track.id==id)=>s.start_or_pause(id),
            Cmd::Play if !s.suspended=>{
                if let Some(id)=s.current {
                    if s.state==State::Ended && let Some(it)=s.items.first() {s.choose(it.track.id);}
                    else {s.start_or_pause(id);}
                }
            }
            Cmd::Auto=>{
                o.autoplay= !o.autoplay;
                s.explicit=false;
                if o.autoplay {s.paused=false;}
            }
            Cmd::Mute=>o.muted= !o.muted,
            Cmd::Volume(value)=>{o.volume=value.clamp(0,100) as f32/100.;o.muted=false;}
            _=>return,
        }
        if matches!(cmd,Cmd::Auto|Cmd::Mute) || matches!(cmd,Cmd::Volume(_)) && !matches!(self.drag,Some(Drag::Volume(..))) {self.save();}
        match cmd {
            Cmd::Menu => self.controls.focus("epub-audio", w, cx),
            Cmd::Play => self.controls.focus("cue-play", w, cx),
            Cmd::Auto => self.controls.focus("cue-auto", w, cx),
            Cmd::Mute => self.controls.focus("cue-mute", w, cx),
            Cmd::Volume(_) => self.controls.focus("cue-volume", w, cx),
            _ => w.focus(&self.focus, cx),
        }
        cx.notify();
    }

    pub(super) fn sound_volume(&mut self,x:f32,left:f32,width:f32,w:&mut Window,cx:&mut Context<Self>) {
        let volume=((x-left)/width*100.).round().clamp(0.,100.) as i32;
        if self.prefs.audio.is_some_and(|o|o.muted || (o.volume*100.).round() as i32!=volume) {
            self.sound_cmd(Cmd::Volume(volume),w,cx);
        }
    }

    fn visible_cues(&self)->Vec<Entry> {
        let area=self.stage();
        let mut list=Vec::<Entry>::new();
        let mut found=HashMap::<u64,usize>::new();
        for p in self.places(self.page) {
            let Some(text)=self.text_at(p.index) else {continue;};
            let size=self.meta.sizes[p.index];
            let dx=p.rect.w/size.w;
            let dy=p.rect.h/size.h;
            for cue in &text.cues {
                let r=cue.rect;
                let x=p.rect.x+r.x*dx;
                let y=p.rect.y+r.y*dy;
                if x>=area.w || y>=area.h || x+r.w*dx<=0. || y+r.h*dy<=0. {continue;}
                for track in cue.tracks.iter() {
                    if let Some(&at)=found.get(&track.id) {
                        list[at].active|=cue.active;
                    } else {
                        found.insert(track.id,list.len());
                        list.push(Entry{page:p.index,track:track.clone(),active:cue.active});
                    }
                }
            }
        }
        list
    }

    pub(super) fn sound_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if !self.soundtrack.enabled {return;}
        let o=self.prefs.audio.unwrap_or_default();
        let ready=self.ready(self.page) && self.animation.is_none() && !self.fatal;
        let items=ready.then(||self.visible_cues());
        let s=&mut self.soundtrack;
        if let Some(items)=items {s.reconcile(items,o.autoplay);}
        if s.waiting.is_some_and(|layout|layout!=self.generation) {
            s.request+=1;
            s.waiting=None;
        }
        s.suspended=self.voice.state().0 || self.voice.preview.is_some() || !self.automated && !w.is_window_active();
        let auto=o.autoplay && s.entry().is_some_and(|it|it.active);
        let pause=s.paused || s.suspended || !(s.explicit || auto) || self.fatal || !ready && self.animation.is_none();
        let controls=(pause,s.suspended || self.fatal,o.gain());
        if s.controls!=Some(controls) {
            s.controls=Some(controls);
            s.player.update(controls.0,controls.1,controls.2);
        }
        if s.current.is_none() || matches!(s.state,State::Ended|State::Failed) {return;}
        if pause {s.state=State::Paused;return;}
        let state=s.player.status();
        if state==State::Ended {
            s.complete(o.autoplay);
            if s.state==State::Ended || s.current.is_none() {return;}
        } else if state==State::Failed {
            s.fallback();
            if s.state==State::Failed {return;}
        }
        s.state=if matches!(s.player.status(),State::Playing|State::Paused) {State::Playing}else{State::Loading};
        if s.waiting.is_none() && s.player.status()==State::Idle && ready
            && let Some((page,id))=s.entry().map(|it|(it.page,it.track.id)) {
            s.request+=1;
            s.waiting=Some(self.generation);
            if self.sender.send(Task::Cue(s.request,self.generation,page,id,s.source)).is_err() {
                s.waiting=None;
                s.state=State::Failed;
            }
        }
        if !s.watch && s.waiting.is_none() && matches!(s.state,State::Playing|State::Loading) {
            s.watch=true;
            cx.spawn(async move |view,cx|{
                loop {
                    cx.background_executor().timer(Duration::from_millis(42)).await;
                    if !view.update(cx,|r,cx|{
                        let s=&mut r.soundtrack;
                        let keep=matches!(s.state,State::Playing|State::Loading) && s.waiting.is_none();
                        if keep && s.state!=s.player.status() {cx.notify();}
                        s.watch=keep;
                        keep
                    }).unwrap_or(false) {break;}
                }
            }).detach();
        }
    }

    pub(super) fn embedded_audio(&mut self,token:u64,epoch:u64,bytes:Vec<u8>,w:&mut Window,cx:&mut Context<Self>) {
        let s=&mut self.soundtrack;
        if token!=s.request || s.waiting!=Some(epoch) {return;}
        s.waiting=None;
        if epoch!=self.generation {return;}
        let Some(entry)=s.entry() else {return;};
        let track=entry.track.clone();
        // Check the viewport once more. Neither a late reply nor a closed
        // preview may start audio that the reader can no longer see.
        if !self.ready(self.page) || !self.visible_cues().iter().any(|it|it.track.id==track.id)
            || self.voice.state().0 || !self.automated && !w.is_window_active() {return;}
        let s=&mut self.soundtrack;
        if s.state==State::Paused {return;}
        let gain=self.prefs.audio.unwrap_or_default().gain();
        if bytes.is_empty() || s.player.start(track,bytes,gain,self.automated).is_err() {s.fallback();}
        s.controls=None;
        self.sound_tick(w,cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id:u64)->Entry {
        Entry{page:0,active:true,track:Arc::new(Track{id,title:String::new(),sources:vec!["1".into(),"2".into()],
            volume:1.,repeat:false,begin:0.,end:None})}
    }

    #[test]
    fn range_does_not_restart_on_page_turn_but_reentering_the_view_replays() {
        let mut s=Playlist::default();
        s.reconcile(vec![entry(1)],true);
        s.state=State::Playing;
        let token=s.request;
        let mut next=entry(1);
        next.page=1;
        s.reconcile(vec![next.clone()],true);
        assert_eq!((s.state,s.request,s.entry().unwrap().page),(State::Playing,token,1));
        s.complete(true);
        s.reconcile(vec![next.clone()],true);
        assert_eq!(s.state,State::Ended);
        s.reconcile(vec![next.clone(),entry(2)],true);
        assert_eq!((s.current,s.state),(Some(2),State::Idle));
        s.reconcile(vec![],true);
        s.reconcile(vec![next],true);
        assert_eq!((s.current,s.state),(Some(1),State::Idle));
    }

    #[test]
    fn manual_pause_stays_across_pages_and_fallback_is_bounded() {
        let mut s=Playlist::default();
        s.reconcile(vec![entry(1)],false);
        assert_eq!(s.state,State::Paused);
        s.start_or_pause(1);
        s.state=State::Loading;
        s.start_or_pause(1);
        s.reconcile(vec![],true);
        s.reconcile(vec![entry(2),entry(3)],true);
        assert!(s.paused && s.state==State::Paused);
        s.start_or_pause(3);
        assert!(!s.paused && s.current==Some(3) && s.finished.contains(&2));
        s.fallback();
        assert_eq!((s.state,s.source),(State::Idle,1));
        s.fallback();
        assert_eq!(s.state,State::Failed);
        s.choose(3);
        s.complete(true);
        assert_eq!(s.state,State::Ended);
    }
}

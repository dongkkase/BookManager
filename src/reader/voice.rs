use super::*;
use crate::narration::{options::{Engine,Options,Voice},stream::{Audio,Packet,Page,Stream}};
use leaf::neural::{Settings,Profile,VOICES};
use rodio::{Player,buffer::SamplesBuffer};
use crossbeam_channel::TryRecvError;
mod actions;
mod transition;
pub(super) use transition::Layers;
mod choices;
mod style;
pub(super) use style::Range as StyleRange;
pub(super) use choices::{Choice, system_voices};

pub(super) fn language() -> &'static str {
    crate::interface::LANGUAGES[crate::interface::current()].0
}

#[derive(Clone,Copy,PartialEq,Default)]
pub(super) enum Sheet { #[default] Voices,Rate,Style }

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum StyleImport {
    #[default]
    Ready,
    Reading,
    Failed,
}

#[derive(Clone,Copy,PartialEq)]
pub(super) enum Cmd {
    Open,Close,Manage,Play,Stop,Move(i32),Auto,Sheet(Sheet),Value(i32),Pick(Engine,usize),Listen(Engine,usize),
    Preview(Option<usize>),Reset,Allow(usize),Advanced(usize),StyleMenu(usize),PickStyle(usize,usize),
    Adjust(StyleRange,i32),Import(usize),Clear(usize),Effects(usize),Soften,
}

#[derive(Default,Clone,Copy,PartialEq)]
enum Mode { #[default] Read,Selection,Preview(Option<usize>),Seek }

struct Start {
    mode:Mode,
    direction:i32,
    from:usize,
    text:Option<String>,
}

struct Pass {
    stream:Stream,
    current:usize,
    mode:Mode,
    advance:bool,
    paused:bool,
    next:Option<usize>,
    direction:i32,
    waiting:bool,
    queued:usize,
    held:Option<Packet>,
    played:bool,
    reported:Option<bool>,
    player:Option<Arc<Player>>,
    speech:speech::Speech,
    grace:Option<Instant>,
    silent_until:Option<Instant>,
}

impl Drop for Pass {
    fn drop(&mut self) {
        if let Some(p)=&self.player {p.stop();}
        self.speech.stop();
    }
}

impl Pass {
    fn active(&self)->bool {
        let (speaking,paused)=self.speech.status();
        speaking || paused || self.grace.is_some_and(|t|Instant::now()<t)
            || self.silent_until.is_some_and(|t|Instant::now()<t)
            || self.player.as_ref().is_some_and(|p|!p.empty())
    }

    fn toggle(&mut self) {
        self.paused = !self.paused;
        if let Some(p)=&self.player {
            if self.paused {p.pause();} else {p.play();}
        }
        self.speech.toggle();
    }

    fn play(&mut self,audio:Audio,o:&Options,voices:&[Voice],silent:bool)->Result<()> {
        match audio {
            Audio::Silent=>self.silent_until=Some(Instant::now()+Duration::from_millis(if silent {750}else{50})),
            Audio::Text(s)=>{
                anyhow::ensure!(!silent && self.speech.start(&s,(o.rate*100.).round() as i32,o.system_voice(language(),voices)),
                    "시스템에서 선택한 낭독 음성을 사용할 수 없습니다.");
                self.grace=Some(Instant::now()+Duration::from_millis(175));
            }
            Audio::Samples(player,pcm,rate,channels,_)=>{
                anyhow::ensure!(!silent,"검증 중에는 소리를 출력하지 않습니다.");
                player.set_speed(o.rate as f32);
                player.append(SamplesBuffer::new(channels.try_into()?,rate.try_into()?,pcm));
                self.player=Some(player);
            }
        }
        self.played=true;
        Ok(())
    }
}

pub(super) struct Bar {
    pub open:bool,
    pub sheet:Sheet,
    pub voices:Vec<Voice>,
    pub settings:Arc<Options>,
    history:crate::narration::history::History,
    pub ready:bool,
    pub available: [bool; 3],
    pub focus_selected: bool,
    pub listening: Option<(Engine, usize)>,
    request: u64,
    pub advanced:[bool;3],
    pub dropdown: Option<SelectPopup<usize>>,
    select_search: crate::style::SelectSearch,
    pub changed: Option<transition::Transition>,
    pub preview:Option<Option<usize>>,
    loading:bool,
    epoch:u64,
    current:Option<Pass>,
    saves:Option<crossbeam_channel::Sender<Arc<Options>>>,
    import:u64,
    pub style_import: StyleImport,
    pub cleared_role: Option<usize>,
}

impl Default for Bar {
    fn default()->Self {
        Self{open:false,sheet:Sheet::Voices,voices:vec![],settings:Arc::new(Options::parse(&Value::Null,100)),
            history:Default::default(),ready:false,available:[false;3],focus_selected:false,listening:None,request:0,
            advanced:[false;3],dropdown:None,changed:None,preview:None,loading:false,epoch:0,current:None,saves:None,import:0,
            select_search: Default::default(),
            style_import:StyleImport::Ready,cleared_role:None}
    }
}

impl Bar {
    pub fn state(&self)->(bool,bool,bool) {
        self.current.as_ref().map_or((false,false,false),|r|(true,r.paused,!r.played))
    }

    pub fn role(&self,i:usize)->&Profile {
        let s=&self.settings.supertonic_reading;
        match i {1=>&s.dialogue,2=>&s.thought,_=>&s.narration}
    }
}

impl Reader {
    pub(super) fn stop_reading(&mut self) {
        self.voice.epoch=self.voice.epoch.wrapping_add(1);
        self.voice.listening=None;
        self.voice.preview=None;
        if self.voice.current.take().is_some() {let _=self.sender.send(Task::StopReading);}
    }

    fn read_more(&self,pass:&mut Pass)->Result<()> {
        if let Some(first)=pass.next && !pass.waiting && pass.queued<4 {
            pass.waiting=true;
            self.sender.send(Task::Read(self.voice.epoch,self.generation,first,self.end_of(first)))
                .map_err(|_|anyhow::anyhow!("이 책에서 낭독할 글을 가져올 수 없습니다."))?;
        }
        Ok(())
    }

    pub(super) fn transcript(&mut self,id:u64,page:usize,text:Result<String>,w:&mut Window,cx:&mut Context<Self>) {
        if id!=self.voice.epoch {return;}
        let Some(mut pass)=self.voice.current.take() else {return;};
        if pass.next!=Some(page) || !pass.waiting {self.voice.current=Some(pass);return;}
        pass.waiting=false;
        let result=(||->Result<bool>{
            let text=text?;
            if !text.chars().any(char::is_alphanumeric) {
                pass.next=self.neighbor(page,pass.direction);
            } else if pass.mode==Mode::Seek {
                self.jump(page,w,cx);
                return Ok(false);
            } else {
                pass.stream.queue(Page{page,text})?;
                pass.queued+=1;
                pass.direction=1;
                pass.next=if pass.advance {self.neighbor(page,1)} else {None};
            }
            if pass.next.is_none() {
                pass.stream.finish();
                if !pass.played && pass.queued==0 {
                    self.notify_message(Tone::Warning, "읽을 텍스트가 없습니다.", cx);
                    return Ok(false);
                }
            }
            self.read_more(&mut pass)?;
            Ok(true)
        })();
        match result {
            Ok(true)=>self.voice.current=Some(pass),
            other=>{
                let _=self.sender.send(Task::StopReading);
                if let Err(e)=other {self.notify_message(Tone::Error, e.to_string(), cx);}
            }
        }
        cx.notify();
    }

    fn play_text(&mut self,start:Start,o:Arc<Options>,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        let Start{mode,direction,from,text}=start;
        self.stop_reading();
        anyhow::ensure!(!self.reflowing && self.count()>0,"본문을 준비하고 있습니다.");
        self.cancel_motion(w,cx);
        self.scroller.stop();
        let stream=Stream::new(o.clone(),self.automated,self.session.shared.clone(),self.voice.history.clone())?;
        let mut pass=Pass{stream,current:self.page,mode,advance:o.auto_advance && mode==Mode::Read,
            paused:false,next:Some(from),direction,waiting:false,queued:0,held:None,played:false,reported:None,
            player:None,speech:Default::default(),grace:None,silent_until:None};
        if let Some(text)=text {
            anyhow::ensure!(text.chars().any(char::is_alphanumeric),"선택한 부분에 읽을 수 있는 글이 없습니다.");
            pass.stream.queue(Page{page:self.page,text})?;
            pass.next=None;
            pass.queued=1;
            pass.stream.finish();
        } else {self.read_more(&mut pass)?;}
        self.voice.preview=match mode {Mode::Preview(idx)=>Some(idx),_=>None};
        self.voice.current=Some(pass);
        let epoch=self.voice.epoch;
        cx.spawn_in(w,async move|weak,cx|{
            loop {
                cx.background_executor().timer(Duration::from_millis(32)).await;
                if !matches!(weak.update_in(cx,|s,w,cx|s.poll_voice(epoch,w,cx)),Ok(true)) {break;}
            }
        }).detach();
        Ok(())
    }

    fn poll_voice(&mut self,id:u64,w:&mut Window,cx:&mut Context<Self>)->bool {
        if id!=self.voice.epoch {return false;}
        let Some(mut pass)=self.voice.current.take() else {return false;};
        let result=(||->Result<bool>{
            if pass.current!=self.page || self.reflowing || self.saved || self.fatal {return Ok(false);}
            if pass.paused {return Ok(true);}
            let active=pass.active();
            if active && pass.player.as_ref().is_none_or(|p|p.len()>1) {return Ok(true);}
            let packet=match pass.held.take() {
                Some(p)=>p,
                None=>match pass.stream.replies.try_recv() {
                    Ok(p)=>p?,
                    Err(TryRecvError::Empty)=>return Ok(true),
                    Err(TryRecvError::Disconnected)=>return Ok(active),
                }
            };
            if packet.page!=self.page {
                if active {pass.held=Some(packet);return Ok(true);}
                self.jump(packet.page,w,cx);
                pass.current=self.page;
                if pass.current!=packet.page {return Ok(false);}
                pass.held=Some(packet);
                return Ok(true);
            }
            if !self.ready(self.page) && !self.scrolling() {
                anyhow::ensure!(self.places(self.page).iter().all(|p|!self.invalid.contains(&p.key)),"해당 쪽을 그릴 수 없습니다.");
                pass.held=Some(packet);
                return Ok(true);
            }
            let model=match &packet.audio{
                Audio::Silent=>None,
                Audio::Text(_)=>Some(false),
                Audio::Samples(_,_,_,_,fallback)=>Some(*fallback),
            };
            pass.play(packet.audio,&self.voice.settings,&self.voice.voices,self.automated)?;
            if let Some(fallback)=model && pass.reported!=model{
                pass.reported=model;
                crate::telemetry::speech(crate::telemetry::Format::book(self.session.path()),self.voice.settings.engine,fallback);
            }
            if packet.last {
                pass.queued=pass.queued.saturating_sub(1);
                self.read_more(&mut pass)?;
            }
            cx.notify();
            Ok(true)
        })();
        match result {
            Ok(true)=>{self.voice.current=Some(pass);true}
            other=>{
                self.voice.listening=None;
                self.voice.preview=None;
                let _=self.sender.send(Task::StopReading);
                if let Err(e)=other {self.notify_message(Tone::Error, e.to_string(), cx);}
                cx.notify();
                false
            }
        }
    }
}

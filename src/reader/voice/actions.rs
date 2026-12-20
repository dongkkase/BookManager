use super::*;
use crate::narration::options::{OPENAI,GOOGLE};
use leaf::neural::{Custom,PRESETS};
use gpui::PathPromptOptions;

fn role(s:&mut Settings,i:usize)->&mut Profile {
    match i {1=>&mut s.dialogue,2=>&mut s.thought,_=>&mut s.narration}
}

fn cycle(i:usize,d:i32,n:usize)->usize {(i as i32+d).rem_euclid(n as i32) as usize}

fn step(v:f64,d:i32,units:f64,low:f64,high:f64)->f64 {
    (((v*units).round()+d as f64)/units).clamp(low,high)
}

impl Reader {
    fn load_voice(&mut self,then:Cmd,w:&mut Window,cx:&mut Context<Self>) {
        if self.voice.loading {return;}
        if self.automated {
            self.voice.ready=true;
            self.voice.settings=Arc::new(Options::parse(&Value::Null,self.prefs.speech_rate));
            if then!=Cmd::Open {self.voice_cmd(then,w,cx);}
            return;
        }
        self.voice.loading=true;
        let original=self.prefs.speech_rate;
        let token=self.voice.epoch;
        let page=self.page;
        let task=cx.background_spawn(async move {Options::load(original)});
        cx.spawn_in(w,async move |weak,cx|{
            let options=task.await;
            let _=weak.update_in(cx,|s,w,cx|{
                if s.saved {return;}
                s.voice.loading=false;
                match options {
                    Ok(mut options)=>{
                        let mut voices=speech::voices();
                        voices.sort_by_key(|v|(!v.lang.starts_with("ko"),v.lang.clone(),v.name.clone()));
                        if !options.voice_uri.is_empty() && let Some(v)=voices.iter().find(|v|v.name==options.voice_uri) {
                            options.voice_uri=v.id.clone();
                        }
                        s.voice.voices=voices;
                        s.voice.settings=Arc::new(options);
                        s.voice.ready=true;
                        if then!=Cmd::Open && token==s.voice.epoch && page==s.page && s.voice.open {
                            s.voice_cmd(then,w,cx);
                        }
                    }
                    Err(_)=>s.message("낭독 설정을 읽지 못했습니다. 기존 설정 파일을 확인하세요.",cx),
                }
                cx.notify();
            });
        }).detach();
    }

    fn save_voice(&mut self,cx:&mut Context<Self>) {
        if self.automated || !self.voice.ready {return;}
        if self.voice.saves.is_none() {
            let (tx,rx)=crossbeam_channel::unbounded::<Arc<Options>>();
            let (error,alerts)=async_channel::bounded(1);
            let result=std::thread::Builder::new().name("reader-voice-settings".into()).spawn(move||{
                while let Ok(mut o)=rx.recv() {
                    for next in rx.try_iter() {o=next;}
                    if o.save().is_err() {let _=error.try_send(());}
                }
            });
            if result.is_err() {self.message("낭독 설정을 저장할 수 없습니다.",cx);return;}
            self.voice.saves=Some(tx);
            cx.spawn(async move|weak,cx|{
                while alerts.recv().await.is_ok() {
                    if weak.update(cx,|s,cx|s.message("낭독 설정을 저장할 수 없습니다.",cx)).is_err() {break;}
                }
            }).detach();
        }
        if self.voice.saves.as_ref().unwrap().send(self.voice.settings.clone()).is_err() {
            self.message("낭독 설정을 저장할 수 없습니다.",cx);
        }
    }

    fn import_style(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        if self.automated {return;}
        self.stop_reading();
        self.voice.import+=1;
        let token=self.voice.import;
        let select=cx.prompt_for_paths(PathPromptOptions{files:true,directories:false,multiple:false,
            prompt:Some("음성 스타일 JSON 선택".into())});
        cx.spawn_in(w,async move|weak,cx|{
            let Ok(Ok(Some(files)))=select.await else {return;};
            let Some(path)=files.into_iter().next() else {return;};
            let result=cx.background_spawn(async move{Custom::read(&path)}).await;
            let _=weak.update_in(cx,|s,_,cx|{
                if s.saved || token!=s.voice.import || !s.voice.open {return;}
                match result {
                    Ok(v)=>{
                        s.stop_reading();
                        role(&mut Arc::make_mut(&mut s.voice.settings).supertonic_reading,i).custom_style=Some(v);
                        s.save_voice(cx);
                        s.message("사용자 음성 스타일을 불러왔습니다.",cx);
                    }
                    Err(e)=>s.message(e.to_string(),cx),
                }
                cx.notify();
            });
        }).detach();
    }

    fn voice_start(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        let mut start=Start{mode:Mode::Read,from:self.first_of(self.page),direction:1,text:None};
        let mut o=self.voice.settings.clone();
        match cmd {
            Cmd::Play if self.voice.preview.is_none() && self.voice.current.is_some()=>{
                self.voice.current.as_mut().unwrap().toggle();
                return Ok(());
            }
            Cmd::Play if self.selection.is_some()=>{
                start.mode=Mode::Selection;
                start.text=Some(self.speech_text()?);
                self.panel=Panel::None;
            }
            Cmd::Move(d)=>{
                let Some(page)=self.neighbor(self.page,d) else {return Ok(());};
                let resume=self.voice.current.as_ref().is_some_and(|p|!p.paused && p.mode==Mode::Read);
                start.from=page;
                start.direction=d;
                if !resume {start.mode=Mode::Seek;}
                self.selection=None;
            }
            Cmd::Preview(idx)=>{
                if self.voice.preview==Some(idx) {self.stop_reading();return Ok(());}
                start.mode=Mode::Preview(idx);
                let line=if o.engine==Engine::Supertonic {
                    let s=&mut Arc::make_mut(&mut o).supertonic_reading;
                    match idx {
                        Some(0)=>"조용한 오후, 창가에 앉아 책을 펼쳤습니다.",
                        Some(1)=>{s.dialogue_enabled=true;"“오늘은 무슨 책을 읽고 있어?”"}
                        Some(_)=>{s.thought_enabled=true;"‘내일은 어디까지 읽을 수 있을까.’"}
                        None=>"창문을 열었다. “아아아악! 깜짝이야.” ‘바람이었구나.’",
                    }
                } else {o.preview(&self.voice.voices)};
                start.text=Some(line.into());
            }
            _=>{}
        }
        self.play_text(start,o,w,cx)
    }

    pub(in crate::reader) fn voice_cmd(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>) {
        self.scroller.stop();
        w.focus(&self.focus,cx);
        cx.notify();
        if cmd==Cmd::Close {
            self.stop_reading();
            self.voice.open=false;
            self.voice.history=Default::default();
            self.voice.import+=1;
            self.panel=Panel::None;
            self.voice.changed=Some(Instant::now());
            return;
        }
        if cmd==Cmd::Stop {self.stop_reading();return;}
        if !self.voice.open {
            self.voice.open=true;
            self.voice.changed=Some(Instant::now());
            if !matches!(self.panel,Panel::Selection(_)) {self.panel=Panel::None;}
        }
        if !self.voice.ready {self.load_voice(cmd,w,cx);return;}
        match cmd {
            Cmd::Open|Cmd::Close|Cmd::Stop=>{}
            Cmd::Manage=>{
                self.stop_reading();
                self.panel=Panel::None;
                crate::narration::manage::open(self.session.shared.clone(),Colors::new(false,0),self.automated,cx);
            }
            Cmd::Play|Cmd::Move(_)|Cmd::Preview(_)=>{
                if cmd==Cmd::Play && matches!(self.panel,Panel::Selection(_)) &&
                    matches!(self.voice.settings.engine,Engine::Openai|Engine::Google) {
                    self.panel=Panel::None;
                    self.message("재생을 누르면 선택한 문장이 클라우드 음성 서비스로 전송됩니다.",cx);
                    return;
                }
                if let Err(e)=self.voice_start(cmd,w,cx) {self.message(e.to_string(),cx);}
            }
            Cmd::Sheet(sheet)=>{
                self.panel=if self.voice.sheet==sheet && self.panel==Panel::Speech {Panel::None} else {Panel::Speech};
                self.panel_scroll=ScrollHandle::new();
                self.voice.sheet=sheet;
                if self.voice.preview.is_some() {self.stop_reading();}
            }
            Cmd::Advanced(i)=>self.voice.advanced[i] = !self.voice.advanced[i],
            Cmd::Import(i)=>self.import_style(i,w,cx),
            _=>{
                self.voice.import+=1;
                let rate=matches!(cmd,Cmd::Rate(_)|Cmd::Value(_));
                let keep=rate && self.voice.settings.engine!=Engine::System;
                let resume=(rate || cmd==Cmd::Auto) && !keep
                    && self.voice.current.as_ref().is_some_and(|p|p.mode==Mode::Read && !p.paused);
                if !keep {self.stop_reading();}
                let o=Arc::make_mut(&mut self.voice.settings);
                let s=&mut o.supertonic_reading;
                match cmd {
                    Cmd::Rate(d)=>o.rate=step(o.rate,d,20.,0.5,2.),
                    Cmd::Value(n)=>o.rate=(n as f64/100.).clamp(0.5,2.),
                    Cmd::Auto=>o.auto_advance = !o.auto_advance,
                    Cmd::Pick(engine,i)=>{
                        o.engine=engine;
                        match engine {
                            Engine::System=>o.voice_uri=i.checked_sub(1).and_then(|n|self.voice.voices.get(n)).map(|v|v.id.clone()).unwrap_or_default(),
                            Engine::Supertonic=>o.supertonic_voice=VOICES[i].into(),
                            Engine::Openai=>o.openai_voice=OPENAI[i].into(),
                            Engine::Google=>o.google_voice=GOOGLE[i].into(),
                        }
                        self.panel=Panel::None;
                    }
                    Cmd::Reset=>{*s=Settings::read(&Value::Null);self.voice.advanced=[false;3];}
                    Cmd::Allow(1)=>s.dialogue_enabled = !s.dialogue_enabled,
                    Cmd::Allow(_)=>s.thought_enabled = !s.thought_enabled,
                    Cmd::RoleVoice(i,d)=>{
                        let p=role(s,i);
                        let n=VOICES.iter().position(|&v|p.voice==v).map_or(0,|j|j+1);
                        let j=cycle(n,d,VOICES.len()+1);
                        p.voice=if j==0 {String::new()}else{VOICES[j-1].into()};
                        p.custom_style=None;
                    }
                    Cmd::Preset(i,d)=>{
                        let p=role(s,i);
                        let pos=p.preset().map_or(0,|n|cycle(n,d,PRESETS.len()));
                        p.select(pos);
                    }
                    Cmd::Speed(i,d)=>{let p=role(s,i);p.speed=step(p.speed,d,20.,0.5,2.);}
                    Cmd::Pause(i,d)=>{let p=role(s,i);p.pause=step(p.pause,d,20.,0.,1.5);}
                    Cmd::Clear(i)=>role(s,i).custom_style=None,
                    Cmd::Steps(d)=>s.total_step=(s.total_step as i32+d).clamp(2,12) as u8,
                    Cmd::Effects(i)=>s.effects_mode=["original","shorten","skip"][i].into(),
                    Cmd::Volume(d)=>s.effects_volume=step(s.effects_volume,d,20.,0.1,1.),
                    Cmd::Maximum(d)=>s.effects_max_seconds=step(s.effects_max_seconds,d,10.,0.5,5.),
                    Cmd::Soften=>s.effects_soften = !s.effects_soften,
                    _=>return,
                }
                if rate {
                    self.prefs.speech_rate=(o.rate*100.).round() as i32;
                    if let Some(p)=self.voice.current.as_ref().and_then(|p|p.player.as_ref()) {p.set_speed(o.rate as f32);}
                }
                self.save_voice(cx);
                if resume && let Err(e)=self.voice_start(Cmd::Play,w,cx) {self.message(e.to_string(),cx);}
            }
        }
    }
}

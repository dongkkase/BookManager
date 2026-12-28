//! The stream, output device and playback clock stay on the same worker.
use super::*;
use rodio::mixer::{Mixer, MixerSource};
use std::sync::Arc;

#[derive(Clone,Copy)]
pub(super) enum Command {
    Toggle,
    Pause,
    Seek(f64),
    Skip(bool),
    Rate(usize),
    Volume(i32),
    SetVolume { percent: u8, preview: bool },
    Mute,
    Mark,
    Delete(f64),
    Interval(bool,u8),
    Continuous,
    Sleep(Sleep),
    Stop,
    #[cfg(feature="visual-checks")]
    Advance(u32),
}

enum Output {
    Sound(MixerDeviceSink),
    // The desktop harness drives the real decoder without acquiring a device.
    Offline(Mixer,Box<MixerSource>),
}

impl Output {
    fn open(offline:bool)->Result<Self> {
        if offline {
            let (sink,source)=rodio::mixer::mixer(1.try_into()?,8_000.try_into()?);
            Ok(Self::Offline(sink,Box::new(source)))
        } else {
            let mut out=DeviceSinkBuilder::open_default_sink().context("사용 가능한 오디오 출력 장치가 없습니다.")?;
            out.log_on_drop(false);
            Ok(Self::Sound(out))
        }
    }

    fn mixer(&self)->&Mixer {
        match self {
            Self::Sound(out)=>out.mixer(),
            Self::Offline(sink,_frames)=>sink,
        }
    }
}

pub(super) struct Event {
    pub status:Status,
    pub error:Option<String>,
    pub advance:bool,
    pub response:bool,
    pub paused:bool,
}

pub(super) struct Transport {
    path:PathBuf,
    key:String,
    status:Status,
    decoder:Option<Stream>,
    progress:Option<shared::Progress>,
    player:Option<Player>,
    output:Option<Output>,
    offline:bool,
    origin:f64,
    elapsed:f64,
    tick:Instant,
    changed:bool,
    options:bool,
    _lock:File,
}

impl Transport {
    pub(super) fn new(prepared:Prepared,offline:bool)->Self {
        let Prepared{key,path,status,decoder,lock,progress,..}=prepared;
        Self{path,key,origin:status.position,status,decoder:Some(decoder),progress,player:None,output:None,
            offline,elapsed:0.,tick:Instant::now(),changed:false,options:false,_lock:lock}
    }

    fn update(&mut self)->bool {
        let now=Instant::now();
        let delta=now.duration_since(self.tick).as_secs_f64();
        self.tick=now;
        if let Some(player)=&self.player && self.status.playing {
            self.elapsed+=delta.min(1.);
            self.status.position=self.origin+player.get_pos().as_secs_f64()*f64::from(self.status.rate());
            if self.status.duration>0. {self.status.position=self.status.position.min(self.status.duration);}
            self.changed=true;
            if player.empty() {
                self.player=None;
                self.output=None;
                return self.status.ended(now);
            }
        }
        if self.status.expired(now) && let Some(player)=&self.player {player.pause();}
        false
    }

    fn start(&mut self)->Result<()> {
        if self.status.finished {self.seek(0.)?;}
        if let Some(player)=&self.player {
            player.play();
        } else {
            if self.output.is_none() {self.output=Some(Output::open(self.offline)?);}
            let player=Player::connect_new(self.output.as_ref().unwrap().mixer());
            player.set_volume(self.status.volume());
            player.set_speed(self.status.rate());
            self.origin=self.status.position;
            player.append(self.decoder.take().context("오디오 파일을 다시 여세요.")?);
            self.player=Some(player);
        }
        self.status.playing=true;
        self.tick=Instant::now();
        Ok(())
    }

    fn seek(&mut self,position:f64)->Result<()> {
        ensure!(position.is_finite(),"이동할 시간을 확인해 주세요.");
        let end=if self.status.duration>0. {(self.status.duration-0.05).max(0.)}else{f64::MAX};
        let pos=position.clamp(0.,end);
        // Validate the new decoder before discarding the current one.
        let next=stream(&self.path,pos)?;
        let was_playing=self.status.playing;
        if let Some(player)=self.player.take() {player.stop();}
        self.decoder=Some(next);
        self.status.finished=false;
        self.status.playing=false;
        self.status.position=pos;
        self.changed=true;
        if was_playing {self.start()?;}
        Ok(())
    }

    fn command(&mut self,command:Command)->Result<()> {
        let original=self.status.prefs;
        match command {
            Command::Toggle if !self.status.playing=>self.start()?,
            Command::Toggle|Command::Pause=>{
                if let Some(player)=&self.player {player.pause();}
                self.status.playing=false;
            }
            Command::Seek(seconds)=>self.seek(seconds)?,
            Command::Skip(forward)=>{
                let delta=if forward {f64::from(original.forward)}else{-f64::from(original.back)};
                self.seek(self.status.position+delta)?;
            }
            Command::Volume(delta)=>{
                self.status.prefs.volume=i32::from(original.volume).saturating_add(delta).clamp(0,100) as u8;
            }
            Command::SetVolume { percent, .. } => self.status.prefs.volume = percent.min(100),
            Command::Mute=>self.status.muted= !self.status.muted,
            Command::Rate(speed) if speed<SPEEDS.len() && speed!=original.speed=>{
                self.status.prefs.speed=speed;
                if self.player.is_some() && let Err(e)=self.seek(self.status.position) {
                    self.status.prefs.speed=original.speed;
                    return Err(e);
                }
                self.changed=true;
            }
            Command::Interval(forward,n) if SKIPS.contains(&n)=>{
                if forward {self.status.prefs.forward=n;}else{self.status.prefs.back=n;}
            }
            Command::Continuous=>self.status.prefs.continuous= !original.continuous,
            Command::Sleep(mode)=>self.status.sleep=mode,
            Command::Mark=>{
                let marks=Arc::make_mut(&mut self.status.marks);
                if state::insert(marks,self.status.position) {
                    self.options=true;
                    self.changed=true;
                }
            }
            Command::Delete(time)=>{
                if let Some(index)=self.status.marks.iter().position(|v|*v==time) {
                    Arc::make_mut(&mut self.status.marks).remove(index);
                    self.options=true;
                }
            }
            #[cfg(feature="visual-checks")]
            Command::Advance(seconds)=>{
                if let Some(Output::Offline(_,frames))=&mut self.output {
                    frames.by_ref().take(seconds.min(180) as usize*8_000).for_each(drop);
                }
            }
            _=>{}
        }
        if matches!(command,Command::Volume(_) | Command::SetVolume { .. } | Command::Mute) && let Some(p)=&self.player {
            p.set_volume(self.status.volume());
        }
        self.options|=original!=self.status.prefs;
        Ok(())
    }

    fn save(&mut self)->Result<()> {
        if self.changed || self.options {
            reader::storage::audio_options(&self.key,&self.status.prefs.json(),&self.status.marks)?;
            self.options=false;
        }
        if self.changed {
            reader::storage::audio_save(&self.key,&self.status.json(),self.elapsed,self.progress.as_mut())?;
            self.changed=false;
            self.elapsed=0.;
        }
        Ok(())
    }

    pub(super) fn run(mut self,commands:Receiver<Command>,events:async_channel::Sender<Event>)->Result<()> {
        loop {
            let received=if self.status.playing || matches!(self.status.sleep,Sleep::Timer(..)) {
                commands.recv_timeout(Duration::from_millis(300))
            } else {commands.recv().map_err(|_|RecvTimeoutError::Disconnected)};
            let mut advance=self.update();
            // The slider sends absolute percentages so queued pointer events cannot
            // compound. Apply the gain immediately and persist on pointer release.
            let preview = matches!(received, Ok(Command::SetVolume { preview: true, .. }));
            let error=match received {
                Ok(Command::Stop)|Err(RecvTimeoutError::Disconnected)=>break,
                Ok(command)=>{
                    if matches!(command,Command::Toggle|Command::Seek(_)|Command::Skip(_)|Command::Pause) {advance=false;}
                    let result=self.command(command);
                    #[cfg(feature="visual-checks")]
                    if matches!(command,Command::Advance(_)) {advance|=self.update();}
                    if preview { result.err() } else { result.and_then(|_|self.save()).err() }
                }
                Err(RecvTimeoutError::Timeout) if !self.status.playing || self.elapsed>=10.=>self.save().err(),
                Err(RecvTimeoutError::Timeout)=>None,
            };
            if error.is_some() {
                if let Some(p)=&self.player {p.pause();}
                self.status.playing=false;
                advance=false;
            }
            let event=Event{status:self.status.clone(),error:error.map(|e|e.to_string()),advance,response:received.is_ok() && !preview,
                paused:matches!(received,Ok(Command::Pause))};
            if events.try_send(event).is_err() && events.is_closed() {break;}
        }
        if let Some(p)=self.player.take() {p.stop();}
        self.save()
    }
}

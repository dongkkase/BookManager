//! A single mixer holds the current EPUB cue and one outgoing fade.
//! Decoding, seeking to SMIL offsets and releasing the device stay off the UI thread.
use anyhow::{Context,Result,ensure};
use crossbeam_channel::{Receiver,RecvTimeoutError,Sender};
use leaf::epub::Track;
use rodio::{Decoder,DeviceSinkBuilder,MixerDeviceSink,Player,Source};
use std::{io::Cursor,sync::{Arc,Mutex},time::{Duration,Instant}};

#[derive(Clone,Copy,Default,PartialEq,Eq,Debug)]
pub(crate) enum State {#[default] Idle,Loading,Playing,Paused,Ended,Failed}

#[derive(Clone)]
struct Bytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self)->&[u8] {self.0.as_slice()}
}

struct Request {
    track:Arc<Track>,
    data:Vec<u8>,
}

#[derive(Default)]
struct Shared {
    serial:u64,
    next:Option<Request>,
    paused:bool,
    muted:bool,
    volume:f32,
    state:State,
    closed:bool,
}

#[derive(Default)]
pub(crate) struct Playback {
    shared:Arc<Mutex<Shared>>,
    signal:Option<Sender<()>>,
}

impl Playback {
    pub fn start(&mut self,track:Arc<Track>,data:Vec<u8>,gain:f32,silent:bool)->Result<()> {
        if self.signal.is_none() {
            let (signal,rx)=crossbeam_channel::bounded(1);
            let state=self.shared.clone();
            std::thread::Builder::new().name("epub-sound".into()).spawn(move||{
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(||run(rx,&state,silent))).is_err()
                    && let Ok(mut shared)=state.lock() {
                    shared.state=State::Failed;
                }
            })?;
            self.signal=Some(signal);
        }
        {
            let mut s=self.shared.lock().map_err(|_|anyhow::anyhow!("오디오 출력 오류"))?;
            s.serial+=1;
            s.next=Some(Request{track,data});
            s.paused=false;
            s.muted=false;
            s.volume=gain;
            s.state=State::Loading;
        }
        if let Some(signal)=&self.signal && let Err(crossbeam_channel::TrySendError::Disconnected(_))=signal.try_send(()) {
            self.signal=None;
            anyhow::bail!("오디오 출력이 중단되었습니다.");
        }
        Ok(())
    }

    pub fn update(&self,pause:bool,mute:bool,gain:f32) {
        let Some(tx)=&self.signal else {return;};
        if let Ok(mut s)=self.shared.lock() {
            s.paused=pause;
            s.muted=mute;
            s.volume=gain;
        }
        let _=tx.try_send(());
    }

    pub fn stop(&self) {
        let Some(tx)=&self.signal else {return;};
        if let Ok(mut s)=self.shared.lock() {
            s.serial+=1;
            s.state=State::Idle;
            s.next=None;
        }
        let _=tx.try_send(());
    }

    pub fn status(&self)->State {
        self.shared.lock().map_or(State::Failed,|s|s.state)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Ok(mut s)=self.shared.lock() {s.closed=true;s.next=None;}
    }
}

struct Slot {
    player:Player,
    duration:Option<f32>,
    gain:f32,
    level:f32,
    sink:Option<(rodio::queue::SourcesQueueOutput,f32)>,
}

impl Slot {
    fn prepare(req:Request,output:&mut Option<MixerDeviceSink>,silent:bool)->Result<Self> {
        let size=req.data.len() as u64;
        let data=Cursor::new(Bytes(Arc::new(req.data)));
        let mut source=Decoder::builder().with_data(data.clone()).with_byte_len(size).with_seekable(true)
            .build().context("재생할 수 없는 음원입니다.")?;
        let t=req.track;
        let start=Duration::try_from_secs_f64(t.begin)?;
        let duration=source.total_duration();
        ensure!(duration.is_none_or(|d|d>start),"음원 범위를 벗어난 구간입니다.");
        if !start.is_zero() {source.try_seek(start)?;}
        let limit=t.end.map(Duration::try_from_secs_f64).transpose()?;
        let until=match (limit,duration) {(Some(stop),Some(length))=>Some(stop.min(length)),(None,d)=>d,(v,None)=>v};
        let length=until.map(|t|t.saturating_sub(start));
        ensure!(length.is_none_or(|d|!d.is_zero()),"비어 있는 오디오 구간입니다.");
        let samples=f32::from(source.channels().get())*source.sample_rate().get() as f32;
        let (player,sink)=if silent {
            let (player,queue)=Player::new();
            (player,Some((queue,samples)))
        } else {
            if output.is_none() {
                let mut device=DeviceSinkBuilder::open_default_sink().context("오디오 출력 장치가 없습니다.")?;
                device.log_on_drop(false);
                *output=Some(device);
            }
            (Player::connect_new(output.as_ref().context("오디오 준비 실패")?.mixer()),None)
        };
        // Start muted until the controller verifies that the cue is still visible.
        player.set_volume(0.);
        player.pause();
        if t.repeat {
            player.append(Decoder::new_looped(data)?);
        } else if let Some(length)=length.filter(|_|limit.is_some()) {
            player.append(source.take_duration(length));
        } else {player.append(source);}
        let duration=if t.repeat {None} else {length.map(|d|d.as_secs_f32())};
        Ok(Self{player,duration,gain:t.volume,level:0.,sink})
    }

    fn step(&mut self,elapsed:f32,volume:f32,paused:bool)->bool {
        let fade=self.duration.map_or(0.4,|d|(d*0.5).clamp(0.001,0.4));
        let remaining=self.duration.map_or(f32::MAX,|d|d-self.player.get_pos().as_secs_f32());
        if paused {
            self.level=(self.level-elapsed/fade).max(0.);
            if self.level==0. {self.player.pause();}
        } else {
            self.level=(self.level+elapsed/fade).min(1.);
            self.player.play();
        }
        let gain=self.level.min((remaining/fade).clamp(0.,1.))*self.gain*volume;
        self.player.set_volume(gain.clamp(0.,1.));
        if let Some((queue,rate))=&mut self.sink && !self.player.is_paused() {
            for _ in 0..(elapsed* *rate) as usize {let _=queue.next();}
        }
        !self.player.empty()
    }
}

fn run(rx:Receiver<()>,shared:&Mutex<Shared>,silent:bool) {
    let mut output=None;
    let mut current:Option<Slot>=None;
    let mut leaving:Option<Slot>=None;
    let mut serial=0;
    let mut last=Instant::now();
    let mut busy=false;
    loop {
        if busy {
            if let Err(RecvTimeoutError::Disconnected)=rx.recv_timeout(Duration::from_millis(15)) {break;}
        } else if rx.recv().is_err() {break;}
        let request={
            let Ok(mut s)=shared.lock() else {break;};
            if s.closed {break;}
            if s.serial!=serial {
                serial=s.serial;
                if let Some(old)=current.take() {leaving=Some(old);}
            }
            s.next.take()
        };
        if let Some(req)=request {
            current=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||Slot::prepare(req,&mut output,silent))).ok().and_then(Result::ok);
            last=Instant::now();
            if let Ok(mut s)=shared.lock() && serial==s.serial && current.is_none() {s.state=State::Failed;}
        }
        let (paused,volume)={
            let Ok(s)=shared.lock() else {break;};
            if s.closed {break;}
            if s.serial!=serial {continue;}
            (s.paused,if s.muted {0.}else{s.volume})
        };
        let elapsed=last.elapsed().as_secs_f32().min(0.1);
        last=Instant::now();
        if let Some(slot)=&mut leaving && (!slot.step(elapsed,volume,true) || slot.level==0.) {leaving=None;}
        if let Some(slot)=&mut current {
            let state=if !slot.step(elapsed,volume,paused) {
                current=None;
                State::Ended
            } else if paused {State::Paused}else{State::Playing};
            if let Ok(mut s)=shared.lock() && s.serial==serial {s.state=state;}
        }
        if current.is_none() && leaving.is_none() {output=None;}
        busy=leaving.is_some() || current.as_ref().is_some_and(|slot|!paused || slot.level>0.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav()->Vec<u8> {
        let mut wav=b"RIFF".to_vec();
        wav.extend(32036u32.to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend(32000u32.to_le_bytes());
        wav.extend([21u8;32000]);
        wav
    }

    fn sample()->Arc<Track> {
        Arc::new(Track{id:3,title:"SMIL".into(),repeat:false,volume:0.5,begin:1.,end:Some(1.25),sources:vec![]})
    }

    #[test]
    fn short_segment_fades_on_both_sides_and_releases_in_silence() {
        let mut out=None;
        let mut slot=Slot::prepare(Request{track:sample(),data:wav()},&mut out,true).unwrap();
        assert!(out.is_none());
        assert_eq!(slot.duration,Some(0.25));
        assert!(slot.step(0.04,0.8,false));
        let initial=slot.player.volume();
        assert!(initial>0. && initial<0.4);
        assert!(slot.step(0.09,0.8,false));
        assert!((slot.player.volume()-0.4).abs()<0.001);
        assert!(slot.step(0.07,0.,false));
        assert_eq!(slot.player.volume(),0.);
        assert!(slot.step(0.012,0.8,false));
        assert!(slot.player.volume()<0.32);
        for _ in 0..20 {slot.step(0.02,0.8,false);}
        assert!(slot.player.empty());
    }

    #[test]
    fn loop_holds_its_position_during_manual_pause_and_rejects_bad_audio() {
        let mut track=sample();
        let t=Arc::make_mut(&mut track);
        t.repeat=true;
        t.begin=0.;
        t.end=None;
        let mut out=None;
        assert!(Slot::prepare(Request{track:track.clone(),data:vec![0;48]},&mut out,true).is_err());
        let mut slot=Slot::prepare(Request{track,data:wav()},&mut out,true).unwrap();
        for _ in 0..25 {assert!(slot.step(0.1,0.5,false));}
        for _ in 0..5 {assert!(slot.step(0.1,0.5,true));}
        assert!(slot.player.is_paused());
        let at=slot.player.get_pos();
        assert!(slot.step(0.1,1.,true));
        assert_eq!(slot.player.get_pos(),at);
        assert!(slot.step(0.1,1.,false) && !slot.player.is_paused());
        assert!(out.is_none());
    }
}

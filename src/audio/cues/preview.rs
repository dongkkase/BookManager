//! A single, user-initiated preview. The device and decoder belong to the
//! preview window, independently of the audiobook and reading position.
use super::*;
use rodio::Source;

#[derive(Default,Clone,PartialEq)]
pub(crate) struct Sample {
    pub length:Duration,
    pub position:Duration,
    pub playing:bool,
    pub ready:bool,
    pub error:Option<String>,
}

#[derive(Clone,Copy)]
pub(crate) enum Action {Toggle,Seek(f64),Volume(f32),Repeat(bool)}

pub(crate) struct AudioSample {
    send:Sender<Action>,
    pub changes:async_channel::Receiver<()>,
    state:Arc<Mutex<Sample>>,
}

impl AudioSample {
    pub fn load(bytes:Arc<[u8]>,silent:bool)->Result<Self> {
        ensure!(bytes.len()<=20<<20,"오디오 크기가 너무 큽니다.");
        let (send,rx)=crossbeam_channel::bounded(16);
        let (notify,changes)=async_channel::bounded(1);
        let state=Arc::new(Mutex::new(Sample::default()));
        let output=state.clone();
        thread::Builder::new().name("audio-preview".to_string()).spawn(move||{
            if let Err(e)=listen(bytes,silent,rx,&output,&notify) && let Ok(mut sample)=output.lock() {
                sample.error=Some(e.to_string());
                sample.playing=false;
                sample.ready=false;
                let _=notify.try_send(());
            }
        })?;
        Ok(Self{send,state,changes})
    }

    pub fn read(&self)->Sample {
        self.state.lock().map(|s|s.clone()).unwrap_or_default()
    }

    pub fn control(&self,action:Action) {let _=self.send.try_send(action);}
}

fn listen(bytes:Arc<[u8]>,silent:bool,rx:Receiver<Action>,out:&Mutex<Sample>,notify:&async_channel::Sender<()>)->Result<()> {
    let length={
        let mut decoder=Decoder::try_from(Cursor::new(bytes.clone())).context("오디오 데이터를 확인하세요.")?;
        ensure!(decoder.next().is_some(),"오디오 샘플을 찾을 수 없습니다.");
        decoder.total_duration().unwrap_or_default()
    };
    let mut s=Sample{length,ready:true,..Default::default()};
    let mut bank=Bank::default();
    let mut player:Option<Player>=None;
    let mut gain=1.;
    let mut repeat=false;
    loop {
        if let Ok(mut state)=out.lock() {*state=s.clone();}
        let _=notify.try_send(());
        let next=if s.playing {rx.recv_timeout(Duration::from_millis(80))}
            else {rx.recv().map_err(|_|RecvTimeoutError::Disconnected)};
        match next {
            Ok(Action::Repeat(enabled)) => repeat = enabled,
            Ok(Action::Toggle)=>{
                s.error=None;
                if let Some(p)=&player {
                    if s.playing {p.pause();} else {p.play();}
                    s.playing = !s.playing;
                } else {
                    let clip=Clip{key:"preview".into(),bytes:bytes.clone(),repeat:false,volume:gain};
                    player=bank.start(clip,silent)?;
                    if let Some(p)=&player && !s.position.is_zero() && p.try_seek(s.position).is_err() {
                        s.position=Duration::ZERO;
                    }
                    s.playing=player.is_some();
                }
            }
            Ok(Action::Seek(f)) if f.is_finite() && !length.is_zero()=>{
                let target=length.mul_f64(f.clamp(0.,1.)).min(length);
                if player.as_ref().is_none_or(|p|p.try_seek(target).is_ok()) {
                    s.position=target;
                    s.error=None;
                } else {s.error=Some("이동할 시간을 확인해 주세요.".into());}
            }
            Ok(Action::Volume(f)) if f.is_finite()=>{
                gain=f.clamp(0.,1.);
                if let Some(p)=&player {p.set_volume(gain);}
            }
            Err(RecvTimeoutError::Disconnected)=>break,
            _=>{}
        }
        if let Some(p)=&player {
            if p.empty() {
                s.position=Duration::ZERO;
                if repeat && s.playing {
                    player=bank.start(Clip { key:"preview".into(), bytes:bytes.clone(), repeat:false, volume:gain }, silent)?;
                    s.playing=player.is_some();
                } else {
                    player=None;
                    bank.output=None;
                    s.playing=false;
                }
            } else {s.position=p.get_pos();}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn sample_only_reads_metadata_until_played_and_shuts_down() {
        let bytes=Arc::from(&include_bytes!("../../../backup/legacy2/src/sounds/meow-1.mp3")[..]);
        let (tx,rx)=crossbeam_channel::bounded(6);
        tx.send(Action::Seek(0.5)).unwrap();
        tx.send(Action::Volume(0.25)).unwrap();
        tx.send(Action::Toggle).unwrap();
        tx.send(Action::Seek(f64::NAN)).unwrap();
        drop(tx);
        let out=Mutex::new(Sample::default());
        let (tx,_rx)=async_channel::bounded(1);
        listen(bytes,true,rx,&out,&tx).unwrap();
        let v=out.into_inner().unwrap();
        assert!(v.ready && !v.playing && v.error.is_none());
        assert!(!v.length.is_zero());
        assert_eq!(v.position,v.length.mul_f64(0.5));
    }
}

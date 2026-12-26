//! Embedded clips share one output per view. An exhausted clip remains
//! associated with its visible text until the last fragment leaves the view.
use super::*;
use std::{collections::{HashMap,HashSet},io::Cursor,sync::{Arc,Mutex},time::Duration};

pub(crate) mod preview;

#[derive(Clone)]
pub(crate) struct Clip {
    pub key:String,
    pub bytes:Arc<[u8]>,
    pub repeat:bool,
    pub volume:f32,
}

#[derive(Default)]
struct Bank {
    output:Option<MixerDeviceSink>,
    clips:HashMap<String,Option<Player>>,
}

impl Bank {
    fn start(&mut self,clip:Clip,silent:bool)->Result<Option<Player>> {
        ensure!(clip.bytes.len()<=32<<20,"오디오 크기가 너무 큽니다.");
        let mut decoder=Decoder::try_from(Cursor::new(clip.bytes.clone())).context("오디오 데이터를 확인하세요.")?;
        if silent {
            ensure!(decoder.next().is_some(),"오디오 샘플을 찾을 수 없습니다.");
            return Ok(None);
        }
        if self.output.is_none() {
            let mut out=DeviceSinkBuilder::open_default_sink().context("사용 가능한 오디오 출력 장치가 없습니다.")?;
            out.log_on_drop(false);
            self.output=Some(out);
        }
        let player=Player::connect_new(self.output.as_ref().expect("output initialized").mixer());
        player.set_volume(clip.volume.clamp(0.,1.));
        if clip.repeat {player.append(Decoder::new_looped(Cursor::new(clip.bytes))?);}
        else {player.append(decoder);}
        Ok(Some(player))
    }

    fn show(&mut self,clips:Vec<Clip>,silent:bool)->Option<String> {
        let keys=clips.iter().map(|c|c.key.as_str()).collect::<HashSet<_>>();
        self.clips.retain(|id,_|keys.contains(id.as_str()));
        let mut error=None;
        for clip in clips.into_iter().take(16) {
            if self.clips.contains_key(&clip.key) {continue;}
            let key=clip.key.clone();
            let value=match self.start(clip,silent) {
                Ok(player)=>player,
                Err(e)=>{error=Some(e.to_string());None}
            };
            self.clips.insert(key,value);
        }
        error
    }

    fn playing(&mut self)->usize {
        for value in self.clips.values_mut() {
            if value.as_ref().is_some_and(|p|p.empty()) {*value=None;}
        }
        let n=self.clips.values().flatten().count();
        if n==0 {self.output=None;}
        n
    }
}

#[derive(Default)]
struct Status {
    serial:u64,
    playing:usize,
    error:Option<String>,
}

#[derive(Default)]
pub(crate) struct Cues {
    serial:u64,
    sender:Option<Sender<(u64,Vec<Clip>)>>,
    active:HashSet<String>,
    status:Arc<Mutex<Status>>,
}

impl Cues {
    pub fn present(&mut self,clips:Vec<Clip>,silent:bool)->Result<()> {
        let keys=clips.iter().map(|c|c.key.clone()).collect::<HashSet<_>>();
        if keys==self.active {return Ok(());}
        if self.sender.is_none() {
            let (tx,rx)=crossbeam_channel::unbounded();
            let shared=self.status.clone();
            thread::Builder::new().name("embedded-audio".into()).spawn(move||run(rx,shared,silent))?;
            self.sender=Some(tx);
        }
        self.serial+=1;
        self.sender.as_ref().context("오디오 준비 실패")?.send((self.serial,clips)).map_err(|_|anyhow::anyhow!("오디오 출력을 확인하세요."))?;
        self.active=keys;
        Ok(())
    }

    pub fn stop(&mut self) {
        if self.sender.is_some() {let _=self.present(Vec::new(),false);}
    }

    pub fn status(&self)->(bool,Option<String>) {
        let Ok(st)=self.status.lock() else {return (false,Some("오디오 출력을 확인하세요.".into()));};
        if st.serial!=self.serial {return (true,None);}
        (st.playing>0,st.error.clone())
    }
}

fn run(rx:Receiver<(u64,Vec<Clip>)>,shared:Arc<Mutex<Status>>,silent:bool) {
    let mut bank=Bank::default();
    let mut status=Status::default();
    loop {
        match rx.recv_timeout(Duration::from_millis(if status.playing==0 {5000} else {80})) {
            Ok((serial,clips))=>{
                status.error=bank.show(clips,silent);
                status.serial=serial;
            }
            Err(RecvTimeoutError::Timeout)=>{}
            Err(RecvTimeoutError::Disconnected)=>break,
        }
        status.playing=bank.playing();
        if let Ok(mut out)=shared.lock() {
            out.serial=status.serial;
            out.playing=status.playing;
            out.error=status.error.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_finished_clip_stays_silent_while_any_segment_is_visible() {
        let mut bank=Bank::default();
        let clip=Clip{key:"one".into(),bytes:Arc::from(&include_bytes!("../../backup/legacy2/src/sounds/meow-1.mp3")[..]),repeat:false,volume:0.5};
        assert_eq!(bank.show(vec![clip.clone(),clip.clone()],true),None);
        assert_eq!(bank.clips.len(),1);
        let mut invalid=clip.clone();
        invalid.bytes=Arc::from([0u8;24]);
        assert!(bank.show(vec![invalid.clone()],true).is_none());
        assert!(bank.show(vec![],true).is_none());
        assert!(bank.show(vec![invalid],true).is_some());
        assert!(bank.output.is_none());
    }
}

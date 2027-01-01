//! Each reading pass owns its request and reply queues. Replacing the pass
//! disconnects both queues, so even a late synthesis cannot start playback.
use super::{options::{Engine,Options},history::{History,Key,Samples},cloud};
use crate::shared::Shared;
use anyhow::{Context,Result,ensure};
use crossbeam_channel::{Receiver,Sender,bounded};
use leaf::neural::{self,Session,Quotes,Stop};
use rodio::{DeviceSinkBuilder,MixerDeviceSink,Player,Decoder,Source};
use std::{sync::Arc,thread};

pub(crate) struct Page {
    pub page:usize,
    pub text:String,
}

pub(crate) enum Audio {
    Text(String),
    Samples(Arc<Player>,Vec<f32>,u32,u16,bool),
    Silent,
}

pub(crate) struct Packet {
    pub page:usize,
    pub audio:Audio,
    pub last:bool,
}

pub(crate) struct Stream {
    requests:Option<Sender<Page>>,
    pub replies:Receiver<Result<Packet>>,
    _keep_alive:Sender<()>,
    cancel:Stop,
}

impl Drop for Stream {
    fn drop(&mut self) {self.cancel.cancel();}
}

impl Stream {
    pub fn new(options:Arc<Options>,silent:bool,link:Option<Shared>,history:History)->Result<Self> {
        let (tx,pages)=bounded(4);
        let (output,replies)=bounded(3);
        let (keep,release)=bounded::<()>(0);
        let cancel=Stop::default();
        let stop=cancel.clone();
        let language = crate::interface::LANGUAGES[crate::interface::current()].0;
        thread::Builder::new().name("reader-voice".into()).spawn(move||{
            let mut engine=Renderer{link,history,language,..Renderer::default()};
            for page in pages {
                if let Err(e)=engine.process(&options,silent,page,&output,&stop) {
                    let _=output.send(Err(e));
                    break;
                }
            }
            // Release CPU model weights even if the last audio is still playing.
            drop(engine.worker.take());
            drop(engine.remote.take());
            drop(output);
            if engine.output.is_some() {let _=release.recv();}
        })?;
        Ok(Self{requests:Some(tx),replies,_keep_alive:keep,cancel})
    }

    pub fn queue(&self,page:Page)->Result<()> {
        ensure!(page.text.len()<=2<<20,"한 번에 읽을 글이 너무 깁니다.");
        self.requests.as_ref().context("낭독이 끝났습니다.")?.try_send(page)
            .map_err(|_|anyhow::anyhow!("음성 처리기가 다음 페이지를 받을 수 없습니다."))
    }

    pub fn finish(&mut self) {self.requests=None;}
}

#[derive(Default)]
struct Renderer {
    language: &'static str,
    output:Option<(MixerDeviceSink,Arc<Player>)>,
    worker:Option<Session>,
    remote:Option<cloud::Remote>,
    credential:Option<Key>,
    history:History,
    link:Option<Shared>,
    quotes:Quotes,
}

impl Renderer {
    fn speaker(&mut self)->Result<Arc<Player>> {
        if self.output.is_none() {
            let mut output=DeviceSinkBuilder::open_default_sink().context("오디오 출력 장치를 확인하세요.")?;
            output.log_on_drop(false);
            let player=Arc::new(Player::connect_new(output.mixer()));
            self.output=Some((output,player));
        }
        Ok(self.output.as_ref().unwrap().1.clone())
    }

    fn process(&mut self,o:&Options,silent:bool,p:Page,replies:&Sender<Result<Packet>>,stop:&Stop)->Result<()> {
        let send=|audio,last|replies.send(Ok(Packet{page:p.page,audio,last})).map_err(|_|anyhow::anyhow!("낭독 중단"));
        if silent {return send(Audio::Silent,true);}
        if o.engine==Engine::System {return send(Audio::Text(p.text),true);}
        let mut local=vec![];
        let mut remote=vec![];
        let mut credential=String::new();
        let (key,count)=if o.engine==Engine::Supertonic {
            local=o.supertonic_reading.requests(&p.text,&o.supertonic_voice,self.language,&mut self.quotes);
            ensure!(local.len()<=1024,"한 번에 읽을 구간이 너무 많습니다.");
            let parts=local.iter().map(|r|(&r.part.text,&r.lang,&r.part.voice,r.part.speed,r.part.effect,
                r.part.custom_style.as_ref().map(|v|&v.id),r.trailing)).collect::<Vec<_>>();
            (Key::new(&(&o.supertonic_reading,parts))?,local.len())
        } else {
            credential=self.link.as_ref().context("공유 서재에서 음성 인증 정보를 설정하세요.")?.voice_key(o.engine)?;
            let current=Key::new(&credential)?;
            ensure!(self.credential.is_none_or(|old|old==current),"음성 인증 정보가 바뀌었습니다. 다시 재생하세요.");
            self.credential=Some(current);
            remote=cloud::pieces(&p.text,o.engine==Engine::Google);
            (Key::new(&(o.engine,&o.google_voice,&o.openai_voice,&credential,&p.text))?,remote.len())
        };
        if count==0 {return send(Audio::Silent,true);}
        ensure!(count<=1024,"한 번에 읽을 구간이 너무 많습니다.");
        let hit=self.history.get(key);
        let mut saved=Vec::new();
        let mut samples=0;
        for i in 0..count {
            let clip=if let Some(items)=&hit {
                items[i].clone()
            } else if o.engine==Engine::Supertonic {
                if self.worker.is_none() {
                    ensure!(neural::model::installed(&super::model_dir()),"Supertonic 3 모델 설치를 확인하세요.");
                    self.worker=Some(Session::start(stop.clone())?);
                }
                Samples{data:self.worker.as_mut().unwrap().render(&local[i])?.into(),rate:neural::RATE as u32,channels:1,fallback:false}
            } else {
                if self.remote.is_none() {self.remote=Some(cloud::Remote::open(o,&credential,stop.clone())?);}
                let (mp3,fallback)=self.remote.as_mut().unwrap().call(remote[i].as_bytes())?;
                decode(mp3,fallback)?
            };
            samples+=clip.data.len();
            send(Audio::Samples(self.speaker()?,clip.data.to_vec(),clip.rate,clip.channels,clip.fallback),i+1==count)?;
            if hit.is_none() && samples<=12<<20 {saved.push(clip);}
            else {saved.clear();}
        }
        if saved.len()==count {self.history.store(key,saved);}
        Ok(())
    }
}

fn decode(bytes:Vec<u8>,fallback:bool)->Result<Samples> {
    let decoder=Decoder::try_from(std::io::Cursor::new(bytes)).context("수신한 음성을 재생할 수 없습니다.")?;
    let channels=decoder.channels().get();
    let rate=decoder.sample_rate().get();
    ensure!((8000..=96000).contains(&rate) && (1..=2).contains(&channels),"오디오 형식을 확인하세요.");
    let data:Vec<_>=decoder.take((16<<20)+1).collect();
    ensure!(!data.is_empty() && data.len()<=16<<20 && data.iter().all(|s|s.is_finite()),"오디오의 길이나 형식을 확인하세요.");
    Ok(Samples{data:data.into(),rate,channels,fallback})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silent_pass_releases_queues_without_accessing_audio_or_models()->Result<()> {
        let opts=Arc::new(Options::parse(&serde_json::json!({"engine":"supertonic"}),100));
        let mut stream=Stream::new(opts,true,None,History::default())?;
        for page in [1,3,5,9] {stream.queue(Page{page,text:"test".into()})?;}
        stream.finish();
        for index in [1,3,5,9] {
            let p=stream.replies.recv_timeout(std::time::Duration::from_secs(3))??;
            assert!(matches!(p.audio,Audio::Silent) && p.last && index==p.page);
        }
        assert!(stream.replies.recv_timeout(std::time::Duration::from_secs(3)).is_err());
        Ok(())
    }
}

//! Each reading pass owns its request and reply queues. Replacing the pass
//! disconnects both queues, so even a late synthesis cannot start playback.
use super::options::{Engine,Options};
use anyhow::{Context,Result,ensure};
use crossbeam_channel::{Receiver,Sender,bounded};
use leaf::neural::{self,Session,Quotes,Stop};
use rodio::{DeviceSinkBuilder,MixerDeviceSink,Player};
use std::{sync::Arc,thread};

pub(crate) struct Page {
    pub page:usize,
    pub text:String,
}

pub(crate) enum Audio {
    Text(String),
    Samples(Arc<Player>,Vec<f32>,u32,u16),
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
    pub fn new(options:Arc<Options>,silent:bool)->Result<Self> {
        let (tx,pages)=bounded(4);
        let (output,replies)=bounded(3);
        let (keep,release)=bounded::<()>(0);
        let cancel=Stop::default();
        let stop=cancel.clone();
        thread::Builder::new().name("reader-voice".into()).spawn(move||{
            let mut engine=Renderer::default();
            for page in pages {
                if let Err(e)=engine.process(&options,silent,page,&output,&stop) {
                    let _=output.send(Err(e));
                    break;
                }
            }
            // Release CPU model weights even if the last audio is still playing.
            drop(engine.worker.take());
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
    output:Option<(MixerDeviceSink,Arc<Player>)>,
    worker:Option<Session>,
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
        match o.engine {
            Engine::System=>send(Audio::Text(p.text),true),
            Engine::Supertonic=>{
                if self.worker.is_none() {
                    ensure!(neural::model::installed(&super::model_dir()),"Supertonic 3 모델 설치를 확인하세요.");
                    self.worker=Some(Session::start(stop.clone())?);
                }
                let items=o.supertonic_reading.requests(&p.text,&o.supertonic_voice,"ko",&mut self.quotes);
                let count=items.len();
                if count==0 {return send(Audio::Silent,true);}
                for (i,item) in items.iter().enumerate() {
                    let pcm=self.worker.as_mut().unwrap().render(item)?;
                    send(Audio::Samples(self.speaker()?,pcm,neural::RATE as u32,1),i+1==count)?;
                }
                Ok(())
            }
            Engine::Google|Engine::Openai=>anyhow::bail!("클라우드 음성 설정을 확인하세요."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silent_pass_releases_queues_without_accessing_audio_or_models()->Result<()> {
        let opts=Arc::new(Options::parse(&serde_json::json!({"engine":"supertonic"}),100));
        let mut stream=Stream::new(opts,true)?;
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

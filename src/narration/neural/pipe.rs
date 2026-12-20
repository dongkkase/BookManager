//! A private pair of pipes carries one bounded request and one PCM response.
//! Neither the source text nor the custom voice is written to disk or argv.
use super::{RATE,Request,inference::Synth};
use anyhow::{Context,Result,ensure};
use std::{
    io::{self,Read,Write},
    path::Path,
    process::{Command,Child,ChildStdin,ChildStdout,Stdio},
    sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},
};

const LIMIT:usize=1<<20;

#[derive(Clone,Default)]
pub struct Stop {
    child:Arc<Mutex<Option<Child>>>,
    stopped:Arc<AtomicBool>,
}

impl Stop {
    pub fn cancel(&self) {
        self.stopped.store(true,Ordering::Release);
        if let Some(child)=self.child.lock().unwrap().as_mut() {let _=child.kill();}
    }
}

pub struct Session {
    input:ChildStdin,
    output:ChildStdout,
    stop:Stop,
}

impl Session {
    pub fn start(stop:Stop)->Result<Self> {Self::spawn(stop,"--supertonic-worker")}

    pub fn start_remote(stop:Stop)->Result<Self> {Self::spawn(stop,"--speech-service")}

    fn spawn(stop:Stop,mode:&'static str)->Result<Self> {
        let mut cmd=Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child=cmd.arg(mode).stdin(Stdio::piped()).stdout(Stdio::piped())
            .stderr(Stdio::null()).spawn()?;
        let input=child.stdin.take().unwrap();
        let output=child.stdout.take().unwrap();
        {
            let mut slot=stop.child.lock().unwrap();
            if slot.is_some() || stop.stopped.load(Ordering::Acquire) {
                let _=child.kill();
                let _=child.wait();
                anyhow::bail!("낭독 준비가 취소되었습니다.");
            }
            *slot=Some(child);
        }
        Ok(Self{input,output,stop})
    }

    fn request(&mut self,data:&[u8])->Result<usize> {
        ensure!(!data.is_empty() && data.len()<=LIMIT,"음성 요청 크기를 확인하세요.");
        self.input.write_all(&(data.len() as u32).to_le_bytes())?;
        self.input.write_all(data)?;
        self.input.flush()?;
        let mut len=[0;4];
        self.output.read_exact(&mut len).context("음성 처리기가 종료되었습니다.")?;
        Ok(u32::from_le_bytes(len) as usize)
    }

    pub fn exchange(&mut self,data:&[u8],limit:usize)->Result<Vec<u8>> {
        let size=self.request(data)?;
        ensure!(size<=limit.min(24<<20),"음성 응답 길이가 허용 범위를 초과했습니다.");
        let mut result=vec![0;size];
        self.output.read_exact(&mut result)?;
        Ok(result)
    }

    pub fn render(&mut self,request:&Request)->Result<Vec<f32>> {
        ensure!(request.valid(),"문장이나 낭독 설정을 확인하세요.");
        let count=self.request(&serde_json::to_vec(request)?)?;
        ensure!((1..=RATE*92).contains(&count),"합성에 실패했습니다. Supertonic 모델과 음성 스타일을 확인하세요.");
        let mut pcm=vec![0u8;count*4];
        self.output.read_exact(&mut pcm)?;
        Ok(pcm.as_chunks::<4>().0.iter().copied().map(f32::from_le_bytes).collect())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(mut child)=self.stop.child.lock().unwrap().take() {
            let _=child.kill();
            let _=child.wait();
        }
    }
}

pub fn serve(dir:&Path)->Result<()> {
    let mut synth=None;
    let (mut input,mut output)=(io::stdin().lock(),io::stdout().lock());
    let mut size=[0;4];
    while input.read_exact(&mut size).is_ok() {
        let len=u32::from_le_bytes(size) as usize;
        ensure!((1..=LIMIT).contains(&len),"합성 요청 크기 오류");
        let mut raw=vec![0;len];
        input.read_exact(&mut raw)?;
        let q:Request=serde_json::from_slice(&raw)?;
        ensure!(q.valid(),"합성 설정 오류");
        let result=(||->Result<Vec<f32>>{
            if synth.is_none() {synth=Some(Synth::open(dir)?);}
            synth.as_mut().unwrap().render(&q,fastrand::f64)
        })();
        let Ok(audio)=result else {
            output.write_all(&0_u32.to_le_bytes())?;
            output.flush()?;
            break;
        };
        output.write_all(&(audio.len() as u32).to_le_bytes())?;
        output.write_all(&audio.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<u8>>())?;
        output.flush()?;
    }
    Ok(())
}

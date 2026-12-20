//! Isolate blocking HTTP in a cancellable worker. Only explicit playback
//! passes a single service's dedicated credential to this private pipe.
pub(crate) mod auth;
mod service;
#[cfg(test)]
mod tests;

use super::options::{Engine,Options};
use anyhow::{Result,ensure};
use leaf::neural::{Session,Stop};
use serde_json::{Value,json};
use std::io::{self,Read,Write};

const MAX_MP3:usize=16<<20;
const MAX_QUERY:usize=1<<20;

pub(super) fn pieces(text:&str,google:bool)->Vec<&str> {
    let limit=if google {5000}else{4096};
    let mut tail=text.trim();
    let mut pieces=vec![];
    while !tail.is_empty() {
        let mut end=0;
        let mut size=0;
        let mut split=None;
        for (i,c) in tail.char_indices() {
            size+=if google {c.len_utf8()}else{c.len_utf16()};
            if size>limit {break;}
            end=i+c.len_utf8();
            if size>=limit/2 && (c.is_whitespace() || ".!?。！？".contains(c)) {split=Some(end);}
        }
        if end!=tail.len() {end=split.unwrap_or(end);}
        pieces.push(tail[..end].trim());
        tail=tail[end..].trim_start();
    }
    pieces
}

fn setup(data:&[u8])->Result<service::Service> {
    let v:Value=serde_json::from_slice(data)?;
    service::Service::init(v["google"]==true,v["key"].as_str().unwrap_or_default(),v["voice"].as_str().unwrap_or_default())
}

pub(crate) fn serve()->Result<()> {
    let (mut input,mut output)=(io::stdin().lock(),io::stdout().lock());
    let mut head=[0;4];
    let mut account=None;
    let transport=service::Transport::default();
    while input.read_exact(&mut head).is_ok() {
        let n=u32::from_le_bytes(head) as usize;
        ensure!((1..=MAX_QUERY).contains(&n),"음성 요청 크기 오류");
        let mut message=vec![0;n];
        input.read_exact(&mut message)?;
        let result=if let Some(service)=account.as_mut() {
            service::Service::synthesize(service,std::str::from_utf8(&message)?,&transport)
        } else {
            setup(&message).map(|service|{account=Some(service);vec![]})
        };
        let (code,reply)=match result {
            // Success code 2 distinguishes audio that actually used tts-1.
            Ok(audio) if account.as_ref().is_some_and(|service|service.fallback)=>(2,audio),
            Ok(audio)=>(0,audio),
            Err(e)=>(1,e.to_string().into_bytes()),
        };
        output.write_all(&((1+reply.len()) as u32).to_le_bytes())?;
        output.write_all(&[code])?;
        output.write_all(&reply)?;
        output.flush()?;
        if code==1 {break;}
    }
    Ok(())
}

pub(super) struct Remote(Session);

impl Remote {
    pub fn open(o:&Options,key:&str,stop:Stop)->Result<Self> {
        let google=o.engine==Engine::Google;
        let voice=if google {&o.google_voice}else{&o.openai_voice};
        let mut s=Self(Session::start_remote(stop)?);
        let hello=serde_json::to_vec(&json!({"google":google,"voice":voice,"key":key}))?;
        s.call(&hello)?;
        Ok(s)
    }

    pub fn call(&mut self,query:&[u8])->Result<(Vec<u8>,bool)> {
        let mut res=self.0.exchange(query,1+MAX_MP3)?;
        ensure!(!res.is_empty(),"음성 요청에 대한 응답이 비었습니다.");
        ensure!(matches!(res[0],0|2),"{}",String::from_utf8_lossy(&res[1..]));
        let fallback=res.remove(0)==2;
        Ok((res,fallback))
    }
}

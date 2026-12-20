//! The existing Chromium settings are a read-only seed. Subsequent changes
//! belong to this user's native reader, including imported voice styles.
use crate::{profile,reader::legacy};
use anyhow::{Result,ensure};
use leaf::neural::{Settings,VOICES};
use serde::Serialize;
use serde_json::Value;
use std::{io::Read,sync::Arc};

pub(crate) const NAMES:[&str;10]=["Alex","James","Robert","Sam","Daniel","Sarah","Lily","Jessica","Olivia","Emily"];
pub(crate) const OPENAI:[&str;13]=["marin","cedar","alloy","ash","ballad","coral","echo","fable","nova","onyx","sage","shimmer","verse"];
pub(crate) const GOOGLE:[&str;3]=["ko-KR","en-US","ja-JP"];
pub(crate) const STORE:&str="bookmanager-viewer-tts-settings";

#[derive(Clone,Copy,Debug,PartialEq,Serialize)]
#[serde(rename_all="lowercase")]
pub(crate) enum Engine { System, Supertonic, Openai, Google }

impl Engine {
    pub fn title(self)->&'static str {
        match self {Self::System=>"시스템",Self::Supertonic=>"Supertonic",Self::Openai=>"OpenAI",Self::Google=>"Google"}
    }
}

#[derive(Clone)]
pub(crate) struct Voice {
    pub id:String,
    pub lang:String,
    pub name:String,
}

impl Voice {
    pub fn supports(&self,language:&str)->bool {
        self.lang.split(['-','_']).next().is_some_and(|code|code.eq_ignore_ascii_case(language))
    }
}

#[derive(Clone,Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Options {
    pub engine:Engine,
    pub rate:f64,
    #[serde(rename="voiceURI")]
    pub voice_uri:String,
    pub supertonic_voice:String,
    pub supertonic_reading:Settings,
    pub openai_voice:String,
    pub google_voice:String,
    pub auto_advance:bool,
}

impl Options {
    pub fn parse(j:&Value,original:i32)->Self {
        let engine=match j["engine"].as_str() {
            Some("openai")=>Engine::Openai,Some("google")=>Engine::Google,
            Some("supertonic")=>Engine::Supertonic,_=>Engine::System,
        };
        let pick=|key:&str,choices:&[&str]|choices.iter().find(|&&v|
            v.eq_ignore_ascii_case(j[key].as_str().unwrap_or_default().trim())).unwrap_or(&choices[0]).to_string();
        Self{engine,rate:j["rate"].as_f64().unwrap_or(f64::from(original)/100.).clamp(0.5,2.),
            voice_uri:j["voiceURI"].as_str().unwrap_or_default().chars().take(1024).collect(),
            supertonic_voice:pick("supertonicVoice",&VOICES),supertonic_reading:Settings::read(&j["supertonicReading"]),
            openai_voice:pick("openaiVoice",&OPENAI),google_voice:pick("googleVoice",&GOOGLE),
            auto_advance:j["autoAdvance"]==true}
    }

    pub fn load(original:i32)->Result<Self> {
        let path=profile::root().join("Voice.json");
        let j=if path.try_exists()? {
            let mut data=vec![];
            std::fs::File::open(path)?.take((4<<20)+1).read_to_end(&mut data)?;
            ensure!(data.len()<=4<<20,"음성 설정 파일의 크기를 확인하세요.");
            serde_json::from_slice(&data)?
        } else {
            let [seed]=legacy::named_preferences([STORE])?;
            seed
        };
        Ok(Self::parse(&j,original))
    }

    pub fn save(self:Arc<Self>)->Result<()> {
        profile::publish(&profile::root().join("Voice.json"),&serde_json::to_vec(&self)?)
    }

    pub fn label(&self,voices:&[Voice])->String {
        match self.engine {
            Engine::System=>if self.voice_uri.is_empty() {"기본 음성".into()}
                else {voices.iter().find(|v|v.id==self.voice_uri).map_or_else(||"사용할 수 없는 음성".into(),|v|v.name.clone())},
            Engine::Supertonic=>voice_name(&self.supertonic_voice).to_owned(),
            Engine::Google=>self.google_voice.clone(),
            Engine::Openai=>self.openai_voice.clone(),
        }
    }

    pub fn system_voice<'a>(&'a self,text:&str,voices:&[Voice])->&'a str {
        let lang=leaf::neural::language(text,"ko");
        if voices.iter().any(|v|v.id==self.voice_uri && (v.lang.is_empty() || v.supports(lang))) {&self.voice_uri} else {""}
    }

    pub fn preview(&self,voices:&[Voice])->&'static str {
        let lang=match self.engine {
            Engine::System=>voices.iter().find(|v|v.id==self.voice_uri).map_or("ko",|v|&v.lang),
            Engine::Google=>&self.google_voice,
            _=>"ko",
        };
        match lang.split('-').next() {
            Some("ja")=>"こんにちは。今日はどんな一日ですか？",
            Some("ko")=>"안녕하세요! 오늘 하루 어떠세요?",
            _=>"Hello! How are you today?",
        }
    }
}

pub(crate) fn voice_name(code:&str)->&'static str {
    VOICES.iter().position(|&v|v==code).map_or("기본 음성",|i|NAMES[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_or_mismatched_voices_fall_back_to_the_language_default() {
        let v=Options::parse(&serde_json::json!({"voiceURI":"sample"}),100);
        let voices=[Voice{id:"sample".into(),name:"A".into(),lang:"en_US".into()}];
        assert_eq!(v.system_voice("test",&voices),"sample");
        assert_eq!(v.system_voice("읽기",&voices),"");
        assert_eq!(v.system_voice("test",&[]),"");
    }

    #[test]
    fn inherited_style_round_trips_without_ever_saving_secrets() {
        let s=Options::parse(&serde_json::json!({"engine":"supertonic","rate":3,"voiceURI":"첫 음성",
            "supertonicVoice":"f2","openaiVoice":"x","googleVoice":"ja-JP","api_keys":"test",
            "autoAdvance":true,"supertonicReading":{"thought":{"pause":0.84,"voice":"M4"}}}),90);
        assert_eq!(s.label(&[]),"Lily");
        assert_eq!(s.openai_voice,"marin");
        assert_eq!(s.rate,2.);
        assert!(s.auto_advance);
        let j=serde_json::to_value(&s).unwrap();
        assert!(j["api_keys"].is_null());
        assert_eq!(j["voiceURI"],"첫 음성");
        assert_eq!(Options::parse(&j,100).supertonic_reading.thought.pause,0.84);
    }
}

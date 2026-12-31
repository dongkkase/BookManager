use anyhow::{Context,Result,ensure};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::{path::Path,sync::Arc};

pub const VOICES:[&str;10]=["M1","M2","M3","M4","M5","F1","F2","F3","F4","F5"];
pub const PRESETS:[(&str,f64,f64);7]=[
    ("오디오북",1.,0.3),("여유로운 낭독",0.9,0.45),("빠른 낭독",1.15,0.2),
    ("일상 대화",1.05,0.18),("차분한 대화",0.95,0.25),("빠른 대화",1.15,0.1),("차분한 독백",0.9,0.4),
];

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Tensor {
    pub dims:[usize;3],
    pub data:Vec<f32>,
}

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Embedding {
    pub style_ttl:Tensor,
    pub style_dp:Tensor,
}

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Custom {
    pub id:String,
    pub name:String,
    pub data:Embedding,
}

#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub struct Profile {
    pub voice:String,
    pub speed:f64,
    pub pause:f64,
    pub custom_style:Option<Arc<Custom>>,
}

#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub struct Settings {
    pub dialogue_enabled:bool,
    pub thought_enabled:bool,
    pub narration:Profile,
    pub dialogue:Profile,
    pub thought:Profile,
    pub total_step:u8,
    pub effects_mode:String,
    pub effects_volume:f64,
    pub effects_max_seconds:f64,
    pub effects_soften:bool,
}

fn numbers(value:&Value,depth:usize,output:&mut Vec<f32>)->Result<()> {
    if let Some(values)=value.as_array() {
        ensure!(depth<=3,"음성 스타일 차원이 올바르지 않습니다.");
        for v in values {numbers(v,depth+1,output)?;}
    } else {
        let n=value.as_f64().context("음성 스타일에 숫자가 아닌 값이 있습니다.")?;
        ensure!(n.is_finite() && n.abs()<=1e4 && output.len()<12800,"음성 스타일 수치가 올바르지 않습니다.");
        output.push(n as f32);
    }
    Ok(())
}

impl Embedding {
    pub fn parse(value:&Value)->Result<Self> {
        let tensor=|key:&str,dims:[usize;3]|->Result<Tensor>{
            let v=&value[key];
            ensure!(v["dims"]==serde_json::json!(dims) && v["data"].is_array(),"Supertonic 3 음성 스타일의 차원을 확인하세요.");
            let mut data=vec![];
            numbers(&v["data"],0,&mut data)?;
            ensure!(data.len()==dims.into_iter().product::<usize>(),"음성 스타일 값의 개수가 올바르지 않습니다.");
            Ok(Tensor{dims,data})
        };
        Ok(Self{style_ttl:tensor("style_ttl",[1,50,256])?,style_dp:tensor("style_dp",[1,8,16])?})
    }
}

impl Custom {
    pub fn read(path:&Path)->Result<Arc<Self>> {
        use std::io::Read;
        let file=std::fs::File::open(path)?;
        ensure!(file.metadata()?.is_file(),"음성 스타일 JSON 파일을 선택하세요.");
        let mut raw=Vec::new();
        file.take(1_048_577).read_to_end(&mut raw)?;
        ensure!(raw.len()<=1_048_576,"음성 스타일 파일은 1 MiB 이하여야 합니다.");
        // File.text() consumes an optional UTF-8 byte order mark.
        let json = raw.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&raw);
        let data=Embedding::parse(&serde_json::from_slice(json).context("JSON 문법을 확인하세요.")?)?;
        let name=path.file_name().and_then(|s|s.to_str()).unwrap_or("Custom").chars().take(100).collect();
        Ok(Arc::new(Custom{id:uuid::Uuid::new_v4().to_string(),name,data}))
    }
}

fn amount(v:&Value,default:f64,min:f64,max:f64)->f64 {
    v.as_f64().or_else(||v.as_str()?.trim().parse().ok()).filter(|v|v.is_finite()).unwrap_or(default).clamp(min,max)
}

impl Profile {
    fn read(value:&Value,defaults:usize)->Self {
        let (_,speed,pause)=PRESETS[defaults];
        let voice=value["voice"].as_str().unwrap_or_default().to_ascii_uppercase();
        let custom=&value["customStyle"];
        let custom_style=custom["id"].as_str().filter(|v|!v.is_empty()).and_then(|id|{
            Some(Arc::new(Custom{id:id.chars().take(100).collect(),
                name:custom["name"].as_str().filter(|s|!s.is_empty()).unwrap_or("Custom").chars().take(100).collect(),
                data:Embedding::parse(&custom["data"]).ok()?}))
        });
        Self{voice:if VOICES.contains(&voice.as_str()) {voice} else {String::new()},
            speed:amount(&value["speed"],speed,0.5,2.),pause:amount(&value["pause"],pause,0.,1.5),custom_style}
    }

    pub fn preset(&self)->Option<usize> {
        if self.custom_style.is_some() {return None;}
        PRESETS.iter().position(|&(_,s,p)|s==self.speed && p==self.pause)
    }

    pub fn select(&mut self,i:usize) {
        if let Some(&(_,s,p))=PRESETS.get(i) {self.speed=s;self.pause=p;self.custom_style=None;}
    }
}

impl Settings {
    pub fn read(value:&Value)->Self {
        let mode=match value["effectsMode"].as_str() {Some("skip")=>"skip",Some("original")=>"original",_=>"shorten"};
        Self{
            dialogue_enabled:value["dialogueEnabled"]!=false,thought_enabled:value["thoughtEnabled"]!=false,
            narration:Profile::read(&value["narration"],0),dialogue:Profile::read(&value["dialogue"],3),
            thought:Profile::read(&value["thought"],6),total_step:amount(&value["totalStep"],8.,2.,12.).round() as u8,
            effects_mode:mode.into(),effects_volume:amount(&value["effectsVolume"],0.7,0.1,1.),
            effects_max_seconds:amount(&value["effectsMaxSeconds"],2.5,0.5,5.),
            effects_soften:value["effectsSoften"]!=false,
        }
    }
}

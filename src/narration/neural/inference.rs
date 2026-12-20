use super::{Embedding,RATE,Request,model,text};
use anyhow::{Context,Result,ensure};
use prost::Message;
use std::{collections::HashMap,path::{Path,PathBuf},sync::Arc};
use tract_onnx::prelude::*;

type Network=Arc<TypedRunnableModel>;

struct Encoder {
    tokens:usize,
    duration:Network,
    text:Network,
}

pub(super) struct Synth {
    dir:PathBuf,
    index:Vec<i64>,
    styles:HashMap<String,Embedding>,
    encoder:Option<Encoder>,
    vector:Network,
    vocoder:Network,
}

fn compile(data:Vec<u8>,inputs:&[&TValue])->Result<Network> {
    // Decode in place from the verified slice. Avoid retaining another full
    // copy of the 245 MiB model while packing weights for CPU inference.
    let proto=tract_onnx::pb::ModelProto::decode(data.as_slice())?;
    drop(data);
    let mut model=tract_onnx::onnx().model_for_proto_model(&proto)?;
    drop(proto);
    // The two attention models use input-dependent padding. Freeze their input
    // dimensions only. The large denoiser and vocoder accept dynamic lengths.
    for (i,v) in inputs.iter().enumerate() {
        model.set_input_fact(i,InferenceFact::dt_shape(v.datum_type(),v.shape()))?;
    }
    model.into_optimized()?.into_runnable()
}

fn tensor(shape:&[usize],data:&[f32])->Result<TValue> {
    Ok(Tensor::from_shape(shape,data)?.into_tvalue())
}

impl Synth {
    pub fn open(dir:&Path)->Result<Self> {
        ensure!(model::installed(dir),"Supertonic 3 모델 설치를 확인하세요.");
        let _=model::read(dir,"LICENSE.supertonic-openrail.txt")?;
        let _=model::read(dir,"onnx/tts.json")?;
        let index=serde_json::from_slice(&model::read(dir,"onnx/unicode_indexer.json")?)?;
        let vector=compile(model::read(dir,"onnx/vector_estimator.onnx")?,&[])?;
        let vocoder=compile(model::read(dir,"onnx/vocoder.onnx")?,&[])?;
        Ok(Self{dir:dir.into(),index,styles:HashMap::new(),encoder:None,vector,vocoder})
    }

    pub fn render(&mut self,r:&Request,mut random:impl FnMut()->f64)->Result<Vec<f32>> {
        ensure!(r.valid(),"잘못된 음성 합성 요청입니다.");
        let part=&r.part;
        let style=if let Some(c)=&part.custom_style {&c.data} else {
            if !self.styles.contains_key(&part.voice) {
                let raw=model::read(&self.dir,&format!("voice_styles/{}.json",part.voice))?;
                self.styles.insert(part.voice.clone(),Embedding::parse(&serde_json::from_slice(&raw)?)?);
            }
            &self.styles[&part.voice]
        };
        let dp=tensor(&style.style_dp.dims,&style.style_dp.data)?;
        let ttl=tensor(&style.style_ttl.dims,&style.style_ttl.data)?;
        let tokens:Vec<i64>=text::prepare(&part.text,&r.lang).chars().map(|c|
            self.index.get(c as usize).copied().unwrap_or(0)).collect();
        let n=tokens.len();
        ensure!(n<=1024,"한 번에 읽을 문장이 너무 깁니다.");
        let ids=Tensor::from_shape(&[1,n],&tokens)?.into_tvalue();
        let tm=tensor(&[1,1,n],&vec![1.;n])?;
        if self.encoder.as_ref().is_none_or(|e|e.tokens!=n) {
            self.encoder=None;
            let duration=compile(model::read(&self.dir,"onnx/duration_predictor.onnx")?,&[&ids,&dp,&tm])?;
            let text=compile(model::read(&self.dir,"onnx/text_encoder.onnx")?,&[&ids,&ttl,&tm])?;
            self.encoder=Some(Encoder{tokens:n,duration,text});
        }
        let e=self.encoder.as_ref().unwrap();
        let duration=e.duration.run(tvec![ids.clone(),dp,tm.clone()])?.remove(0);
        let seconds=f64::from(duration.as_plain_ram().context("읽기 길이")?.as_slice::<f32>()?[0])/part.speed;
        ensure!(seconds.is_finite() && seconds>0.,"잘못된 음성 길이입니다.");
        let samples=(seconds.min(part.max_seconds.unwrap_or(90.))*RATE as f64) as usize;
        let len=samples.div_ceil(3072).max(1);
        let text=e.text.run(tvec![ids,ttl.clone(),tm.clone()])?.remove(0);
        let mut noise=vec![0.;144*len];
        for i in 0..len {
            for d in 0..144 {
                let scale=(-2.*random().max(1e-10).ln()).sqrt();
                noise[d*len+i]=(scale*(std::f64::consts::TAU*random()).cos()) as f32;
            }
        }
        let mut latent=tensor(&[1,144,len],&noise)?;
        let mask=tensor(&[1,1,len],&vec![1.;len])?;
        let total=tensor(&[1],&[r.steps as f32])?;
        for step in 0..r.steps {
            let cursor=tensor(&[1],&[step as f32])?;
            latent=self.vector.run(tvec![latent,text.clone(),ttl.clone(),mask.clone(),tm.clone(),cursor,total.clone()])?.remove(0);
        }
        let wave=self.vocoder.run(tvec![latent])?.remove(0);
        let data=wave.as_plain_ram().context("음성 데이터")?.as_slice::<f32>()?;
        let mut audio=data[..samples.min(data.len())].to_vec();
        ensure!(audio.iter().any(|x|x.is_finite() && x.abs()>1e-6),"모델이 유효한 음성을 생성하지 못했습니다.");
        finish(&mut audio,r);
        Ok(audio)
    }
}

pub(super) fn finish(data:&mut Vec<f32>,r:&Request) {
    let peak=data.iter().filter(|v|v.is_finite()).fold(1.0_f64,|m,v|m.max(v.abs() as f64));
    let gain=r.part.volume*if peak>1. {0.98/peak} else {1.};
    let n=data.len();
    let fade=(RATE/if r.part.effect {25} else {200}).min(n/2);
    let factor=1.-(-std::f64::consts::TAU*4500./RATE as f64).exp();
    let (mut low,mut output)=(0.,0.);
    for (i,x) in data.iter_mut().enumerate() {
        let mut sample=if x.is_finite() {*x as f64} else {0.};
        if r.part.soften {
            low+=factor*(sample-low);
            output+=factor*(low-output);
            sample=output;
        }
        let envelope=if fade==0 {1.} else {i.min(n-1-i).min(fade) as f64/fade as f64};
        *x=(sample*gain*envelope) as f32;
    }
    data.resize(n+(r.trailing*RATE as f64) as usize,0.);
}

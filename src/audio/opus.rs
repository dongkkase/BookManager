//! Symphonia reads Ogg pages and Matroska blocks. Keep only one decoded
//! Opus packet, and decode a short preroll to rebuild the predictor on seek.
use super::*;
use opus_decoder::OpusDecoder;
use rodio::{ChannelCount,SampleRate,source::SeekError};
use symphonia::{
    core::{codecs::CODEC_TYPE_OPUS,formats::{FormatOptions,FormatReader,SeekMode,SeekTo},
        io::MediaSourceStream,probe::Hint,units::TimeBase},
    default::get_probe,
};

const RATE:u32=48_000;

struct Opus {
    reader:Box<dyn FormatReader>,
    track:u32,
    base:TimeBase,
    duration:Option<Duration>,
    channels:usize,
    gain:f32,
    delay:usize,
    decoder:OpusDecoder,
    samples:Vec<f32>,
    offset:usize,
    end:usize,
    done:bool,
}

fn seconds(base:TimeBase,ts:u64)->f64 {
    ts as f64*f64::from(base.numer)/f64::from(base.denom)
}

pub(super) fn open(path:&Path)->Result<Stream>{
    let data=MediaSourceStream::new(Box::new(crate::book_file::open(path)?),Default::default());
    let mut hint=Hint::new();
    if let Some(ext)=path.extension().and_then(|s|s.to_str()){hint.with_extension(ext);}
    let options=FormatOptions{enable_gapless:true,..Default::default()};
    let reader=get_probe().format(&hint,data,&options,&Default::default())?.format;
    let track=reader.tracks().iter().find(|t|t.codec_params.codec==CODEC_TYPE_OPUS)
        .context("Opus 오디오 트랙을 찾을 수 없습니다.")?;
    let params=&track.codec_params;
    let base=params.time_base.context("오디오 시간 정보가 없습니다.")?;
    ensure!(base.numer>0 && base.denom>0,"오디오 시간 정보가 올바르지 않습니다.");
    let head=params.extra_data.as_deref().filter(|h|h.len()>=19 && h.starts_with(b"OpusHead"))
        .context("Opus 헤더를 확인하세요.")?;
    let channels=usize::from(head[9]);
    ensure!((1..=2).contains(&channels) && head[18]==0,"모노·스테레오 Opus 음원을 지원합니다.");
    let gain=10f32.powf(f32::from(i16::from_le_bytes([head[16],head[17]]))/(256.*20.));
    // Gapless Ogg packets have their own trim_start. Matroska stores
    // pre-skip in OpusHead without exposing a decoder delay in the track.
    let delay=if params.delay.is_some(){0}else{usize::from(u16::from_le_bytes([head[10],head[11]]))};
    let duration=params.n_frames.filter(|n|*n>0).and_then(|n|Duration::try_from_secs_f64(seconds(base,n)).ok());
    let decoder=OpusDecoder::new(RATE,channels)?;
    let samples=vec![0.;channels*decoder.max_frame_size_per_channel()];
    let mut stream=Opus{track:track.id,base,duration,channels,reader,gain,delay,decoder,samples,offset:0,end:0,done:false};
    stream.packet(0)?;
    Ok(Box::new(stream))
}

impl Opus {
    fn packet(&mut self,target:usize)->Result<()> {
        loop {
            let p=self.reader.next_packet()?;
            if p.track_id()!=self.track {continue;}
            ensure!(!p.data.is_empty() && p.data.len()<=65536,"Opus 패킷 크기를 확인하세요.");
            let frames=self.decoder.decode_float(&p.data,&mut self.samples,false)?;
            let timestamp=(seconds(self.base,p.ts)*f64::from(RATE)).round() as usize;
            let trim=(p.trim_start as usize).max(self.delay.saturating_sub(timestamp));
            let begin=trim.saturating_add(target.saturating_sub(timestamp));
            let end=frames.saturating_sub(p.trim_end as usize);
            if begin>=end {continue;}
            self.offset=begin*self.channels;
            self.end=end*self.channels;
            return Ok(());
        }
    }

    fn seek_to(&mut self,position:Duration)->Result<()>{
        self.decoder.reset();
        self.offset=0;
        self.end=0;
        self.done=true;
        if self.duration.is_some_and(|d|position>=d){return Ok(());}
        let seconds=position.as_secs_f64();
        let pre=(seconds-0.12).max(0.)*f64::from(self.base.denom)/f64::from(self.base.numer);
        self.reader.seek(SeekMode::Accurate,SeekTo::TimeStamp{ts:pre as u64,track_id:self.track})?;
        self.packet((seconds*f64::from(RATE)).round() as usize)?;
        self.done=false;
        Ok(())
    }
}

impl Iterator for Opus {
    type Item=f32;
    fn next(&mut self)->Option<f32>{
        if self.done {return None;}
        if self.offset>=self.end && self.packet(0).is_err() {self.done=true;return None;}
        let value=self.samples[self.offset]*self.gain;
        self.offset+=1;
        Some(if value.is_finite(){value.clamp(-1.,1.)}else{0.})
    }
}

impl Source for Opus {
    fn current_span_len(&self)->Option<usize>{None}
    fn channels(&self)->ChannelCount{(self.channels as u16).try_into().unwrap()}
    fn sample_rate(&self)->SampleRate{RATE.try_into().unwrap()}
    fn total_duration(&self)->Option<Duration>{self.duration}
    fn try_seek(&mut self,position:Duration)->Result<(),SeekError>{
        self.seek_to(position).map_err(|e|SeekError::Other(e.into_boxed_dyn_error().into()))
    }
}

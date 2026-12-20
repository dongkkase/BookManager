//! AMR storage files have variable-sized 20 ms frames and no seek table.
//! Index one byte offset per 256 frames. The PCM buffer holds one frame.
use super::*;
use rodio::{ChannelCount,SampleRate,source::SeekError};
use std::{fs::File,io::{BufReader,Read,Seek,SeekFrom}};

#[path="three_gp.rs"]
pub(super) mod three_gp;

const GROUP:u64=256;

enum Codec {
    Narrow(Box<amr_nb::Decoder>),
    Wide(Box<amr_wb::Decoder>),
}

impl Codec {
    fn magic(&self)->&'static [u8] {
        match self {
            Self::Narrow(_)=>amr_nb::rfc4867::STORAGE_MAGIC,
            Self::Wide(_)=>amr_wb::rfc4867::STORAGE_MAGIC,
        }
    }

    fn samples(&self)->usize {
        match self {Self::Narrow(_)=>amr_nb::L_FRAME,Self::Wide(_)=>amr_wb::L_FRAME}
    }

    fn payload(&self,byte:u8)->Result<usize>{
        ensure!(byte&0x83==0,"AMR 프레임 헤더가 올바르지 않습니다.");
        let ft=usize::from(byte>>3);
        let bits=match (self,ft) {
            (_,15)|(Self::Wide(_),14)=>0,
            (Self::Narrow(_),8)=>amr_nb::SID_BITS+4,
            (Self::Wide(_),9)=>amr_wb::SID_BITS+5,
            (Self::Narrow(_),_)=>amr_nb::Mode::from_index(ft).context("AMR-NB 프레임 형식을 확인하세요.")?.bits(),
            (Self::Wide(_),_)=>amr_wb::Mode::from_index(ft).context("AMR-WB 프레임 형식을 확인하세요.")?.bits(),
        };
        Ok(bits.div_ceil(8))
    }

    fn reset(&mut self) {
        match self {Self::Narrow(d)=>d.reset(),Self::Wide(d)=>d.reset()}
    }

    fn decode(&mut self,bytes:&[u8],pcm:&mut [i16;320])->Result<()> {
        match self {
            Self::Narrow(d)=>{
                let f=amr_nb::rfc4867::read_storage(bytes)?.next().context("빈 AMR 프레임")??;
                d.decode(f.frame_type,f.mode,&f.bits,(&mut pcm[..amr_nb::L_FRAME]).try_into().unwrap());
            }
            Self::Wide(d)=>{
                let f=amr_wb::rfc4867::read_storage(bytes)?.next().context("빈 AMR 프레임")??;
                d.decode(f.frame_type,f.mode,&f.bits,pcm);
            }
        }
        Ok(())
    }
}

enum Input {
    Storage{file:BufReader<File>,anchors:Vec<u64>},
    Container(three_gp::Packets),
}

struct Amr {
    data:Input,
    decoder:Codec,
    frames:u64,
    next_frame:u64,
    pcm:[i16;320],
    cursor:usize,
}

pub(super) fn open(file:File)->Result<Stream>{
    let len=file.metadata()?.len();
    let mut data=BufReader::with_capacity(65536,file);
    let mut head=[0;9];
    data.read_exact(&mut head[..6])?;
    let decoder=if &head[..6]==amr_nb::rfc4867::STORAGE_MAGIC {
        Codec::Narrow(Box::default())
    }else{
        data.read_exact(&mut head[6..])?;
        ensure!(&head==amr_wb::rfc4867::STORAGE_MAGIC,"AMR 헤더가 올바르지 않습니다.");
        Codec::Wide(Box::default())
    };
    let mut anchors=Vec::new();
    let mut frames=0u64;
    let mut offset=decoder.magic().len() as u64;
    while offset<len {
        if frames.is_multiple_of(GROUP) {
            ensure!(anchors.len()<1_000_000,"AMR 탐색 정보가 너무 큽니다.");
            anchors.push(offset);
        }
        let mut byte=[0];
        data.read_exact(&mut byte)?;
        let size=decoder.payload(byte[0])?;
        offset+=1+size as u64;
        ensure!(offset<=len,"마지막 AMR 프레임이 잘렸습니다.");
        data.seek_relative(size as i64)?;
        frames+=1;
    }
    ensure!(frames>0,"비어 있는 AMR 음원입니다.");
    data.seek(SeekFrom::Start(anchors[0]))?;
    start(Input::Storage{file:data,anchors},decoder,frames)
}

fn start(data:Input,decoder:Codec,frames:u64)->Result<Stream> {
    let mut stream=Amr{data,decoder,frames,next_frame:0,pcm:[0;320],cursor:0};
    stream.read_frame(true)?;
    Ok(Box::new(stream))
}

impl Amr {
    fn read_frame(&mut self,decode:bool)->Result<()> {
        let mut bytes=[0u8;72];
        let header=self.decoder.magic();
        let index=header.len();
        let size=match &mut self.data {
            Input::Storage{file,..}=>{
                file.read_exact(&mut bytes[index..=index])?;
                let len=self.decoder.payload(bytes[index])?;
                if decode {
                    file.read_exact(&mut bytes[index+1..index+1+len])?;
                }else{
                    file.seek_relative(len as i64)?;
                }
                len+1
            }
            Input::Container(packets)=>packets.frame(&self.decoder,&mut bytes[index..])?,
        };
        if decode {
            bytes[..index].copy_from_slice(header);
            self.decoder.decode(&bytes[..index+size],&mut self.pcm)?;
            self.cursor=0;
        }
        self.next_frame+=1;
        Ok(())
    }

    fn seek_to(&mut self,time:Duration)->Result<()>{
        let count=self.decoder.samples() as u64;
        let sample=(time.as_secs_f64()*(count*50) as f64).round() as u64;
        let target=sample/count;
        self.cursor=count as usize;
        self.next_frame=self.frames;
        if target>=self.frames {return Ok(());}
        self.decoder.reset();
        let start=target.saturating_sub(12);
        self.next_frame=match &mut self.data {
            Input::Storage{file,anchors}=>{
                let index=start/GROUP;
                file.seek(SeekFrom::Start(anchors[index as usize]))?;
                index*GROUP
            }
            Input::Container(packets)=>packets.seek(start)?,
        };
        while self.next_frame<=target {self.read_frame(self.next_frame>=start)?;}
        self.cursor=(sample%count) as usize;
        Ok(())
    }
}

impl Iterator for Amr {
    type Item=f32;
    fn next(&mut self)->Option<f32>{
        if self.cursor==self.decoder.samples() {
            if self.next_frame>=self.frames {return None;}
            if self.read_frame(true).is_err(){self.next_frame=self.frames;return None;}
        }
        let value=self.pcm[self.cursor];
        self.cursor+=1;
        Some(f32::from(value)/32768.)
    }
}

impl Source for Amr {
    fn current_span_len(&self)->Option<usize>{None}
    fn channels(&self)->ChannelCount{ChannelCount::MIN}
    fn sample_rate(&self)->SampleRate{(self.decoder.samples() as u32*50).try_into().unwrap()}
    fn total_duration(&self)->Option<Duration>{Some(Duration::from_millis(self.frames*20))}
    fn try_seek(&mut self,time:Duration)->Result<(),SeekError>{
        self.seek_to(time).map_err(|e|SeekError::Other(e.into_boxed_dyn_error().into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify(path:&Path,rate:u32)->Result<()>{
        let name=if rate==8000{"AMR-NB"}else{"AMR-WB"};
        assert_eq!(super::super::amr_codec(path),Some(name));
        let mut source=super::super::open(path,0.)?;
        assert_eq!(source.sample_rate().get(),rate);
        assert_eq!(source.total_duration(),Some(Duration::from_secs(6)));
        assert!(source.by_ref().take(3000).any(|s|s.abs()>0.001));
        source.try_seek(Duration::from_millis(5375))?;
        assert_eq!(source.by_ref().count(),(rate*5/8) as usize);
        source.try_seek(Duration::ZERO)?;
        assert_eq!(source.by_ref().count(),(rate*6) as usize);
        source.try_seek(Duration::from_secs(9))?;
        assert_eq!(source.next(),None);
        Ok(())
    }

    fn tones()->Result<[(Vec<u8>,u32);2]>{
        let mut nb=amr_nb::Encoder::default();
        let mut wb=amr_wb::Encoder::default();
        let tone=|i:usize|((i as f32*0.18).sin()*15000.) as i16;
        let narrow=(0..300).map(|i|nb.encode(amr_nb::Mode::from_index(i%8).unwrap(),
            &std::array::from_fn(|j|tone(i*160+j)))).collect::<Vec<_>>();
        let wide=(0..300).map(|i|wb.encode(amr_wb::Mode::from_index(i%9).unwrap(),
            &std::array::from_fn(|j|tone(i*320+j)))).collect::<Vec<_>>();
        Ok([(amr_nb::rfc4867::write_storage(&narrow)?,8000),(amr_wb::rfc4867::write_storage(&wide)?,16000)])
    }

    #[test]
    fn variable_size_narrowband_and_wideband_duration_and_repeated_seeks()->Result<()>{
        let dir=tempfile::tempdir()?;
        let path=dir.path().join("test.AMR");
        for (data,rate) in tones()? {
            std::fs::write(&path,&data)?;
            verify(&path,rate)?;
            std::fs::write(&path,&data[..data.len()-1])?;
            assert!(super::super::open(&path,0.).is_err());
        }
        Ok(())
    }

    #[test]
    #[ignore="requires ffmpeg for muxing only"]
    fn amr_tracks_in_3gp_are_detected_and_seekable()->Result<()> {
        let dir=tempfile::tempdir()?;
        let source=dir.path().join("test.amr");
        for (data,rate) in tones()? {
            let path=dir.path().join(format!("{rate}.3gp"));
            std::fs::write(&source,data)?;
            let mux=std::process::Command::new("ffmpeg").args(["-nostdin","-loglevel","error","-i"])
                .arg(&source).args(["-c:a","copy"]).arg(&path).status()?;
            ensure!(mux.success(),"3GP 검사 파일을 만들 수 없습니다.");
            verify(&path,rate)?;
        }
        Ok(())
    }

    #[test]
    fn truncated_and_reserved_amr_headers_are_rejected()->Result<()> {
        let root=tempfile::tempdir()?;
        let path=root.path().join("invalid.amr");
        for data in [b"#!AMR\n".as_slice(),b"#!AMR\n\x64",b"#!AMR-WB\n\x04",b"#!AMR\n\x84",b"other data"] {
            std::fs::write(&path,data)?;
            assert!(super::super::open(&path,0.).is_err());
        }
        Ok(())
    }
}

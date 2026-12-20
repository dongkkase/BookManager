//! Symphonia exposes AMR sample packets as an unknown ISO media track.
//! Inspect its single stsd entry. The existing demuxer still owns packet
//! offsets, interleaved audio/video, timing and random access.
use super::*;
use std::ops::Range;
use symphonia::{
    core::{formats::{FormatReader,SeekMode,SeekTo},io::MediaSourceStream,probe::Hint},
    default::get_probe,
};

#[derive(Clone,Copy)]
pub(in super::super) enum Band { Narrow, Wide }

fn boxes(file:&mut File,range:Range<u64>,name:&[u8;4])->Result<Vec<Range<u64>>> {
    let mut hits=Vec::new();
    let mut pos=range.start;
    let mut count=0;
    while pos<range.end {
        count+=1;
        ensure!(count<=8192 && range.end-pos>=8,"3GP 구조를 확인하세요.");
        let mut head=[0;8];
        file.seek(SeekFrom::Start(pos))?;
        file.read_exact(&mut head)?;
        let (size,prefix)=match u32::from_be_bytes(head[..4].try_into()?) {
            0=>(range.end-pos,8),
            1=>{
                let mut bytes=[0;8];
                file.read_exact(&mut bytes)?;
                (u64::from_be_bytes(bytes),16)
            }
            n=>(u64::from(n),8),
        };
        ensure!(size>=prefix && size<=range.end-pos,"잘못된 3GP 항목 길이입니다.");
        if &head[4..]==name {
            ensure!(hits.len()<64,"3GP 항목이 너무 많습니다.");
            hits.push(pos+prefix..pos+size);
        }
        pos+=size;
    }
    Ok(hits)
}

pub(in super::super) fn track(file:&mut File)->Result<(u32,Band)> {
    let len=file.metadata()?.len();
    let movie=boxes(file,0..len,b"moov")?.into_iter().next().context("3GP moov")?;
    'track: for (i,mut area) in boxes(file,movie,b"trak")?.into_iter().enumerate(){
        for name in [b"mdia",b"minf",b"stbl",b"stsd"] {
            let Some(child)=boxes(file,area,name)?.into_iter().next() else {continue 'track;};
            area=child;
        }
        if area.end-area.start<16 {continue;}
        let mut table=[0;16];
        file.seek(SeekFrom::Start(area.start))?;
        file.read_exact(&mut table)?;
        if u32::from_be_bytes(table[4..8].try_into()?)!=1 {continue;}
        let size=u64::from(u32::from_be_bytes(table[8..12].try_into()?));
        if size<36 || size>area.end-area.start-8 {continue;}
        let band=match &table[12..16] {
            b"samr"=>Band::Narrow,
            b"sawb"=>Band::Wide,
            _=>continue,
        };
        return Ok((i as u32,band));
    }
    anyhow::bail!("AMR 음성 트랙을 찾을 수 없습니다.")
}

pub(super) struct Packets {
    reader:Box<dyn FormatReader>,
    id:u32,
    timescale:u32,
    packet:Box<[u8]>,
    cursor:usize,
}

pub(in super::super) fn open(mut file:File)->Result<Stream>{
    let (id,band)=track(&mut file)?;
    file.seek(SeekFrom::Start(0))?;
    let decoder=match band {Band::Narrow=>Codec::Narrow(Box::default()),Band::Wide=>Codec::Wide(Box::default())};
    let stream=MediaSourceStream::new(Box::new(file),Default::default());
    let mut hint=Hint::new();
    hint.with_extension("mp4");
    let reader=get_probe().format(&hint,stream,&Default::default(),&Default::default())?.format;
    let params=&reader.tracks().iter().find(|t|t.id==id).context("3GP 트랙 번호")?.codec_params;
    let base=params.time_base.filter(|b|b.numer==1 && b.denom>0).context("3GP 시간 단위")?;
    let ticks=params.n_frames.filter(|n|*n>0).context("3GP 재생 시간")?;
    let frames=ticks.checked_mul(50).context("3GP 재생 시간")?.div_ceil(u64::from(base.denom));
    let data=Input::Container(Packets{reader,id,timescale:base.denom,packet:Box::default(),cursor:0});
    start(data,decoder,frames)
}

impl Packets {
    pub(super) fn seek(&mut self,frame:u64)->Result<u64>{
        let ts=frame.checked_mul(u64::from(self.timescale)).context("3GP 재생 시간")?/50;
        let pos=self.reader.seek(SeekMode::Accurate,SeekTo::TimeStamp{ts,track_id:self.id})?;
        self.cursor=self.packet.len();
        let actual=pos.actual_ts.saturating_mul(50)/u64::from(self.timescale);
        ensure!(actual<=frame && frame-actual<=256,"3GP 탐색 위치를 확인하세요.");
        Ok(actual)
    }

    pub(super) fn frame(&mut self,decoder:&Codec,bytes:&mut [u8])->Result<usize>{
        while self.cursor>=self.packet.len() {
            let packet=self.reader.next_packet()?;
            if packet.track_id()!=self.id {continue;}
            ensure!(!packet.data.is_empty() && packet.data.len()<=65536,"3GP 패킷 크기를 확인하세요.");
            self.packet=packet.data;
            self.cursor=0;
        }
        let len=1+decoder.payload(self.packet[self.cursor])?;
        let frame=self.packet.get(self.cursor..self.cursor+len).context("잘린 3GP 음성 프레임")?;
        bytes[..len].copy_from_slice(frame);
        self.cursor+=len;
        Ok(len)
    }
}

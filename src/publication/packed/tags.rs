//! Fast, append-only ComicInfo updates. Reading the directory at a specific
//! length also lets recovery inspect the original archive under an incomplete tail.
use super::*;
use crate::publication::{info::Fields,metadata::{comic,get}};
use anyhow::bail;
use flate2::read::DeflateDecoder;
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use std::collections::HashSet;
use std::ops::Range;

pub(crate) const LIMIT:u64=2<<30;
const META:u64=2<<20;
const CENTRAL:usize=64<<20;
const ENTRIES:usize=20_000;
const BAD:&str="CBZ의 ZIP 목록이나 항목 경계가 올바르지 않습니다.";

#[derive(Clone,PartialEq,Eq,Debug,Serialize,Deserialize)]
pub(crate) struct Fingerprint {
    pub size:u64,
    pub directory:[u8;32],
    pub metadata:[u8;32],
}

pub(crate) struct Packet {
    pub bytes:Vec<u8>,
    pub result:Fingerprint,
}

struct Directory {
    headers:Vec<u8>,
    entries:Vec<Range<usize>>,
    end:Vec<u8>,
    start:u64,
}

fn read_at(file:&mut (impl Read+Seek),at:u64,n:usize)->Result<Vec<u8>> {
    let position=file.stream_position()?;
    if at!=position {file.seek_relative(at as i64-position as i64)?;}
    let mut buf=vec![0;n];
    file.read_exact(&mut buf)?;
    Ok(buf)
}

fn bounds(header:&[u8])->(u64,u64) {
    (long(header,42),long(header,20))
}

fn extra(mut bytes:&[u8])->Result<()> {
    while !bytes.is_empty() {
        ensure!(bytes.len()>=4 && word(bytes,0)!=1,"잘못된 확장 필드 또는 ZIP64입니다.");
        bytes=bytes.get(4+word(bytes,2)..).context(BAD)?;
    }
    Ok(())
}

fn fingerprint(directory:&[u8],comment:&[u8])->[u8;32] {
    Sha256::new().chain_update(directory).chain_update(comment).finalize().into()
}

impl Directory {
    fn read(file:&mut File,size:u64)->Result<Self> {
        ensure!((22..=LIMIT).contains(&size),"2 GiB 이하의 CBZ만 지원합니다.");
        let n=size.min(65535+22);
        let tail=read_at(file,size-n,n as usize)?;
        let offset=(0..=tail.len()-22).rev().find(|&i|tail[i..].starts_with(b"PK\x05\x06")
            && i+22+word(&tail,i+20)==tail.len()).context("ZIP 끝 레코드가 없거나 후행 데이터가 있습니다.")?;
        let end=tail[offset..].to_vec();
        let start=long(&end,16);
        let length=long(&end,12) as usize;
        let count=word(&end,10);
        ensure!(long(&end,4)==0 && word(&end,8)==count && (1..=ENTRIES).contains(&count)
            && length<=CENTRAL && start+length as u64+end.len() as u64==size,
            "분할·ZIP64, 빈 압축, 2만 개를 초과하는 ZIP 항목은 지원하지 않습니다.");
        let headers=read_at(file,start,length)?;
        let mut entries=Vec::with_capacity(count);
        let mut spans=Vec::with_capacity(count);
        let mut names=HashSet::with_capacity(count);
        let mut at=0;
        let mut uncompressed=0;
        for _ in 0..count {
            let bytes=&headers[at..];
            ensure!(bytes.len()>=46 && bytes.starts_with(b"PK\x01\x02") && word(bytes,34)==0,BAD);
            let (local,packed)=bounds(bytes);
            let size=long(bytes,24);
            let method=word(bytes,10);
            let flags=word(bytes,8);
            let name_len=word(bytes,28);
            let extra_len=word(bytes,30);
            let len=46+name_len+extra_len+word(bytes,32);
            ensure!(len<=bytes.len() && name_len!=0 && flags & !0x080e==0 && (method==8 || method==0 && size==packed),
                "암호화되었거나 지원하지 않는 ZIP 압축 방식입니다.");
            let name=&bytes[46..46+name_len];
            ensure!(!name.starts_with(b"/") && !name.contains(&0) && !name.contains(&b'\\') &&
                !name.split(|&b|b==b'/').any(|p|p==b".." || p==b".") && names.insert(name),
                "ZIP 항목 이름이 중복되었거나 안전하지 않습니다.");
            extra(&bytes[46+name_len..46+name_len+extra_len])?;
            uncompressed+=size;
            ensure!(size<=512<<20 && uncompressed<=4<<30,"압축을 푼 크기가 허용 범위를 넘습니다.");
            let end=local+30+name_len as u64+packed;
            ensure!(end<=start,BAD);
            spans.push((local,end));
            entries.push(at..at+len);
            at+=len;
        }
        ensure!(at==headers.len(),BAD);
        spans.sort_unstable();
        ensure!(spans.windows(2).all(|pair|pair[0].1<=pair[1].0),BAD);
        Ok(Self{headers,entries,end,start})
    }

    fn record(&self,i:usize)->&[u8] {&self.headers[self.entries[i].clone()]}
    fn name(&self,i:usize)->&[u8] {
        let h=self.record(i);
        &h[46..46+word(h,28)]
    }

    fn metadata(&self)->Result<Option<(usize,bool)>> {
        // The append-only path fingerprints one record for crash recovery.
        // Leave archives with additional records to the full editor.
        let mut records = (0..self.entries.len()).map(|i| self.name(i)).filter(|name| {
            leaf::comic::visible(name) && name.rsplit(|&b| b == b'/' || b == b'\\').next()
                .is_some_and(|base| base.eq_ignore_ascii_case(b"ComicInfo.xml"))
        });
        ensure!(records.nth(1).is_none(), "ComicInfo.xml 항목이 여러 개입니다.");
        Ok(comic::select((0..self.entries.len()).map(|i| self.name(i)))?.map(|(i, _, exists)| (i, exists)))
    }

    fn read_entry(&self,i:usize,input:&mut (impl Read+Seek),limit:u64,keep:bool,stop:&impl Fn()->bool)->Result<Vec<u8>> {
        let h=self.record(i);
        let (at,packed)=bounds(h);
        let size=long(h,24);
        let flags=word(h,8);
        let name=self.name(i);
        ensure!(!keep || size<=META && packed<=META+65536,"2 MiB 이하의 만화 정보 XML만 지원합니다.");
        let head=read_at(input,at,30)?;
        ensure!(head.starts_with(b"PK\x03\x04") && head[6..10]==h[8..12] && word(&head,26)==name.len(),BAD);
        let tail=word(&head,28);
        let offset=at+30+name.len() as u64+tail as u64;
        let end=offset+packed;
        ensure!(end<=limit,BAD);
        let inner=read_at(input,at+30,name.len()+tail)?;
        ensure!(&inner[..name.len()]==name,BAD);
        extra(&inner[name.len()..])?;
        if flags&8==0 {
            ensure!(head[14..26]==h[16..28],BAD);
        } else {
            ensure!([0,4,8].into_iter().all(|d|matches!(long(&head,14+d),n if n==0 || n==long(h,16+d))),BAD);
            ensure!(end+12<=limit,BAD);
            let descriptor=read_at(input,end,(limit-end).min(16) as usize)?;
            ensure!(descriptor[..12]==h[16..28] || descriptor.len()==16 && descriptor.starts_with(b"PK\x07\x08")
                && descriptor[4..]==h[16..28],BAD);
            input.seek_relative(-((packed+descriptor.len() as u64) as i64))?;
        }
        let mut out=Vec::new();
        let mut n=0u64;
        let mut crc=Crc::new();
        let mut consume=|source:&mut dyn Read|->Result<()> {
            let mut block=[0u8;65536];
            loop {
                ensure!(!stop(),"중단");
                let len=source.read(&mut block)?;
                if len==0 {break;}
                n+=len as u64;
                ensure!(n<=size,BAD);
                crc.update(&block[..len]);
                if keep {out.extend_from_slice(&block[..len]);}
            }
            Ok(())
        };
        let mut source=input.take(packed);
        if word(h,10)==0 {consume(&mut source)?;}
        else {
            let mut data=DeflateDecoder::new(source);
            consume(&mut data)?;
            ensure!(data.total_in()==packed,BAD);
        }
        ensure!(n==size && crc.sum() as u64==long(h,16),"ZIP 항목의 CRC 또는 실제 크기가 다릅니다.");
        Ok(out)
    }

    fn check_all(&self,input:&mut File,stop:&impl Fn()->bool)->Result<()> {
        let mut order=(0..self.entries.len()).map(|i|(bounds(self.record(i)).0,i)).collect::<Vec<_>>();
        order.sort_unstable();
        let mut input=io::BufReader::with_capacity(1<<20,input);
        for (n,&(_,i)) in order.iter().enumerate() {
            let limit=order.get(n+1).map_or(self.start,|v|v.0);
            self.read_entry(i,&mut input,limit,false,stop)?;
        }
        Ok(())
    }
}

pub(crate) fn marker(path:&Path)->Result<std::path::PathBuf> {
    use unicode_normalization::UnicodeNormalization;
    let name=path.file_name().and_then(|v|v.to_str()).context("CBZ 파일 이름을 확인하세요.")?
        .nfc().collect::<String>().to_lowercase();
    use std::fmt::Write;
    let mut hash=String::with_capacity(32);
    for byte in Sha256::digest(name.as_bytes()).iter().take(16) {write!(hash,"{byte:02x}")?;}
    Ok(path.with_file_name(format!(".bookmanager-tag-cleanup-{hash}.json")))
}

mod xml;

pub(crate) struct Book {
    pub before:Fingerprint,
    pub fields:Fields,
    pub exists:bool,
    zip:Directory,
    text:String,
    index:Option<usize>,
}

impl Book {
    pub fn read(file:&mut File,size:u64)->Result<Self> {
        use crate::publication::markup::EMPTY_COMIC;
        let zip=Directory::read(file,size)?;
        let mut index=None;
        let mut text=EMPTY_COMIC.to_string();
        let mut metadata=[0;32];
        if let Some((i,exists))=zip.metadata()? {
            let local=bounds(zip.record(i)).0;
            let next=zip.entries.iter().map(|r|bounds(&zip.headers[r.clone()]).0)
                .filter(|&at|at>local).min().unwrap_or(zip.start);
            let bytes=zip.read_entry(i,file,next,true,&||false)?;
            metadata=Sha256::digest(&bytes).into();
            let xml=String::from_utf8(bytes).context("UTF-8 만화 정보만 지원합니다.")?;
            let name=std::str::from_utf8(zip.name(i)).context("만화 정보 경로가 UTF-8이 아닙니다.")?;
            if exists {index=Some(i);text=xml;} else {text=comic::convert(name,&xml)?;}
        }
        let fields=xml::fields(&text)?;
        let before=Fingerprint{size,directory:fingerprint(&zip.headers,&zip.end[22..]),metadata};
        Ok(Self{before,fields,exists:index.is_some(),zip,text,index})
    }

    pub fn verify_all(&self,file:&mut File,stop:&impl Fn()->bool)->Result<()> {
        self.zip.check_all(file,stop)
    }

    pub fn prepare(&self,patch:&Fields)->Result<Packet> {
        ensure!(!patch.is_empty(),"수정할 항목이 없습니다.");
        let text=xml::updated(&self.text,patch)?;
        let zip=&self.zip;
        let name=match self.index {Some(i)=>std::str::from_utf8(zip.name(i))?,None=>"ComicInfo.xml"};
        let mut local=io::Cursor::new(Vec::new());
        let mut changed=encode_data(&mut local,name,text.as_bytes(),self.index.map(|i|zip.record(i)),None)?;
        let size=self.before.size;
        put(&mut changed,42,size)?;
        let mut bytes=local.into_inner();
        let start=bytes.len();
        for i in 0..zip.entries.len() {
            bytes.extend_from_slice(if Some(i)==self.index {&changed} else {zip.record(i)});
        }
        if self.index.is_none() {bytes.extend_from_slice(&changed);}
        let count=zip.entries.len()+usize::from(self.index.is_none());
        let dir_len=bytes.len()-start;
        let length=size+(bytes.len()+zip.end.len()) as u64;
        ensure!(length<=LIMIT && dir_len<=CENTRAL && count<=ENTRIES,"저장 결과가 ZIP 제한을 초과합니다.");
        let result=Fingerprint{size:length,directory:fingerprint(&bytes[start..],&zip.end[22..]),metadata:Sha256::digest(text.as_bytes()).into()};
        let mut end=zip.end.clone();
        for at in [8,10] {end[at..at+2].copy_from_slice(&(count as u16).to_le_bytes());}
        put(&mut end,12,dir_len as u64)?;
        put(&mut end,16,size+start as u64)?;
        bytes.extend_from_slice(&end);
        Ok(Packet{bytes,result})
    }
}

#[cfg(test)]
mod tests;

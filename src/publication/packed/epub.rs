//! Bounded EPUB rewriting. Preserve unchanged members byte for byte. Verify
//! CRCs on both sides, including any source entry the user chose to omit.
use super::*;
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

const MAX_FILE:u64=2<<30;
pub(crate) const REPACK:u64=128<<20;
const MIMETYPE:&str="mimetype";

pub(crate) struct Entry {
    pub name:String,
    pub size:u64,
    pub packed:u64,
    pub directory:bool,
}

pub(crate) struct Archive {
    path:std::path::PathBuf,
    file:File,
    zip:ZipArchive<File>,
    records:Vec<Record>,
    tail:Vec<u8>,
    pub entries:Vec<Entry>,
    pub standard:bool,
}

pub(crate) enum Payload {
    Keep,
    Remove,
    Required(Vec<u8>),
    Smaller(Vec<u8>),
}

fn valid_name(name:&str)->bool {
    let stem=name.strip_suffix('/').unwrap_or(name);
    !stem.is_empty() && stem.len()<=4096 && !stem.contains(['\\',':','?','#'])
        && !stem.chars().any(char::is_control)
        && stem.split('/').all(|piece|!matches!(piece,""|"."|".."))
}

impl Archive {
    fn writable(&self)->Result<()> {
        ensure!(self.tail.len()==22+word(&self.tail,20),"EPUB 뒤에 불명확한 데이터가 있습니다.");
        Ok(())
    }

    pub fn open(path:&Path)->Result<Self> {
        let archive=Self::for_import(path)?;
        archive.writable()?;
        Ok(archive)
    }

    /// Conversion reads only entries addressed by the verified central directory.
    /// Data after the archive comment is never copied to a new manuscript.
    pub fn for_import(path:&Path)->Result<Self> {
        let mut file=File::open(path)?;
        ensure!(file.metadata()?.len()<=MAX_FILE,"2 GiB 이하의 EPUB만 지원합니다.");
        let mut zip=ZipArchive::new(File::open(path)?)?;
        ensure!((1..=20_000).contains(&zip.len()),"ZIP 항목 수가 올바르지 않습니다.");
        let (records,tail)=directory(&mut file,&mut zip)?;
        ensure!(records.iter().any(|r|r.local==0),"EPUB 앞에 불명확한 데이터가 있습니다.");
        let mut entries=Vec::with_capacity(records.len());
        let mut seen=HashSet::new();
        let mut total=0;
        let mut standard=false;
        for (i,record) in records.iter().enumerate() {
            let entry=zip.by_index_raw(i)?;
            let name=record.name.nfc().collect::<String>();
            ensure!(!entry.is_symlink() && valid_name(&name) && seen.insert(name.clone()) &&
                !record.unicode_path && entry.name_raw()==record.name.as_bytes(),"EPUB 경로 중복, 링크 또는 지원하지 않는 이름이 있습니다.");
            let h=&record.header;
            ensure!(word(h,8)&!0x80e==0 && (word(h,10)==8 || word(h,10)==0 && entry.size()==entry.compressed_size()),
                "암호화되었거나 지원하지 않는 ZIP 압축 방식입니다.");
            let start=46+word(h,28);
            let mut extra=&h[start..start+word(h,30)];
            while !extra.is_empty() {
                ensure!(extra.len()>=4 && word(extra,0)!=1,"ZIP64 형식은 최적화할 수 없습니다.");
                extra=extra.get(4+word(extra,2)..).context("ZIP 확장 필드를 읽을 수 없습니다.")?;
            }
            total+=entry.size();
            ensure!(entry.size()<=512<<20 && total<=4<<30,"EPUB의 압축을 푼 크기가 허용 범위를 넘습니다.");
            if name==MIMETYPE {
                standard=record.local==0 && word(h,10)==0 && entry.data_start()==30+MIMETYPE.len() as u64;
            }
            entries.push(Entry{name,directory:entry.is_dir(),size:entry.size(),packed:entry.compressed_size()});
        }
        Ok(Self{path:path.to_owned(),file,zip,records,tail,entries,standard})
    }

    pub fn read(&mut self,i:usize,limit:u64)->Result<Vec<u8>> {
        let size=self.entries[i].size;
        ensure!(size<=limit && self.entries[i].packed<=limit,"EPUB 내부 자료가 너무 큽니다.");
        let mut bytes=Vec::with_capacity(size as usize);
        self.zip.by_index(i)?.take(size+1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64==size,"EPUB 내부 자료의 크기가 다릅니다.");
        Ok(bytes)
    }

    fn verify(&mut self,i:usize,stop:&impl Fn()->bool)->Result<()> {
        let mut entry=self.zip.by_index(i)?;
        rewrite::copy_exact(&mut entry,&mut io::sink(),self.entries[i].size,stop)?;
        ensure!(entry.read(&mut [0])?==0,"압축 항목이 손상됐습니다.");
        Ok(())
    }

    fn raw(&mut self,i:usize,out:&mut File,stop:&impl Fn()->bool)->Result<Vec<u8>> {
        let record=&self.records[i];
        let mut header=record.header.clone();
        put(&mut header,42,out.stream_position()?)?;
        self.file.seek(SeekFrom::Start(record.local))?;
        rewrite::copy_exact(&mut self.file,out,record.end-record.local,stop)?;
        Ok(header)
    }

    fn replace(&self,i:usize,out:&mut File,data:&[u8],required:bool)->Result<Option<Vec<u8>>> {
        let entry=&self.records[i];
        let at=out.stream_position()?;
        let rewind=|out:&mut File|->Result<()> {
            out.set_len(at)?;
            out.seek(SeekFrom::Start(at))?;
            Ok(())
        };
        let mut header=if entry.name==MIMETYPE {
            encode_data(out,MIMETYPE,data,None,None)?
        } else {
            encode_data(out,&entry.name,data,Some(&entry.header),Some(Compression::best()))?
        };
        if long(&header,20)>data.len() as u64 {
            rewind(out)?;
            header=encode_data(out,&entry.name,data,Some(&entry.header),None)?;
        }
        if !required && long(&header,20)>=self.entries[i].packed {
            rewind(out)?;
            return Ok(None);
        }
        Ok(Some(header))
    }

    pub fn write(&mut self,dest:&Path,stop:&impl Fn()->bool,
        mut revise:impl FnMut(&mut Self,usize)->Result<Payload>)->Result<usize> {
        self.writable()?;
        ensure!(self.path!=dest,"최적화 임시 경로를 확인하세요.");
        let mut out=File::create(dest)?;
        let mut headers=Vec::new();
        let mut names=Vec::new();
        let first=self.entries.iter().position(|r|r.name==MIMETYPE).context("mimetype 항목이 없습니다.")?;
        let mut changed=0;
        for i in std::iter::once(first).chain((0..self.entries.len()).filter(|&n|n!=first)) {
            ensure!(!stop(),"작업 중단");
            self.verify(i,stop)?;
            let payload=if i==first {Payload::Required(b"application/epub+zip".to_vec())}
                else if self.entries[i].directory {Payload::Keep}
                else {revise(self,i)?};
            let replacement=match payload {
                Payload::Remove=>continue,
                Payload::Keep=>None,
                Payload::Smaller(data)=>self.replace(i,&mut out,&data,false)?,
                Payload::Required(data)=>self.replace(i,&mut out,&data,true)?,
            };
            let header=if let Some(header)=replacement {
                if i!=first {changed+=1;}
                header
            } else {self.raw(i,&mut out,stop)?};
            ensure!(out.stream_position()?<=MAX_FILE,"최적화 결과가 2 GiB를 넘습니다.");
            headers.push(header);
            names.push(i);
        }
        let cd=out.stream_position()?;
        for header in &headers {out.write_all(header)?;}
        let mut end=self.tail.clone();
        for i in [8,10] {end[i..i+2].copy_from_slice(&(headers.len() as u16).to_le_bytes());}
        put(&mut end,12,out.stream_position()?-cd)?;
        put(&mut end,16,cd)?;
        out.write_all(&end)?;
        out.sync_all()?;
        drop(out);
        ensure!(!stop(),"작업 중단");
        let mut verify=Self::open(dest)?;
        ensure!(verify.standard && verify.entries.len()==headers.len() && verify.tail==end,
            "EPUB 출력 목록·주석 또는 mimetype이 다릅니다.");
        for (i,header) in headers.iter().enumerate() {
            ensure!(verify.records[i].header==*header && verify.entries[i].name==self.entries[names[i]].name,
                "출력 EPUB의 내부 자료가 달라졌습니다.");
            verify.verify(i,stop)?;
        }
        Ok(changed)
    }
}

//! Shared comic archive reader. No entry name is ever used to extract a file.
use super::Progress;
use anyhow::{Context,Result,ensure};
use sevenz_rust2::{ArchiveReader,BlockDecoder,Password};
use std::{
    collections::{HashMap,HashSet},
    fs::File,
    io::{self,Read,Seek,Write},
    path::{Path,PathBuf},
};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

mod pack;
mod render;
mod rewrite;
pub use rewrite::write as rewrite;
pub use render::{Recipe, RenderSource};
pub use pack::{Item,pack};
pub(crate) use crate::publication::packed::rewrite::Slot;

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Kind {Zip,Seven,Rar}

impl Kind {
    pub fn detect(path:&Path)->Result<Self> {
        Self::from_reader(&mut File::open(path)?)
    }

    fn from_reader(file:&mut File)->Result<Self> {
        if leaf::rar::signature(file)? {return Ok(Self::Rar);}
        let mut sig=[0;6];
        file.read_exact(&mut sig)?;
        if sig==[0x37,0x7a,0xbc,0xaf,0x27,0x1c] {return Ok(Self::Seven);}
        ensure!(&sig[..2]==b"PK","읽을 수 없는 압축 형식입니다.");
        Ok(Self::Zip)
    }

    pub fn target(self,format:&str)->Self {
        match format {
            "7z"|"cb7"=>Self::Seven,
            "cbr"|"rar"=>Self::Rar,
            "zip"|"cbz"=>Self::Zip,
            _=>self,
        }
    }
}

pub struct Entry {
    pub name:String,
    pub size:u64,
    pub directory:bool,
}

enum Reader {
    Zip(ZipArchive<File>),
    Seven(Box<ArchiveReader<File>>,File),
    Rar(Box<leaf::rar::Reader>),
}

pub struct Archive {
    pub entries:Vec<Entry>,
    reader:Reader,
}

pub fn check_name(name:&str)->Result<String> {
    let normalized=name.replace('\\',"/");
    ensure!(!normalized.contains([':', '\0']) && normalized.len()<=4096
        && !normalized.trim_end_matches('/').split('/').any(|s|matches!(s,""|"."|"..")),
        "안전하지 않은 압축 내부 경로입니다.");
    Ok(normalized.trim_end_matches('/').nfc().collect::<String>().to_lowercase())
}

const MEMORY_KB:usize=96*1024;

impl Archive {
    pub fn open(path:&Path,progress:&Progress)->Result<Self> {
        Self::from_file(File::open(path)?,progress)
    }

    pub fn from_file(mut file:File,progress:&Progress)->Result<Self> {
        let kind=Kind::from_reader(&mut file)?;
        file.rewind()?;
        let mut entries=vec![];
        let mut seen=HashSet::new();
        let mut total=0u64;
        let mut add=|name:&str,size:u64,directory:bool|->Result<()>{
            ensure!(!progress.stopped(),"작업 중단");
            ensure!(seen.insert(check_name(name)?),"같은 이름의 압축 항목이 있습니다.");
            total=total.saturating_add(size);
            ensure!(entries.len()<65_536 && total<=32<<30 && size<=4<<30,"압축 해제 한도를 넘었습니다.");
            entries.push(Entry{name:name.to_owned(),size,directory});
            Ok(())
        };
        let reader=match kind {
            Kind::Zip=>{
                let mut zip=ZipArchive::new(file)?;
                ensure!(zip.len()<=65_536,"압축 항목이 너무 많습니다.");
                for i in 0..zip.len() {
                    let f=zip.by_index_raw(i)?;
                    ensure!(!f.encrypted() && !f.is_symlink(),"암호화 또는 링크 항목이 있습니다.");
                    add(f.name(),f.size(),f.is_dir())?;
                }
                Reader::Zip(zip)
            }
            Kind::Seven=>{
                let mut reader=ArchiveReader::new_with_memory_limit(file.try_clone()?,Password::empty(),MEMORY_KB)?;
                reader.set_thread_count(1);
                let a=reader.archive();
                for (i,f) in a.files.iter().enumerate() {
                    ensure!(!f.is_anti_item && !a.is_file_encrypted(i),"암호화 또는 특수 7z 항목이 있습니다.");
                    add(&f.name,f.size,f.is_directory)?;
                }
                Reader::Seven(Box::new(reader),file)
            }
            Kind::Rar=>{
                let reader=leaf::rar::Reader::from_file(file)?;
                for f in &reader.members {add(&f.name,f.size,f.directory)?;}
                Reader::Rar(Box::new(reader))
            }
        };
        Ok(Self{entries,reader})
    }

    pub fn read(&mut self,index:usize,limit:u64)->Result<Vec<u8>> {
        let e=self.entries.get(index).context("압축 내부 항목이 변경됐습니다.")?;
        ensure!(!e.directory && e.size<=limit.min(192<<20),"선택한 항목이 너무 큽니다.");
        let data=match &mut self.reader {
            Reader::Zip(zip)=>{
                let mut data=Vec::new();
                zip.by_index(index)?.take(e.size+1).read_to_end(&mut data)?;
                data
            }
            Reader::Seven(reader,_)=>reader.read_file(&e.name)?,
            Reader::Rar(reader)=>reader.read(index,limit)?,
        };
        ensure!(data.len() as u64==e.size,"파일이 손상됐습니다.");
        Ok(data)
    }

    pub fn packed_bytes(&mut self)->Option<u64> {
        match &mut self.reader {
            Reader::Zip(z)=>(0..z.len()).try_fold(0u64,|sum,i|sum.checked_add(z.by_index_raw(i).ok()?.compressed_size())),
            Reader::Seven(a,_)=>a.archive().pack_sizes().iter().try_fold(0u64,|n,v|n.checked_add(*v)),
            Reader::Rar(a)=>a.members.iter().try_fold(0u64,|n,v|n.checked_add(v.packed)),
        }
    }

    pub fn comment(&self)->Result<Vec<u8>> {
        Ok(match &self.reader {
            Reader::Zip(zip)=>zip.comment().to_vec(),
            Reader::Rar(reader)=>reader.comment()?.unwrap_or_default(),
            Reader::Seven(..)=>vec![],
        })
    }

    // Consume each file stream completely. The outer reader checks size and integrity
    // before advancing to the next member, including any unselected attachments.
    pub(super) fn visit(&mut self,p:&Progress,mut f:impl FnMut(usize,&mut dyn Read)->Result<()>)->Result<()> {
        let entries=&self.entries;
        let mut seen=HashSet::new();
        let mut next=|i:usize,stream:&mut dyn Read|->Result<()>{
            ensure!(!p.stopped(),"작업 중단");
            ensure!(seen.insert(i),"중복 압축 스트림입니다.");
            let size=entries[i].size;
            let mut reader=stream.take(size+1);
            if !entries[i].directory {f(i,&mut reader)?;}
            ensure!(reader.read(&mut [0])?==0 && reader.limit()==1,"압축 크기가 일치하지 않습니다.");
            Ok(())
        };
        match &mut self.reader {
            Reader::Zip(zip)=>{
                for i in 0..entries.len() {next(i,&mut zip.by_index(i)?)?;}
            }
            Reader::Rar(reader)=>{
                for (i,e) in entries.iter().enumerate() {
                    ensure!(!p.stopped(),"작업 중단");
                    if !e.directory {next(i,&mut reader.read(i,192<<20)?.as_slice())?;}
                }
            }
            Reader::Seven(reader,file)=>{
                let a=reader.archive();
                let by_name:HashMap<_,_>=entries.iter().enumerate().map(|(i,e)|(e.name.as_str(),i)).collect();
                file.rewind()?;
                for block in 0..a.blocks.len() {
                    ensure!(!p.stopped(),"작업 중단");
                    let mut failure=None;
                    BlockDecoder::new_with_memory_limit(1,MEMORY_KB,block,a,&Password::empty(),file)
                        .for_each_entries(&mut |entry,stream|{
                            let i=by_name[entry.name.as_str()];
                            if let Err(err)=next(i,stream) {
                                failure=Some(err);
                                return Ok(false);
                            }
                            Ok(true)
                        })?;
                    if let Some(error)=failure {return Err(error);}
                }
            }
        }
        for (i,e) in entries.iter().enumerate() {
            if !e.directory && !seen.contains(&i) {
                ensure!(e.size==0,"압축 스트림이 누락됐습니다.");
                f(i,&mut io::empty())?;
            }
        }
        Ok(())
    }

    pub fn verify(&mut self,p:&Progress)->Result<()> {
        self.visit(p,|_,reader|transfer(reader,&mut io::sink(),p).map(|_|()))
    }

    pub fn extract(&mut self,index:usize,p:&Progress)->Result<tempfile::NamedTempFile> {
        let entry=self.entries.get(index).context("내부 압축을 확인하세요.")?;
        ensure!(!entry.directory,"선택한 항목이 폴더입니다.");
        let expected=entry.size;
        let mut file=tempfile::Builder::new().prefix("bookmanager-member-").tempfile()?;
        match &mut self.reader {
            Reader::Zip(z)=>{
                let mut reader=z.by_index(index)?.take(expected+1);
                transfer(&mut reader,&mut file,p)?;
            }
            _=>self.visit(p,|i,stream|{
                if i==index {transfer(stream,&mut file,p)?;} else {transfer(stream,&mut io::sink(),p)?;}
                Ok(())
            })?,
        }
        ensure!(file.as_file().metadata()?.len()==expected,"중첩 압축의 크기가 잘못됐습니다.");
        file.rewind()?;
        Ok(file)
    }

    pub fn unpack(&mut self,p:&Progress)->Result<Parts> {
        let root=tempfile::Builder::new().prefix("bookmanager-unpack-").tempdir()?;
        let mut paths=vec![None;self.entries.len()];
        self.visit(p,|i,reader|{
            let path=root.path().join(i.to_string());
            let mut out=File::create_new(&path)?;
            transfer(reader,&mut out,p)?;
            paths[i]=Some(path);
            Ok(())
        })?;
        Ok(Parts{_root:root,paths})
    }
}

pub struct Parts {
    _root:tempfile::TempDir,
    paths:Vec<Option<PathBuf>>,
}

impl Parts {
    pub fn path(&self,i:usize)->Option<&Path> {self.paths.get(i)?.as_deref()}
}

pub fn transfer(input:&mut dyn Read,output:&mut dyn Write,p:&Progress)->Result<u64> {
    let mut bytes=vec![0;128*1024];
    let mut total=0u64;
    loop {
        ensure!(!p.stopped(),"작업 중단");
        let count=input.read(&mut bytes)?;
        if count==0 {return Ok(total);}
        output.write_all(&bytes[..count])?;
        total+=count as u64;
    }
}

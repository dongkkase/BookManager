//! Read pages from the validated file handle. Never extract to a path supplied
//! by a client or by an archive member.
use super::{catalog::{self,ext,image_mime},scope::Scope,wire};
use crate::work::container::Archive;
use anyhow::{Context,Result,ensure};
use std::{fs::File,io::{self,Read,Seek},path::Path};

const MAX:u64=80<<20;
const TOTAL:u64=12<<30;

enum Source {
    Compressed(Box<Archive>),
    Tar(File,bool),
}

pub(super) struct Pages {
    pub entries:Vec<(String,usize)>,
    source:Source,
}

fn in_tar(file:&mut File,gzip:bool,mut take:impl FnMut(usize,String,u64,&mut dyn Read)->Result<bool>)->Result<()> {
    file.rewind()?;
    let reader:Box<dyn Read+'_>=if gzip {Box::new(flate2::read::MultiGzDecoder::new(file))}else{Box::new(file)};
    let mut archive=tar::Archive::new(reader.take(TOTAL));
    let mut total=0_u64;
    for (index,entry) in archive.entries()?.enumerate() {
        let mut entry=entry?;
        total=total.saturating_add(entry.size());
        ensure!(index<65_536 && total<=TOTAL,"해제 한도 초과");
        if !entry.header().entry_type().is_file() {continue;}
        let name=entry.path()?.to_string_lossy().into_owned();
        ensure!(name.len()<=4096);
        if take(index,name,entry.size(),&mut entry)? {break;}
    }
    Ok(())
}

fn eligible(name:&str)->bool {
    !name.contains("__MACOSX") && !name.split(['\\','/']).any(|p|p.starts_with('.'))
        && image_mime(Path::new(name)).is_some()
}

impl Pages {
    pub fn open(scope:&Scope,path:&Path)->Result<Self> {
        ensure!(catalog::book_type(path).is_some_and(|(_,kind)|kind=="Archive"));
        let (_,mut file)=scope.open(path)?;
        let mut entries=Vec::new();
        let extension=ext(path);
        let source=if matches!(extension.as_str(),"tar"|"gz"|"cbt") {
            let gzip=extension=="gz";
            in_tar(&mut file,gzip,|i,name,size,_|{
                if size>0 && size<=MAX && eligible(&name) {entries.push((name.replace('\\',"/"),i));}
                Ok(false)
            })?;
            Source::Tar(file,gzip)
        }else{
            let archive=Archive::from_file(file,&Default::default())?;
            for (i,entry) in archive.entries.iter().enumerate() {
                if !entry.directory && entry.size>0 && entry.size<=MAX && eligible(&entry.name) {
                    entries.push((entry.name.replace('\\',"/"),i));
                }
            }
            Source::Compressed(Box::new(archive))
        };
        entries.sort_by(|(a,_),(b,_)|leaf::comic::natural(a,b));
        Ok(Self{entries,source})
    }

    pub fn image(&mut self,index:usize)->Result<wire::Reply> {
        let (name,slot)=self.entries.get(index).context("없는 페이지")?;
        let mime=image_mime(Path::new(name)).context("이미지 형식")?;
        let data=match &mut self.source {
            Source::Compressed(archive)=>archive.read(*slot,MAX)?,
            Source::Tar(file,gzip)=>{
                let mut data=Vec::new();
                in_tar(file,*gzip,|i,current,size,reader|{
                    if i!=*slot {return Ok(false);}
                    ensure!(size<=MAX && current.replace('\\',"/")==*name);
                    io::copy(&mut reader.take(size+1),&mut data)?;
                    ensure!(data.len() as u64==size);
                    Ok(true)
                })?;
                ensure!(!data.is_empty());
                data
            }
        };
        let mut res=wire::reply(200,mime,data);
        wire::set(&mut res,"cache-control","private, max-age=3600");
        Ok(res)
    }

    pub fn select(&mut self,name:Option<&str>,index:Option<&str>)->Result<wire::Reply> {
        let pick=if let Some(name)=name.filter(|name|!name.is_empty()) {
            let name=name.replace('\\',"/");
            self.entries.iter().position(|(path,_)|path==&name).context("없는 페이지")?
        }else{index.unwrap_or("0").parse::<usize>()?};
        self.image(pick)
    }
}

impl Pages {
    pub fn size(&self,slot:usize)->u64 {
        match &self.source {
            Source::Compressed(a)=>a.entries.get(slot).map_or(0,|e|e.size),
            Source::Tar(..)=>0,
        }
    }

    pub fn info(&mut self)->(&'static str,String) {
        let defaults=("ltr",String::new());
        let Source::Compressed(a)=&mut self.source else{return defaults;};
        let Some(i)=a.entries.iter().position(|e|e.name.eq_ignore_ascii_case("ComicInfo.xml")) else{return defaults;};
        let Ok(data)=a.read(i,2<<20) else{return defaults;};
        let Ok(text)=std::str::from_utf8(&data) else{return defaults;};
        let Ok(doc)=roxmltree::Document::parse(text) else{return defaults;};
        let get=|name:&str|doc.descendants().find(|n|n.tag_name().name().eq_ignore_ascii_case(name))
            .and_then(|node|node.text()).unwrap_or_default().trim();
        let reading=format!("{} {}",get("Manga"),get("ReadingDirection")).to_ascii_lowercase();
        let rtl=["righttoleft","right-to-left","rtl"].iter().any(|s|reading.contains(s));
        (if rtl {"rtl"}else{"ltr"},get("Format").chars().take(128).collect())
    }
}

//! A common writer for internal names, multi-volume extraction and conversion.
use super::*;
use crate::{publication::packed::rewrite,work::{bitmap::{self,Policy},intake::{ext,picture}}};
use std::{borrow::Cow,fs};

pub struct Recipe<'a> {
    pub slots:Vec<Slot>,
    pub compression:&'a str,
    pub format:&'a str,
    pub policy:Policy,
}

#[derive(Default)]
pub struct Stats {
    pub changed:usize,
    pub webp:usize,
}

impl Recipe<'_> {
    pub fn render(&mut self,source:&Path,dest:&Path,p:&Progress)->Result<Stats> {
        let kind=Kind::detect(source)?;
        let target=kind.target(self.format);
        let mut archive=Archive::open(source,p)?;
        let raw=kind==Kind::Zip && target==Kind::Zip;
        let mut stats=Stats::default();
        let cache=tempfile::Builder::new().prefix("bookmanager-page-").tempdir()?;
        let mut edited=HashMap::<usize,PathBuf>::new();
        let parts=if raw {None} else {Some(archive.unpack(p)?)};
        let mut names=HashSet::new();
        let mut ids=HashSet::new();
        let total=self.slots.len();
        for (n,slot) in self.slots.iter_mut().enumerate() {
            ensure!(!p.stopped(),"작업 중단");
            let id=slot.index;
            ensure!(ids.insert(id),"중복된 압축 항목입니다.");
            let item=archive.entries.get(id).context("내부 항목이 변경됐습니다.")?;
            let original=item.name.clone();
            if !item.directory && picture(&ext(Path::new(&original))) && self.policy.enabled() {
                p.mark("이미지 최적화",&original,n,total);
                ensure!(item.size<=bitmap::MAX_BYTES,"변환할 이미지의 크기 한도를 넘었습니다.");
                let data=if let Some(path)=parts.as_ref().and_then(|v|v.path(id)) {
                    fs::read(path)?
                } else {archive.read(id,bitmap::MAX_BYTES)?};
                let mut converted=false;
                if let Some((after,webp))=bitmap::edit(&data,self.policy)? {
                    let path=cache.path().join(id.to_string());
                    fs::write(&path,after)?;
                    edited.insert(id,path);
                    stats.changed+=1;
                    stats.webp+=usize::from(webp);
                    converted=webp;
                }
                if self.policy.webp {
                    let source_ext=original.rsplit_once('.').map_or("jpg",|v|v.1);
                    let suffix=if converted {"webp"} else {source_ext};
                    let stem=slot.name.rsplit_once('.').context("이미지 확장자를 확인하세요.")?.0;
                    slot.name=format!("{stem}.{suffix}");
                }
            }
            ensure!(names.insert(check_name(&slot.name)?),"저장할 내부 파일명이 중복됩니다.");
        }
        if raw {
            let write=|mode:&str,to:&Path|rewrite::reorder(source,to,&self.slots,mode,||p.stopped(),|i,z|{
                if let Some(path)=edited.get(&i) {return Ok(Some(fs::read(path)?));}
                if mode!="auto" {
                    let item=z.by_index(i)?;
                    let size=item.size();
                    if item.is_file() && size<=bitmap::MAX_BYTES && picture(&ext(Path::new(item.name()))) {
                        let mut bytes=Vec::new();
                        item.take(size+1).read_to_end(&mut bytes)?;
                        ensure!(bytes.len() as u64==size,"원본 이미지 데이터가 손상됐습니다.");
                        return Ok(Some(bytes));
                    }
                }
                Ok(None)
            });
            retry_smaller(source,dest,self.compression,self.policy.enabled(),p,write)?;
        } else {
            let parts=parts.as_ref().unwrap();
            let items=self.slots.iter().map(|step|{
                let name:Cow<'_,str>=if step.name.contains('\\') {Cow::Owned(step.name.replace('\\',"/"))}
                    else {Cow::Borrowed(&step.name)};
                Item{name:name.into_owned(),file:edited.get(&step.index).cloned().or_else(||parts.path(step.index).map(Path::to_owned))}
            }).collect::<Vec<_>>();
            let comment=archive.comment()?;
            retry_smaller(source,dest,self.compression,self.policy.enabled(),p,|mode,to|
                pack(target,to,&items,&comment,mode=="maximum",p))?;
        }
        Ok(stats)
    }
}

fn retry_smaller(source:&Path,dest:&Path,mode:&str,optimize:bool,p:&Progress,
    write:impl Fn(&str,&Path)->Result<()>)->Result<()> {
    write(mode,dest)?;
    if mode=="auto" && optimize && dest.metadata()?.len()>source.metadata()?.len() {
        ensure!(!p.stopped(),"작업 중단");
        let alt=tempfile::NamedTempFile::new_in(dest.parent().unwrap())?.into_temp_path();
        if write("maximum",&alt).is_ok() && alt.metadata()?.len()<dest.metadata()?.len() {
            fs::copy(alt,dest)?;
        }
    }
    ensure!(!p.stopped(),"작업 중단");
    Ok(())
}

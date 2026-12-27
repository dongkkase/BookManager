use super::names;
use crate::work::{Progress,container::{Archive,Slot},intake::{self,Member}};
use anyhow::{Context,Result,ensure};
use std::{collections::{BTreeMap,HashMap},path::{Path,PathBuf},sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone)]
pub struct Volume {
    pub original:String,
    pub name:String,
    pub extracted:String,
    pub suffix:String,
    pub pages:usize,
    pub nested:Option<usize>,
    pub slots:Vec<Slot>,
    pub prefix:String,
}

impl Volume {
    pub fn extension<'a>(&'a self,format:&'a str)->&'a str {
        if format=="none" {&self.suffix} else {format}
    }
}

#[derive(Clone,Default)]
pub struct Plan {
    pub series:String,
    pub target:PathBuf,
    pub manual:bool,
    pub volumes:Vec<Volume>,
    pub wrapper:Option<usize>,
    pub extra:bool,
}

fn comparable(name:&str)->String {
    let name=name.nfc().collect::<String>().to_lowercase();
    if intake::archive(&intake::ext(Path::new(&name))) {names::stem(Path::new(&name))} else {name}
}

fn common<'a>(path:&Path,entries:&[&'a Member])->Option<&'a str> {
    let first=entries.first()?.name.split_once(['/','\\'])?.0;
    let wanted=comparable(first);
    if wanted!=comparable(&names::stem(path)) {return None;}
    entries.iter().all(|e|e.name.split_once(['/','\\']).is_some_and(|pair|pair.0==first)).then_some(first)
}

fn split(path:&Path,entries:&[Member],series:&str)->Vec<Volume> {
    static SEASON:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(
        r"(?i)(?:제\s*)?[0-9]+\s*부(?:[^가-힣]|$)|시즌|season|part").unwrap());
    let targets=entries.iter().filter(|v|v.nested || v.image).collect::<Vec<_>>();
    let outer=common(path,&targets);
    let mut volumes:Vec<Volume>=vec![];
    let mut keys=HashMap::<String,usize>::new();
    for item in targets {
        let normalized=item.name.replace('\\',"/");
        let part=if outer.is_some() {normalized.split_once('/').unwrap().1} else {&normalized};
        let mut components=part.split('/');
        let top=components.next().unwrap();
        let second=components.next();
        let name=if item.nested {
            part.rsplit_once('.').map_or(part,|v|v.0).to_owned()
        } else if let Some(inner)=second {
            if SEASON.is_match(&top.nfc().collect::<String>()) && components.next().is_some() {format!("{top}/{inner}")}
            else {top.to_string()}
        } else {"Root_Files".to_owned()};
        let nested=item.nested.then_some(item.index);
        let key=if item.nested {format!("a{}",item.index)} else {format!("f{name}")};
        let group=*keys.entry(key).or_insert_with(||{
            let prefix=if item.nested {normalized.clone()} else {
                let mut prefix=outer.map(|s|format!("{s}/")).unwrap_or_default();
                if name!="Root_Files" {prefix.push_str(&name);prefix.push('/');}
                prefix
            };
            let suffix=if item.nested {intake::ext(Path::new(part))}
                else if name=="Root_Files" {intake::ext(path)} else {"zip".to_string()};
            volumes.push(Volume{original:name,name:String::new(),extracted:String::new(),suffix,pages:0,nested,slots:vec![],prefix});
            volumes.len()-1
        });
        let volume=&mut volumes[group];
        if !item.nested {
            volume.pages+=1;
            let name=normalized.strip_prefix(&volume.prefix).unwrap_or(&normalized).to_string();
            volume.slots.push(Slot{index:item.index,name});
        }
    }
    let total=volumes.len();
    for (index,v) in volumes.iter_mut().enumerate() {
        let leaf=if v.original=="Root_Files" {names::stem(path)} else {v.original.rsplit('/').next().unwrap().to_owned()};
        v.extracted=names::suggested(series,&leaf,index,total);
        v.name.clone_from(&v.extracted);
    }
    volumes
}

fn add_attachments(plan:&mut Plan,archive:&Archive) {
    let mut claimed=vec![false;archive.entries.len()];
    let mut groups=BTreeMap::new();
    let mut first=None;
    for (i,v) in plan.volumes.iter().enumerate() {
        if let Some(at)=v.nested {claimed[at]=true;}
        else {
            first.get_or_insert(i);
            groups.insert(v.prefix.clone(),i);
            for s in &v.slots {claimed[s.index]=true;}
        }
    }
    for (i,e) in archive.entries.iter().enumerate() {
        if claimed[i] || e.directory {continue;}
        let name=e.name.replace('\\',"/");
        let Some(index)=name.rmatch_indices('/').find_map(|(at,_)|groups.get(&name[..=at]).copied())
            .or_else(||groups.get("").copied()).or(first) else {
            // The file belongs to the outer container and cannot be represented
            // inside a nested archive without changing that archive.
            plan.extra=true;
            continue;
        };
        let v=&mut plan.volumes[index];
        let leaf=name.strip_prefix(&v.prefix).unwrap_or(&name).to_string();
        v.slots.push(Slot{index:i,name:leaf});
    }
}

pub fn analyze(path:&Path,members:&[Member],p:&Progress)->Result<Plan> {
    let series=names::series(path);
    let volumes=split(path,members,&series);
    ensure!(!volumes.is_empty(),"이미지나 내부 압축 파일이 없습니다.");
    let mut plan=Plan {target:path.parent().context("원본 폴더를 확인하세요.")?.to_owned(),series,volumes,..Default::default()};
    let mut archive=Archive::open(path,p)?;
    if plan.volumes.len()==1 && let Some(i)=plan.volumes[0].nested
        && matches!(intake::ext(path).as_str(),"zip"|"cbz") && matches!(plan.volumes[0].suffix.as_str(),"zip"|"cbz")
        && comparable(&names::stem(Path::new(&plan.volumes[0].prefix)))==comparable(&names::stem(path)) {
        let tmp=archive.extract(i,p)?;
        let children=intake::inspect_archive(tmp.path(),p)?;
        let inner=split(Path::new(&plan.volumes[0].prefix),&children,&plan.series);
        if inner.len()>1 {
            plan.volumes=inner;
            plan.wrapper=Some(i);
            plan.extra=archive.entries.iter().enumerate().any(|(j,e)|j!=i && !e.directory);
            archive=Archive::open(tmp.path(),p)?;
        } else {
            plan.volumes[0].pages=children.iter().filter(|m|m.image).count().max(1);
        }
    }
    // A child name is used to identify wrappers, but "original format"
    // always refers to the archive the user added to the queue.
    let outer = intake::ext(path);
    for volume in &mut plan.volumes { volume.suffix.clone_from(&outer); }
    add_attachments(&mut plan,&archive);
    Ok(plan)
}

pub fn group_key(path:&Path,plan:&Plan)->(String,String) {
    (path.parent().map(intake::key).unwrap_or_default(),plan.series.split_whitespace().collect::<String>().to_lowercase())
}

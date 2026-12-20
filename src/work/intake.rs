//! Expand paths off the UI thread. Never follow links or use archive names
//! as filesystem paths. Replacing a queue commits only after full analysis.
use super::{HashSet,Path,PathBuf,Tab,Progress};
use crate::{import::{identity,Identity},publication::info::{self,Fields}};
use anyhow::{Result,ensure,Context};
use std::{fs::{self,File},io::{BufReader,Read}};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

const MAX_PATHS:usize=250_000;
const MAX_ENTRIES:usize=65_536;
const MAX_MEMBERS:usize=1_000_000;

pub fn combined(text:&str,preserve:bool)->String {
    let bytes=text.as_bytes();
    let windows=bytes.len()>2 && ((bytes[0].is_ascii_alphabetic() && bytes[1]==b':' && matches!(bytes[2],b'/'|b'\\'))
        || bytes.starts_with(b"\\\\") || bytes.starts_with(b"//"));
    let value=if preserve {text.to_string()} else {text.nfc().collect()};
    if windows {value.replace('\\',"/").to_lowercase()} else {value}
}

pub fn key(path:&Path)->String {combined(&path.to_string_lossy(),false)}

pub fn unique(paths:impl IntoIterator<Item=PathBuf>,preserve:bool)->Vec<PathBuf> {
    let mut seen=HashSet::new();
    paths.into_iter().filter(|path|{
        let Some(text)=path.to_str() else {return false;};
        !text.is_empty() && !text.contains('\0') && seen.insert(combined(text,preserve))
    }).collect()
}

pub fn filename(path:&Path)->String {path.file_name().unwrap_or_default().to_string_lossy().into_owned()}

pub fn ext(path:&Path)->String {
    path.extension().and_then(|s|s.to_str()).unwrap_or_default().trim_end_matches(|c:char|c.is_whitespace()
        || matches!(c,'"'|'\''|'“'|'”'|'‘'|'’'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'|'\u{feff}'))
        .to_ascii_lowercase()
}

pub fn archive(e:&str)->bool {matches!(e,"zip"|"cbz"|"cbr"|"rar"|"7z")}

pub fn accepts(tab:Tab,e:&str)->bool {
    archive(e) || tab==Tab::Metadata && (matches!(e,"pdf"|"epub"|"txt"|"caf") || crate::inspect::audio_format(e))
}

pub fn picture(e:&str)->bool {matches!(e,"jpg"|"jpeg"|"png"|"bmp"|"gif"|"webp"|"avif"|"jxl"|"tiff"|"tif"|"heic")}

#[derive(Debug,Clone)]
pub struct Member {
    pub name:String,
    pub size:u64,
    pub index:usize,
    pub image:bool,
    pub nested:bool,
}

fn member(name:&str,index:usize,size:u64)->Result<Option<Member>> {
    ensure!(name.len()<=4096 && !name.contains(['\0',':']) && !name.starts_with(['/','\\'])
        && !name.split(['\\','/']).any(|s|s==".."),"올바르지 않은 내부 경로");
    if name.split(['\\','/']).any(|s|s.is_empty() || s.starts_with('.') || s.eq_ignore_ascii_case("__MACOSX")) {
        return Ok(None);
    }
    let e=ext(Path::new(name));
    Ok(Some(Member {name:name.to_owned(),size,index,image:picture(&e),nested:archive(&e) || e=="cb7"}))
}

fn inspect_archive(path:&Path,e:&str,signal:&Progress)->Result<Vec<Member>> {
    let mut input=BufReader::new(File::open(path)?);
    let mut header=[0;6];
    input.read_exact(&mut header)?;
    let mut members=Vec::new();
    if header==[0x37,0x7a,0xbc,0xaf,0x27,0x1c] || e=="7z" {
        let reader=sevenz_rust2::ArchiveReader::new_with_memory_limit(File::open(path)?,sevenz_rust2::Password::empty(),96*1024)
            .context("7z 목록을 읽을 수 없음")?;
        let entries=&reader.archive().files;
        ensure!(entries.len()<=MAX_ENTRIES,"내부 항목 수 초과");
        for (index,f) in entries.iter().enumerate() {
            ensure!(!signal.stopped(),"작업 중단");
            if f.is_directory() || f.is_anti_item() {continue;}
            if let Some(m)=member(&f.name,index,f.size)? {members.push(m);}
        }
    } else {
        ensure!(!header.starts_with(b"Rar!"),"RAR 쓰기 미지원");
        let mut zip=ZipArchive::new(input).context("압축 목록을 읽을 수 없음")?;
        ensure!(zip.len()<=MAX_ENTRIES,"내부 항목 수 초과");
        for i in 0..zip.len() {
            ensure!(!signal.stopped(),"작업 중단");
            let f=zip.by_index_raw(i).context("압축 항목 오류")?;
            if f.is_dir() {continue;}
            ensure!(!f.is_symlink() && !f.encrypted(),"링크 또는 암호화한 항목");
            if let Some(m)=member(f.name(),i,f.size())? {members.push(m);}
        }
    }
    members.sort_by(|a,b|leaf::comic::natural(&a.name,&b.name));
    Ok(members)
}

pub struct Source {
    pub path:PathBuf,
    pub stamp:Identity,
    pub members:Vec<Member>,
    pub fields:Fields,
    pub checked:bool,
}

impl Source {
    fn inspect(path:PathBuf,tab:Tab,signal:&Progress)->Result<Self> {
        let e=ext(&path);
        ensure!(accepts(tab,&e),"지원하지 않는 형식");
        let stamp=identity(&path)?.context("파일을 찾을 수 없음")?;
        let mut members=Vec::new();
        let mut fields=Fields::new();
        if archive(&e) {
            members=inspect_archive(&path,&e,signal)?;
            let nested=members.iter().any(|m|m.nested);
            ensure!(!nested || tab==Tab::Organizer,"내부에 다른 압축 파일이 있음");
            ensure!(members.iter().any(|m|m.image) || nested || tab==Tab::Metadata,"이미지 없음");
        }
        if tab==Tab::Metadata {
            info::supplement(&path,&mut fields).context("서지 정보를 읽을 수 없음")?;
        }
        ensure!(identity(&path)?.as_ref()==Some(&stamp),"분석 중 원본이 변경됨");
        Ok(Self {path,stamp,members,fields,checked:true})
    }
}

#[derive(Default)]
pub struct Batch {
    pub items:Vec<Source>,
    pub omitted:Vec<(PathBuf,String)>,
    pub duplicates:usize,
}

pub fn walk(roots:Vec<PathBuf>,signal:&Progress,accept:impl Fn(&Path)->bool,
    omitted:&mut Vec<(PathBuf,String)>)->Result<Vec<PathBuf>> {
    let mut paths=Vec::new();
    let mut visited=HashSet::new();
    let mut pending:Vec<_>=roots.into_iter().rev().map(|p|(p,0)).collect();
    while let Some((path,depth))=pending.pop() {
        ensure!(!signal.stopped(),"작업 중단");
        ensure!(visited.len()+pending.len()<=MAX_PATHS,"경로가 너무 많습니다. 폴더를 나누어 추가하세요.");
        if !visited.insert(key(&path)) {continue;}
        if path.to_str().is_none() || !path.is_absolute() {
            omitted.push((path,"경로 형식을 확인하세요.".into()));
            continue;
        }
        if visited.len()%64==1 {signal.mark("파일 수집",&filename(&path),paths.len(),0);}
        let meta=match path.symlink_metadata() {
            Ok(info)=>info,
            Err(_)=>{omitted.push((path,"경로를 읽을 수 없음".into()));continue;}
        };
        if meta.is_dir() {
            if depth>=128 {omitted.push((path,"폴더 깊이 초과".into()));continue;}
            let Ok(children)=fs::read_dir(&path) else {omitted.push((path,"폴더 접근 실패".into()));continue;};
            let mut list=Vec::new();
            for child in children {
                ensure!(!signal.stopped(),"작업 중단");
                ensure!(list.len()+visited.len()+pending.len()<=MAX_PATHS,"파일이 너무 많습니다. 폴더를 나누어 추가하세요.");
                let Ok(child)=child else {omitted.push((path.clone(),"일부 항목을 읽을 수 없음".into()));continue;};
                let name=child.file_name();
                let label=name.to_string_lossy();
                if label.starts_with('.') || label.eq_ignore_ascii_case("__MACOSX")
                    || (label.eq_ignore_ascii_case("bak") && child.file_type().is_ok_and(|f|f.is_dir())) {continue;}
                list.push(child.path());
            }
            list.sort();
            pending.extend(list.into_iter().rev().map(|p|(p,depth+1)));
        } else if meta.is_file() && accept(&path) {
            paths.push(path);
        } else if depth==0 || meta.is_symlink() {
            omitted.push((path,if meta.is_file() {"지원하지 않는 형식"} else {"링크 또는 특수 파일"}.into()));
        }
    }
    Ok(paths)
}

pub fn collect(tab:Tab,roots:Vec<PathBuf>,known:HashSet<String>,signal:Progress)->Result<Batch> {
    let mut batch=Batch::default();
    let files=walk(roots,&signal,|p|accepts(tab,&ext(p)),&mut batch.omitted)?;
    let count=files.len();
    let mut members=0;
    for (n,path) in files.into_iter().enumerate() {
        ensure!(!signal.stopped(),"작업 중단");
        signal.mark("파일 분석",&filename(&path),n,count);
        if known.contains(&key(&path)) {batch.duplicates+=1;continue;}
        match Source::inspect(path.clone(),tab,&signal) {
            Ok(item)=>{
                members+=item.members.len();
                ensure!(members<=MAX_MEMBERS,"내부 항목이 너무 많습니다. 폴더를 나누어 추가하세요.");
                batch.items.push(item);
            }
            Err(err)=>batch.omitted.push((path,err.to_string())),
        }
    }
    ensure!(signal.finish(),"작업 중단");
    Ok(batch)
}

//! Expand paths off the UI thread. Never follow links or use archive names
//! as filesystem paths. Replacing a queue commits only after full analysis.
use super::{HashSet,Path,PathBuf,Tab,Progress};
use crate::{import::{identity,Identity},publication::{metadata,info::Fields}};
use anyhow::{Result,ensure,Context};
use std::fs;
use unicode_normalization::UnicodeNormalization;

const MAX_PATHS:usize=250_000;
const MAX_MEMBERS:usize=1_000_000;

pub fn combined(text:&str,preserve:bool)->String {
    let bytes=text.as_bytes();
    let sep=|c:u8|matches!(c,b'/'|b'\\');
    let windows=bytes.len()>2 && ((bytes[0].is_ascii_alphabetic() && bytes[1]==b':' && sep(bytes[2]))
        || sep(bytes[0]) && sep(bytes[1]) && !sep(bytes[2]));
    // Use this value only to compare. Opening and renaming always use the
    // original OS spelling, including decomposed Hangul.
    let value=if preserve {text.to_string()} else {text.nfc().collect()};
    if !windows {return value;}
    let path=value.replace('\\',"/").to_lowercase();
    let net;
    let local=if let Some(rest)=path.strip_prefix("//?/unc/") {
        net=format!("//{rest}");
        net.as_str()
    } else if let Some(rest)=path.strip_prefix("//?/").filter(|s|s.as_bytes().get(1..3)==Some(b":/")) {
        rest
    } else {&path};
    let mut folded=String::with_capacity(local.len());
    if local.starts_with("//") {folded.push_str("//");}
    let mut parts=local.split('/').filter(|s|!s.is_empty() && *s!=".");
    if let Some(root)=parts.next() {
        folded.push_str(root);
        for part in parts {folded.push('/');folded.push_str(part);}
    }
    folded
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

pub fn archive(e:&str)->bool {matches!(e,"zip"|"cbz"|"cbr"|"rar"|"7z"|"cb7")}

pub fn accepts(tab:Tab,e:&str)->bool {
    archive(e) || matches!(tab,Tab::Metadata|Tab::Tools) && (matches!(e,"pdf"|"epub"|"txt"|"caf") || crate::inspect::audio_format(e))
}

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
    if !leaf::comic::visible(name.as_bytes()) {
        return Ok(None);
    }
    let e=ext(Path::new(name));
    Ok(Some(Member {name:name.to_owned(),size,index,image:leaf::comic::page_name(name),nested:archive(&e)}))
}

pub(super) fn archive_members(archive: &super::container::Archive) -> Result<Vec<Member>> {
    let mut members=Vec::new();
    for (index,entry) in archive.entries.iter().enumerate() {
        if !entry.directory && let Some(m)=member(&entry.name,index,entry.size)? {members.push(m);}
    }
    members.sort_by(|a,b|leaf::comic::natural(&a.name,&b.name));
    Ok(members)
}

#[derive(Clone)]
pub struct Source {
    pub path:PathBuf,
    pub stamp:Identity,
    pub members:Vec<Member>,
    pub fields:Fields,
    pub meta:Option<Box<crate::shared::metadata::Draft>>,
    pub checked:bool,
    pub pages:super::renamer::Pages,
    pub org:super::organizer::Plan,
}

impl Source {
    pub(super) fn inspect(path:PathBuf,tab:Tab,signal:&Progress)->Result<Self> {
        let e=ext(&path);
        ensure!(accepts(tab,&e),"지원하지 않는 형식");
        let stamp=identity(&path)?.context("파일을 찾을 수 없음")?;
        let mut members=Vec::new();
        let mut fields=Fields::new();
        let mut org = super::organizer::Plan::default();
        if archive(&e) {
            let archive = super::container::Archive::open(&path, signal)?;
            members = archive_members(&archive)?;
            let nested=members.iter().any(|m|m.nested);
            if tab == Tab::Renamer {
                ensure!(!nested && !members.iter().any(|m| matches!(ext(Path::new(&m.name)).as_str(), "alz" | "egg")),
                    "내부에 다른 압축 파일이 있음");
            }
            let record_only = tab == Tab::Tools && members.len() == 1 && members[0].name.eq_ignore_ascii_case("ComicInfo.xml");
            ensure!(members.iter().any(|m|m.image) || nested || tab==Tab::Metadata || record_only,"이미지 없음");
            if tab == Tab::Organizer { org = super::organizer::analyze(&path, &members, archive, signal)?; }
        }
        if tab==Tab::Metadata {
            fields = metadata::read(&path).map_err(|e| anyhow::anyhow!("서지 정보를 읽을 수 없음 · {e}"))?;
        }
        let pages=if tab==Tab::Renamer {super::renamer::Pages::new(&members)} else {Default::default()};
        ensure!(identity(&path)?.as_ref()==Some(&stamp),"분석 중 원본이 변경됨");
        Ok(Self {path,stamp,members,fields,meta:None,checked:true,pages,org})
    }
}

#[derive(Default)]
pub struct Batch {
    pub items:Vec<Source>,
    pub omitted:Vec<(PathBuf,String)>,
    pub duplicates:usize,
}

pub fn walk_book_files(roots:Vec<PathBuf>,signal:&Progress,accept:impl Fn(&Path)->bool,
    omitted:&mut Vec<(PathBuf,String)>)->Result<Vec<PathBuf>> {
    walk_files(roots,signal,true,|path,_|accept(path),omitted)
}

fn book_order(left: &Path, right: &Path) -> std::cmp::Ordering {
    let a = left.file_name().unwrap_or_default().to_string_lossy();
    let b = right.file_name().unwrap_or_default().to_string_lossy();
    crate::interface::collation::KOREAN.base.compare(&a, &b)
        .then_with(|| a.encode_utf16().cmp(b.encode_utf16()))
}

fn walk_files(roots:Vec<PathBuf>,signal:&Progress,books_first:bool,mut accept:impl FnMut(&Path,u64)->bool,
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
        if crate::library::reparse_point(&meta) && meta.is_dir() {
            omitted.push((path, "링크 또는 특수 파일".into()));
            continue;
        }
        if meta.is_dir() {
            if depth>=128 {omitted.push((path,"폴더 깊이 초과".into()));continue;}
            let Ok(children)=fs::read_dir(&path) else {omitted.push((path,"폴더 접근 실패".into()));continue;};
            let mut list=Vec::new();
            let mut directories = Vec::new();
            for child in children {
                ensure!(!signal.stopped(),"작업 중단");
                ensure!(list.len()+directories.len()+visited.len()+pending.len()<=MAX_PATHS,"파일이 너무 많습니다. 폴더를 나누어 추가하세요.");
                let Ok(child)=child else {omitted.push((path.clone(),"일부 항목을 읽을 수 없음".into()));continue;};
                let name=child.file_name();
                let label=name.to_string_lossy();
                if books_first {
                    if label.contains('\\') {continue;}
                    if child.file_type().is_ok_and(|f| f.is_dir()) {
                        if !label.starts_with('.') && !label.eq_ignore_ascii_case("bak") {
                            directories.push(child.path());
                        }
                        continue;
                    }
                } else if label.starts_with('.') || label.eq_ignore_ascii_case("__MACOSX")
                    || (label.eq_ignore_ascii_case("bak") && child.file_type().is_ok_and(|f|f.is_dir())) {continue;}
                list.push(child.path());
            }
            if books_first {
                // coverEditorFolderPaths visits a folder's books before its subfolders.
                list.sort_unstable_by(|a, b| book_order(a, b));
                directories.sort_unstable_by(|a, b| book_order(a, b));
                pending.extend(directories.into_iter().rev().map(|p| (p, depth + 1)));
            } else {
                list.sort();
            }
            pending.extend(list.into_iter().rev().map(|p|(p,depth+1)));
        } else if meta.is_file() && accept(&path,meta.len()) {
            paths.push(path);
        } else if depth==0 || meta.is_symlink() {
            omitted.push((path,if meta.is_file() {"지원하지 않는 형식"} else {"링크 또는 특수 파일"}.into()));
        }
    }
    Ok(paths)
}

pub(super) fn organizer_order(left: &Path, right: &Path) -> std::cmp::Ordering {
    crate::interface::collation::folder_rail().base.compare(&left.to_string_lossy(), &right.to_string_lossy())
}

pub fn collect(tab: Tab, roots: Vec<PathBuf>, known: HashSet<String>, signal: Progress, threads: usize,
    link: Option<&crate::shared::Shared>) -> Result<Batch> {
    let mut batch=Batch::default();
    let mut heavy=false;
    let mut files=walk_files(roots,&signal,tab==Tab::Tools,|path,size|{
        let e=ext(path);
        if !accepts(tab,&e) {return false;}
        heavy|=size>64<<20 || matches!(e.as_str(),"7z"|"cb7"|"rar"|"cbr"|"pdf");
        true
    },&mut batch.omitted)?;
    // The organizer numbers files in the order of the fully expanded batch,
    // including files added individually and alongside directories.
    if tab == Tab::Organizer {
        files.sort_by(|a, b| organizer_order(a, b));
    }
    let language = crate::interface::current();
    use rayon::prelude::*;
    let count=files.len();
    let width=super::limits::workers(threads,count,heavy);
    let pool=rayon::ThreadPoolBuilder::new().num_threads(width).build()?;
    let mut members=0;
    let prepare = matches!(tab, Tab::Metadata | Tab::Tools);
    let db = if prepare { link.map(crate::shared::Shared::read).transpose()? } else { None };
    let mut field_bytes = 0;
    for (n,pair) in files.chunks(width).enumerate() {
        ensure!(!signal.stopped(),"작업 중단");
        signal.mark("파일 분석",&filename(&pair[0]),n*width,count);
        let results=pool.install(||pair.par_iter().map(|path|{
            if known.contains(&key(path)) {return None;}
            Some(crate::interface::with_language(language, || Source::inspect(path.clone(), tab, &signal)))
        }).collect::<Vec<_>>());
        // Resolve catalog data in input order before counting a file as complete.
        // Keep the SQLite connection on this thread and inspect the archive chunks in parallel.
        for (offset, (path, result)) in pair.iter().zip(results).enumerate() {
            ensure!(!signal.stopped(), "작업 중단");
            if prepare && offset > 0 {
                signal.mark("파일 분석", &filename(path), n * width + offset, count);
            }
            match result {
                Some(Ok(mut item))=>{
                    members+=item.members.len();
                    ensure!(members<=MAX_MEMBERS,"내부 항목이 너무 많습니다. 폴더를 나누어 추가하세요.");
                    if prepare {
                        match super::metadata::prepare(&mut item, db.as_ref(), &signal) {
                            Ok(size) => field_bytes += size,
                            Err(err) => {
                                batch.omitted.push((item.path, err.to_string()));
                                continue;
                            }
                        }
                        ensure!(field_bytes < 64 << 20, "서지 정보가 많습니다. 나누어 추가하세요.");
                    }
                    batch.items.push(item);
                }
                Some(Err(err))=>batch.omitted.push((path.clone(),err.to_string())),
                None=>batch.duplicates+=1,
            }
        }
    }
    if let Some(last) = files.last() {
        signal.mark("파일 분석", &filename(last), count, count);
    }
    ensure!(signal.finish(),"작업 중단");
    Ok(batch)
}

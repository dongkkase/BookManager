//! Opt-in UTF-8 log shared with the desktop tools. Collect additional archive
//! facts only when requested and only describe files that actually committed.
use super::{Progress,bitmap,container::Archive,filename,renamer::Options};
use std::{
    collections::{BTreeMap,BTreeSet},fmt::Write as _,fs::{self,File},io::Write as _,
    path::{Path,PathBuf},sync::Mutex,
};
use anyhow::{Result,ensure};

mod metadata;

const NAME:&str="BookManager.operations.bmlog";
static SERIAL:Mutex<()>=Mutex::new(());

fn append(dir:&Path,text:&str)->Result<()> {
    let _guard=SERIAL.lock().unwrap_or_else(|e|e.into_inner());
    let path=dir.join(NAME);
    crate::files::engine::check_parent(&path)?;
    let mut options=File::options();
    options.append(true);
    if path.try_exists()? {ensure!(path.symlink_metadata()?.is_file(),"로그가 일반 파일이 아닙니다.");}
    else {options.create_new(true);}
    #[cfg(target_os="macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file=options.open(&path)?;
    let meta=file.metadata()?;
    ensure!(meta.is_file(),"로그 경로를 확인하세요.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(meta.nlink()==1,"로그가 하드 링크에 연결됐습니다.");
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle,FILE_ATTRIBUTE_REPARSE_POINT};
        let mut info=std::mem::MaybeUninit::uninit();
        // Query the handle we will write to, not a newly resolved path.
        let info=unsafe {
            ensure!(GetFileInformationByHandle(file.as_raw_handle(),info.as_mut_ptr())!=0);
            info.assume_init()
        };
        ensure!(info.nNumberOfLinks==1 && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT==0);
    }
    file.write_all(text.as_bytes())?;
    file.sync_data()?;
    Ok(())
}

fn clean(text:&str)->String {
    text.chars().map(|c|if c.is_control() || matches!(c,'\u{2028}'|'\u{2029}') {' '} else {c}).collect()
}

#[derive(Default)]
struct Snapshot {
    path:PathBuf,
    size:Option<u64>,
    entries:BTreeMap<String,u64>,
    packed:Option<u64>,
    tags:Option<usize>,
}

impl Snapshot {
    fn read(path:&Path,strip:bool,p:&Progress,excluded:&BTreeSet<usize>)->Self {
        let mut value=Self{path:path.to_owned(),size:fs::metadata(path).ok().map(|m|m.len()),..Default::default()};
        let Ok(mut archive)=Archive::open(path,p) else {return value;};
        value.packed=archive.packed_bytes();
        let mut tags=Some(0usize);
        let mut budget=512u64<<20;
        for i in 0..archive.entries.len() {
            let e=&archive.entries[i];
            if e.directory {continue;}
            value.entries.insert(e.name.clone(),e.size);
            if strip && !excluded.contains(&i) && tags.is_some() && leaf::comic::page_name(&e.name) {
                if p.stopped() || budget<e.size {tags=None;continue;}
                budget-=e.size;
                tags=archive.read(i,bitmap::MAX_BYTES).and_then(|b|bitmap::has_tags(&b))
                    .ok().map(|has|tags.unwrap_or(0)+usize::from(has));
            }
        }
        value.tags=tags;
        value
    }
}

fn ratio(files:&[Snapshot])->String {
    let total:u64=files.iter().flat_map(|s|s.entries.values()).sum();
    if total>0 && let Some(packed)=files.iter().map(|v|v.packed).sum::<Option<u64>>() {
        return format!("{:.2}%",packed as f64*100./total as f64);
    }
    "확인 불가".into()
}

pub struct Record {
    pub operation:&'static str,
    pub opts:Options,
    pub strip:bool,
    pub optimize:bool,
    pub paths:Vec<PathBuf>,
    pub skipped:bool,
    pub failed:bool,
    before:Snapshot,
    fields:Option<metadata::Changes>,
}

impl Record {
    pub fn start(operation:&'static str,source:&Path,paths:Vec<PathBuf>,opts:&Options,p:&Progress,excluded:&BTreeSet<usize>)->Self {
        Self {operation,opts:opts.clone(),strip:opts.strip,optimize:opts.optimize,paths,skipped:false,failed:false,fields:None,
            before:Snapshot::read(source,opts.strip,p,excluded)}
    }

    fn text(&self,result:&str,outputs:&[Snapshot])->String {
        let mut out=String::new();
        let before=&self.before;
        let detail=self.opts.detailed;
        let old=std::slice::from_ref(before);
        let _=writeln!(out,"\n[{}] {} · {} · {result}",chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true),
            self.operation,clean(&filename(&before.path)));
        let previous=ratio(old);
        let next=ratio(outputs);
        if self.operation=="내부 파일명 변경" || detail || previous!=next {
            let _=writeln!(out,"- 압축률: {previous} → {next}");
        }
        if self.operation=="내부 파일명 변경" {
            let _=writeln!(out,"- 이미지 압축 품질 설정: {}%",self.opts.quality);
            let exif=if !self.strip {"설정 꺼짐"} else if outputs.is_empty() || self.skipped {"미적용"} else {
                match (before.tags,outputs.iter().map(|v|v.tags).sum::<Option<usize>>()) {
                    (Some(0),Some(0))=>"제거할 정보 없음",
                    (Some(_),Some(0))=>"제거 완료",
                    (Some(a),Some(b)) if b<a=>"일부 잔존",
                    (Some(_),Some(_))=>"미적용",
                    _=>"확인 불가",
                }
            };
            let _=writeln!(out,"- EXIF 제거: {exif}");
        }
        if !outputs.is_empty() {
            if outputs.iter().any(|v|v.path!=before.path) {
                let summary=outputs.iter().take(3).map(|v|clean(&filename(&v.path))).collect::<Vec<_>>().join(", ");
                let _=writeln!(out,"- 결과 파일: {summary}{}",if outputs.len()>3 {format!(" 외 {}개",outputs.len()-3)} else {String::new()});
            }
            if let (Some(a),Some(b))=(before.size,outputs.iter().map(|v|v.size).sum::<Option<u64>>())
                && (a!=b || detail) && a>0 {
                let _=writeln!(out,"- 파일 크기: {a} B → {b} B · 용량 감소율 {:.2}%",(1.-b as f64/a as f64)*100.);
            }
            let mut retained=BTreeSet::new();
            let mut added=0;
            let mut resized=0;
            for new in outputs {
                for (name,size) in &new.entries {
                    if let Some(old)=before.entries.get(name) && retained.insert(name) {
                        resized+=usize::from(old!=size);
                    } else {added+=1;}
                }
            }
            let removed=before.entries.len()-retained.len();
            if removed+added>0 {let _=writeln!(out,"- 내부 파일 경로 변경: 이전 {removed}개 → 이후 {added}개");}
            if resized>0 {let _=writeln!(out,"- 내부 파일 용량 변경: {resized}개");}
        }
        if let Some(fields)=&self.fields {fields.write(&mut out,detail);}
        if detail {
            let _=writeln!(out,"- 설정: {}",serde_json::to_string(&self.opts).unwrap_or_default());
            let _=writeln!(out,"- 이미지 압축 {} · EXIF 제거 {}",self.optimize,self.strip);
            let _=writeln!(out,"- 압축률은 내부 압축 크기 합계 / 압축 전 크기 합계 × 100");
            for (tag,file) in std::iter::once(("원본",before)).chain(outputs.iter().map(|s|("저장",s))) {
                let _=writeln!(out,"- {tag}: {} · {} B · {}",clean(&file.path.to_string_lossy()),
                    file.size.map(|n|n.to_string()).unwrap_or("확인 불가".into()),ratio(std::slice::from_ref(file)));
                for (name,size) in &file.entries {let _=writeln!(out,"    - {} · {size} B",clean(name));}
            }
        }
        out
    }

    fn save(self,ok:bool,p:&Progress)->Result<()> {
        let ok = ok && !self.failed;
        let status=if !ok {if p.stopped() {"취소"} else {"실패"}} else if self.skipped {"유지"} else {"완료"};
        let outputs=if ok {self.paths.iter().map(|path|Snapshot::read(path,self.strip,p,&BTreeSet::new())).collect::<Vec<_>>()} else {vec![]};
        let text=self.text(status,&outputs);
        let folders=if outputs.is_empty() {vec![self.before.path.parent().unwrap()]}
            else {outputs.iter().filter_map(|s|s.path.parent()).collect()};
        let mut failed=false;
        for dir in folders.into_iter().collect::<BTreeSet<_>>() {failed|=append(dir,&text).is_err();}
        ensure!(!failed,"작업 기록을 저장하지 못했습니다.");
        Ok(())
    }
}

pub fn finish(records:Vec<Record>,ok:bool,p:&Progress)->bool {
    let mut failed=false;
    for record in records {
        failed|= !matches!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(||record.save(ok,p))),Ok(Ok(())));
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(path:&Path,name:&str)->Result<()> {
        let mut zip=zip::ZipWriter::new(File::create(path)?);
        zip.start_file(name,zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored))?;
        zip.write_all(b"abc")?;
        zip.finish()?;
        Ok(())
    }

    #[test]
    fn compact_log_is_append_only_and_failure_does_not_claim_metadata_removal()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let folder=tmp.path().canonicalize()?;
        let path=folder.join("sample.cbz");
        sample(&path,"001.png")?;
        let mut opts=Options{logging:true,quality:94,..Default::default()};
        let p=Progress::default();
        let record=Record::start("내부 파일명 변경",&path,vec![path.clone()],&opts,&p,&BTreeSet::new());
        sample(&path,"cover.png")?;
        assert!(!finish(vec![record],true,&p));
        let log=folder.join(NAME);
        let compact=fs::read_to_string(&log)?;
        assert!(!compact.contains(folder.to_str().unwrap()) && !compact.contains("001.png"));
        assert!(compact.contains("이전 1개 → 이후 1개") && compact.contains("100.00% → 100.00%")
            && compact.contains("설정: 94%") && compact.contains("EXIF 제거: 설정 꺼짐"));
        opts.strip=true;
        opts.detailed=true;
        let record=Record::start("내부 파일명 변경",&path,vec![path.clone()],&opts,&p,&BTreeSet::new());
        assert!(!finish(vec![record],false,&p));
        let detail=fs::read_to_string(&log)?;
        assert!(detail.starts_with(&compact) && detail.contains("cover.png") && detail.contains("실패")
            && detail.contains("EXIF 제거: 미적용"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn log_does_not_follow_links_or_write_into_an_existing_link_target()->Result<()> {
        let dir=tempfile::tempdir()?;
        let root=dir.path().canonicalize()?;
        let target=root.join("keep");
        fs::write(&target,b"safe")?;
        std::os::unix::fs::symlink(&target,root.join(NAME))?;
        assert!(append(&root,"wrong").is_err());
        fs::remove_file(root.join(NAME))?;
        fs::hard_link(&target,root.join(NAME))?;
        assert!(append(&root,"wrong").is_err());
        assert_eq!(fs::read(target)?,b"safe");
        Ok(())
    }
}

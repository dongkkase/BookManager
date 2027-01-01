use super::{Options,pages::base};
use crate::{
    files::{engine::{self,Remap},output::Batch},
    import::identity,
    publication::replace::check,
    shared::Shared,
    work::{Progress,Source,Tab,bitmap::Policy,container::{self,Archive,Recipe,Slot},filename,intake,history},
};
use anyhow::{Context,Result,ensure};
use std::{collections::{HashMap,HashSet},path::{Path,PathBuf}};

pub(super) enum ArchiveOutput {
    Saved { source: PathBuf, path: PathBuf },
    Kept(PathBuf),
}

pub struct ResultSet {
    pub changed:Vec<(usize,Source)>,
    pub skipped:usize,
    pub(super) outputs:Vec<ArchiveOutput>,
    pub modified:usize,
    pub webp:usize,
    pub map:Remap,
    pub warning:bool,
    pub log_warning:bool,
}

impl ResultSet {
    pub fn forward_count(&self,include_unchanged:bool)->usize {
        self.outputs.len()-if include_unchanged {0}else{self.skipped}
    }

    pub fn metadata_paths(&self,include_unchanged:bool)->Vec<PathBuf> {
        self.outputs.iter().filter_map(|item| match item {
            ArchiveOutput::Saved { path, .. } => Some(path.clone()),
            ArchiveOutput::Kept(path) => include_unchanged.then(|| path.clone()),
        }).collect()
    }

    fn keep(&mut self,path:PathBuf,log:&mut [history::Record]) {
        self.skipped+=1;
        if let Some(last)=log.last_mut() {last.skipped=true;}
        self.outputs.push(ArchiveOutput::Kept(path));
    }
}

pub(super) fn output_path(original: &str, label: &str, flatten: bool) -> String {
    if flatten { return label.to_owned(); }
    let prefix = &original[..original.len()-base(original).len()];
    format!("{}{label}", prefix.replace('\\', "/"))
}

pub fn names(file:&Source,opts:&Options)->Result<Vec<Slot>> {
    let mut seen=HashSet::new();
    let mut slots=Vec::new();
    let pages=&file.pages;
    ensure!(pages.count()>0,"내부 이미지를 전부 삭제할 수 없습니다.");
    for (i,row) in pages.rows.iter().enumerate() {
        if row.deleted {continue;}
        let original=&file.members[row.member];
        let label=pages.proposed(i,slots.len(),&file.path,&file.members,opts);
        ensure!(engine::valid(&label),"사용할 수 없는 내부 파일명입니다.");
        let suffix=intake::ext(Path::new(&label));
        let actual=intake::ext(Path::new(&original.name));
        ensure!(suffix==actual || opts.webp && suffix=="webp"
            || matches!(suffix.as_str(),"jpeg"|"jpg") && matches!(actual.as_str(),"jpeg"|"jpg"),
            "이미지 형식을 바꾸려면 WebP 변환을 사용하세요.");
        let name = output_path(&original.name, &label, opts.flatten);
        ensure!(seen.insert(container::check_name(&name)?),"같은 이름으로 저장할 페이지가 있습니다.");
        slots.push(Slot{index:original.index,name});
    }
    Ok(slots)
}

fn arrange(file:&Source,opts:&Options,p:&Progress)->Result<(Vec<Slot>,bool)> {
    let archive=Archive::open(&file.path,p)?;
    let images=file.pages.rows.iter().map(|v|file.members[v.member].index).collect::<HashSet<_>>();
    let mut plan=names(file,opts)?;
    let mut sidecars=Vec::new();
    for (i,e) in archive.entries.iter().enumerate() {
        if images.contains(&i) || e.directory && opts.flatten {continue;}
        sidecars.push(Slot{index:i,name:e.name.clone()});
    }
    let different=file.pages.deleted!=0 || plan.iter().any(|s|{
        let Some(original)=archive.entries.get(s.index) else {return true;};
        let value=original.name.replace('\\',"/");
        if opts.webp {Path::new(&s.name).with_extension("")!=Path::new(&value).with_extension("")}
        else {s.name!=value}
    }) || plan.windows(2).any(|s|s[0].index>s[1].index)
        || opts.flatten && archive.entries.iter().any(|e|e.directory);
    plan.extend(sidecars);
    Ok((plan,different))
}

pub fn run(files:Vec<(usize,Source)>,opts:&Options,legacy_cbr:bool,link:&Shared,root:&Path,p:&Progress)->Result<ResultSet> {
    let mut records=Vec::new();
    let result=execute(files,opts,legacy_cbr,link,root,p,&mut records);
    let failed=history::finish(records,result.is_ok(),p);
    match result {
        Ok(mut state)=>{state.log_warning=failed;Ok(state)}
        Err(e) if failed=>anyhow::bail!("{e:#} · 작업 로그를 저장하지 못했습니다."),
        Err(e)=>Err(e),
    }
}

fn execute(files:Vec<(usize,Source)>,opts:&Options,legacy_cbr:bool,link:&Shared,root:&Path,p:&Progress,
    records:&mut Vec<history::Record>)->Result<ResultSet> {
    ensure!(!files.is_empty(),"체크한 파일이 없습니다.");
    Batch::journal(root)?;
    let mut results=ResultSet{changed:vec![],skipped:0,outputs:vec![],modified:0,webp:0,map:Remap::default(),warning:false,log_warning:false};
    let mut batch=Batch::default();
    // The legacy ZIP-in-CBR choice only applies to this confirmed run.
    let format=if legacy_cbr && opts.format=="cbr" {"zip"} else {&opts.format};
    let mut destinations=HashSet::new();
    let mut keep=HashMap::new();
    for (_,file) in &files {
        let to=opts.target(&file.path);
        check(&file.path,&file.stamp)?;
        ensure!(destinations.insert(engine::folded(&to)),"출력 경로가 중복됩니다.");
        ensure!(file.path==to || identity(&to)?.is_none(),"이미 같은 이름의 책이 있습니다.");
        names(file,opts)?;
    }
    for (i,(index,file)) in files.iter().enumerate() {
        ensure!(!p.stopped(),"작업 중단");
        let path=&file.path;
        let dest=opts.target(path);
        let current=filename(path);
        p.archive_file(&current, i, files.len(), false);
        let (slots,different)=arrange(file,opts,p).with_context(||format!("{current} · 내부 경로를 확인하세요."))?;
        let policy=Policy{optimize:file.pages.optimize,strip:file.pages.strip,quality:opts.quality,webp:opts.webp};
        let structural=different || dest!=*path || (format!="none" && {
            let source=container::Kind::detect(path)?;
            source!=source.target(format)
        });
        if opts.logging {
            let actual=Options{strip:policy.strip,optimize:policy.optimize,..opts.clone()};
            let removed=file.pages.rows.iter().filter(|item|item.deleted).map(|item|file.members[item.member].index).collect();
            records.push(history::Record::start("내부 파일명 변경",path,vec![dest.clone()],&actual,p,&removed));
        }
        if !structural && !policy.enabled() && opts.compression=="auto" {
            results.keep(dest,records);
            p.archive_file(&current, i, files.len(), true);
            continue;
        }
        let mut recipe=Recipe{slots,policy,format,compression:&opts.compression};
        let mut stats=None;
        let temp=batch.stage(path,&file.stamp,&dest,Some(file.pages.count()),|out|{
            stats=Some(recipe.render(path,out,file.pages.deleted != 0,p)?);
            Ok(())
        }).map_err(|err|anyhow::anyhow!("{current} · {err:#}"))?;
        let stats=stats.unwrap();
        if !structural && policy.enabled() && !policy.strip && temp.metadata()?.len()>file.stamp.size {
            batch.discard_last();
            results.keep(dest,records);
            p.archive_file(&current, i, files.len(), true);
            continue;
        }
        let mut next=Source::inspect(temp.to_owned(),Tab::Renamer,p)?;
        ensure!(next.pages.count()==file.pages.count(),"결과 이미지 수를 확인하세요.");
        next.path=dest.clone();
        next.pages.optimize=file.pages.optimize;
        next.pages.strip=file.pages.strip;
        keep.insert(dest.clone(),next.stamp.clone());
        results.outputs.push(ArchiveOutput::Saved { source: path.clone(), path: dest.clone() });
        results.changed.push((*index,next));
        results.modified+=stats.changed;
        results.webp+=stats.webp;
        batch.outputs.last_mut().unwrap().page_map = stats.pages;
        batch.replace(path,&file.stamp,&dest,opts.backup)?;
        p.archive_file(&current, i, files.len(), true);
    }
    if batch.outputs.is_empty() {ensure!(p.finish(),"작업 중단");return Ok(results);}
    p.archive_saving();
    results.map=link.publish(root,batch,p,|_|Ok(()))?;
    let mut refresh=Vec::new();
    for (_,f) in &mut results.changed {
        match identity(&f.path) {
            Ok(Some(stamp)) if keep.get(&f.path).is_some_and(|old|old.size==stamp.size
                && old.modified_time()==stamp.modified_time())=>{
                f.stamp=stamp;
                refresh.push(f.path.clone());
            }
            _=>results.warning=true,
        }
    }
    results.warning|=crate::work::refresh_outputs(link,refresh,p).is_err();
    Ok(results)
}

#[test]
fn archive_patterns_write_the_preview_and_keep_the_source_and_custom_spaces() -> Result<()> {
    use std::{fs, io::{Read, Write}};
    use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

    let temp = tempfile::tempdir()?;
    let source = temp.path().join("Book  03.cbz");
    let mut input = ZipWriter::new(fs::File::create(&source)?);
    for (name, page) in [("ch 1/page1.png", b"first"), ("ch 1/page2.png", b"other")] {
        input.start_file(name, SimpleFileOptions::default())?;
        input.write_all(page)?;
    }
    drop(input.finish()?);
    let original = fs::read(&source)?;
    let progress = Progress::default();
    let file = Source::inspect(source.clone(), Tab::Renamer, &progress)?;
    for (pattern, first, second) in [
        (2, "Book_03_03.png", "Book_03_04.png"),
        (3, "Book_03_Cover.png", "Book_03_Page_04.png"),
        (4, "My Series_03.png", "My Series_04.png"),
    ] {
        let opts = Options { pattern, start: 3, custom: "My Series".into(), ..Options::default() };
        let (slots, changed) = arrange(&file, &opts, &progress)?;
        assert!(changed);
        let dest = temp.path().join(format!("output-{pattern}.cbz"));
        let mut recipe = Recipe { slots, policy: Policy::default(), format: "cbz", compression: "auto" };
        recipe.render(&source, &dest, false, &progress)?;
        let mut archive = ZipArchive::new(fs::File::open(dest)?)?;
        assert_eq!(archive.len(), 2);
        for (i, (label, content)) in [(first, "first"), (second, "other")].into_iter().enumerate() {
            assert_eq!(file.pages.proposed(i, i, &source, &file.members, &opts), label);
            let mut bytes = String::new();
            archive.by_name(&format!("ch 1/{label}"))?.read_to_string(&mut bytes)?;
            assert_eq!(bytes, content);
        }
    }
    assert_eq!(fs::read(&source)?, original);
    Ok(())
}

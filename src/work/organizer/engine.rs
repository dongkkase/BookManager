use super::*;
use crate::{
    files::{engine::{Remap,folded},output::Batch},
    publication::replace::check,
    shared::Shared,
    work::{bitmap::Policy,container::{self,Archive,Kind,Recipe,Slot},history,renamer::Options},
};
use anyhow::{Result,ensure};
use std::fs::File;

pub struct Completion {
    pub outputs:Vec<PathBuf>,
    pub unchanged:HashSet<PathBuf>,
    pub skipped:usize,
    pub preserved:usize,
    pub map:Remap,
    pub warning:bool,
    pub log_warning:bool,
}

pub struct Input {
    pub file:Source,
    pub paths:Vec<PathBuf>,
}

pub(super) fn flatten(slots:Vec<Slot>)->Result<Vec<Slot>> {
    let mut seen=HashSet::new();
    let mut output=vec![];
    for mut step in slots {
        if step.name.ends_with(['/','\\']) {continue;}
        if !leaf::comic::visible(step.name.as_bytes()) {
            ensure!(seen.insert(container::check_name(&step.name)?), "숨김 파일 경로가 중복됩니다.");
            output.push(step);
            continue;
        }
        let base=step.name.rsplit(['/','\\']).next().unwrap();
        let mut value=base.to_string();
        let mut n=0usize;
        while !seen.insert(container::check_name(&value)?) {
            n+=1;
            let (stem,suffix)=base.rsplit_once('.').map_or((base,"".to_string()),|(a,b)|(a,format!(".{b}")));
            value=format!("{stem}_{n}{suffix}");
        }
        step.name=value;
        output.push(step);
    }
    Ok(output)
}

fn render(input:&Path,to:&Path,format:&str,slots:Vec<Slot>,opts:&Options,p:&Progress)
    -> Result<Option<crate::publication::artwork::comic::Map>> {
    let policy=Policy{webp:opts.webp,quality:opts.quality,..Default::default()};
    let slots=if opts.flatten {flatten(slots)?} else {slots};
    let mut recipe=Recipe{slots,format,policy,compression:"auto"};
    Ok(recipe.render(input,to,false,p)?.pages)
}

fn direct(input:&Path,dest:&Path,p:&Progress)->Result<()> {
    let mut data=File::open(input)?;
    let mut out=File::create(dest)?;
    let len=container::transfer(&mut data,&mut out,p)?;
    ensure!(data.metadata()?.len()==len,"복사 중 원본이 바뀌었습니다.");
    out.sync_all()?;
    drop(out);
    Archive::open(dest,p)?.verify(p)
}

pub(super) fn build(item:&Input,opts:&Options,batch:&mut Batch,p:&Progress)->Result<bool> {
    let file=&item.file;
    let org=&file.org;
    let path=&file.path;
    check(path,&file.stamp)?;
    ensure!(org.volumes.len()==item.paths.len() && !item.paths.is_empty(),"변경할 권을 확인하세요.");
    let mut archive=Archive::open(path,p)?;
    let wrapper=org.wrapper.map(|i|archive.extract(i,p)).transpose()?;
    let source=if let Some(ref tmp)=wrapper {
        archive=Archive::open(tmp.path(),p)?;
        tmp.path()
    } else {path.as_path()};
    let source_kind=Kind::detect(source)?;
    for (i,(v,dest)) in org.volumes.iter().zip(&item.paths).enumerate() {
        ensure!(!p.stopped(),"작업 중단");
        p.mark("권별 압축을 확인하는 중",&filename(dest),i,org.volumes.len());
        let separate=v.nested.map(|id|archive.extract(id,p)).transpose()?;
        let input=separate.as_ref().map_or(source,|s|s.path());
        let kind=if separate.is_some() {Kind::detect(input)?} else {source_kind};
        let format=v.extension(&opts.format);
        let full=separate.is_some() || org.volumes.len()==1 && v.root && v.prefix.is_empty();
        let target = if opts.format == "none" {
            // The enclosing archive can contain a different archive type.
            // Preserve the outer type when extracting a whole nested volume.
            source_kind
        } else { kind.target(format) };
        let can_copy=full && target==kind && !opts.webp && !opts.flatten;
        if can_copy && separate.is_none() && source==dest {return Ok(false);}
        let (slots,pages)=if separate.is_some() {
            let inner=Archive::open(input,p)?;
            let count=inner.entries.iter().filter(|f|!f.directory && leaf::comic::page_name(&f.name)).count();
            ensure!(count>0,"내부 압축에 바로 읽을 수 있는 이미지가 없습니다.");
            let entries=inner.entries.iter().enumerate().map(|(index,m)|Slot{index,name:m.name.clone()}).collect();
            (entries,count)
        } else {(v.slots.clone(),v.pages)};
        let mut page_map = None;
        batch.stage(path,&file.stamp,dest,Some(pages),|out|{
            if can_copy {direct(input,out,p)?;} else {
                let format = if target == kind { "none" } else if opts.format != "none" { format } else {
                    match target { Kind::Seven => "7z", Kind::Zip => "zip", Kind::Rar => "rar" }
                };
                page_map = render(input,out,format,slots,opts,p)?;
            }
            let actual=Archive::open(out,p)?;
            ensure!(actual.entries.iter().filter(|e|!e.directory && leaf::comic::page_name(&e.name)).count() == pages,
                "결과 이미지 수를 확인하세요.");
            Ok(())
        })?;
        if org.volumes.len() == 1 && separate.is_none() {
            batch.outputs.last_mut().unwrap().page_map = page_map;
        }
    }
    Ok(true)
}

fn execute(inputs:&[Input],opts:&Options,link:&Shared,root:&Path,p:&Progress,records:&mut Vec<history::Record>)->Result<Completion> {
    ensure!(!inputs.is_empty(),"작업할 압축 파일을 체크하세요.");
    let mut batch=Batch::default();
    let mut result=Completion{outputs:vec![],unchanged:HashSet::new(),skipped:0,preserved:0,map:Remap::default(),warning:false,log_warning:false};
    let mut paths=HashSet::new();
    for item in inputs {
        check(&item.file.path,&item.file.stamp)?;
        for (i,path) in item.paths.iter().enumerate() {
            ensure!(paths.insert(folded(path)) && (i==0 && path==&item.file.path || !path.try_exists()? && !path.is_symlink()),
                "저장할 경로가 바뀌었습니다. 출력 이름을 다시 확인하세요.");
        }
    }
    use rayon::prelude::*;
    let heavy=opts.webp || opts.format=="7z" || inputs.iter().any(|item|item.file.stamp.size>64<<20
        || item.file.org.wrapper.is_some() || item.file.members.iter().any(|entry|entry.nested)
        || matches!(intake::ext(&item.file.path).as_str(),"7z"|"cb7"|"rar"|"cbr"));
    let width=super::super::limits::workers(opts.max_threads,inputs.len(),heavy);
    let pool=rayon::ThreadPoolBuilder::new().num_threads(width).build()?;
    for (n,pair) in inputs.chunks(width).enumerate() {
        ensure!(!p.stopped(),"작업 중단");
        let start=records.len();
        for item in pair {
            for dest in &item.paths {batch.create_parent(dest)?;}
            if opts.logging {
                let actual=Options{strip:false,optimize:false,compression:"auto".into(),backup:opts.backup || item.file.org.extra,..opts.clone()};
                records.push(history::Record::start("압축 파일 구조 정리",&item.file.path,item.paths.clone(),&actual,p,&Default::default()));
            }
        }
        let staged=pool.install(||pair.par_iter().enumerate().map(|(i, item)|{
            let current = filename(&item.file.path);
            let index = n * width + i;
            p.archive_file(&current, index, inputs.len(), false);
            let mut part=Batch::default();
            let changed=build(item,opts,&mut part,p).map_err(|e|anyhow::anyhow!("{current} · {e:#}"))?;
            p.archive_file(&current, index, inputs.len(), true);
            Ok((part,changed))
        }).collect::<Result<Vec<_>>>())?;
        for (i,(item,(part,changed))) in pair.iter().zip(staged).enumerate() {
            if changed {
                batch.join_stages(part)?;
                let file=&item.file;
                batch.replace(&file.path,&file.stamp,&item.paths[0],opts.backup || file.org.extra)?;
                if file.org.extra && !opts.backup {result.preserved+=1;}
            } else {
                result.skipped+=1;
                result.unchanged.extend(item.paths.iter().cloned());
                if let Some(record)=records.get_mut(start+i) {record.skipped=true;}
            }
            result.outputs.extend(item.paths.iter().cloned());
        }
    }
    if !batch.outputs.is_empty() {
        result.map=link.publish(root,batch,p,|_|Ok(()))?;
        result.warning=refresh_outputs(link,result.outputs.clone(),p).is_err();
    } else {ensure!(p.finish(),"작업 중단");}
    result.outputs.retain(|path|path.symlink_metadata().is_ok_and(|m|m.is_file()));
    Ok(result)
}

pub fn run(inputs:Vec<Input>,opts:&Options,link:&Shared,root:&Path,p:&Progress)->Result<Completion> {
    let mut records=vec![];
    let outcome=execute(&inputs,opts,link,root,p,&mut records);
    let failed=history::finish(records,outcome.is_ok(),p);
    match outcome {
        Ok(mut result)=>{result.log_warning=failed;Ok(result)}
        Err(e) if failed=>anyhow::bail!("{e} · 작업 로그 저장 실패"),
        Err(e)=>Err(e),
    }
}

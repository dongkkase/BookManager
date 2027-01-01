use super::*;
use crate::{
    files::{engine::{Remap,folded},output::Batch},
    publication::replace::check,
    shared::Shared,
    work::{bitmap::Policy,container::{self,Archive,Kind,Recipe,RenderSource,Slot},history,renamer::Options},
};
use anyhow::{Context as _, Result, ensure};
use std::fs::File;

#[derive(Default)]
pub struct Completion {
    pub outputs:Vec<PathBuf>,
    pub unchanged:HashSet<PathBuf>,
    pub failed: HashMap<PathBuf, String>,
    pub preserved:usize,
    pub map:Remap,
    pub warning:bool,
    pub log_warning:bool,
    pub(super) title_changes: Option<Titles>,
}

pub struct Input {
    pub file:Source,
    pub paths:Vec<PathBuf>,
}

impl Input {
    // Keep existing catalog references at their original path when a later
    // volume reuses it. Otherwise the first volume inherits the old entry.
    pub(super) fn replacement(&self) -> &Path {
        self.paths.iter().find(|dest| **dest == self.file.path).unwrap_or(&self.paths[0])
    }
}

pub(super) fn flatten(slots:Vec<Slot>)->Result<Vec<Slot>> {
    let mut seen = HashSet::with_capacity(slots.len());
    let mut counters = HashMap::new();
    let mut output = Vec::with_capacity(slots.len());
    for mut step in slots {
        if step.name.ends_with(['/','\\']) {continue;}
        if !leaf::comic::visible(step.name.as_bytes()) {
            ensure!(seen.insert(container::check_name(&step.name)?), "숨김 파일 경로가 중복됩니다.");
            output.push(step);
            continue;
        }
        let base = step.name.rsplit(['/', '\\']).next().unwrap();
        if seen.insert(container::check_name(base)?) {
            step.name = base.to_owned();
        } else {
            // Each earlier suffix stays reserved, including explicit names such as 01_1.png.
            let counter = counters.entry(base.to_owned()).or_insert(0usize);
            let (stem, suffix) = base.split_at(base.rfind('.').unwrap_or(base.len()));
            step.name = loop {
                *counter += 1;
                let name = format!("{stem}_{counter}{suffix}");
                if seen.insert(container::check_name(&name)?) { break name; }
            };
        }
        output.push(step);
    }
    Ok(output)
}

fn render(input:&mut RenderSource,to:&Path,format:&str,slots:Vec<Slot>,opts:&Options,p:&Progress)
    -> Result<Option<crate::publication::artwork::comic::Map>> {
    let policy=Policy{webp:opts.webp,quality:opts.quality,..Default::default()};
    let slots=if opts.flatten {flatten(slots)?} else {slots};
    let mut recipe=Recipe{slots,format,policy,compression:"auto"};
    Ok(recipe.render_from(input,to,false,p)?.pages)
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

// A solid archive must be decoded in stream order. Keep just one extracted
// book open, then join the staged outputs in the order shown in the tree.
fn split_nested(archive: &mut Archive, org: &Plan, batch: &mut Batch, p: &Progress,
    mut stage: impl FnMut(usize, &mut RenderSource, &mut Batch) -> Result<bool>) -> Result<()> {
    let mut pending: HashMap<_, _> = org.volumes.iter().enumerate()
        .filter_map(|(i, v)| v.nested.map(|id| (id, i))).collect();
    ensure!(pending.len() == org.volumes.len(), "변경할 권을 확인하세요.");
    let mut books: Vec<_> = (0..pending.len()).map(|_| Batch::default()).collect();
    archive.visit(p, |id, stream| {
        if let Some(i) = pending.remove(&id) {
            let mut member = tempfile::Builder::new().prefix("bookmanager-member-").tempfile()?;
            container::transfer(stream, &mut member, p)?;
            let mut input = RenderSource::open(member.path(), p)?;
            stage(i, &mut input, &mut books[i])?;
        } else {
            container::transfer(stream, &mut std::io::sink(), p)?;
        }
        Ok(())
    })?;
    ensure!(pending.is_empty(), "압축 스트림이 누락됐습니다.");
    for part in books { batch.join_stages(part)?; }
    Ok(())
}

pub(super) fn build(item:&Input,opts:&Options,batch:&mut Batch,p:&Progress)->Result<bool> {
    let file=&item.file;
    let org=&file.org;
    let path=&file.path;
    check(path,&file.stamp)?;
    ensure!(org.volumes.len()==item.paths.len() && !item.paths.is_empty(),"변경할 권을 확인하세요.");
    let wrapper;
    let mut source = RenderSource::open(path, p)?;
    wrapper = org.wrapper.map(|i| source.archive.extract(i, p)).transpose()?;
    if let Some(tmp) = &wrapper { source = RenderSource::open(tmp.path(), p)?; }
    let source_kind = source.kind();
    let mut done = 0;
    let mut stage = |i: usize, input: &mut RenderSource, batch: &mut Batch| -> Result<bool> {
        let v = &org.volumes[i];
        let dest = &item.paths[i];
        ensure!(!p.stopped(),"작업 중단");
        p.mark("권별 압축을 확인하는 중",&filename(dest),done,org.volumes.len());
        done += 1;
        let kind = input.kind();
        let format=v.extension(&opts.format);
        let full=v.nested.is_some() || org.volumes.len()==1 && v.root && v.prefix.is_empty();
        let target = if opts.format == "none" {
            // The enclosing archive can contain a different archive type.
            // Preserve the outer type when extracting a whole nested volume.
            source_kind
        } else { kind.target(format) };
        let can_copy=full && target==kind && !opts.webp && !opts.flatten;
        if can_copy && v.nested.is_none() && input.path()==dest {return Ok(false);}
        let (slots,pages)=if v.nested.is_some() {
            let inner = &input.archive;
            let count=inner.entries.iter().filter(|f|!f.directory && leaf::comic::page_name(&f.name)).count();
            ensure!(count>0,"내부 압축에 바로 읽을 수 있는 이미지가 없습니다.");
            let entries=inner.entries.iter().enumerate().map(|(index,m)|Slot{index,name:m.name.clone()}).collect();
            (entries,count)
        } else {(v.slots.clone(),v.pages)};
        let mut page_map = None;
        batch.stage(path,&file.stamp,dest,Some(pages),|out|{
            if can_copy {direct(input.path(),out,p)?;} else {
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
        if org.volumes.len() == 1 && v.nested.is_none() {
            batch.outputs.last_mut().unwrap().page_map = page_map;
        }
        Ok(true)
    };
    let sequential = source_kind != Kind::Zip && org.volumes.len() > 1;
    if sequential && org.volumes.iter().all(|v| v.nested.is_some()) {
        split_nested(&mut source.archive, org, batch, p, stage)?;
        return Ok(true);
    }
    for (i, volume) in org.volumes.iter().enumerate() {
        ensure!(!p.stopped(), "작업 중단");
        if let Some(id) = volume.nested {
            let member;
            let path = if sequential {
                // A folder volume already needs the extracted streams for conversion.
                source.unpack(p)?.path(id).context("내부 압축을 확인하세요.")?
            } else {
                member = source.archive.extract(id, p)?;
                member.path()
            };
            let mut input = RenderSource::open(path, p)?;
            stage(i, &mut input, batch)?;
        } else if !stage(i, &mut source, batch)? { return Ok(false); }
    }
    Ok(true)
}

pub(super) fn prepare(inputs: &[Input], opts: &Options, p: &Progress, records: &mut Vec<history::Record>)
    -> Result<(Batch, Completion)> {
    ensure!(!inputs.is_empty(), "작업할 압축 파일을 체크하세요.");
    let mut batch = Batch::default();
    let mut result = Completion::default();
    let mut paths = HashSet::new();
    for path in inputs.iter().flat_map(|item| &item.paths) {
        ensure!(paths.insert(folded(path)), "저장할 경로가 바뀌었습니다. 출력 이름을 다시 확인하세요.");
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
            if opts.logging {
                let actual=Options{strip:false,optimize:false,compression:"auto".into(),backup:opts.backup || item.file.org.extra,..opts.clone()};
                records.push(history::Record::start("압축 파일 구조 정리",&item.file.path,item.paths.clone(),&actual,p,&Default::default()));
            }
        }
        // Create shared destination directories serially. Each worker owns only
        // its temporary volumes until the original can be reserved as well.
        let ready = pair.iter().map(|item| {
            let mut part = Batch::default();
            let ready = item.paths.iter().try_for_each(|dest| part.create_parent(dest).map(drop));
            (part, ready)
        }).collect::<Vec<_>>();
        let staged = pool.install(|| pair.par_iter().zip(ready).enumerate().map(|(i, (item, (mut part, ready)))| {
            let current = filename(&item.file.path);
            let index = n * width + i;
            p.archive_file(&current, index, inputs.len(), false);
            let built = ready.and_then(|_| build(item, opts, &mut part, p));
            p.archive_file(&current, index, inputs.len(), true);
            (part, built)
        }).collect::<Vec<_>>());
        for (i, (item, (mut part, staged))) in pair.iter().zip(staged).enumerate() {
            ensure!(!p.stopped(), "작업 중단");
            let file = &item.file;
            let accepted = staged.and_then(|changed| {
                if changed {
                    part.replace(&file.path, &file.stamp, item.replacement(), opts.backup || file.org.extra)?;
                    batch.join_stages(part)?;
                }
                Ok(changed)
            });
            match accepted {
                Err(error) => {
                    result.failed.insert(file.path.clone(), format!("{error:#}"));
                    if let Some(record) = records.get_mut(start + i) { record.failed = true; }
                    continue;
                }
                Ok(false) => {
                    result.unchanged.insert(file.path.clone());
                    if let Some(record) = records.get_mut(start + i) { record.skipped = true; }
                }
                Ok(true) if file.org.extra && !opts.backup => result.preserved += 1,
                Ok(true) => {}
            }
            result.outputs.extend(item.paths.iter().cloned());
        }
    }
    Ok((batch, result))
}

fn execute(inputs: &[Input], opts: &Options, link: &Shared, root: &Path, p: &Progress,
    records: &mut Vec<history::Record>) -> Result<Completion> {
    // Check before encoding large books. Publication repeats the check under the path lock.
    Batch::journal(root)?;
    let (batch, mut result) = prepare(inputs, opts, p, records)?;
    if !batch.outputs.is_empty() {
        p.archive_saving();
        result.map = link.publish(root, batch, p, |_| Ok(()))?;
        result.warning = refresh_outputs(link, result.outputs.clone(), p).is_err();
    } else { ensure!(p.finish(), "작업 중단"); }
    result.outputs.retain(|path| path.symlink_metadata().is_ok_and(|m| m.is_file()));
    Ok(result)
}

pub fn run(inputs:Vec<Input>,opts:&Options,link:&Shared,root:&Path,p:&Progress)->Result<Completion> {
    let mut records=vec![];
    let outcome=execute(&inputs,opts,link,root,p,&mut records);
    let failed=history::finish(records,outcome.is_ok(),p);
    match outcome {
        Ok(mut result) => {
            result.log_warning = failed;
            // Outputs have committed. A title history error must not trigger a retry of the archive work.
            result.title_changes = Titles::save(root, &inputs, &result.outputs, &result.unchanged).ok();
            Ok(result)
        }
        Err(e) if failed => anyhow::bail!("{e:#} · 작업 로그 저장 실패"),
        Err(e)=>Err(e),
    }
}

//! Session-owned CBZ plans. Only a freshly checked plan can be consumed by the writer.
use super::*;
use crate::{files::engine,publication::packed::tags::{Book,Fingerprint,Packet}};
use std::{collections::HashSet,fs::File,io};
use sha2::{Sha256,Digest};
use disk::Stamp;
mod disk;
pub(crate) use disk::space;
mod journal;
pub(crate) use journal::{Pending,pending};
mod selection;
mod scan;
mod apply;
pub(crate) use apply::{Report,resolve};
pub(crate) use scan::direct;
pub(crate) use selection::{Input,Label,LABELS,NUMBERS,merge,remove};

struct Item {
    path:PathBuf,
    stamp:Stamp,
    identity:Identity,
    before:Fingerprint,
    fields:Fields,
}

pub(crate) struct Scan {
    rows:Vec<Item>,
    registered:Vec<(PathBuf,PathBuf)>,
    pub add:bool,
    pub labels:[Vec<Label>;2],
    pub errors:Vec<(PathBuf,String)>,
    pub missing:usize,
    pub found:usize,
}

struct Edit {
    i:usize,
    changes:Fields,
    hash:[u8;32],
    growth:u64,
}

// Only the worker owns the single-use plan. The UI may keep showing its
// immutable preview while a large archive is being backed up or verified.
pub(crate) struct Plan(Arc<Preview>);

impl std::ops::Deref for Plan {
    type Target = Preview;

    fn deref(&self) -> &Self::Target { &self.0 }
}

impl Plan {
    pub fn displayed(&self) -> std::sync::Weak<Preview> { Arc::downgrade(&self.0) }
}

pub(crate) struct Preview {
    scan:Arc<Scan>,
    edits:Vec<Edit>,
    pub input:Input,
    pub backup:bool,
    pub skipped:usize,
    pub copies:u64,
    pub growth:u64,
    pub temporary:u64,
}

impl Item {
    fn load(path:&Path,add:bool)->Result<Option<Self>> {
        no_marker(path)?;
        let mut file=disk::open(path,false,false)?;
        let stamp=Stamp::read(path,&file)?;
        let identity=identity(path)?.context("CBZ가 없습니다.")?;
        let book=Book::read(&mut file,stamp.size)?;
        stamp.check(path,&file)?;
        if !book.exists && !add {return Ok(None);}
        Ok(Some(Self{path:path.to_owned(),stamp,identity,before:book.before,fields:book.fields}))
    }

    fn packet(&self,file:&mut File,changes:&Fields)->Result<Packet> {
        self.stamp.check(&self.path,file)?;
        let current=Book::read(file,self.stamp.size)?;
        ensure!(current.before==self.before,"검사 후 ZIP 목록이나 XML이 변경됐습니다.");
        let data=current.prepare(changes)?;
        self.stamp.check(&self.path,file)?;
        Ok(data)
    }
}

fn no_marker(path:&Path)->Result<()> {
    let marker=crate::publication::packed::tags::marker(path)?;
    ensure!(matches!(marker.symlink_metadata(),Err(e) if e.kind()==io::ErrorKind::NotFound),
        "미확정 태그 작업이 있습니다. 중단된 작업을 먼저 확인하세요.");
    Ok(())
}

impl Scan {
    pub fn count(&self)->usize {self.rows.len()}

    pub fn preview(self:&Arc<Self>,input:Input,backup:bool,p:&Job)->Result<Plan> {
        let input=input.checked()?;
        ensure!(matches!(input,Input::Add{..})==self.add,"검사한 작업 모드가 다릅니다.");
        if let Input::Remove(keys)=&input {
            for (i,selected) in keys.iter().enumerate() {
                ensure!(self.labels[i].iter().filter(|tag|selected.contains(&tag.text)).count()==selected.len(),
                    "이전에 검사한 선택 항목입니다. 다시 선택하세요.");
            }
        }
        let (mut numbers,skipped)=if matches!(input,Input::Add{auto:true,..}) {
            selection::numbers(self.rows.iter().map(|r|(r.path.as_path(),&r.fields)))
        } else {(Vec::new(),0)};
        let mut plan=Preview{scan:self.clone(),edits:Vec::new(),input,backup,skipped,copies:0,growth:0,temporary:0};
        for (i,row) in self.rows.iter().enumerate() {
            ensure!(!p.stopped(),"중단");
            let edits=numbers.get_mut(i).map(std::mem::take).unwrap_or_default();
            let changes=plan.input.edits(&row.fields,edits);
            if changes.is_empty() {continue;}
            p.tag_file("변경 미리보기", &row.path, i, self.count());
            no_marker(&row.path)?;
            let mut file=disk::open(&row.path,false,false)?;
            let data=row.packet(&mut file,&changes)
                .with_context(||format!("{}의 변경 전 상태를 확인하세요.",engine::label(&row.path)))?;
            let growth=data.bytes.len() as u64;
            if backup {plan.copies+=row.stamp.size;}
            plan.growth+=growth;
            plan.temporary=plan.temporary.max(growth);
            plan.edits.push(Edit{i,changes,hash:Sha256::digest(&data.bytes).into(),growth});
        }
        Ok(Plan(Arc::new(plan)))
    }
}

impl Preview {
    pub fn len(&self)->usize {self.edits.len()}
    pub fn paths(&self)->impl Iterator<Item=&PathBuf> {
        self.edits.iter().map(|e|&self.scan.rows[e.i].path)
    }
    pub fn samples(&self)->impl Iterator<Item=(&Path,&Fields,&Fields)> {
        self.edits.iter().take(20).map(|e|{
            let row=&self.scan.rows[e.i];
            (row.path.as_path(),&row.fields,&e.changes)
        })
    }
}

#[cfg(test)]
mod tests;

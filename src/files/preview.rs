use super::{engine::{self,Change,Version},rule::Rule};
use std::{collections::{HashMap,VecDeque},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
use anyhow::{Result,ensure};

pub struct Source {
    pub path:PathBuf,
    pub old:String,
    pub version:Option<Version>,
}

impl Source {
    pub fn read(path:PathBuf)->Self {
        let old=engine::label(&path);
        let version=Version::read(&path).ok();
        Self{path,old,version}
    }

    pub fn parent(&self)->String {
        self.path.parent().map(engine::label).unwrap_or_default()
    }
}

#[derive(Copy,Clone,PartialEq,Eq,Default,Debug)]
pub enum State {
    #[default]
    Ready,
    Same,
    Conflict,
    Invalid,
    Unavailable,
}

impl State {
    pub fn text(self)->&'static str {
        match self {
            Self::Ready=>"변경",Self::Same=>"변경 없음",Self::Conflict=>"중복",
            Self::Invalid=>"사용 불가",Self::Unavailable=>"접근 불가",
        }
    }
}

#[derive(Default)]
pub struct Row {
    pub next:String,
    pub state:State,
}

#[derive(Default)]
pub struct Preview {
    pub rows:Vec<Row>,
    pub changes:Vec<Change>,
}

// Output drafts live only in the organizer. No filesystem probes or rename plan here.
pub fn draft(files:&[Source],rule:&Rule,serial:&AtomicU64,id:u64)->Result<Preview> {
    let mut data=Preview::default();
    let pattern=rule.compile()?;
    for (i,file) in files.iter().enumerate() {
        ensure!(serial.load(Ordering::Relaxed)==id,"취소");
        let next=if files.len()==1 {rule.new.clone()} else {pattern.name(&file.old,i)};
        let state=if !engine::valid(&next) {State::Invalid}
            else if next==file.old {State::Same} else {State::Ready};
        data.rows.push(Row{next,state});
    }
    Ok(data)
}

pub fn make(files:&[Source],rule:&Rule,serial:&AtomicU64,id:u64)->Result<Preview> {
    let mut data=Preview::default();
    let mut sources=HashMap::new();
    let mut targets=HashMap::new();
    let pattern=rule.compile()?;
    for (i,file) in files.iter().enumerate() {
        ensure!(serial.load(Ordering::Relaxed)==id,"취소");
        sources.insert(engine::folded(&file.path),i);
        let next=if files.len()==1 {rule.new.clone()} else {pattern.name(&file.old,i)};
        let state=if file.version.is_none() {State::Unavailable}
            else if !engine::valid(&next) || (file.version.as_ref().is_some_and(|v|!v.folder)
                && Path::new(&file.old).extension().is_some() && Path::new(&next).extension().is_none()) {State::Invalid}
            else if next==file.old {State::Same}
            else if targets.insert(engine::folded(&file.path.with_file_name(&next)),i).is_some() {State::Conflict}
            else {State::Ready};
        data.rows.push(Row{next,state});
    }
    // Only a valid moving file can vacate a name. Propagate conflicts back
    // along the chain without treating an actual permutation as a collision.
    let mut incoming=vec![Vec::<usize>::new();files.len()];
    let mut blocked=VecDeque::new();
    for (i,row) in data.rows.iter_mut().enumerate() {
        ensure!(serial.load(Ordering::Relaxed)==id,"취소");
        if row.state==State::Ready {
            let dest=files[i].path.with_file_name(&row.next);
            match dest.try_exists() {
                Ok(true) if !dest.is_symlink()=>{
                    if let Some(&other)=sources.get(&engine::folded(&dest))
                        && files[other].version.as_ref().is_some_and(|v|v.check(&dest).is_ok()) {
                        incoming[other].push(i);
                    } else {row.state=State::Conflict;}
                }
                Ok(false) if !dest.is_symlink()=>{}
                _=>row.state=State::Unavailable,
            }
        }
        if row.state!=State::Ready {blocked.push_back(i);}
    }
    while let Some(i)=blocked.pop_front() {
        for &source in &incoming[i] {
            if data.rows[source].state!=State::Ready {continue;}
            data.rows[source].state=State::Conflict;
            blocked.push_back(source);
        }
    }
    for (file,row) in files.iter().zip(&data.rows) {
        if row.state==State::Ready {
            data.changes.push(Change{from:file.path.clone(),to:file.path.with_file_name(&row.next),
                version:file.version.clone().unwrap()});
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_cascades_conflicts_and_stale_work_stops() -> Result<()> {
        let dir=tempfile::tempdir()?;
        let paths=["1.epub","2.epub","3.epub","blocked.epub"].map(|name|dir.path().join(name));
        for p in &paths {std::fs::write(p,b"sample")?;}
        let files=paths[..3].iter().cloned().map(Source::read).collect::<Vec<_>>();
        let serial=AtomicU64::new(7);
        let rule=Rule {old:"%1.epub".into(),new:"blocked.epub".into(),..Default::default()};
        assert!(make(&files,&rule,&serial,5).is_err());
        let preview=make(&files,&rule,&serial,7)?;
        assert_eq!(preview.changes.len(),0);
        assert!(preview.rows.iter().all(|r|r.state==State::Conflict));
        let rule=Rule {old:"1".into(),new:"2".into(),..rule};
        assert_eq!(make(&files,&rule,&serial,7)?.rows[0].state,State::Conflict);
        let rule=Rule {old:"1".into(),new:"파일".into(),..rule};
        assert_eq!(make(&files,&rule,&serial,7)?.changes.len(),1);
        for name in ["..","../test","CON.txt","Q:folder","a.epub ","*",""] {
            assert!(!engine::valid(name));
        }
        Ok(())
    }
}

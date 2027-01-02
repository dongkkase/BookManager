//! Selection and confirmation are separate from the worker and from recycling.
use super::*;
use crate::files::engine::{self,Version};
use std::path::Path;
use anyhow::{Result,ensure};
use serde::{Deserialize,Serialize};

#[derive(Debug,Serialize,Deserialize,Clone)]
pub struct Item {
    pub path:PathBuf,
    pub version:Version,
    // Only the Favorites context menu can request recycling a registered root.
    #[serde(default)]
    pub(crate) favorite_root: bool,
    // Set only for a disk item explicitly included in the confirmation.
    #[serde(default)]
    pub(crate) browsed: bool,
    #[cfg(unix)]
    change:(i64,i64),
}

impl Item {
    pub fn capture(path:PathBuf)->Result<Self> {
        engine::check_parent(&path)?;
        let version=Version::read(&path)?;
        #[cfg(unix)]
        let change={
            use std::os::unix::fs::MetadataExt;
            let m=path.symlink_metadata()?;
            ensure!(m.dev()==path.parent().unwrap().metadata()?.dev(),"마운트 지점은 삭제할 수 없습니다.");
            (m.ctime(),m.ctime_nsec())
        };
        Ok(Self {path,version,favorite_root:false,browsed:false,#[cfg(unix)] change})
    }

    pub fn verify(&self)->Result<()> {
        engine::check_parent(&self.path)?;
        self.version.check(&self.path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m=self.path.symlink_metadata()?;
            ensure!(self.change==(m.ctime(),m.ctime_nsec()),"선택한 항목이 변경되었습니다.");
        }
        Ok(())
    }

    pub fn permanent(&self)->Result<()> {
        self.verify()?;
        if self.version.folder {
            let mut stack=vec![self.path.clone()];
            let mut nodes=0;
            #[cfg(unix)]
            use std::os::unix::fs::MetadataExt;
            #[cfg(unix)]
            let device=self.path.metadata()?.dev();
            while let Some(folder)=stack.pop() {
                for child in std::fs::read_dir(folder)? {
                    let entry=child?;
                    let path=entry.path();
                    let m=path.symlink_metadata()?;
                    ensure!(m.is_file() || m.is_dir(),"하위 링크나 특수 파일이 있습니다.");
                    #[cfg(unix)]
                    ensure!(m.dev()==device,"다른 볼륨을 포함하는 폴더입니다.");
                    #[cfg(windows)]
                    {
                        use std::os::windows::fs::MetadataExt;
                        ensure!(m.file_attributes() & 0x400==0,"하위 경로에 연결 지점이 있습니다.");
                    }
                    if m.is_dir() {stack.push(path);}
                    nodes+=1;
                    ensure!(nodes<=1_000_000,"하위 항목이 너무 많습니다.");
                }
            }
            self.verify()?;
            std::fs::remove_dir_all(&self.path)?;
        } else {
            std::fs::remove_file(&self.path)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Removed {
    paths:HashSet<PathBuf>,
    folders:HashSet<PathBuf>,
}

impl Removed {
    pub fn new(items:&[Item])->Self {
        let mut result=Self::default();
        for entry in items {
            let list=if entry.version.folder {&mut result.folders} else {&mut result.paths};
            list.insert(snapshot::key(&entry.path));
        }
        result
    }

    pub fn includes(&self,p:&Path)->bool {
        let key=snapshot::key(p);
        self.paths.contains(&key) || (!self.folders.is_empty() && key.ancestors().any(|d|self.folders.contains(d)))
    }
}

#[derive(Clone,Copy,PartialEq,Eq,Default)]
pub enum Action {
    #[default]
    Trash,
    Permanent,
    Reconcile,
    Report,
}

#[derive(Default,Clone)]
pub struct Batch {
    pub action:Action,
    pub items:Vec<Item>,
    pub failures:Vec<String>,
    pub errors:Vec<String>,
    pub count:usize,
    pub skipped:usize,
    pub selection:Option<usize>,
    pub folder_context: bool,
}

impl Batch {
    pub fn prepare(paths:Vec<PathBuf>,progress:&work::Progress)->Result<Self> {
        let mut batch=Self::default();
        ensure!(!paths.is_empty() && paths.len()<=250_000,"선택한 파일 수를 확인하세요.");
        let mut seen=HashSet::new();
        let total=paths.len();
        for (i,path) in paths.into_iter().enumerate() {
            ensure!(!progress.stopped(),"중단");
            let name=engine::label(&path);
            progress.mark("삭제 대상 확인",&name,i,total);
            if !seen.insert(snapshot::key(&path)) {continue;}
            match Item::capture(path) {
                Ok(item)=>batch.items.push(item),
                Err(error)=>batch.errors.push(format!("{name} · {error}")),
            }
        }
        let all=Removed::new(&batch.items);
        batch.items.retain(|item|!item.path.parent().is_some_and(|parent|all.includes(parent)));
        if batch.items.is_empty() {batch.action=Action::Report;}
        Ok(batch)
    }

    pub fn process(&mut self,progress:&work::Progress,mut trash:impl FnMut(&Item)->Result<()>)->Vec<Item> {
        let mut done=Vec::new();
        let items=std::mem::take(&mut self.items);
        self.failures.clear();
        let total=items.len();
        for (i,item) in items.into_iter().enumerate() {
            if progress.stopped() {self.skipped+=total-i;break;}
            let name=engine::label(&item.path);
            if self.action==Action::Reconcile {
                match item.path.try_exists() {
                    Ok(false) if !item.path.is_symlink() && item.path.parent().is_some_and(Path::is_dir)=>done.push(item),
                    _=>self.skipped+=1,
                }
                continue;
            }
            let permanent=self.action==Action::Permanent;
            progress.mark(if permanent {"영구 삭제"} else {"휴지통으로 이동"},&name,i,total);
            if let Err(e)=item.verify() {self.errors.push(format!("{name} · {e}"));continue;}
            let result=if permanent {item.permanent()} else {trash(&item)};
            match result.and_then(|()|{
                ensure!(!item.path.try_exists()? && !item.path.is_symlink(),"원래 위치에 항목이 남아 있습니다.");
                Ok(())
            }) {
                Ok(())=>done.push(item),
                Err(error) if !permanent && !item.favorite_root && item.verify().is_ok()=>{
                    self.failures.push(error.to_string());
                    self.items.push(item);
                }
                Err(error)=>self.errors.push(format!("{name} · {error}")),
            }
        }
        self.count+=done.len();
        self.action=if self.items.is_empty() {Action::Report} else {Action::Permanent};
        done
    }
}

//! Check one directory off the UI thread. A read-only visit never turns an
//! unplugged drive or a failed read into a deletion in either application.
use super::*;
use unicode_normalization::UnicodeNormalization;
use std::{fs,io,path::Path,sync::{Arc,atomic::{AtomicBool,Ordering}}};

const LIMIT:usize=8;
type FileSet=HashMap<String,(u64,i64)>;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Check {Current,Changed,Unavailable}

#[derive(Default)]
pub(super) struct History {
    generation:usize,
    pending:HashMap<usize,Arc<AtomicBool>>,
    latest:VecDeque<(usize,Instant,Check)>,
}

impl Drop for History {
    fn drop(&mut self) {
        for job in self.pending.values() {job.store(true,Ordering::Relaxed);}
    }
}

impl History {
    fn finish(&mut self,id:usize,result:Check) {
        self.pending.remove(&id);
        self.latest.retain(|v|v.0!=id);
        self.latest.push_front((id,Instant::now(),result));
        self.latest.truncate(LIMIT);
    }

    fn state(&self,id:usize)->Option<Check> {
        self.latest.iter().find(|v|v.0==id && v.1.elapsed()<Duration::from_secs(45)).map(|v|v.2)
    }

    fn request(&mut self,id:usize)->Option<Arc<AtomicBool>> {
        if self.state(id).is_some() || self.pending.contains_key(&id) {return None;}
        if self.pending.len()>=2 {
            for (_,job) in self.pending.drain() {job.store(true,Ordering::Relaxed);}
        }
        let job=Arc::new(AtomicBool::new(false));
        self.pending.insert(id,job.clone());
        Some(job)
    }
}

fn contents(folder:&Path,mut files:FileSet,mut dirs:HashSet<String>,stop:&AtomicBool)->io::Result<Check> {
    if !folder.symlink_metadata()?.is_dir() {return Ok(Check::Unavailable);}
    for item in fs::read_dir(folder)? {
        if stop.load(Ordering::Relaxed) {return Err(io::ErrorKind::Interrupted.into());}
        let item=item?;
        let name=item.file_name();
        if name.as_encoded_bytes().starts_with(b".") {continue;}
        let name=name.to_string_lossy().nfd().collect::<String>();
        let kind=item.file_type()?;
        if kind.is_dir() {
            if !dirs.remove(&name) {return Ok(Check::Changed);}
        } else if kind.is_file() && shared::scan::supported(&item.path()) {
            let Some((size,ms))=files.remove(&name) else {return Ok(Check::Changed);};
            let stat=item.metadata()?;
            let seconds=stat.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0,|d|d.as_secs() as i64);
            if stat.len()!=size || seconds!=ms {return Ok(Check::Changed);}
        }
    }
    Ok(if files.is_empty() && dirs.is_empty() {Check::Current} else {Check::Changed})
}

impl Desk {
    pub fn check_location(&mut self,cx:&mut Context<Self>) {
        if self.lib.shared.is_none() || self.pending || self.work_busy() || self.automated {return;}
        let Route::Folder(id)=self.browser.route else {return;};
        if self.lib.folders[id].transient {return;}
        let generation=self.generation;
        if self.registry.history.generation!=generation {
            self.registry.history=History::default();
            self.registry.history.generation=generation;
        }
        let Some(cancel)=self.registry.history.request(id) else {return;};
        let dir=&self.lib.folders[id];
        let path=dir.path.clone();
        let children=dir.children.iter().filter_map(|&i|Some(self.lib.folders[i].path.file_name()?.to_string_lossy().nfd().collect())).collect();
        let mut known=Vec::with_capacity(dir.direct.len());
        for &i in &dir.direct {
            let book=&self.lib.books[i];
            if let Some(name)=book.file.as_ref().and_then(|f|f.file_name()) {
                known.push((name.to_owned(),book.size,book.modified_ms / 1000));
            }
        }
        let token=cancel.clone();
        let task=cx.background_spawn(async move {
            let items=known.into_iter().filter_map(|(name,size,time)|{
                if !shared::scan::supported(Path::new(&name)) {return None;}
                Some((name.to_string_lossy().nfd().collect(),(size,time)))
            }).collect();
            contents(&path,items,children,&token).unwrap_or(Check::Unavailable)
        });
        cx.spawn(async move|view,cx|{
            let result=task.await;
            let _=view.update(cx,|s,cx|{
                if s.generation!=generation || cancel.load(Ordering::Relaxed) {return;}
                s.registry.history.finish(id,result);
                if s.browser.route==Route::Folder(id) {cx.notify();}
            });
        }).detach();
    }

    pub fn changed_folder(&self)->Option<(usize,&'static str)> {
        let Route::Folder(id)=self.browser.route else {return None;};
        if self.registry.history.generation!=self.generation {return None;}
        let label=match self.registry.history.state(id)? {
            Check::Current=>return None,Check::Changed=>"변경 감지",Check::Unavailable=>"연결 확인",
        };
        let root=*self.lib.roots.iter().find(|&&r|self.lib.under(id,r))?;
        Some((root,label))
    }
}

#[cfg(test)]
mod tests {
    use super::{Check,History,contents,FileSet,HashSet};
    #[test]
    fn separate_folders_delayed_replies_capacity_and_uncached_changes()->anyhow::Result<()> {
        let mut history=History::default();
        let first=history.request(0).unwrap();
        assert!(history.request(0).is_none());
        history.request(1).unwrap();
        history.request(2).unwrap();
        assert!(first.load(std::sync::atomic::Ordering::Relaxed));
        for i in 0..10 {history.finish(i,if i==9 {Check::Current} else {Check::Changed});}
        assert!(history.request(0).is_some());
        assert!(history.request(1).is_some());
        assert_eq!(history.state(9),Some(Check::Current));
        assert_eq!(history.state(8),Some(Check::Changed));
        let tmp=tempfile::tempdir()?;
        let check=||contents(tmp.path(),FileSet::new(),HashSet::new(),&Default::default());
        std::fs::write(tmp.path().join(".hidden.pdf"),b"")?;
        assert_eq!(check()?,Check::Current);
        std::fs::write(tmp.path().join("소설.txt"),b"x")?;
        assert_eq!(check()?,Check::Changed);
        Ok(())
    }
}

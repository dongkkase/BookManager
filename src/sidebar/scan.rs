//! Read one level only. Never walk a mounted drive recursively on expansion.
use std::{collections::{HashMap,VecDeque},fs,io,path::{Path,PathBuf},sync::{Arc,atomic::{AtomicBool,Ordering}},time::Instant};
use async_channel::Sender;

const PARALLEL:usize=4;

#[derive(Debug)]
pub(super) struct Child {
    pub path:PathBuf,
    pub file:Option<(u64,i64)>,
}

#[derive(Debug)]
pub(super) enum Event {
    Batch(Vec<Child>),
    Complete(usize),
    Failed(io::ErrorKind),
}

#[derive(Clone)]
pub(super) struct Job {
    pub id:usize,
    pub files:bool,
    stop:Arc<AtomicBool>,
}

impl Job {
    pub fn stopped(&self)->bool {self.stop.load(Ordering::Acquire)}
}

#[derive(Default)]
pub(super) struct Queue {
    waiting:VecDeque<(usize,bool)>,
    running:HashMap<usize,Job>,
    #[cfg(feature = "visual-checks")]
    held: Option<usize>,
}

impl Drop for Queue {
    fn drop(&mut self) {
        for job in self.running.values() {job.stop.store(true,Ordering::Release);}
    }
}

impl Queue {
    pub fn pending(&self)->bool {
        #[cfg(feature = "visual-checks")]
        if let Some(held) = self.held {
            return !self.running.is_empty() || self.waiting.iter().any(|&(id, _)| id != held);
        }
        !self.waiting.is_empty() || !self.running.is_empty()
    }

    // Exercise the queued scan before the first batch, independent of disk speed.
    #[cfg(feature = "visual-checks")]
    pub fn hold_for_check(&mut self, id: usize) {
        assert!(!self.pending() && self.held.is_none());
        self.request(id, true);
        self.held = Some(id);
    }

    pub fn busy(&self,id:usize)->bool {
        self.waiting.iter().any(|v|v.0==id) || self.running.get(&id).is_some_and(|v|!v.stopped())
    }

    pub fn request(&mut self,id:usize,files:bool) {
        if let Some(job)=self.running.get(&id).filter(|v|!v.stopped()) {
            if job.files || !files {return;}
            job.stop.store(true,Ordering::Release);
        }
        if let Some(entry)=self.waiting.iter_mut().find(|v|v.0==id) {
            entry.1|=files;
        } else if files {self.waiting.push_front((id,true));}
        else {self.waiting.push_back((id,false));}
    }

    pub fn start(&mut self)->Option<Job> {
        if self.running.len()>=PARALLEL {return None;}
        let index=self.waiting.iter().position(|v|!self.running.contains_key(&v.0))?;
        let (id,files)=self.waiting.remove(index)?;
        #[cfg(feature = "visual-checks")]
        if self.held == Some(id) { self.held = None; }
        let job=Job{id,files,stop:Arc::new(AtomicBool::new(false))};
        self.running.insert(id,job.clone());
        Some(job)
    }

    pub fn cancel(&mut self,id:usize) {
        #[cfg(feature = "visual-checks")]
        if self.held == Some(id) { self.held = None; }
        self.waiting.retain(|v|v.0!=id);
        if let Some(job)=self.running.get(&id) {job.stop.store(true,Ordering::Release);}
    }

    pub fn current(&self,job:&Job)->bool {
        self.running.get(&job.id).is_some_and(|v|Arc::ptr_eq(&v.stop,&job.stop))
    }

    pub fn finish(&mut self,job:&Job) {
        if self.current(job) {self.running.remove(&job.id);}
    }
}

fn entry(dir:fs::DirEntry,files:bool)->io::Result<Option<Child>> {
    let kind=dir.file_type()?;
    if kind.is_symlink() || kind.is_dir() && dir.file_name().as_encoded_bytes().starts_with(b".") {
        return Ok(None);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if dir.metadata()?.file_attributes() & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT!=0 {
            return Ok(None);
        }
    }
    let path=dir.path();
    if kind.is_dir() {return Ok(Some(Child{path,file:None}));}
    if !files || !kind.is_file() || !path.extension().and_then(|v|v.to_str())
        .is_some_and(|v|crate::library::EXTENSIONS.contains(&v.to_ascii_lowercase().as_str())) {
        return Ok(None);
    }
    let meta=dir.metadata()?;
    let modified = crate::library::file_millis(meta.modified());
    Ok(Some(Child{path,file:Some((meta.len(),modified))}))
}

pub(super) fn read(path:&Path,job:&Job,send:Sender<Event>) {
    if job.stopped() {return;}
    let items=match fs::read_dir(path) {
        Ok(v)=>v,
        Err(e)=>{let _=send.send_blocking(Event::Failed(e.kind()));return;}
    };
    let mut batch=Vec::new();
    let mut skipped=0;
    let mut last=Instant::now();
    let mut threshold=64;
    for result in items {
        if job.stopped() || send.is_closed() {return;}
        match result.and_then(|dir|entry(dir,job.files)) {
            Ok(Some(row))=>batch.push(row),
            Ok(None)=>{},
            Err(_)=>skipped+=1,
        }
        if !batch.is_empty() && (batch.len()>=threshold || last.elapsed().as_millis()>=150) {
            if send.send_blocking(Event::Batch(std::mem::take(&mut batch))).is_err() {return;}
            threshold=(threshold*2).min(2048);
            last=Instant::now();
        }
    }
    if !job.stopped() {
        if !batch.is_empty() && send.send_blocking(Event::Batch(batch)).is_err() {return;}
        let _=send.send_blocking(Event::Complete(skipped));
    }
}

#[cfg(test)]
mod tests {
    use super::{Event,Queue,read};
    use std::{fs,io};

    #[test]
    fn reader_caps_active_requests_coalesces_and_rejects_stale_jobs() {
        let mut queue=Queue::default();
        for id in 0..8 {queue.request(id,false);queue.request(id,false);}
        assert_eq!(queue.waiting.len(),8);
        let jobs=(0..4).map(|_|queue.start().unwrap()).collect::<Vec<_>>();
        assert!(queue.start().is_none());
        queue.cancel(0);
        assert!(jobs[0].stopped());
        queue.request(0,true);
        assert!(queue.start().is_none());
        queue.finish(&jobs[0]);
        let new=queue.start().unwrap();
        assert!(new.files && queue.busy(0) && queue.current(&new));
        queue.finish(&jobs[0]);
        assert!(!queue.current(&jobs[0]) && queue.current(&new));
        queue.request(1,true);
        assert!(jobs[1].stopped());
        queue.cancel(7);
        assert!(!queue.busy(7));
        drop(queue);
        assert!(new.stopped());
    }

    #[test]
    fn one_level_scan_distinguishes_empty_missing_hidden_links_and_streams_files() {
        let temp=tempfile::tempdir().unwrap();
        let home=temp.path();
        let scan=|files:bool,name:&str| {
            let (tx,rx)=async_channel::unbounded();
            let mut queue=Queue::default();
            queue.request(0,files);
            read(&home.join(name),&queue.start().unwrap(),tx);
            let mut out=vec![];
            while let Ok(event)=rx.try_recv() {out.push(event);}
            out
        };
        assert!(matches!(scan(true,"").as_slice(),[Event::Complete(0)]));
        assert!(matches!(scan(false,"absent").as_slice(),[Event::Failed(io::ErrorKind::NotFound)]));
        fs::create_dir(home.join("책")).unwrap();
        fs::create_dir(home.join(".cache")).unwrap();
        for name in ["책/inside.txt",".숨김.pdf","memo.ini"] {fs::write(home.join(name),"글").unwrap();}
        #[cfg(unix)]
        std::os::unix::fs::symlink(home,home.join("cycle")).unwrap();
        for i in 0..130 {fs::write(home.join(format!("{i}.TXT")),"글").unwrap();}
        let dirs=scan(false,"");
        assert!(matches!(&dirs[0],Event::Batch(rows) if rows.len()==1 && rows[0].file.is_none()));
        let all=scan(true,"");
        assert!(all.len()>=3 && matches!(all.last(),Some(Event::Complete(0))));
        let files=all.iter().filter_map(|e|if let Event::Batch(v)=e {Some(v)} else {None})
            .flatten().filter(|v|v.file.is_some_and(|f|f.0==3)).count();
        assert_eq!(files,131);
        assert!(all.iter().any(|e| matches!(e, Event::Batch(rows)
            if rows.iter().any(|child| child.path == home.join(".숨김.pdf") && child.file.is_some()))));
    }
}

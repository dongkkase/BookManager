//! Process-wide byte budget and scheduling for comic reader documents.
//! A worker that already owns an open archive performs the read. Joining
//! callers wait outside the UI thread and share even non-cacheable results.
use super::*;
use std::{
    collections::HashMap,
    fs::Metadata,
    path::PathBuf,
    sync::{Condvar,Mutex,MutexGuard,OnceLock},
    time::Duration,
};

type Bytes=Arc<Vec<u8>>;
type Output=std::result::Result<Bytes,String>;

#[derive(Clone,Copy,PartialEq,Eq,Ord,PartialOrd)]
pub enum Priority { Visible, Preview, Thumbnail }

#[derive(Clone,PartialEq,Eq,Hash)]
struct Revision {
    size:u64,
    modified:Option<SystemTime>,
    created:Option<SystemTime>,
    #[cfg(unix)]
    identity:(u64,u64,i64,i64),
}

impl Revision {
    fn new(meta:&Metadata)->Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self{
            size:meta.len(),modified:meta.modified().ok(),created:meta.created().ok(),
            #[cfg(unix)]
            identity:(meta.dev(),meta.ino(),meta.ctime(),meta.ctime_nsec()),
        }
    }
}

#[derive(Clone,PartialEq,Eq,Hash)]
struct Edition {
    path:PathBuf,
    revision:Revision,
    #[cfg(windows)]
    id:Option<(u64,u64)>,
}

#[cfg(windows)]
fn file_id(file:&File)->Option<(u64,u64)> {
    let info=winapi_util::file::information(file).ok()?;
    Some((info.volume_serial_number(),info.file_index()))
}

struct Job {
    id:u64,
    edition:Arc<Edition>,
    page:Option<usize>,
    subscribers:Vec<(u64,Priority)>,
    running:bool,
    draining:bool,
    output:Option<Output>,
}

#[derive(Default)]
struct State {
    next:u64,
    active:HashMap<Arc<Edition>,usize>,
    jobs:Vec<Job>,
    recent:VecDeque<(Arc<Edition>,usize,Bytes)>,
    used:usize,
}

impl State {
    fn ticket(&mut self,edition:&Arc<Edition>,page:Option<usize>,priority:Priority)->(u64,u64) {
        self.next=self.next.wrapping_add(1);
        let subscriber=self.next;
        if page.is_some() && let Some(job)=self.jobs.iter_mut().find(|job|
            job.page==page && &job.edition==edition && !job.draining) {
            job.subscribers.push((subscriber,priority));
            return (job.id,subscriber);
        }
        self.jobs.push(Job{id:subscriber,edition:edition.clone(),page,subscribers:vec![(subscriber,priority)],
            running:false,draining:false,output:None});
        (subscriber,subscriber)
    }

    fn first(&self)->Option<u64> {
        if self.jobs.iter().filter(|j|j.running).count()>=2 {return None;}
        self.jobs.iter().filter(|j|!j.running && j.output.is_none() &&
            !self.jobs.iter().any(|r|r.running && r.edition.path==j.edition.path))
            .min_by_key(|j|j.subscribers.iter().map(|s|s.1).min()).map(|j|j.id)
    }

    fn leave(&mut self,id:u64,subscriber:u64) {
        if let Some(ix)=self.jobs.iter().position(|j|j.id==id) {
            let job=&mut self.jobs[ix];
            job.subscribers.retain(|s|s.0!=subscriber);
            if !job.running && job.subscribers.is_empty() {self.jobs.remove(ix);}
        }
    }

    fn keep(&mut self,edition:Arc<Edition>,index:usize,bytes:Bytes,budget:usize) {
        if bytes.len()>budget {return;}
        while self.recent.len()>=12 || self.used+bytes.len()>budget {
            if let Some((_,_,data))=self.recent.pop_back() {self.used-=data.len();}
            else {break;}
        }
        self.used+=bytes.len();
        self.recent.push_front((edition,index,bytes));
    }
}

struct Pool {
    state:Mutex<State>,
    wake:Condvar,
    budget:usize,
}

impl Pool {
    fn new(budget:usize)->Arc<Self> {
        Arc::new(Self{state:Mutex::default(),wake:Condvar::new(),budget})
    }

    fn lock(&self)->MutexGuard<'_,State> {
        self.state.lock().unwrap_or_else(|e|e.into_inner())
    }

    fn open(self:&Arc<Self>,edition:Edition)->Arc<Lease> {
        let edition=Arc::new(edition);
        *self.lock().active.entry(edition.clone()).or_default()+=1;
        Arc::new(Lease{edition,pool:self.clone()})
    }
}

pub(super) struct Lease {
    edition:Arc<Edition>,
    pool:Arc<Pool>,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state=self.pool.lock();
        if let Some(count)=state.active.get_mut(&self.edition) {
            *count-=1;
            if *count!=0 {return;}
        }
        state.active.remove(&self.edition);
        state.recent.retain(|(book,_,_)|book!=&self.edition);
        state.used=state.recent.iter().map(|(_,_,b)|b.len()).sum();
    }
}

enum Turn {Cached(Bytes),Read(Permit),Cancelled}

pub(super) struct Permit {
    lease:Arc<Lease>,
    id:u64,
    subscriber:u64,
    released:bool,
}

impl Permit {
    fn alone(&self)->bool {
        let mut state=self.lease.pool.lock();
        let Some(job)=state.jobs.iter_mut().find(|job|job.id==self.id) else {return true;};
        if job.subscribers.len()==1 {job.draining=true;}
        job.draining
    }

    fn release(&mut self,result:Output,cache:bool) {
        self.released=true;
        let pool=&self.lease.pool;
        let mut state=pool.lock();
        let Some(job)=state.jobs.iter_mut().find(|j|j.id==self.id && j.running) else {return;};
        job.running=false;
        job.output=Some(result.clone());
        if let Some(page)=job.page && let Ok(bytes)=result && !job.draining && cache {
            state.keep(self.lease.edition.clone(),page,bytes,pool.budget);
        }
        state.leave(self.id,self.subscriber);
        pool.wake.notify_all();
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        // Keep an occupied slot until the archive read has actually returned,
        // including unwinding a decoder error.
        if !self.released {self.release(Err("압축 읽기가 중단됐습니다.".into()),false);}
    }
}

static SHARED:OnceLock<Arc<Pool>>=OnceLock::new();

#[cfg(feature="visual-checks")]
pub fn check_usage()->[usize;6] {
    let Some(pool)=SHARED.get() else {return [0;6];};
    let state=pool.lock();
    [state.active.values().sum(),state.jobs.len(),state.jobs.iter().filter(|j|j.running).count(),
        state.jobs.iter().map(|j|j.subscribers.len()).sum(),state.recent.len(),state.used]
}

impl Lease {
    pub fn new(path:&Path,info:&Metadata,_file:&File)->Result<Arc<Self>> {
        let actual=path.canonicalize().or_else(|_|crate::book_file::locate(path).and_then(|(p,_)|p.canonicalize()))?;
        Ok(SHARED.get_or_init(||Pool::new(BYTE_BUDGET)).open(Edition{
            path:actual,revision:Revision::new(info),#[cfg(windows)] id:file_id(_file),
        }))
    }

    pub fn check(&self,file:&File)->Result<()> {
        #[cfg(windows)]
        if let Some(id)=self.edition.id {
            ensure!(file_id(&File::open(&self.edition.path)?)==Some(id),"압축 파일이 교체됐습니다. 다시 열어 주세요.");
        }
        let revision=&self.edition.revision;
        ensure!(Revision::new(&file.metadata()?)==*revision && self.edition.path.metadata().is_ok_and(|m|
            Revision::new(&m)==*revision),"압축 파일이 변경됐습니다. 다시 열어 주세요.");
        Ok(())
    }

    fn begin(self:&Arc<Self>,page:Option<usize>,priority:Priority,stop:&dyn Fn()->bool)->Result<Turn> {
        if stop() {return Ok(Turn::Cancelled);}
        let mut state=self.pool.lock();
        if let Some(page)=page && let Some(i)=state.recent.iter().position(|(book,n,_)|
            *n==page && book==&self.edition) {
            let entry=state.recent.remove(i).unwrap();
            let bytes=entry.2.clone();
            state.recent.push_front(entry);
            return Ok(Turn::Cached(bytes));
        }
        let (id,subscriber)=state.ticket(&self.edition,page,priority);
        self.pool.wake.notify_all();
        loop {
            let job=state.jobs.iter().find(|job|job.id==id).context("대기 중인 만화 요청이 없습니다.")?;
            if let Some(result)=job.output.clone() {
                state.leave(id,subscriber);
                return result.map(Turn::Cached).map_err(anyhow::Error::msg);
            }
            if state.first()==Some(id) {
                state.jobs.iter_mut().find(|job|job.id==id).unwrap().running=true;
                self.pool.wake.notify_all();
                return Ok(Turn::Read(Permit{lease:self.clone(),id,subscriber,released:false}));
            }
            let (guard,_)=self.pool.wake.wait_timeout(state,Duration::from_millis(16))
                .unwrap_or_else(|e|e.into_inner());
            drop(guard);
            let cancel=stop();
            state=self.pool.lock();
            if cancel {
                state.leave(id,subscriber);
                self.pool.wake.notify_all();
                return Ok(Turn::Cancelled);
            }
        }
    }

    pub fn directory(self:&Arc<Self>,priority:Priority,stop:&dyn Fn()->bool)->Result<Permit> {
        match self.begin(None,priority,stop)? {
            Turn::Read(permit)=>Ok(permit),
            _=>anyhow::bail!("압축 목록 읽기가 중단됐습니다."),
        }
    }

    pub fn read(self:&Arc<Self>,page:usize,priority:Priority,stop:&dyn Fn()->bool,
        pull:impl FnOnce(&dyn Fn()->bool)->Result<Vec<u8>>)->Result<Option<Bytes>> {
        let result=match self.begin(Some(page),priority,stop)? {
            Turn::Cancelled=>return Ok(None),
            Turn::Cached(hit)=>Ok(hit),
            Turn::Read(mut permit)=>{
                let result=pull(&||stop() && permit.alone()).map(|mut bytes|{
                    if bytes.capacity()>bytes.len() {bytes.shrink_to_fit();}
                    Arc::new(bytes)
                });
                let cache= !stop() || !permit.alone();
                permit.release(result.as_ref().map(Arc::clone).map_err(|e|e.to_string()),cache);
                result
            }
        };
        if stop() {Ok(None)}else{result.map(Some)}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::{atomic::{AtomicBool,Ordering},mpsc},thread,time::Instant};
    use Priority::*;

    fn book(pool:&Arc<Pool>,path:&str)->Arc<Lease> {
        let revision=Revision{size:1,modified:None,created:None,#[cfg(unix)] identity:(0,0,0,0)};
        pool.open(Edition{path:PathBuf::from(path),revision,#[cfg(windows)] id:None})
    }

    fn wait_for(pool:&Pool,f:impl Fn(&State)->bool) {
        let start=Instant::now();
        loop {
            if f(&pool.lock()) {return;}
            assert!(start.elapsed()<Duration::from_secs(4),"queue did not reach test barrier");
            thread::yield_now();
        }
    }

    #[test]
    fn budget_is_shared_and_cleared_on_last_close() {
        let pool=Pool::new(15);
        let a=book(&pool,"A");
        let twin=book(&pool,"A");
        let b=book(&pool,"B");
        let bytes=a.read(0,Visible,&||false,|_|Ok(vec![1;6])).unwrap().unwrap();
        let duplicate=twin.read(0,Preview,&||false,|_|panic!("duplicate read")).unwrap().unwrap();
        assert!(Arc::ptr_eq(&bytes,&duplicate));
        for i in 1..25 {b.read(i,Thumbnail,&||false,|_|Ok(vec![2])).unwrap();}
        assert_eq!(pool.lock().recent.len(),12);
        assert_eq!(pool.lock().used,12);
        b.read(25,Visible,&||false,|_|Ok(vec![3;16])).unwrap();
        assert_eq!(pool.lock().used,12);
        a.read(0,Visible,&||false,|_|Ok(vec![4;6])).unwrap();
        assert_eq!(pool.lock().used,15);
        drop(a);
        assert_eq!(twin.read(0,Visible,&||false,|_|unreachable!()).unwrap().unwrap()[0],4);
        drop(b);
        assert_eq!(pool.lock().used,6);
        drop(twin);
        let state=pool.lock();
        assert!(state.recent.is_empty() && state.active.is_empty() && state.jobs.is_empty());
        assert_eq!(state.used,0);
        assert_eq!(bytes[0],1);
    }

    #[test]
    fn one_cancelled_reader_does_not_abort_the_other_even_above_budget() {
        let pool=Pool::new(2);
        let original=book(&pool,"A");
        let second=book(&pool,"A");
        let cancelled=Arc::new(AtomicBool::new(false));
        let flag=cancelled.clone();
        let (tx,rx)=mpsc::channel();
        let lead=thread::spawn(move||original.read(5,Preview,&||flag.load(Ordering::SeqCst),|stop|{
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(!stop());
            Ok(vec![42;4])
        }).unwrap());
        wait_for(&pool,|s|s.jobs.len()==1 && s.jobs[0].running);
        let join=thread::spawn(move||second.read(5,Visible,&||false,|_|panic!("duplicate read")).unwrap());
        wait_for(&pool,|s|s.jobs[0].subscribers.len()==2);
        cancelled.store(true,Ordering::SeqCst);
        tx.send(()).unwrap();
        assert!(lead.join().unwrap().is_none());
        assert_eq!(join.join().unwrap().as_deref(),Some(&vec![42;4]));
        assert!(pool.lock().jobs.is_empty());
        assert!(pool.lock().recent.is_empty());
    }

    #[test]
    fn priority_is_recomputed_for_subscribers_and_parallelism_is_bounded() {
        let pool=Pool::new(100);
        let a=book(&pool,"A");
        let b=book(&pool,"B");
        let c=book(&pool,"C");
        let a_dir=a.directory(Visible,&||false).unwrap();
        let b_dir=b.directory(Visible,&||false).unwrap();
        let mut state=pool.lock();
        let (a1,_)=state.ticket(&a.edition,Some(1),Visible);
        let (c1,_)=state.ticket(&c.edition,Some(1),Preview);
        let (c2,_)=state.ticket(&c.edition,Some(2),Thumbnail);
        let (duplicate,observer)=state.ticket(&c.edition,Some(2),Visible);
        assert_eq!(c2,duplicate);
        assert_eq!(state.first(),None);
        drop(state);
        drop(b_dir);
        let mut state=pool.lock();
        assert_eq!(state.first(),Some(c2));
        state.leave(c2,observer);
        assert_eq!(state.first(),Some(c1));
        drop(state);
        drop(a_dir);
        assert_eq!(pool.lock().first(),Some(a1));
    }

    #[test]
    fn queued_and_active_cancellation_leave_no_cache_or_slot() {
        let pool=Pool::new(12);
        let a=book(&pool,"A");
        let directory=a.directory(Visible,&||false).unwrap();
        let other=a.clone();
        let cancelled=Arc::new(AtomicBool::new(false));
        let flag=cancelled.clone();
        let pending=thread::spawn(move||other.read(0,Thumbnail,&||flag.load(Ordering::SeqCst),|_|unreachable!()).unwrap());
        wait_for(&pool,|s|s.jobs.len()==2);
        cancelled.store(true,Ordering::SeqCst);
        assert!(pending.join().unwrap().is_none());
        assert_eq!(pool.lock().jobs.len(),1);
        drop(directory);
        cancelled.store(false,Ordering::SeqCst);
        assert!(a.read(3,Visible,&||cancelled.load(Ordering::SeqCst),|stop|{
            cancelled.store(true,Ordering::SeqCst);
            assert!(stop());
            Ok(vec![1])
        }).unwrap().is_none());
        assert!(pool.lock().jobs.is_empty());
        assert!(pool.lock().recent.is_empty());
        assert!(a.read(3,Visible,&||false,|_|anyhow::bail!("failed")).is_err());
        assert!(pool.lock().jobs.is_empty());
    }

    #[test]
    fn replaced_archive_cannot_reuse_an_open_documents_cached_bytes() {
        fn archive(value:u8)->Vec<u8> {
            use std::io::Write;
            let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));
            zip.start_file("page.png",zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)).unwrap();
            zip.write_all(&[value;8]).unwrap();
            zip.finish().unwrap().into_inner()
        }
        let root=tempfile::tempdir().unwrap();
        let input=root.path().join("test.cbz");
        let old=root.path().join("old.cbz");
        std::fs::write(&input,archive(9)).unwrap();
        let mut first=Document::open(&input).unwrap();
        let mut second=Document::open(&input).unwrap();
        let bytes=first.page_bytes(0).unwrap();
        assert!(Arc::ptr_eq(&bytes,&second.page_bytes(0).unwrap()));
        std::fs::rename(&input,old).unwrap();
        std::fs::write(&input,archive(2)).unwrap();
        assert!(first.page_bytes(0).is_err());
        assert_eq!(Document::open(&input).unwrap().page_bytes(0).unwrap()[0],2);
    }
}

//! The exclusive marker uses the same filename as legacy2. A pending journal
//! only authorizes a byte-for-byte prefix check of the one recorded append.
use super::*;
use crate::publication::packed::tags::marker;
use serde::{Serialize,Deserialize};
use std::io::{Read,Write};
use uuid::Uuid;

const STOP:&str="미확정 작업의 기록과 파일이 일치하지 않습니다. 백업과 작업 기록을 확인하세요.";

#[derive(Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Header {
    version:u32,
    method:String,
    id:String,
    source_path:PathBuf,
    marker_path:PathBuf,
    journal_path:PathBuf,
    backup_path:Option<PathBuf>,
    stamp:Stamp,
    previous:Identity,
    original:Fingerprint,
    result:Fingerprint,
    append:[u8;32],
    fields:Vec<String>,
}

impl Header {
    fn build(dir:&Path,item:&Item,edit:&Edit,result:&Fingerprint,backup:bool)->Result<Self> {
        let id=Uuid::new_v4().to_string();
        let path=&item.path;
        Ok(Self{version:3,method:"append".into(),journal_path:dir.join(format!("{id}.jsonl")),
            backup_path:if backup {Some(copy_path(path,&id)?)} else {None},
            id,source_path:path.clone(),stamp:item.stamp.clone(),previous:item.identity.clone(),marker_path:marker(path)?,
            original:item.before.clone(),result:result.clone(),append:edit.hash,
            fields:edit.changes.keys().map(|k|k.to_string()).collect()})
    }

    fn archived_path(&self) -> Result<PathBuf> {
        let file = self.journal_path.file_name().context(STOP)?;
        Ok(self.journal_path.parent().context(STOP)?.join("history").join(file))
    }

    fn verify(&self,log:&Path)->Result<()> {
        let path=&self.source_path;
        ensure!(self.version==3 && self.method=="append" && uuid(&self.id) && path.is_absolute()
            && path.components().all(|c|c!=std::path::Component::ParentDir)
            && extension(path)=="cbz" && log==self.journal_path
            && log.file_stem().and_then(|v|v.to_str())==Some(&self.id)
            && self.marker_path==marker(path)? && self.original.size==self.stamp.size
            && self.result.size>self.original.size && self.result.size-self.original.size<=67<<20
            && self.result.size<=crate::publication::packed::tags::LIMIT
            && (self.backup_path.is_none() || self.backup_path==Some(copy_path(path,&self.id)?))
            && !self.fields.is_empty() && self.fields.len()<=5
            && self.fields.iter().all(|s|LABELS.contains(&s.as_str()) || NUMBERS.contains(&s.as_str())),STOP);
        Ok(())
    }

    fn temp(&self)->PathBuf {
        self.journal_path.with_file_name(format!(".bookmanager-tags-{}",self.id))
    }

    fn bytes(&self)->Result<Vec<u8>> {
        let stored=serde_json::to_vec(self)?;
        ensure!(stored.len()<=32768,"경로가 너무 깁니다.");
        Ok(stored)
    }
}

fn uuid(id:&str)->bool {Uuid::parse_str(id).is_ok_and(|v|v.to_string()==id)}

fn copy_path(path:&Path,id:&str)->Result<PathBuf> {
    Ok(path.parent().context(STOP)?.join("bak").join(format!("tag-cleanup-{id}")).join(path.file_name().context(STOP)?))
}

#[derive(Clone)]
pub(crate) struct Pending {
    pub id:String,
    pub path:PathBuf,
    pub log:PathBuf,
    pub backup:Option<PathBuf>,
}

pub(super) struct Journal {
    head:Header,
    state:String,
    started:bool,
}

fn read_checked(path:&Path,limit:u64)->Result<Vec<u8>> {
    let mut f=disk::open(path,false,false)?;
    let before=Stamp::read(path,&f)?;
    ensure!(before.size<=limit,STOP);
    let mut data=Vec::with_capacity(before.size as usize);
    Read::by_ref(&mut f).take(limit+1).read_to_end(&mut data)?;
    before.check(path,&f)?;
    ensure!(before.size==data.len() as u64,STOP);
    Ok(data)
}

impl Journal {
    fn load(log:&Path)->Result<Self> {
        let data=read_checked(log,512<<10)?;
        let mut lines=data.split(|&v|v==b'\n');
        let head:Header=serde_json::from_slice(lines.next().context(STOP)?).context(STOP)?;
        head.verify(log)?;
        let mut state=String::new();
        let mut started=false;
        let mut ended=false;
        for line in lines.filter(|s|!s.is_empty()) {
            let v:Value=serde_json::from_slice(line).context(STOP)?;
            let name=v["stage"].as_str().context(STOP)?;
            ensure!(!ended && matches!(name,"created"|"prepared"|"backup-verified"|"append-started"|"verified"|
                "rollback-started"|"completed"|"aborted"|"resolved"),STOP);
            started|=name=="append-started";
            ended=matches!(name,"completed"|"aborted"|"resolved");
            state=name.to_owned();
        }
        Ok(Self{head,state,started})
    }

    fn terminal(&self)->bool {matches!(self.state.as_str(),"completed"|"aborted"|"resolved")}

    fn record(&mut self,stage:&str)->Result<()> {
        ensure!(!self.terminal(),STOP);
        let log=&self.head.journal_path;
        let mut f=disk::open(log,false,true)?;
        Stamp::read(log,&f)?;
        writeln!(f,"{}",json!({"stage":stage,"at":chrono::Utc::now().to_rfc3339()}))?;
        f.sync_all()?;
        self.state=stage.to_owned();
        self.started|=stage=="append-started";
        Ok(())
    }

    fn owner(&self)->Result<()> {
        ensure!(read_checked(&self.head.marker_path,32768)?==self.head.bytes()?,STOP);
        Ok(())
    }

    fn release(&self)->Result<()> {
        self.owner()?;
        fs::remove_file(&self.head.marker_path)?;
        disk::sync(self.head.source_path.parent().context(STOP)?)
    }

    fn finish(&mut self,stage:&str)->Result<()> {
        self.record(stage)?;
        self.release()?;
        self.archive()
    }

    // Retain completed records while keeping the startup queue small.
    fn archive(&self)->Result<()> {
        ensure!(self.terminal(),STOP);
        let h=&self.head;
        if h.marker_path.try_exists()? {
            let data=read_checked(&h.marker_path,32768)?;
            if data==h.bytes()? {self.release()?;}
            else {ensure!(self.state=="aborted",STOP);}
        }
        let temp=h.temp();
        if temp.try_exists()? {
            ensure!(temp.symlink_metadata()?.is_dir(),STOP);
            engine::check_parent(&temp.join("append.bin"))?;
            let bytes=temp.join("append.bin");
            if bytes.try_exists()? {
                ensure!(bytes.symlink_metadata()?.is_file(),STOP);
                fs::remove_file(bytes)?;
            }
            fs::remove_dir(&temp)?;
        }
        let log=&h.journal_path;
        let dir=log.parent().context(STOP)?;
        let history=dir.join("history");
        disk::directory(&history,false)?;
        engine::move_exclusive(log, &h.archived_path()?)?;
        disk::sync(&history)?;
        disk::sync(dir)
    }

    pub(super) fn begin(dir:&Path,item:&Item,edit:&Edit,packet:&Packet,backup:bool)->Result<Self> {
        let head=Header::build(dir,item,edit,&packet.result,backup)?;
        head.verify(&head.journal_path)?;
        let header=head.bytes()?;
        let mut file=disk::create(&head.journal_path)?;
        file.write_all(&header)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        disk::sync(dir)?;
        let mut j=Journal{head,state:String::new(),started:false};
        j.record("created")?;
        let mut lock=match disk::create(&j.head.marker_path) {
            Ok(file)=>file,
            Err(e)=>{
                if j.record("aborted").is_ok() {let _=j.archive();}
                return Err(e.context("중복 작업이나 기록 경로의 권한을 확인하세요."));
            }
        };
        lock.write_all(&header)?;
        lock.sync_all()?;
        drop(lock);
        disk::sync(item.path.parent().context(STOP)?)?;
        j.owner()?;
        Ok(j)
    }

    fn pending(&self)->Pending {
        Pending{id:self.head.id.clone(),path:self.head.source_path.clone(),log:self.head.journal_path.clone(),
            backup:self.head.backup_path.clone()}
    }
}

fn list(dir:&Path)->Result<Vec<Pending>> {
    let mut items=Vec::new();
    for entry in dir.read_dir()? {
        let path=entry?.path();
        if path.extension().is_none_or(|s|s!="jsonl") {continue;}
        let journal=Journal::load(&path).context("태그 작업 기록을 읽을 수 없습니다. 기록 폴더를 확인하세요.")?;
        if journal.terminal() {journal.archive()?;} else {items.push(journal.pending());}
    }
    Ok(items)
}

pub(crate) fn location(root:&Path)->PathBuf {root.join("comic-tag-cleanup-recovery")}

pub(super) fn lock(root:&Path)->Result<(File,PathBuf)> {
    profile::ensure_private(root)?;
    let lock=profile::open_private(&root.join(".changes-lock"))?;
    lock.try_lock().context("다른 창의 파일 작업이 끝난 뒤 다시 시도하세요.")?;
    let dir=location(root);
    disk::directory(&dir,false)?;
    profile::ensure_private(&dir)?;
    Ok((lock,dir))
}

pub(crate) fn pending(root:&Path)->Result<Vec<Pending>> {
    let (_lock,dir)=lock(root)?;
    list(&dir)
}

pub(super) fn queue(root:&Path)->Result<(File,PathBuf)> {
    let (lock,dir)=lock(root)?;
    ensure!(list(&dir)?.is_empty(),"중단된 태그 작업을 먼저 확인하고 다시 시도하세요.");
    Ok((lock,dir))
}

mod writing;
mod recovery;

pub(super) struct Outcome {
    pub journal: PathBuf,
    pub path:PathBuf,
    pub stamp:Identity,
    pub previous:Identity,
    pub fields:Fields,
    pub changes:Fields,
    pub before:Fields,
    pub backup:Option<PathBuf>,
    pub appended:bool,
}

impl Journal {
    fn check_source(&self,full:bool,p:&Job)->Result<(File,Stamp,Book)> {
        let h=&self.head;
        let path=&h.source_path;
        let mut file=disk::open(path,false,false)?;
        let stamp=Stamp::read(path,&file)?;
        ensure!(stamp.id==h.stamp.id && (h.original.size..=h.result.size).contains(&stamp.size),STOP);
        let original=Book::read(&mut file,h.original.size)?;
        ensure!(original.before==h.original,STOP);
        if full {original.verify_all(&mut file,&||p.stopped())?;}
        stamp.check(path,&file)?;
        Ok((file,stamp,original))
    }

    fn check_backup(&self,full:bool,p:&Job)->Result<()> {
        let Some(path)=&self.head.backup_path else {return Ok(());};
        let mut file=disk::open(path,false,false)?;
        let stamp=Stamp::read(path,&file)?;
        let backup=Book::read(&mut file,stamp.size)?;
        ensure!(backup.before==self.head.original,"백업의 목록이나 XML이 원본과 다릅니다.");
        if full {backup.verify_all(&mut file,&||p.stopped())?;}
        stamp.check(path,&file)
    }

    fn payload(&self)->Result<Vec<u8>> {
        let h=&self.head;
        let growth=h.result.size-h.original.size;
        let bytes=read_checked(&h.temp().join("append.bin"),growth)?;
        let hash:[u8;32]=Sha256::digest(&bytes).into();
        ensure!(bytes.len() as u64==growth && hash==h.append,STOP);
        Ok(bytes)
    }

    fn outcome(&self,check_all:bool,p:&Job)->Result<Outcome> {
        let h=&self.head;
        let (mut file,stat,original)=self.check_source(check_all,p)?;
        let appended=stat.size==h.result.size;
        let mut changes=Fields::new();
        let fields=if appended {
            let new=Book::read(&mut file,stat.size)?;
            ensure!(new.before==h.result && new.exists,"추가 저장 결과가 예상한 ZIP 목록·XML과 다릅니다.");
            for key in LABELS.into_iter().chain(NUMBERS) {
                if h.fields.iter().any(|v|v==key) {changes.insert(key,get(&new.fields,key).to_owned());}
            }
            new.fields
        } else {
            ensure!(stat.size==h.original.size,STOP);
            original.fields.clone()
        };
        let stamp=identity(&h.source_path)?.context(STOP)?;
        stat.check(&h.source_path,&file)?;
        Ok(Outcome{path:h.source_path.clone(),journal:h.archived_path()?,stamp,previous:h.previous.clone(),fields,changes,before:original.fields,appended,
            backup:h.backup_path.clone().filter(|f|f.is_file())})
    }
}

pub(super) fn recover(root:&Path,id:&str,path:&Path,p:&Job)->Result<Outcome> {
    ensure!(uuid(id),"작업 ID를 확인하세요.");
    let (_guard,dir)=lock(root)?;
    let mut journal=Journal::load(&dir.join(format!("{id}.jsonl")))?;
    ensure!(!journal.terminal() && journal.head.id==id && journal.head.source_path==path,STOP);
    journal.resolve(p)
}

pub(super) use writing::space;

#[cfg(test)]
mod tests;

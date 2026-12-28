//! Native working folders use the original v2 manifest. Older working folders
//! are read-only inputs. Publishing a manifest is the last step of a checkpoint.
use super::*;
use crate::{profile,import::{identity,Identity}};
use std::{fs,io::Read,sync::Weak};
mod persist;
const LIMIT:usize=DOCUMENT+16384+CHAPTERS*48;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Origin {Native,Legacy}

#[derive(Clone,Debug)]
pub(crate) struct Record {
    pub origin:Origin,
    pub id:String,
    pub title:String,
    pub author:String,
    pub updated_at:String,
    pub count:usize,
    pub saved_path:Option<PathBuf>,
    stamp:Identity,
}

#[derive(Clone)]
pub(crate) struct Store {
    pub(super) root:PathBuf,
    pub(super) legacy:Option<PathBuf>,
}

#[derive(Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
struct Header {
    recovery_version:Option<u8>,
    #[serde(default)]
    chapter_files:Vec<String>,
    project:Project,
    saved_path:Option<PathBuf>,
    saved_hash:Option<String>,
    #[serde(default="unsaved")]
    saved_revision:i64,
    updated_at:String,
}

fn unsaved()->i64 {-1}

#[derive(Clone)]
struct Cached {
    chapter:Weak<Chapter>,
    nodes:usize,
    file:String,
    stamp:Identity,
}

#[derive(Clone,Default)]
struct Cache {
    header:Option<Identity>,
    files:HashMap<String,Cached>,
    assets:HashMap<String,(Weak<[u8]>,Identity)>,
}

#[derive(Clone)]
pub(crate) struct Recovery {
    pub id:String,
    pub book:Book,
    pub saved_path:Option<PathBuf>,
    pub saved_hash:Option<String>,
    pub saved_revision:i64,
    pub recorded:Option<u64>,
    cache:Cache,
}

fn session_id(s:&str)->bool {
    s.strip_prefix("s_").is_some_and(|v|v.len()==36 && Uuid::parse_str(v).is_ok())
}
fn chapter_file(s:&str)->bool {
    s.strip_suffix(".json").is_some_and(|v|v.len()==36 && Uuid::parse_str(v).is_ok())
}

pub(super) fn read(path:&Path,limit:usize)->Result<(Vec<u8>,Identity)> {
    let version=identity(path)?.context("프로젝트 자료를 찾을 수 없습니다.")?;
    ensure!(version.size<=limit as u64 && !path.is_symlink(),"자료가 너무 크거나 연결된 파일입니다.");
    let mut bytes=Vec::with_capacity(version.size as usize);
    fs::File::open(path)?.take(version.size+1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==version.size && identity(path)?.as_ref()==Some(&version),"파일이 변경됐습니다.");
    Ok((bytes,version))
}

fn header(directory:&Path)->Result<(Header,Identity)> {
    ensure!(directory.is_dir() && !directory.is_symlink(),"복구 폴더를 확인하세요.");
    let (data,stamp)=read(&directory.join("recovery.json"),LIMIT)?;
    let head:Header=serde_json::from_slice(&data)?;
    ensure!(head.project.is_supported(),"복구 프로젝트의 버전이 다릅니다.");
    let n=match head.recovery_version {
        Some(2)=>{
            let mut seen=HashSet::new();
            ensure!(head.project.chapters.is_empty() && head.chapter_files.iter().all(|s|chapter_file(s) && seen.insert(s)),
                "장 파일 이름을 확인하세요.");
            head.chapter_files.len()
        }
        None if head.chapter_files.is_empty()=>head.project.chapters.len(),
        _=>bail!("지원하지 않는 자동 복구 버전입니다."),
    };
    ensure!((1..=CHAPTERS).contains(&n),"저장된 장 수가 올바르지 않습니다.");
    ensure!(head.saved_path.as_deref().is_none_or(|p|p.is_absolute() && crate::publication::extension(p)=="bmepub")
        && head.saved_hash.as_deref().is_none_or(|h|h.len()==64 && h.bytes().all(|b|b.is_ascii_hexdigit())),"저장한 파일 위치를 확인하세요.");
    Ok((head,stamp))
}

impl Recovery {
    pub fn new(book:Book)->Self {
        Self{id:uid("s"),book,saved_path:None,saved_hash:None,saved_revision:-1,recorded:None,cache:Cache::default()}
    }
    pub fn opened(path:&Path,stop:&impl Fn()->bool)->Result<Self> {
        let (book,hash)=Book::open(path,stop)?;
        let mut work=Self::new(book);
        work.saved(path.to_path_buf(),hash);
        Ok(work)
    }
    pub fn saved(&mut self,path:PathBuf,hash:String) {
        self.saved_path=Some(path);
        self.saved_hash=Some(hash);
        self.saved_revision=self.book.project.revision as i64;
        self.recorded=None;
    }
    pub fn dirty(&self)->bool {self.saved_revision!=self.book.project.revision as i64}
    pub fn pending(&self)->bool {self.recorded!=Some(self.book.project.revision)}
    pub fn accept_checkpoint(&mut self,new:Self) {
        if self.id!=new.id {return;}
        self.cache=new.cache;
        // An explicit Save As may finish while the old checkpoint is on disk.
        self.recorded=if self.saved_hash==new.saved_hash && self.saved_path==new.saved_path &&
            self.saved_revision==new.saved_revision {new.recorded} else {None};
    }
}

impl Store {
    pub fn new(import:bool)->Self {
        let root=profile::root().join("epub-editor");
        let legacy=if import {profile::annotation_source().and_then(|path|Some(path.parent()?.parent()?.join("epub-editor")))} else {None};
        Self{root,legacy}
    }

    #[cfg(test)]
    pub fn sandbox(root:&Path,legacy:Option<PathBuf>)->Self {Self{root:root.join("epub-editor"),legacy}}

    fn directory(&self,record:&Record)->Result<PathBuf> {
        ensure!(session_id(&record.id),"복구 작업의 ID가 올바르지 않습니다.");
        let base=match record.origin {
            Origin::Native=>&self.root,
            Origin::Legacy=>self.legacy.as_ref().context("기존 복구 폴더를 확인하세요.")?,
        };
        ensure!(!base.is_symlink(),"복구 폴더가 링크입니다.");
        Ok(base.join(&record.id))
    }

    fn lock(&self)->Result<fs::File> {
        profile::ensure_private(&self.root)?;
        let file=profile::open_private(&self.root.join(".recovery-lock"))?;
        file.try_lock().context("다른 창이 복구 기록을 변경하고 있습니다.")?;
        Ok(file)
    }

    pub fn list(&self)->Result<(Vec<Record>,usize)> {
        let mut list=vec![];
        let mut bad=0;
        let mut seen=HashSet::new();
        for (origin,base) in [(Origin::Native,Some(&self.root)),(Origin::Legacy,self.legacy.as_ref())] {
            let Some(base)=base else {continue;};
            if !base.try_exists()? {continue;}
            ensure!(!base.is_symlink(),"복구 작업 폴더가 링크입니다.");
            for item in fs::read_dir(base)? {
                let item=item?;
                let name=item.file_name().to_string_lossy().to_string();
                if !session_id(&name) || seen.contains(&name) || !item.file_type()?.is_dir() {continue;}
                if origin==Origin::Legacy && self.root.join(format!("hide-{name}")).is_file() {continue;}
                let Ok((head,stamp))=header(&item.path()) else {bad+=1;continue;};
                seen.insert(name.clone());
                list.push(Record{origin,id:name,title:head.project.meta("title").to_owned(),author:head.project.meta("author").to_owned(),
                    updated_at:head.updated_at,count:head.chapter_files.len().max(head.project.chapters.len()),saved_path:head.saved_path,stamp});
            }
        }
        list.sort_by(|a,b|b.updated_at.cmp(&a.updated_at).then_with(||a.id.cmp(&b.id)));
        list.truncate(20);
        Ok((list,bad))
    }

    pub fn resume(&self,record:&Record,stop:&impl Fn()->bool)->Result<Recovery> {
        let directory=self.directory(record)?;
        let (head,stamp)=header(&directory)?;
        ensure!(stamp==record.stamp,"복구 기록이 바뀌었습니다. 목록을 새로 고치세요.");
        let mut project=head.project;
        let mut total=stamp.size as usize;
        let mut cache=Cache::default();
        let chapters=directory.join("chapters");
        ensure!(!chapters.is_symlink(),"장 폴더가 링크입니다.");
        for file in head.chapter_files {
            check(stop)?;
            let (data,version)=read(&chapters.join(&file),LIMIT.saturating_sub(total))?;
            total+=data.len();
            let chapter=Arc::new(serde_json::from_slice::<Chapter>(&data).context("저장된 장을 읽을 수 없습니다.")?);
            if record.origin==Origin::Native {
                let cached=Cached{chapter:Arc::downgrade(&chapter),nodes:chapter.validate()?,file,stamp:version};
                cache.files.insert(chapter.id.clone(),cached);
            }
            project.chapters.push(chapter);
        }
        project.validate()?;
        let assets=directory.join("assets");
        ensure!(!assets.is_symlink(),"자료 폴더가 링크입니다.");
        let mut resources=HashMap::new();
        for item in &project.assets {
            check(stop)?;
            let (bytes,version)=read(&assets.join(item.filename()),item.size)?;
            item.verify(&bytes)?;
            let bytes:Arc<[u8]>=bytes.into();
            if record.origin==Origin::Native {cache.assets.insert(item.id.clone(),(Arc::downgrade(&bytes),version));}
            resources.insert(item.id.clone(),bytes);
        }
        check(stop)?;
        ensure!(identity(&directory.join("recovery.json"))?==Some(stamp.clone()),"불러오는 동안 복구 기록이 변경됐습니다.");
        let native=record.origin==Origin::Native;
        if native {cache.header=Some(stamp);}
        let recorded=native.then_some(project.revision);
        Ok(Recovery{id:record.id.clone(),book:Book{project,resources},saved_path:head.saved_path,saved_hash:head.saved_hash,
            saved_revision:head.saved_revision,recorded,cache})
    }

    pub fn duplicate(&self, record: &Record, locale: &str, stop: &impl Fn() -> bool) -> Result<String> {
        let mut book=self.resume(record,stop)?.book;
        let (entries,_)=self.list()?;
        let (untitled, copy) = match locale {
            "en" => ("Untitled book", "Copy"),
            "ja" => ("無題の本", "コピー"),
            _ => ("제목 없는 책", "복사본"),
        };
        let original = book.project.meta("title").trim();
        let base = if original.is_empty() { untitled } else { original };
        let names: HashSet<_> = entries.iter().map(|r| r.title.as_str()).collect();
        let mut n = 1;
        let title = loop {
            let suffix = if n == 1 { format!(" ({copy})") } else { format!(" ({copy} {n})") };
            let prefix = structure::limited(base, 2000 - suffix.encode_utf16().count());
            let next = format!("{prefix}{suffix}");
            if !names.contains(next.as_str()) { break next; }
            n += 1;
        };
        book.project.id=uid("p");
        book.project.metadata["title"]=json!(title);
        book.project.metadata["identifier"]=json!(format!("urn:uuid:{}",Uuid::new_v4()));
        book.project.revision=0;
        let mut working=Recovery::new(book);
        self.persist(&mut working,stop)?;
        Ok(working.id)
    }

    pub fn remove(&self,record:&Record)->Result<()> {
        let _lock=self.lock()?;
        let path=self.directory(record)?;
        ensure!(!path.is_symlink() && identity(&path.join("recovery.json"))?.as_ref()==Some(&record.stamp),
            "복구 기록이 달라졌습니다. 목록을 새로 고치세요.");
        let legacy=self.legacy.as_ref().is_some_and(|base|base.join(&record.id).is_dir());
        if legacy {profile::publish(&self.root.join(format!("hide-{}",record.id)),b"1")?;}
        if record.origin==Origin::Native {
            let trash=self.root.join(uid(".remove"));
            fs::rename(&path,&trash)?;
            if let Err(e)=fs::remove_dir_all(&trash) {
                if !path.exists() {let _=fs::rename(&trash,&path);}
                return Err(e.into());
            }
        }
        Ok(())
    }
}

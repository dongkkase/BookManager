//! Explicit library indexing. A completed directory walk updates the legacy
//! target index, while absent books keep their catalog and reading records.
use super::*;
use crate::work::Progress;
use std::{collections::{BTreeMap,HashMap,HashSet},time::Instant};

mod disk;
mod extract;
mod folder;
pub(super) mod registry;
use disk::{Entry,Walk,millis};
pub(crate) use disk::supported;
pub(crate) use registry::{Registration,Status};

#[derive(Debug)]
pub(crate) enum Scope {
    Library{root:PathBuf,priority:Option<PathBuf>,metadata:bool,force:bool},
    Folder{root:PathBuf,dir:PathBuf,recursive:bool},
    Books(Vec<PathBuf>),
    // Only explicit "Update files" selections can be outside registered roots.
    Previews(Vec<PathBuf>),
}

#[derive(Default,Debug)]
pub(crate) struct Report {
    pub total:usize,
    pub processed:usize,
    pub covers:usize,
    pub failed:usize,
    pub added:usize,
    pub updated:usize,
    pub removed:usize,
    pub hidden:usize,
}

struct Stage<'a> {
    link:&'a Shared,
    progress:&'a Progress,
    db:&'a Connection,
    root:Option<String>,
    last:String,
    heartbeat:Instant,
}

fn heartbeat(stamp: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(stamp).ok().map(|v| v.timestamp_millis())
}

// Use the same two-minute window as legacy2's folderLibraryStatus.js, including
// the boundary. The sidebar and the write guard must agree about a live scan.
fn live(checked: Option<i64>, now: i64) -> bool {
    checked.is_some_and(|last| now.saturating_sub(last) <= 120_000)
}

impl Stage<'_> {
    // Sample cached covers while comparing the index, after discovery. Opening
    // books for this animation would double the work on a first scan.
    fn sample(&self, index: usize, entry: &Entry, known: Option<&str>) {
        if index >= 32 && !index.is_multiple_of(32) { return; }
        if !self.progress.needs_library_sample() { return; }
        let cached;
        let name = match known {
            Some(name) => Some(name),
            None => {
                cached = self.db.query_row(
                    "SELECT coalesce(nullif(cover_override_path,''),thumb_path) FROM files
                     WHERE path IN (?1,?2) ORDER BY path=?1 DESC LIMIT 1",
                    params![entry.path, entry.path.nfc().collect::<String>()], |r| r.get::<_, String>(0),
                ).ok();
                cached.as_deref()
            }
        };
        // As in the shelf snapshot, a relocated library may have a basename or
        // the old absolute path. Never open a path outside the current cache.
        let folder = self.link.0.source.join("thumbnails");
        let path = name.and_then(|s| Path::new(s).file_name())
            .filter(|_| !folder.is_symlink()).map(|file| folder.join(file));
        self.progress.cached_preview(Path::new(&entry.path), path.as_deref());
    }

    fn check_idle(&self,path:&str)->Result<()> {
        let mut q=self.db.prepare("SELECT status,last_checked_at FROM library_scan_state WHERE library_path IN (?1,?2)")?;
        let mut rows=q.query(params![path,path.nfc().collect::<String>()])?;
        while let Some(row)=rows.next()? {
            if row.get_ref(0)?.as_str().ok() == Some("scanning") {
                let checked = heartbeat(row.get_ref(1)?.as_str().unwrap_or_default());
                ensure!(!live(checked, chrono::Utc::now().timestamp_millis()),
                    "다른 창에서 이 라이브러리를 갱신 중입니다.");
            }
        }
        Ok(())
    }

    fn start(&mut self,path:&str,reason:&str)->Result<()> {
        self.check_idle(path)?;
        self.db.execute("INSERT INTO library_scan_state(library_path,status,last_checked_at,last_error,scan_reason)
            VALUES(?1,'scanning',?2,'',?3) ON CONFLICT(library_path) DO UPDATE SET
            status='scanning',last_checked_at=?2,last_error='',scan_reason=?3",params![path,self.last,reason])?;
        self.root=Some(path.to_owned());
        Ok(())
    }

    fn tick(&mut self)->Result<()> {
        ensure!(!self.progress.stopped(),"작업을 중단했습니다.");
        if self.heartbeat.elapsed()>=Duration::from_secs(5) && let Some(path)=&self.root {
            let stamp=now();
            ensure!(self.db.execute("UPDATE library_scan_state SET last_checked_at=?3 WHERE library_path=?1 AND last_checked_at=?2 AND status='scanning'",
                params![path,self.last,stamp])?==1,"다른 앱에서 이 서재를 갱신했습니다.");
            self.last=stamp;
            self.heartbeat=Instant::now();
        }
        Ok(())
    }

    fn failed(&self) {
        if let Some(path)=&self.root {
            let (status,message)=if self.progress.stopped() {("cancelled","")} else {("error","서재와 도서 파일을 확인하고 다시 시도하세요.")};
            let _=self.db.execute("UPDATE library_scan_state SET status=?3,last_error=?4,last_checked_at=?5
                WHERE library_path=?1 AND last_checked_at=?2 AND status='scanning'",params![path,self.last,status,message,now()]);
        }
    }
}

fn index(db:&Connection,root:&str)->Result<HashMap<String,(String,u64,f64)>> {
    let mut values=HashMap::new();
    let mut q=db.prepare("SELECT full_path,coalesce(size,0),coalesce(mtime,0) FROM dup_target_index WHERE target_folder IN (?1,?2)
        ORDER BY target_folder=?1")?;
    let mut rows=q.query(params![root,root.nfc().collect::<String>()])?;
    while let Some(row)=rows.next()? {
        let original=row.get_ref(0)?.as_str()?;
        let file=key(Path::new(original))?;
        if !Path::new(&file).starts_with(root) {continue;}
        values.insert(file,(original.to_owned(),row.get::<_,f64>(1)? as u64,row.get(2)?));
    }
    Ok(values)
}

#[derive(Clone, Copy, PartialEq)]
enum Input { Index, Registered, Preview }

fn previous(roots:&[PathBuf],targets:Vec<PathBuf>,report:&mut Report,stage:&mut Stage,input:Input)->Result<Vec<Entry>> {
    let strict = input != Input::Index;
    let mut files=Vec::new();
    let mut seen=HashSet::new();
    let mut checked=HashSet::new();
    for (i,path) in targets.iter().enumerate() {
        if i.is_multiple_of(64) {
            stage.tick()?;
            stage.progress.mark("기존 색인과 대조",&path.file_name().unwrap_or_default().to_string_lossy(),i,targets.len());
        }
        let path=PathBuf::from(key(path)?);
        if input == Input::Preview {
            ensure!(supported(&path), "일반 도서 파일을 선택하세요.");
            ensure!(!path.starts_with(&stage.link.0.source) && !path.starts_with(&stage.link.0.backup),
                "서재 데이터 폴더를 확인하세요.");
        } else {
            ensure!(roots.iter().any(|r|path.starts_with(r)),"등록된 라이브러리의 도서를 선택하세요.");
        }
        let parent=path.parent().context("도서 위치를 확인하세요.")?;
        if !checked.contains(parent) {
            let mut safe=true;
            for p in parent.ancestors() {
                if checked.contains(p) {break;}
                if !p.symlink_metadata().is_ok_and(|v|v.is_dir()) {safe=false;break;}
                if roots.iter().any(|r|r==p) {break;}
            }
            if !safe {
                ensure!(!strict,"선택한 도서의 폴더를 확인하세요.");
                report.failed+=1;
                continue;
            }
            checked.insert(parent.to_owned());
        }
        if seen.insert(path.clone()) {
            match Entry::read(&path) {
                Ok(entry) => {
                    if !strict { stage.sample(i, &entry, None); }
                    files.push(entry);
                }
                Err(e) if strict=>return Err(e),
                Err(_)=>report.failed+=1,
            }
        }
    }
    Ok(files)
}

fn upsert_index(db:&Connection,root:&str)->Result<()> {
    db.execute("INSERT INTO dup_target_index(full_path,target_folder,name,size,mtime)
        SELECT path,?1,name,bytes,ms FROM temp.collected WHERE true
        ON CONFLICT(full_path) DO UPDATE SET target_folder=?1,name=excluded.name,size=excluded.size,mtime=excluded.mtime
        WHERE target_folder IS NOT ?1 OR size IS NOT excluded.size OR mtime IS NOT excluded.mtime OR name IS NOT excluded.name",[root])?;
    Ok(())
}

fn prepare_index(db:&Connection,files:&[Entry],old:&mut HashMap<String,(String,u64,f64)>,report:&mut Report,stage:&mut Stage)->Result<()> {
    db.execute_batch("CREATE TEMP TABLE collected(path TEXT PRIMARY KEY,name TEXT,bytes INTEGER,ms REAL);
        CREATE TEMP TABLE spellings(path TEXT PRIMARY KEY)")?;
    let mut q=db.prepare("INSERT INTO temp.collected VALUES(?1,?2,?3,?4)")?;
    let mut spelling=db.prepare("INSERT OR IGNORE INTO temp.spellings VALUES(?1)")?;
    let batch=db.unchecked_transaction()?;
    for (i,e) in files.iter().enumerate() {
        if i.is_multiple_of(1024) {
            ensure!(!stage.progress.stopped(),"갱신을 중단했습니다.");
            stage.progress.indexing(&e.path, i, files.len());
        }
        q.execute(params![e.path,e.name(),e.size,e.modified])?;
        spelling.execute([&e.path])?;
        if cfg!(target_os="macos") && !e.path.is_ascii() {spelling.execute([e.path.nfc().collect::<String>()])?;}
        if let Some((_,bytes,ms))=old.remove(&e.path) {
            if !e.same(bytes,ms) {report.updated+=1;} else {stage.sample(i, e, None);}
        } else {report.added+=1;}
    }
    batch.commit()?;
    stage.tick()?;
    report.removed=old.len();
    Ok(())
}

// A missing index entry can be an unsupported, hidden or differently spelt
// file. Only an actual NotFound result suppresses it in the Rust projection.
fn missing_entries(db:&Connection,root:&str,stage:&mut Stage,scope:Option<&folder::Refresh>)->Result<()> {
    db.execute_batch("CREATE TEMP TABLE absent(path TEXT PRIMARY KEY,size,mtime)")?;
    let mut q=db.prepare("SELECT path,size,mtime FROM files WHERE path>=?1 AND path<?2
        AND NOT EXISTS(SELECT 1 FROM temp.spellings WHERE spellings.path=files.path)")?;
    let mut missing=db.prepare("INSERT OR IGNORE INTO temp.absent VALUES(?1,?2,?3)")?;
    let nfc=root.nfc().collect::<String>();
    let mut checked=0usize;
    for prefix in [root,&nfc] {
        let sep=std::path::MAIN_SEPARATOR;
        let base=prefix.trim_end_matches(sep);
        let mut cursor=q.query(params![format!("{base}{sep}"),format!("{base}{}",(sep as u8+1) as char)])?;
        while let Some(r)=cursor.next()? {
            checked+=1;
            let path=r.get_ref(0)?.as_str()?;
            if checked.is_multiple_of(128) {
                stage.tick()?;
                stage.progress.mark("색인에 없는 파일 대조","",checked,0);
            }
            let p=Path::new(path);
            if scope.is_some_and(|refresh|!refresh.includes(p)) {continue;}
            if key(p).is_ok_and(|s|Path::new(&s).starts_with(root))
                && p.symlink_metadata().is_err_and(|e|e.kind()==std::io::ErrorKind::NotFound) {
                missing.execute(params![path,r.get::<_,rusqlite::types::Value>(1)?,r.get::<_,rusqlite::types::Value>(2)?])?;
            }
        }
        if root==nfc {break;}
    }
    Ok(())
}

impl Shared {
    fn scan_file(&self)->Result<PathBuf> {
        Ok(self.0.backup.parent().context("서재 프로필을 확인하세요.")?.join("Scan.sqlite"))
    }

    pub(crate) fn missing(&self,db:&Connection,roots:&[PathBuf])->Result<HashSet<String>> {
        let path=self.scan_file()?;
        let mut out=HashSet::new();
        if identity(&path)?.is_none_or(|v|v.size==0) {return Ok(out);}
        let live=key(&self.0.source)?;
        let cache=open_existing(&path,false)?;
        if !paths::has(&cache,"missing","source")? {return Ok(out);}
        let mut current=db.prepare("SELECT 1 FROM files WHERE path=?1 AND size IS ?2 AND mtime IS ?3")?;
        let mut q=cache.prepare("SELECT path,size,mtime FROM missing WHERE source=?1 AND root=?2")?;
        for root in roots {
            let mut rows=q.query(params![live,key(root)?])?;
            while let Some(r)=rows.next()? {
                if current.exists(params![r.get_ref(0)?.as_str()?,r.get::<_,rusqlite::types::Value>(1)?,r.get::<_,rusqlite::types::Value>(2)?])? {out.insert(r.get(0)?);}
            }
        }
        Ok(out)
    }

    pub(crate) fn scan(&self,scope:Scope,progress:&Progress)->Result<Report> {
        ensure!(!progress.stopped(),"작업을 중단했습니다.");
        let guard=profile::open_private(&self.0.backup.parent().unwrap().join(".changes-lock"))?;
        guard.try_lock().context("다른 창의 서재 작업이 끝난 뒤 다시 시도하세요.")?;
        let roots=self.registrations()?.into_iter().map(|r|key(&r.path).map(PathBuf::from)).collect::<Result<Vec<_>>>()?;
        let db=self.connect(true)?;
        db.execute_batch("PRAGMA temp_store=FILE;")?;
        if matches!(&scope,Scope::Library{metadata:false,..}|Scope::Folder{..}) {
            let path=self.scan_file()?;
            profile::open_private(&path)?;
            ensure!(paths::attach(&db,"scan_cache",&path)?);
            db.execute_batch("CREATE TABLE IF NOT EXISTS scan_cache.missing(
                source TEXT,root TEXT,path TEXT,size,mtime,PRIMARY KEY(source,root,path)) WITHOUT ROWID")?;
        }
        let mut stage=Stage{link:self,db:&db,progress,root:None,last:now(),heartbeat:Instant::now()};
        let result=self.run_scan(scope,&roots,&mut stage);
        if result.is_err() {stage.failed();}
        result
    }

    fn run_scan(&self,scope:Scope,roots:&[PathBuf],stage:&mut Stage)->Result<Report> {
        let db=stage.db;
        let mut report=Report::default();
        let version=||db.query_row("PRAGMA main.data_version",[],|r|r.get::<_,i64>(0));
        let initial=version()?;
        let mut tree=None;
        let mut refresh=None;
        let mut signature=String::new();
        let mut optimize=false;
        let force;
        let preview = matches!(&scope, Scope::Previews(_));
        let selected = preview || matches!(&scope, Scope::Books(_));
        let files=match scope {
            Scope::Library{root,priority,metadata,force:all}=>{
                stage.progress.library_stage(metadata);
                let path=key(&root)?;
                let root=PathBuf::from(&path);
                ensure!(roots.contains(&root),"등록된 라이브러리가 변경됐습니다.");
                force=all;
                optimize=metadata;
                let reason=if metadata {"metadata"} else if force {"force"} else {"smart"};
                {
                    let tx=db.unchecked_transaction()?;
                    stage.start(&path,reason)?;
                    tx.commit()?;
                }
                ensure!(root.symlink_metadata().is_ok_and(|a|a.is_dir()),"라이브러리 폴더를 연결해 주세요.");
                let mut old=index(db,&path)?;
                let mut entries=if metadata {
                    ensure!(!old.is_empty(),"먼저 라이브러리 목록을 갱신하세요.");
                    previous(std::slice::from_ref(&root),old.into_keys().map(PathBuf::from).collect(),&mut report,stage,Input::Index)?
                } else {
                    let mut walk=Walk::collect(&root,priority.as_deref(),stage)?;
                    signature=disk::fingerprint(&walk.files);
                    prepare_index(db,&walk.files,&mut old,&mut report,stage)?;
                    missing_entries(db,&path,stage,None)?;
                    let entries=std::mem::take(&mut walk.files);
                    tree=Some(walk);
                    entries
                };
                if let Some(priority)=priority && let Ok(priority)=key(&priority) {
                    entries.sort_by_key(|f|!Path::new(&f.path).starts_with(&priority));
                }
                entries
            }
            Scope::Folder{root,dir,recursive}=>{
                force=false;
                let (update,mut walk)=folder::Refresh::prepare(roots,&root,&dir,recursive,&mut report,stage)?;
                let files=std::mem::take(&mut walk.files);
                refresh=Some(update);
                tree=Some(walk);
                files
            }
            Scope::Books(targets) | Scope::Previews(targets) => {
                ensure!(!targets.is_empty(),"갱신할 도서를 선택하세요.");
                force=true;
                let source = if preview { Input::Preview } else { Input::Registered };
                previous(roots, targets, &mut report, stage, source)?
            }
        };
        report.total=files.len();
        if tree.is_some() && refresh.is_none() { stage.progress.library_stage(true); }
        let covers=extract::prepare(db,&files,force,optimize,stage,&mut report)?;
        if let Some(walk)=&tree {walk.verify(stage)?;}
        for (i,f) in files.iter().enumerate() {
            if i.is_multiple_of(256) {
                stage.tick()?;
                stage.progress.mark("변경된 도서 확인",f.name(),i,report.total);
            }
            let current=Entry::read(Path::new(&f.path))?;
            ensure!(f.same(current.size,current.modified),"작업 중 파일이 변경되었습니다. 다시 시도하세요.");
        }
        let mut settings=self.settings()?;
        ensure!(registry::paths(&settings.value)?==roots,"등록된 폴더가 바뀌었습니다. F5로 새로고침하세요.");
        ensure!(stage.progress.finish(),"작업을 중단했습니다.");
        stage.progress.mark("서재에 저장 중","",report.total,report.total);
        let tx=Transaction::new_unchecked(db,TransactionBehavior::Immediate)?;
        ensure!(version()?==initial,"다른 앱에서 서재가 변경되었습니다. 다시 시도하세요.");
        let at=now();
        if let Some(refresh)=refresh {
            refresh.save(&tx,&key(&self.0.source)?,&at,&mut report)?;
        } else if selected && paths::has(&tx, "dup_target_index", "full_path")? {
            // A just-moved or newly listed book may not have an index entry.
            // Add only the selected paths, without rescanning their siblings.
            let mut add = tx.prepare("INSERT INTO dup_target_index(full_path,target_folder,name,size,mtime)
                SELECT ?1,?2,?3,?4,?5 WHERE NOT EXISTS
                (SELECT 1 FROM dup_target_index WHERE full_path IN (?1,?6))")?;
            let mut changed = Vec::new();
            for entry in &files {
                let path = Path::new(&entry.path);
                // A cached disk preview is not library membership.
                let Some(root) = roots.iter().filter(|r| path.starts_with(r)).max_by_key(|r| r.components().count()) else {
                    ensure!(preview, "등록된 라이브러리의 도서를 선택하세요.");
                    continue;
                };
                if add.execute(params![entry.path, key(root)?, entry.name(), entry.size, entry.modified,
                    entry.path.nfc().collect::<String>()])? > 0 {
                    changed.push(path);
                }
            }
            report.added += changed.len();
            tree::refresh(&tx, roots, &changed, "refresh")?;
        } else if let (Some(walk),Some(root))=(tree,&stage.root) {
            let nfc=root.nfc().collect::<String>();
            let dir=Path::new(root);
            let stamp=millis(&dir.symlink_metadata()?)?;
            if force {
                tx.execute("DELETE FROM dup_target_index WHERE target_folder IN (?1,?2)",params![root,nfc])?;
            } else {
                tx.execute("DELETE FROM dup_target_index WHERE target_folder IN (?1,?2)
                    AND NOT EXISTS(SELECT 1 FROM temp.collected c WHERE c.path=dup_target_index.full_path)",params![root,nfc])?;
            }
            upsert_index(&tx,root)?;
            let source=key(&self.0.source)?;
            tx.execute("DELETE FROM scan_cache.missing WHERE source=?1 AND root=?2",params![source,root])?;
            report.hidden=tx.execute("INSERT INTO scan_cache.missing SELECT ?1,?2,path,size,mtime FROM temp.absent",
                params![source,root])?;
            walk.save(&tx,dir,&at)?;
            tx.execute("UPDATE library_scan_state SET root_mtime=?2,fingerprint=?3,file_count=?4,indexed_count=?4,
                added_count=?5,updated_count=?6,removed_count=?7,last_scanned_at=?8,
                last_changed_at=CASE WHEN ?5+?6+?7>0 THEN ?8 ELSE last_changed_at END WHERE library_path=?1",
                params![root,stamp,signature,report.total,report.added,report.updated,report.removed,at])?;
            let map=&mut settings.value["index_last_mtimes"];
            if map.is_null() {*map=serde_json::json!({});}
            let map=map.as_object_mut().context("서재 색인 설정을 확인하세요.")?;
            map.remove(&nfc);
            map.insert(root.clone(),Value::String(signature));
        }
        if let Some(root)=&stage.root {
            ensure!(tx.execute("UPDATE library_scan_state SET status='ready',last_checked_at=?2,last_error=''
                WHERE library_path=?1 AND last_checked_at=?3 AND status='scanning'",params![root,at,stage.last])?==1,
                "갱신 요청이 변경되었습니다.");
        }
        drop(files);
        if report.processed>0 {extract::apply(&tx)?;}
        self.verify_paths()?;
        settings.commit(||Ok(tx.commit()?))?;
        covers.save();
        Ok(report)
    }
}

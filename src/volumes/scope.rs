use super::*;
use crate::{shared,snapshot};
use anyhow::{Result,ensure};
use std::{collections::HashSet,path::PathBuf,sync::atomic::{AtomicBool,Ordering},time::Duration};

#[derive(Default)]
pub struct Detection {
    token:Option<Arc<AtomicBool>>,
    serial:u64,
    announced:bool,
    pub warning:Option<&'static str>,
}

impl Drop for Detection {
    fn drop(&mut self) {
        if let Some(flag)=self.token.take() {flag.store(true,Ordering::Relaxed);}
    }
}

#[derive(Default)]
struct Sources {
    data:HashMap<PathBuf,Option<Arc<str>>>,
    skipped:usize,
}

fn stopped(flag:&AtomicBool)->bool {flag.load(Ordering::Relaxed)}

fn list(db:rusqlite::Connection,roots:&[PathBuf],manual:bool,flag:&AtomicBool)->Result<Sources> {
    let roots=roots.iter().map(|p|snapshot::key(p)).collect::<Vec<_>>();
    let mut output=Sources::default();
    let mut series=HashMap::new();
    let mut old=db.prepare("SELECT path,series FROM files WHERE path GLOB '*[0-9]*'")?;
    let mut rows=old.query([])?;
    while let Some(r)=rows.next()? {
        ensure!(!stopped(flag));
        let path=Path::new(r.get_ref(0)?.as_str()?);
        if !eligible(path) {continue;}
        let path=snapshot::key(path);
        if !roots.iter().any(|p|path.starts_with(p)) {continue;}
        let name=r.get_ref(1)?.as_str().unwrap_or_default().trim();
        let title=if name.is_empty(){None}else{Some(Arc::from(name))};
        if manual {
            if title.is_some() {series.insert(path,title);}
        } else {output.data.insert(path,title);}
    }
    if !manual {
        let mut other=db.prepare("SELECT full_path FROM dup_target_index WHERE full_path GLOB '*[0-9]*'")?;
        let mut rows=other.query([])?;
        while let Some(r)=rows.next()? {
            ensure!(!stopped(flag));
            let path=Path::new(r.get_ref(0)?.as_str()?);
            if !eligible(path) {continue;}
            let path=snapshot::key(path);
            if roots.iter().any(|p|path.starts_with(p)) {output.data.entry(path).or_default();}
        }
    } else {
        drop(rows);
        drop(old);
        drop(db);
        let mut todo=roots;
        let mut visited=HashSet::new();
        while let Some(path)=todo.pop() {
            ensure!(!stopped(flag));
            if !visited.insert(path.clone()) {continue;}
            if !path.symlink_metadata().is_ok_and(|m|m.is_dir()) {output.skipped+=1;continue;}
            let Ok(dir)=std::fs::read_dir(path) else {output.skipped+=1;continue;};
            for entry in dir {
                ensure!(!stopped(flag));
                let Ok(file)=entry else {output.skipped+=1;continue;};
                if file.file_name().as_encoded_bytes().starts_with(b".") {continue;}
                let Ok(kind)=file.file_type() else {output.skipped+=1;continue;};
                if kind.is_dir() {todo.push(file.path());}
                else if kind.is_file() && eligible(&file.path()) && shared::scan::supported(&file.path()) {
                    let path=snapshot::key(&file.path());
                    let title=series.remove(&path).flatten();
                    output.data.insert(path,title);
                }
                ensure!(visited.len()+todo.len()+output.data.len()<=1_000_000);
            }
        }
    }
    Ok(output)
}

fn eligible(path:&Path)->bool {
    path.is_absolute() && !path.components().any(|p|p==std::path::Component::ParentDir)
        && path.file_stem().is_some_and(|f|f.as_encoded_bytes().iter().any(u8::is_ascii_digit))
}

type Findings=(BTreeMap<usize,Gap>,HashMap<usize,PathBuf>,usize);

fn detect(source:Sources,flag:&AtomicBool)->Result<Findings> {
    let mut records=source.data.into_iter().collect::<Vec<_>>();
    records.sort_unstable_by(|a,b|a.0.cmp(&b.0));
    let mut parents=HashMap::new();
    let mut folders=Vec::new();
    let mut data=Vec::new();
    for (id,(path,series)) in records.iter().enumerate() {
        ensure!(!stopped(flag));
        let Some(dir)=path.parent() else {continue;};
        let folder=*parents.entry(dir).or_insert_with(||{
            folders.push(dir.file_name().unwrap_or_default().to_string_lossy().nfc().collect());
            folders.len()-1
        });
        let stem=path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        data.push(Input{id,folder,stem,series:series.clone()});
    }
    let result=find_interruptible(data,folders,||stopped(flag));
    ensure!(!stopped(flag));
    let paths=result.keys().map(|&id|(id,records[id].0.clone())).collect();
    Ok((result,paths,source.skipped))
}

impl Desk {
    pub fn stop_volumes(&mut self) {
        self.volumes.serial=self.volumes.serial.wrapping_add(1);
        if let Some(token)=self.volumes.token.take() {token.store(true,Ordering::Relaxed);}
        self.lib.detecting_gaps=false;
    }

    pub fn schedule_volumes(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.volumes.warning=None;
        if self.automated || !self.lib.local || self.lib.roots.is_empty() {return;}
        let generation=self.generation;
        let check=self.volumes.serial;
        cx.spawn_in(w,async move|view,cx|{
            cx.background_executor().timer(Duration::from_millis(2500)).await;
            let _=view.update_in(cx,|s,w,cx|{
                if s.volumes.serial==check && s.generation==generation && !s.work_busy() && !s.pending {
                    s.find_volumes(w,cx);
                }
            });
        }).detach();
    }

    pub fn recheck_volumes(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.detecting_gaps {
            self.stop_volumes();
            self.volumes.warning=Some("누락 검사를 중단했습니다. 다시 검사할 수 있습니다.");
            cx.notify();
        } else {self.run_volume_check(true,w,cx);}
    }

    pub fn find_volumes(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.gaps.is_none() {self.run_volume_check(false,w,cx);}
    }

    fn run_volume_check(&mut self,manual:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local || self.lib.detecting_gaps || self.work_busy() {return;}
        self.lib.detecting_gaps=true;
        self.volumes.warning=None;
        let flag=Arc::new(AtomicBool::new(false));
        self.volumes.token=Some(flag.clone());
        let link=self.lib.shared.clone();
        let roots=self.lib.connections();
        let fallback=link.is_none().then(||(inputs(&self.lib),self.lib.folders.iter().map(|f| f.name.clone()).collect()));
        let reader=flag.clone();
        let task=cx.background_spawn(async move {
            if let Some((files,folders))=fallback {
                return Ok((find_interruptible(files,folders,||stopped(&reader)),HashMap::new(),0));
            }
            detect(list(link.unwrap().read()?,&roots,manual,&reader)?,&reader)
        });
        cx.spawn_in(w,async move|desk,cx|{
            let result=task.await;
            let _=desk.update_in(cx,|s,_,cx|{
                if !s.volumes.token.as_ref().is_some_and(|job|Arc::ptr_eq(&flag,job)) {return;}
                s.volumes.token=None;
                s.lib.detecting_gaps=false;
                let Ok((found,paths,skipped))=result else {
                    let warning="누락 권수를 확인하지 못했습니다. 폴더 연결 후 다시 검사하세요.";
                    s.volumes.warning=Some(warning);
                    s.message(warning,cx);
                    return;
                };
                let mut mapped=BTreeMap::new();
                for (index,gap) in found {
                    let id=if let Some(path)=paths.get(&index) {
                        let Some(id)=s.lib.recent_file(path).or_else(||s.lib.outside_book(path)) else {continue;};
                        id
                    } else {index};
                    mapped.insert(id,gap);
                }
                let count=mapped.len();
                s.lib.gaps=Some(mapped);
                if s.browser.route==Route::Missing {
                    s.browser.update_stats(&s.lib);
                    if s.browser.entries.is_empty() {s.grid_scroll=gpui::UniformListScrollHandle::new();}
                }
                if skipped>0 {
                    s.volumes.warning=Some("일부 폴더에 접근하지 못했습니다. 다시 검사하세요.");
                    s.message(crate::interface::translated!("누락 {}개 시리즈 · 연결되지 않은 항목 {}개", count, skipped),cx);
                } else if manual || (count>0 && !s.volumes.announced && s.menu==crate::Menu::None && !s.work_busy()) {
                    s.volumes.announced=true;
                    s.message(if count==0 {"누락된 권·화가 없습니다.".into()} else {crate::interface::translated!("누락된 권·화가 있는 시리즈 {}개를 찾았습니다.", count)},cx);
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_catalog_with_index_and_honors_disk_cancellation()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let root=tmp.path().canonicalize()?;
        let db=tmp.path().join("catalog.db");
        let init=rusqlite::Connection::open(&db)?;
        init.execute_batch("CREATE TABLE files(path,series);CREATE TABLE dup_target_index(full_path);")?;
        let one=root.join("책 1권.txt");
        let three=root.join("책 3권.txt");
        std::fs::write(&one,"a")?;
        init.execute("INSERT INTO files VALUES(?1,'책')",[one.to_str()])?;
        for path in [&one,&three,&root.with_file_name("외부").join("책 9권.txt")] {
            init.execute("INSERT INTO dup_target_index VALUES(?1)",[path.to_str()])?;
        }
        let run=|manual,flag:&AtomicBool|detect(list(rusqlite::Connection::open(&db)?,std::slice::from_ref(&root),manual,flag)?,flag);
        let index=run(false,&AtomicBool::default())?;
        assert_eq!(index.0.values().next().unwrap().missing,[2]);
        assert!(run(true,&AtomicBool::default())?.0.is_empty());
        std::fs::write(three,"c")?;
        assert_eq!(run(true,&AtomicBool::default())?.0.len(),1);
        assert!(run(true,&AtomicBool::new(true)).is_err());
        assert!(run(false,&AtomicBool::new(true)).is_err());
        Ok(())
    }

    #[test]
    #[ignore="needs a validated, read-only snapshot"]
    fn audit_index_only()->Result<()> {
        let root=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
        let prefs:serde_json::Value=serde_json::from_slice(&std::fs::read(root.join("preferences.json"))?)?;
        let roots:Vec<PathBuf>=serde_json::from_value(prefs["libraries"].clone())?;
        let start=std::time::Instant::now();
        let source=list(snapshot::open(&root)?,&roots,false,&AtomicBool::default())?;
        let files=source.data.len();
        let result=detect(source,&AtomicBool::default())?;
        assert!(result.0.values().all(|v|!v.missing.is_empty() && v.missing.len()<150));
        println!("indexed filenames with digits {files}, series with gaps {}, {} ms",result.0.len(),start.elapsed().as_millis());
        Ok(())
    }
}

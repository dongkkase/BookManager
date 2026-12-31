use super::*;
use crate::{shared,snapshot};
use anyhow::{Result,ensure};
use std::{collections::HashSet,path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering},time::Duration};

#[derive(Default)]
pub struct Detection {
    pub(super) folder: folder::Alert,
    token:Option<Arc<AtomicBool>>,
    serial:u64,
    announced:bool,
    pub(super) expanded: HashSet<usize>,
    pub(super) results: Vec<usize>,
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

pub(super) const BACKGROUND_DELAY: Duration = Duration::from_millis(2500);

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
        if !roots.iter().any(|root| visible_in(&path, root)) {continue;}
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
            if roots.iter().any(|root| visible_in(&path, root)) {output.data.entry(path).or_default();}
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
                let Ok(kind)=file.file_type() else {output.skipped+=1;continue;};
                if kind.is_dir() {
                    if !file.file_name().as_encoded_bytes().starts_with(b".") { todo.push(file.path()); }
                } else if kind.is_file() && eligible(&file.path()) {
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

fn visible_in(path: &Path, root: &Path) -> bool {
    path.parent().and_then(|p| p.strip_prefix(root).ok()).is_some_and(|relative| {
        !relative.components().any(|p| p.as_os_str().as_encoded_bytes().starts_with(b"."))
    })
}

fn eligible(path:&Path)->bool {
    path.is_absolute() && !path.components().any(|p|p==std::path::Component::ParentDir)
        && path.file_name().is_some_and(|f|f.as_encoded_bytes().iter().any(u8::is_ascii_digit))
        && shared::scan::supported(path)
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
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        data.push(Input { id, folder, name, series: series.clone() });
    }
    let result=find_interruptible(data,folders,||stopped(flag));
    ensure!(!stopped(flag));
    let paths=result.keys().map(|&id|(id,records[id].0.clone())).collect();
    Ok((result,paths,source.skipped))
}

impl Desk {
    pub fn stop_volumes(&mut self) {
        self.cancel_folder_alert();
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
            cx.background_executor().timer(BACKGROUND_DELAY).await;
            let _=view.update_in(cx,|s,w,cx|{
                if s.volumes.serial==check && s.generation==generation && !s.work_busy() && !s.pending {
                    // A manual check may have completed while this timer was pending.
                    // Announce the cached count without resetting an open results dialog.
                    if s.lib.gaps.is_some() {
                        s.announce_volumes(cx);
                    } else {
                        s.find_volumes(w,cx);
                    }
                }
            });
        }).detach();
    }

    pub(crate) fn check_missing_volumes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.lib.detecting_gaps || self.checking_matches() { return; }
        if self.lib.local {
            self.run_volume_check(true, w, cx);
        } else {
            self.go(Route::Missing, w, cx);
        }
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

    pub(super) fn finish_volumes(&mut self, mapped: BTreeMap<usize, Gap>, manual: bool, skipped: usize,
        w: &mut Window, cx: &mut Context<Self>) {
        let count = mapped.len();
        self.volumes.results.clear();
        if manual {
            let mut rows: Vec<_> = mapped.iter().collect();
            let order = &crate::interface::collation::folder_rail().lexical;
            rows.sort_by(|a, b| order.compare(&a.1.title, &b.1.title));
            self.volumes.results.extend(rows.into_iter().map(|(&id, _)| id));
        }
        self.volumes.expanded.clear();
        self.lib.gaps = Some(mapped);
        if self.browser.route == Route::Missing {
            self.browser.update_stats(&self.lib);
            if self.browser.entries.is_empty() { self.grid_scroll = gpui::UniformListScrollHandle::new(); }
        }
        if skipped > 0 {
            self.volumes.warning = Some("일부 폴더에 접근하지 못했습니다. 다시 검사하세요.");
            self.message(crate::interface::translated!("누락 {}개 시리즈 · 연결되지 않은 항목 {}개", count, skipped), cx);
        }
        if manual && count > 0 && self.menu == crate::Menu::None {
            self.pop(crate::Menu::MissingVolumes, w, cx);
        } else if manual && count == 0 && skipped == 0 {
            let message = crate::interface::tr("누락된 권수가 없습니다.");
            if self.automated || self.menu != crate::Menu::None {
                self.message(message, cx);
            } else {
                let title = super::dialog::title();
                let ok = crate::interface::tr("확인");
                drop(w.prompt(gpui::PromptLevel::Info, title, Some(message), &[ok], cx));
            }
        } else if !manual {
            self.announce_volumes(cx);
        }
        cx.notify();
    }

    fn announce_volumes(&mut self, cx: &mut Context<Self>) {
        if self.volumes.announced || self.volumes.warning.is_some() || self.work_busy()
            || !matches!(self.menu, crate::Menu::None | crate::Menu::MissingVolumes) { return; }
        let Some(count) = self.lib.gaps.as_ref().map(BTreeMap::len).filter(|n| *n > 0) else { return; };
        self.volumes.announced = true;
        self.notice(crate::notice::Tone::Warning,
            crate::interface::translated!("누락된 권/화가 있는 시리즈가 {}건 있습니다.", count), cx);
    }

    fn run_volume_check(&mut self,manual:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local || self.lib.detecting_gaps || self.work_busy() {return;}
        self.lib.detecting_gaps=true;
        self.volumes.warning=None;
        let flag=Arc::new(AtomicBool::new(false));
        self.volumes.token=Some(flag.clone());
        let link=self.lib.shared.clone();
        let roots=self.lib.connections();
        let current = match self.browser.route {
            Route::Folder(id) if manual && roots.is_empty() => Some(id),
            _ => None,
        };
        let reader = flag.clone();
        let task = if let Some(id) = current {
            self.cancel_folder_alert();
            cx.spawn_in(w, async move |view, cx| {
                let gaps = folder::inspect(&view, cx, id, reader).await.unwrap_or_default();
                Ok((gaps, HashMap::new(), 0))
            })
        } else if let Some(link) = link {
            cx.background_spawn(async move {
                detect(list(link.read()?, &roots, manual, &reader)?, &reader)
            })
        } else {
            let files = inputs(&self.lib);
            let folders = self.lib.folders.iter().map(|f| f.name.clone()).collect();
            cx.background_spawn(async move {
                Ok((find_interruptible(files, folders, || stopped(&reader)), HashMap::new(), 0))
            })
        };
        cx.spawn_in(w,async move|desk,cx|{
            let result=task.await;
            let _=desk.update_in(cx,|s,w,cx|{
                if !s.volumes.token.as_ref().is_some_and(|job|Arc::ptr_eq(&flag,job)) {return;}
                s.volumes.token=None;
                s.lib.detecting_gaps=false;
                if current.is_some_and(|id| s.browser.route != Route::Folder(id) || !s.work.folder()) {
                    cx.notify();
                    return;
                }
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
                s.finish_volumes(mapped, manual, skipped, w, cx);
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
        let hidden = root.join(".hidden");
        std::fs::create_dir(&hidden)?;
        for path in [hidden.join("책 5권.txt"), root.join("책 8권.png")] {
            std::fs::write(&path, "ignored")?;
            init.execute("INSERT INTO dup_target_index VALUES(?1)", [path.to_str()])?;
            init.execute("INSERT INTO files VALUES(?1,'책')", [path.to_str()])?;
        }
        assert!(visible_in(&hidden.join("책 5권.txt"), &hidden));
        let run=|manual,flag:&AtomicBool|detect(list(rusqlite::Connection::open(&db)?,std::slice::from_ref(&root),manual,flag)?,flag);
        let index=run(false,&AtomicBool::default())?;
        assert_eq!(index.0.values().next().unwrap().missing,[2]);
        assert!(run(true,&AtomicBool::default())?.0.is_empty());
        std::fs::write(three,"c")?;
        let disk = run(true, &AtomicBool::default())?;
        assert_eq!(disk.0.len(), 1);
        assert_eq!(disk.0.values().next().unwrap().missing, [2]);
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

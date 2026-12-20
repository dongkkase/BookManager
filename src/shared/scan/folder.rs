//! F5 refreshes the visible directory (or a requested subtree). Keep sibling
//! indexes, disconnected roots and historical file/reading rows intact.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone,Copy,Default,PartialEq,Eq)]
struct Counts {
    children:usize,
    direct:usize,
    total:usize,
}

struct Row {
    library:String,
    path:String,
    counts:Counts,
}

pub(super) struct Refresh {
    library:String,
    directory:PathBuf,
    recursive:bool,
    excluded:Vec<PathBuf>,
    before:BTreeMap<PathBuf,Row>,
    after:BTreeMap<PathBuf,Counts>,
    removed:HashSet<PathBuf>,
    stale:Vec<String>,
}

impl Refresh {
    pub(super) fn prepare(roots:&[PathBuf],root:&Path,dir:&Path,recursive:bool,report:&mut Report,stage:&mut Stage)->Result<(Self,Walk)> {
        let library=key(root)?;
        let root=Path::new(&library);
        let folder=key(dir)?;
        let directory=PathBuf::from(&folder);
        ensure!(roots.iter().filter(|p|directory.starts_with(p)).max_by_key(|p|p.components().count())
            .is_some_and(|r|r==root),"등록된 라이브러리가 변경됐습니다.");
        stage.check_idle(&library)?;
        for part in directory.ancestors().take_while(|p|p.starts_with(root)) {
            ensure!(part.symlink_metadata().is_ok_and(|m|m.is_dir()),"라이브러리 폴더를 연결해 주세요.");
        }
        let excluded=roots.iter().filter(|p|**p!=directory && p.starts_with(&directory)).cloned().collect::<Vec<_>>();
        let walk=Walk::scan(&directory,None,recursive,&excluded,stage)?;
        let db=stage.db;
        let mut update=Self{library,directory,recursive,excluded,before:BTreeMap::new(),after:BTreeMap::new(),removed:HashSet::new(),stale:Vec::new()};
        update.directories(&walk,stage)?;
        let mut old=HashMap::new();
        let mut query=db.prepare("SELECT full_path,coalesce(size,0),coalesce(mtime,0) FROM dup_target_index
            WHERE target_folder IN (?1,?2) AND full_path>=?3 AND full_path<?4")?;
        let sep=std::path::MAIN_SEPARATOR;
        let normalized=folder.nfc().collect::<String>();
        let alias=update.library.nfc().collect::<String>();
        for prefix in [&folder,&normalized] {
            let base=prefix.trim_end_matches(sep);
            let mut rows=query.query(params![update.library,alias,format!("{base}{sep}"),format!("{base}{}",(sep as u8+1) as char)])?;
            let mut n=0usize;
            while let Some(row)=rows.next()? {
                if n.is_multiple_of(1024) {stage.tick()?;}
                n+=1;
                let exact=row.get_ref(0)?.as_str()?;
                let p=Path::new(exact);
                if !update.includes(p) {continue;}
                let path=key(p)?;
                if path!=exact {update.stale.push(exact.to_owned());}
                old.insert(path,(exact.to_owned(),row.get::<_,f64>(1)? as u64,row.get(2)?));
            }
            if normalized==folder {break;}
        }
        prepare_index(db,&walk.files,&mut old,report,stage)?;
        update.stale.extend(old.into_values().map(|(original,_,_)|original));
        missing_entries(db,&folder,stage,Some(&update))?;
        Ok((update,walk))
    }

    pub(super) fn includes(&self,path:&Path)->bool {
        let Some(parent)=path.parent() else {return false;};
        if parent==self.directory {return true;}
        let Ok(key)=key(parent) else {return false;};
        let norm=Path::new(&key);
        if self.excluded.iter().any(|p|norm.starts_with(p)) {return false;}
        norm==self.directory || (norm.starts_with(&self.directory) && (self.recursive || self.removed.contains(norm)))
    }

    fn directories(&mut self,walk:&Walk,stage:&mut Stage)->Result<()> {
        let mut query=stage.db.prepare("SELECT library_path,folder_path,coalesce(child_folder_count,0),
            coalesce(direct_file_count,0),coalesce(recursive_file_count,0)
            FROM library_folders WHERE library_path IN (?1,?2)")?;
        let mut cursor=query.query(params![self.library,self.library.nfc().collect::<String>()])?;
        let root=Path::new(&self.library);
        while let Some(r)=cursor.next()? {
            if self.before.len().is_multiple_of(1024) {stage.tick()?;}
            let path:String=r.get(1)?;
            let normalized=PathBuf::from(key(Path::new(&path))?);
            if !normalized.starts_with(root) {continue;}
            let counts=Counts{children:r.get(2)?,direct:r.get(3)?,total:r.get(4)?};
            let row=Row{library:r.get(0)?,path,counts};
            ensure!(self.before.insert(normalized.clone(),row).is_none(),"같은 경로를 가진 폴더가 있습니다.");
            self.after.insert(normalized,counts);
        }

        let mut touched=BTreeSet::new();
        for p in self.directory.ancestors().take_while(|p|p.starts_with(root)) {
            touched.insert(p.to_owned());
            self.after.entry(p.to_owned()).or_default();
        }
        let mut seen=HashSet::new();
        for (path,direct) in walk.directories() {
            seen.insert(path.to_owned());
            touched.insert(path.to_owned());
            self.after.entry(path.to_owned()).or_default().direct=direct;
        }
        for path in &walk.frontier {
            seen.insert(path.clone());
            self.after.entry(path.clone()).or_default();
        }
        // Only an actual NotFound is evidence of removal. Iterate parents
        // first so that removing an entire subtree needs just one stat.
        for p in self.before.keys() {
            if !p.starts_with(&self.directory) || seen.contains(p) || self.excluded.iter().any(|r|p.starts_with(r)) {continue;}
            if let Some(parent)=p.parent() && (self.removed.contains(parent)
                || ((self.recursive || parent==self.directory) && seen.contains(parent)
                    && p.symlink_metadata().is_err_and(|e|e.kind()==std::io::ErrorKind::NotFound))) {
                self.after.remove(p);
                self.removed.insert(p.clone());
            }
        }

        // Work from leaves to root. Unvisited child counts come from the
        // index; F5 in a single folder must never walk a disconnected sibling.
        for path in &touched {
            if let Some(c)=self.after.get_mut(path) {c.children=0;c.total=c.direct;}
        }
        for path in self.after.keys().cloned().collect::<Vec<_>>().into_iter().rev() {
            if let Some(parent)=path.parent() && touched.contains(parent) {
                let count=self.after[&path].total;
                let c=self.after.get_mut(parent).context("상위 폴더가 등록되지 않았습니다.")?;
                c.children+=1;
                c.total=c.total.checked_add(count).context("폴더 집계가 올바르지 않습니다.")?;
            }
        }
        Ok(())
    }

    pub(super) fn save(&self,db:&Connection,source:&str,at:&str,report:&mut Report)->Result<()> {
        let alias=self.library.nfc().collect::<String>();
        let mut remove=db.prepare("DELETE FROM dup_target_index WHERE target_folder IN (?1,?2) AND full_path=?3")?;
        for path in &self.stale {remove.execute(params![self.library,alias,path])?;}
        upsert_index(db,&self.library)?;
        db.execute("DELETE FROM scan_cache.missing WHERE source=?1 AND root=?2
            AND path IN (SELECT path FROM temp.spellings)",params![source,self.library])?;
        report.hidden=db.execute("INSERT OR REPLACE INTO scan_cache.missing SELECT ?1,?2,path,size,mtime FROM temp.absent",
            params![source,self.library])?;

        let mut drop_folder=db.prepare("DELETE FROM library_folders WHERE library_path=?1 AND folder_path=?2")?;
        for path in &self.removed {
            let row=&self.before[path];
            drop_folder.execute(params![row.library,row.path])?;
        }
        let mut save=db.prepare("INSERT INTO library_folders(library_path,folder_path,parent_path,name,child_folder_count,
            direct_file_count,recursive_file_count,last_seen_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
            ON CONFLICT(library_path,folder_path) DO UPDATE SET child_folder_count=excluded.child_folder_count,
            direct_file_count=excluded.direct_file_count,recursive_file_count=excluded.recursive_file_count,last_seen_at=excluded.last_seen_at")?;
        let root=Path::new(&self.library);
        for (path,c) in &self.after {
            let old=self.before.get(path);
            if old.is_some_and(|r|r.counts==*c) {continue;}
            let library=old.or_else(||self.before.get(root)).map_or(&self.library,|r|&r.library);
            let exact=old.map_or(path.as_path(),|r|Path::new(&r.path));
            let parent=if path==root {Path::new("")} else {
                let p=path.parent().context("상위 폴더가 없습니다.")?;
                self.before.get(p).map_or(p,|r|Path::new(&r.path))
            };
            save.execute(params![library,exact.to_string_lossy(),parent.to_string_lossy(),path.file_name().unwrap_or_default().to_string_lossy(),
                c.children,c.direct,c.total,at])?;
        }
        Ok(())
    }
}

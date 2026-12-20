//! Recompute just the affected registered trees, preserving known empty folders.
//! The legacy index contains an independent row for each owning root.
use super::*;
use std::collections::{BTreeMap,HashSet};

#[derive(Default)]
struct Node {
    children:usize,
    direct:usize,
    total:usize,
    seen:Option<String>,
}

fn include(nodes:&mut BTreeMap<PathBuf,Node>,root:&Path,path:&Path) {
    for folder in path.ancestors() {
        if !folder.starts_with(root) || nodes.contains_key(folder) {break;}
        nodes.insert(folder.to_owned(),Node::default());
    }
}

pub(super) fn refresh(db:&Connection,roots:&[PathBuf],changed:&[&Path],reason:&str)->Result<()> {
    if changed.is_empty() || !paths::has(db,"library_folders","recursive_file_count")? {return Ok(());}
    let mut affected=HashSet::new();
    for item in changed {
        let path=snapshot::key(item);
        for root in roots {
            if path.starts_with(snapshot::key(root)) {affected.insert(PathBuf::from(key(root)?));}
        }
    }
    if affected.is_empty() {return Ok(());}
    let mut folders=BTreeMap::new();
    {
        let mut q=db.prepare("SELECT folder_path,last_seen_at FROM library_folders WHERE folder_path IS NOT NULL")?;
        let mut cursor=q.query([])?;
        while let Some(row)=cursor.next()? {
            let p=Path::new(row.get_ref(0)?.as_str()?);
            if affected.iter().any(|r|p.starts_with(r)) {
                folders.insert(p.to_owned(),row.get::<_,Option<String>>(1)?);
            }
        }
    }
    let stamp=now();
    let mut add=db.prepare("INSERT INTO library_folders(library_path,folder_path,parent_path,name,
        child_folder_count,direct_file_count,recursive_file_count,last_seen_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?;
    for root in &affected {
        let library=key(root)?;
        let mut nodes=BTreeMap::new();
        include(&mut nodes,root,root);
        for (path,seen) in &folders {
            if !path.starts_with(root) {continue;}
            include(&mut nodes,root,path);
            if let Some(node)=nodes.get_mut(path) {node.seen.clone_from(seen);}
        }
        let mut q=db.prepare("SELECT path FROM files WHERE path>=?1 AND path<?2")?;
        let sep=std::path::MAIN_SEPARATOR;
        let mut cursor=q.query(params![format!("{library}{sep}"),format!("{library}{}",(sep as u8+1) as char)])?;
        while let Some(row)=cursor.next()? {
            let p=Path::new(row.get_ref(0)?.as_str()?);
            if let Some(folder)=p.parent().filter(|p|p.starts_with(root)) {
                include(&mut nodes,root,folder);
                nodes.get_mut(folder).unwrap().direct+=1;
            }
        }
        db.execute("DELETE FROM library_folders WHERE library_path=?1",[&library])?;
        let mut count=0;
        while let Some((path,mut node))=nodes.pop_last() {
            node.total+=node.direct;
            let parent=if &path==root {count=node.total;String::new()} else {
                let parent=path.parent().context("폴더 인덱스를 확인하세요.")?;
                let higher=nodes.get_mut(parent).context("상위 폴더 인덱스를 확인하세요.")?;
                higher.children+=1;
                higher.total+=node.total;
                key(parent)?
            };
            let name=path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
            add.execute(params![library,key(&path)?,parent,name,node.children,node.direct,node.total,node.seen.as_ref().unwrap_or(&stamp)])?;
        }
        if paths::has(db,"library_scan_state","scan_reason")? {
            let mtime=root.metadata().and_then(|m|m.modified()).ok()
                .and_then(|t|t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.,|v|v.as_secs_f64()*1000.);
            db.execute("UPDATE library_scan_state SET fingerprint='',root_mtime=?1,file_count=?2,indexed_count=?2,
                added_count=max(0,?2-indexed_count),removed_count=max(0,indexed_count-?2),updated_count=0,
                last_checked_at=?3,last_changed_at=?3,scan_reason=?4 WHERE library_path=?5",
                params![mtime,count,stamp,reason,library])?;
        }
    }
    Ok(())
}

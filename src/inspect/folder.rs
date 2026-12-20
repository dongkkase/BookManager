//! The selected folder includes non-book files. Visible library totals and
//! actual directory contents can differ until the next scan.
use super::*;
use std::{collections::HashMap, fs, path::MAIN_SEPARATOR};
use unicode_normalization::UnicodeNormalization;

#[derive(Default, Debug)]
pub(super) struct Summary {
    pub files: usize,
    pub folders: usize,
    pub pages: usize,
    pub seconds: f64,
    pub missing_pages: usize,
    pub missing_time: usize,
    pub unreadable: usize,
    pub created: i64,
    pub modified: i64,
}

fn current(cancel: &AtomicBool) -> Result<()> {
    anyhow::ensure!(!cancel.load(Ordering::Relaxed),"선택한 폴더가 변경됐습니다.");
    Ok(())
}

fn normalized(path: &Path) -> String {
    let name = path.to_string_lossy();
    if cfg!(target_os="macos") { name.nfd().collect() } else { name.into_owned() }
}

fn metadata(db: Option<&Connection>, root:&Path, cancel:&AtomicBool) -> Result<HashMap<String,(usize,f64)>> {
    let mut rows = HashMap::new();
    let Some(db) = db else {return Ok(rows);};
    let mut prefix = normalized(root);
    if !prefix.ends_with(MAIN_SEPARATOR) {prefix.push(MAIN_SEPARATOR);}
    let end = format!("{prefix}\u{10ffff}");
    let duration = if db.column_exists(None,"files","duration_seconds")? {"CAST(duration_seconds AS REAL)"} else {"NULL"};
    let mut query = db.prepare(&format!("SELECT path,CAST(page_count AS INTEGER),{duration} FROM files WHERE path>=?1 AND path<?2"))?;
    let mut items = query.query([&prefix,&end])?;
    while let Some(row) = items.next()? {
        current(cancel)?;
        let path:String = row.get(0)?;
        let pages = row.get::<_,u32>(1).unwrap_or_default() as usize;
        let seconds = row.get::<_,f64>(2).unwrap_or_default();
        if pages>0 || seconds>0. {rows.insert(path,(pages,seconds));}
    }
    Ok(rows)
}

pub(super) fn count(db:Option<&Connection>,root:&Path,cancel:&AtomicBool)->Result<Summary> {
    let info=root.symlink_metadata()?;
    anyhow::ensure!(info.is_dir(),"폴더 연결을 확인해 주세요.");
    let mut summary=Summary {created:seconds(info.created()),modified:seconds(info.modified()),..Default::default()};
    let known=metadata(db,root,cancel)?;
    let mut folders=vec![root.to_owned()];
    while let Some(folder)=folders.pop() {
        current(cancel)?;
        let entries=match fs::read_dir(&folder) {
            Ok(entries)=>entries,
            Err(e) if folder==root => return Err(e.into()),
            Err(_) => {summary.unreadable+=1; continue;}
        };
        for entry in entries {
            current(cancel)?;
            let Ok(entry)=entry else {summary.unreadable+=1; continue;};
            if entry.file_name().as_encoded_bytes().starts_with(b".") {continue;}
            let Ok(kind)=entry.file_type() else {summary.unreadable+=1; continue;};
            if kind.is_dir() {
                summary.folders+=1;
                folders.push(entry.path());
            } else if kind.is_file() {
                summary.files+=1;
                let path=entry.path();
                let format=extension(&path);
                let audio=audio_format(&format);
                if !audio && !matches!(format.as_str(),"txt"|"epub"|"pdf"|"zip"|"cbz"|"7z"|"cb7"|"rar"|"cbr") {continue;}
                let (pages,duration)=known.get(&normalized(&path)).copied().unwrap_or_default();
                if audio {
                    if duration.is_finite() && duration>0. {summary.seconds+=duration;}
                    else {summary.missing_time+=1;}
                } else if pages>0 {
                    summary.pages=summary.pages.saturating_add(pages);
                    summary.seconds+=pages as f64 * 20.;
                } else {
                    summary.missing_pages+=1;
                    summary.missing_time+=1;
                }
            }
        }
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_skip_hidden_files_links_and_count_time_separately_from_pages() -> Result<()> {
        let dir=tempfile::tempdir()?;
        let root=dir.path();
        let sub=root.join("sub");
        fs::create_dir(&sub)?;
        let db=Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE files(path PRIMARY KEY,page_count,duration_seconds)")?;
        for (path,pages,time) in [(sub.join("a.pdf"),3,0),(sub.join("b.wav"),98,65),
            (sub.join(".hidden.txt"),5,0),(root.join("c.epub"),0,0),(root.join("settings.ini"),0,0)] {
            fs::write(&path,b"file")?;
            db.execute("INSERT INTO files VALUES(?1,?2,?3)",rusqlite::params![normalized(&path),pages,time])?;
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(root,sub.join("loop"))?;
        let cancel=AtomicBool::new(false);
        let s=count(Some(&db),root,&cancel)?;
        assert_eq!((s.files,s.folders,s.pages,s.missing_pages,s.missing_time),(4,1,3,1,1));
        assert_eq!(s.seconds,125.);
        cancel.store(true,Ordering::Relaxed);
        assert!(count(Some(&db),root,&cancel).is_err());
        assert!(count(None,&root.join("missing"),&AtomicBool::new(false)).is_err());
        Ok(())
    }
}

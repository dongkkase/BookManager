//! Copy regular files and replay WAL only in the staging directory. Verify
//! the source list twice so concurrent edits cannot produce a mixed library.
use super::*;
use crate::import::{Identity,identity};
use crate::startup::Progress;
use std::collections::BTreeMap;

type Manifest=BTreeMap<PathBuf,Option<Identity>>;

fn inventory(root:&Path)->Result<Manifest>{
    ensure!(root.is_dir() && !root.is_symlink(),"이전 저장 폴더를 확인하세요.");
    let mut items=Manifest::new();
    let mut dirs=vec![PathBuf::new()];
    while let Some(relative)=dirs.pop(){
        let current=root.join(&relative);
        ensure!(!current.is_symlink(),"저장 폴더 안의 링크를 확인하세요.");
        for entry in fs::read_dir(current)? {
            let entry=entry?;
            let kind=entry.file_type()?;
            let name=relative.join(entry.file_name());
            ensure!(kind.is_file() || kind.is_dir(),"저장 폴더 안에 복사할 수 없는 링크나 특수 파일이 있습니다.");
            let stamp=if kind.is_dir(){dirs.push(name.clone());None}else{
                Some(identity(&entry.path())?.context("복사 준비 중 파일이 변경되었습니다.")?)
            };
            items.insert(name,stamp);
        }
    }
    Ok(items)
}

const DBS:[&str;3]=["library.db",".api_cache.db","content_index/content.db"];

pub(super) fn tree(source:&Path,dir:&Path)->Result<()>{
    let root=source.canonicalize()?;
    ensure!(!dir.canonicalize()?.starts_with(&root),"복사 대상이 원본 폴더 안에 있습니다.");
    Progress::CheckingFiles.report();
    let items=inventory(source)?;
    for (done, (relative, stamp)) in items.iter().enumerate() {
        Progress::Migrating { done, total: items.len() }.report();
        let target=dir.join(relative);
        let original=source.join(relative);
        let Some(stamp)=stamp else {
            ensure_private(&target)?;
            continue;
        };
        ensure!(identity(&original)?.as_ref()==Some(stamp),"이전 데이터가 변경되었습니다.");
        if let Some(path)=DBS.iter().map(Path::new).find(|p|*p==relative) {
            let parent=path.parent().unwrap_or(Path::new(""));
            let filename=path.file_name().and_then(|s|s.to_str()).context("잘못된 DB 파일 이름입니다.")?;
            crate::import::copy_database(&source.join(parent),&dir.join(parent),filename)?;
            continue;
        }
        if DBS.iter().any(|db|["-shm","-wal","-journal"].iter().any(|suffix|relative==Path::new(&format!("{db}{suffix}")))){
            continue;
        }
        let mut input=File::open(&original)?;
        let mut opts=OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600 | (input.metadata()?.permissions().mode() & 0o100));
        let mut output=opts.open(&target)?;
        ensure!(std::io::copy(&mut input,&mut output)?==stamp.size,"데이터를 모두 복사하지 못했습니다.");
        if relative==Path::new("config.json"){output.sync_all()?;}
    }
    Progress::CheckingFiles.report();
    ensure!(items==inventory(source)?,"복사 중 이전 데이터가 변경되었습니다. 기존 앱을 종료한 뒤 다시 시도하세요.");
    Ok(())
}

fn remap(value:&str,old:&str,new:&str)->Option<String>{
    let tail=value.strip_prefix(old)?;
    if Path::new(tail).components().any(|c|!matches!(c,std::path::Component::Normal(_))) {return None;}
    Some(format!("{new}{tail}"))
}

pub(super) fn covers(dir:&Path,source:&Path,active:&Path)->Result<()>{
    let prefix=|p:&Path|->Result<String>{
        Ok(format!("{}{}",p.to_str().context("데이터 경로의 문자 인코딩을 확인하세요.")?,std::path::MAIN_SEPARATOR))
    };
    let old=prefix(source)?;
    let new=prefix(active)?;
    if old==new{return Ok(());}
    let mut db=database(dir)?;
    let tx=db.transaction()?;
    for (table,candidates) in [("files",["thumb_path","cover_override_path"]),
        ("file_info",["thumb_path","thumbnail"]),("text_metadata",["cover_path",""])] {
        if !tx.table_exists(None,table)? {continue;}
        for column in candidates {
            if column.is_empty() || !tx.column_exists(None,table,column)? {continue;}
            // Only rewrite values rooted in the previous data directory.
            let sql=format!("UPDATE {table} SET {column}=?2 || substr({column},length(?1)+1)
                WHERE instr({column},?1)=1 AND instr(substr({column},length(?1)+1),'../')=0
                AND instr(substr({column},length(?1)+1),'..\\')=0");
            tx.execute(&sql,[&old,&new])?;
        }
    }
    if tx.table_exists(None,"text_metadata")? && tx.column_exists(None,"text_metadata","record_json")? {
        let mut items=tx.prepare("SELECT content_hash,record_json FROM text_metadata")?;
        let mut rows=items.query([])?;
        let mut update=tx.prepare("UPDATE text_metadata SET record_json=?1 WHERE content_hash=?2")?;
        while let Some(row)=rows.next()? {
            let hash:String=row.get(0)?;
            let raw:String=row.get(1)?;
            let mut record:Value=serde_json::from_str(&raw)?;
            let mut changed=false;
            for name in ["thumb_path","cover_override_path"] {
                if let Some(next)=record[name].as_str().and_then(|text|remap(text,&old,&new)){
                    record[name]=Value::String(next);
                    changed=true;
                }
            }
            if changed {update.execute([record.to_string(),hash])?;}
        }
    }
    tx.commit()?;
    db.close().map_err(|(_,e)|e)?;
    Ok(())
}

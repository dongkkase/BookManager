//! The web client uses absolute book IDs for compatibility. Every disk
//! operation resolves those IDs through the current sharing scope first.
use super::{format,Session};
use super::super::{catalog::{self,field,name},scope::Scope,wire::{self,Params}};
use crate::shared;
use anyhow::{Context,Result,ensure};
use rusqlite::{Connection,OptionalExtension};
use serde_json::{Value,json};
use std::{collections::{HashSet,VecDeque},fs,path::{Path,PathBuf},time::UNIX_EPOCH};
use unicode_normalization::UnicodeNormalization;

const FIELDS:&[&str]=&["title","series","series_group","volume","number","writer","creators","penciller","inker",
    "colorist","letterer","cover_artist","publisher","imprint","genre","volume_count","total_volume","page_count",
    "format","manga","language","rating","age_rating","publish_date","summary","description","characters","teams",
    "locations","story_arc","tags","notes","web","link","resolution"];

pub(super) fn paths(scope:&Scope,dir:&Path)->Result<(Vec<PathBuf>,Vec<PathBuf>)> {
    let (_,real,m)=scope.path(dir)?;
    ensure!(m.is_dir());
    let mut dirs=Vec::new();
    let mut files=Vec::new();
    for child in fs::read_dir(real)?.flatten() {
        let Ok(ty)=child.file_type() else {continue;};
        if !(ty.is_dir() || ty.is_file() && format(&child.path()).is_some()) {continue;}
        if scope.project(&child.path()).is_err() {continue;}
        #[cfg(windows)]
        if scope.path(&child.path()).is_err() {continue;}
        if ty.is_dir() {dirs.push(child.path());}else{files.push(child.path());}
        ensure!(dirs.len()+files.len()<=250_000,"한 폴더의 항목이 너무 많습니다.");
    }
    for paths in [&mut dirs,&mut files] {
        let mut keyed=paths.drain(..).map(|p|(leaf::comic::order_key(&name(&p)),p)).collect::<Vec<_>>();
        keyed.sort_by(|a,b|leaf::comic::natural(&a.0,&b.0));
        paths.extend(keyed.into_iter().map(|(_,p)|p));
    }
    Ok((dirs,files))
}

fn record(db:&Connection,path:&Path)->Result<Value> {
    let mut data=json!({});
    let mut known=false;
    if let Some(key)=shared::file_key(db,path)? {
        db.prepare_cached("SELECT * FROM files WHERE path=?")?.query_row([key],|row|{
            for &key in FIELDS {
                let mut text=field(row,key);
                if key=="format" && format(Path::new(&format!("book.{}",text.trim_start_matches('.')))).is_some() {
                    text.clear();
                }
                if !text.is_empty() {known=true;}
                data[key]=Value::String(text.chars().take(32_768).collect());
            }
            let flag=field(row,"has_metadata");
            if !flag.is_empty() {known=flag=="1" || flag=="true";}
            Ok(())
        })?;
    }
    for (a,b) in [("summary","description"),("web","link"),("total_volume","volume_count")] {
        if data[a].as_str().unwrap_or_default().is_empty() {data[a]=data[b].clone();}
        if data[b].as_str().unwrap_or_default().is_empty() {data[b]=data[a].clone();}
    }
    data["has_metadata"]=json!(known);
    Ok(data)
}

fn book(db:&Connection,scope:&Scope,path:&Path)->Result<Value> {
    let (_,real,info)=scope.path(path)?;
    ensure!(info.is_file());
    let path=scope.display(&real)?;
    let kind=format(&path).context("형식")?;
    let mut value=record(db,&path)?;
    value["path"]=json!(path);
    value["name"]=json!(name(&path));
    value["size"]=json!(info.len());
    for (key,stamp,epoch) in [("created",info.created(),"ctime"),("modified",info.modified(),"mtime")] {
        if let Ok(time)=stamp {
            value[key]=json!(catalog::date(time));
            value[epoch]=json!(time.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64);
        }
    }
    // Use the book as the thumbnail key. Never return a private cache path.
    value["thumb_path"]=json!(path);
    value["cover"]=json!(path);
    value["viewable"]=json!(kind.viewable);
    if kind.viewable {
        value["viewer_url"]=json!(format!("/viewer?viewer=1&webViewer=1&file={}",wire::encode(&path.to_string_lossy())));
    }
    Ok(value)
}

pub(super) fn detail(service:&Session,path:&Path,directory:bool)->Result<Value> {
    let db=service.link.read()?;
    if directory {
        let mut rows=prefix(&db,&service.scope,path)?;
        if rows.is_empty() {rows=paths(&service.scope,path)?.1;}
        for candidate in rows {
            if let Ok(data)=book(&db,&service.scope,&candidate) && data["has_metadata"]==true {return Ok(data);}
        }
        return Ok(json!({}));
    }
    let data=book(&db,&service.scope,path)?;
    if data["has_metadata"]==true {Ok(data)}else{Ok(json!({}))}
}

fn prefix(db:&Connection,scope:&Scope,path:&Path)->Result<Vec<PathBuf>> {
    let (_,dir,m)=scope.path(path)?;
    ensure!(m.is_dir());
    let display=scope.display(&dir)?;
    let lo=format!("{}{}",display.to_string_lossy(),std::path::MAIN_SEPARATOR);
    let hi=format!("{}{}",display.to_string_lossy(),if cfg!(windows) {']'}else{'0'});
    let mut statement=db.prepare_cached("SELECT path FROM files WHERE path>=?1 AND path<?2 ORDER BY path LIMIT 2500")?;
    let mut out=Vec::new();
    let mut rows=statement.query([lo,hi])?;
    while let Some(row)=rows.next()? {
        let path=PathBuf::from(row.get::<_,String>(0)?);
        if format(&path).is_some() && scope.project(&path).is_ok_and(|(_,p)|p.starts_with(&dir)) {out.push(path);}
    }
    Ok(out)
}

fn folder(db:&Connection,scope:&Scope,path:&Path)->Result<Value> {
    let (i,real,m)=scope.path(path)?;
    ensure!(m.is_dir());
    let root=&scope.roots[i];
    let library=real==root.path;
    let display=scope.display(&real)?;
    let title=if library {root.name.clone()}else{name(&display)};
    let indexed=db.prepare_cached("SELECT recursive_file_count,child_folder_count FROM library_folders
        WHERE library_path=?1 AND folder_path=?2").and_then(|mut q|
            q.query_row([root.source.to_string_lossy(),display.to_string_lossy()],
                |row|Ok((row.get::<_,usize>(0)?,row.get::<_,usize>(1)?))).optional()).unwrap_or(None);
    let mut limited=false;
    let mut count=indexed.map_or(0,|x|x.0);
    let mut sub=indexed.is_some_and(|x|x.1>0);
    let mut samples=prefix(db,scope,&real)?;
    if indexed.is_none() {
        let mut queue=VecDeque::from([real.clone()]);
        let mut seen=0;
        while let Some(p)=queue.pop_front() {
            let Ok((dirs,files))=paths(scope,&p) else{continue;};
            seen+=1;
            sub|= !dirs.is_empty();
            count+=files.len();
            if samples.len()<128 {samples.extend(files.into_iter().take(128));}
            queue.extend(dirs);
            if count>=500 || seen>=1200 {
                limited= !queue.is_empty() || count>500;
                count=count.min(500);
                break;
            }
        }
    }
    let mut thumb=String::new();
    let mut metadata=false;
    for path in samples.iter().take(128) {
        let Ok((_,path,attrs))=scope.path(path) else {continue;};
        if !attrs.is_file() {continue;}
        let file=scope.display(&path)?;
        if thumb.is_empty() {thumb=file.to_string_lossy().into_owned();}
        if library {break;}
        if record(db,&file)?["has_metadata"]==true {metadata=true;break;}
    }
    Ok(json!({"path":display,"name":title,"is_library":library,"group":if library {root.group.as_str()}else{""},
        "count":count,"count_limited":limited,"thumb_path":thumb,"has_subfolders":sub || library,"has_metadata":metadata}))
}

fn search(db:&Connection,scope:&Scope,input:&str)->Result<(Vec<PathBuf>,Vec<PathBuf>)> {
    let mut dirs=Vec::new();
    let mut files=Vec::new();
    if input.is_empty() {return Ok((dirs,files));}
    let term=input.nfd().collect::<String>().to_lowercase();
    ensure!(term.chars().count()<=1024);
    let raw=term.replace('\\',"\\\\").replace('%',"\\%").replace('_',"\\_");
    let nfc=raw.nfc().collect::<String>();
    let columns:HashSet<String>=db.prepare("SELECT name FROM pragma_table_info('files')")?
        .query_map([],|row|row.get(0))?.collect::<rusqlite::Result<_>>()?;
    let fields=std::iter::once("path").chain(FIELDS.iter().copied()).filter(|col|columns.contains(*col))
        .map(|col|format!(r#"(f."{col}" LIKE ?1 ESCAPE '\' OR f."{col}" LIKE ?2 ESCAPE '\')"#)).collect::<Vec<_>>();
    let sql=format!("SELECT path FROM files f WHERE {} ORDER BY path",fields.join(" OR "));
    let mut statement=db.prepare(&sql)?;
    let mut rows=statement.query([format!("%{raw}%"),format!("%{nfc}%")])?;
    let mut seen=HashSet::new();
    while let Some(row)=rows.next()? {
        let raw=row.get::<_,String>(0)?;
        let path=Path::new(&raw);
        if format(path).is_none() {continue;}
        let Ok((_,real,attrs))=scope.path(path) else {continue;};
        if !attrs.is_file() {continue;}
        if let Some(parent)=real.parent() && seen.insert(parent.to_owned()) {dirs.push(parent.to_owned());}
        files.push(real);
        if files.len()==160 {break;}
    }
    if files.is_empty() {
        let mut work=scope.roots.iter().map(|r|r.path.clone()).collect::<VecDeque<_>>();
        let mut visited=HashSet::new();
        while let Some(dir)=work.pop_front() {
            if !visited.insert(dir.clone()) {continue;}
            if visited.len()>1200 || files.len()>=160 || dirs.len()>=160 {break;}
            let Ok((folders,items))=paths(scope,&dir) else {continue;};
            work.extend(folders);
            let contains=|p:&Path|name(p).nfd().collect::<String>().to_lowercase().contains(&term);
            let full=contains(&dir);
            if full && seen.insert(dir.clone()) {dirs.push(dir.clone());}
            for item in items {
                if !full && !contains(&item) {continue;}
                if dirs.len()<160 && seen.insert(dir.clone()) {dirs.push(dir.clone());}
                files.push(item);
                if files.len()>=160 {break;}
            }
        }
    }
    Ok((dirs,files))
}

pub(super) fn list(service:&Session,q:&Params,filter:bool)->Result<Value> {
    let scope=&service.scope;
    let db=service.link.read()?;
    let mut result=json!({"can_zip":true});
    let (dirs,files)=if filter {
        let input=q.get("q").unwrap_or_default().trim();
        result["query"]=json!(input);
        search(&db,scope,input)?
    }else if let Some(dir)=q.path("dir") {
        let (i,real,m)=scope.path(dir)?;
        ensure!(m.is_dir());
        let root=&scope.roots[i];
        let entry=scope.display(&real)?;
        result["current_dir"]=json!(entry);
        result["current_name"]=json!(if root.path==real {root.name.clone()}else{name(&real)});
        result["parent_dir"]=if root.path==real {json!("")}else{json!(entry.parent())};
        paths(scope,&real)?
    }else{
        result["current_dir"]=json!("");
        result["current_name"]=json!("");
        result["parent_dir"]=json!("");
        (scope.roots.iter().map(|r|r.path.clone()).collect(),Vec::new())
    };
    let offset=q.get("offset").and_then(|s|s.parse::<usize>().ok()).unwrap_or_default();
    let limit=q.get("limit").and_then(|s|s.parse::<usize>().ok()).filter(|n|*n>0).unwrap_or(80).min(200);
    let total=dirs.len()+files.len();
    let end=offset.saturating_add(limit);
    result["page"]=json!({"offset":offset,"limit":limit,"next_offset":(end<total).then_some(end),"has_more":end<total,
        "folder_total":dirs.len(),"file_total":files.len(),"total":total});
    result["folders"]=Value::Array(dirs.iter().skip(offset).take(limit).filter_map(|dir|folder(&db,scope,dir).ok()).collect());
    let mut output=Vec::new();
    let mut size=0_usize;
    for path in files.iter().take(end.saturating_sub(dirs.len())).skip(offset.saturating_sub(dirs.len())) {
        let Ok(mut file)=book(&db,scope,path) else{continue;};
        if file["title"].as_str().unwrap_or_default().is_empty() {file["title"]=file["name"].clone();}
        if let Some(data)=file.as_object_mut() {
            data.retain(|key,_|matches!(key.as_str(),"path"|"name"|"title"|"size"|"thumb_path"|"series"|"writer"|"publisher"
                |"imprint"|"genre"|"tags"|"rating"|"summary"|"format"|"manga"|"page_count"|"volume_count"|"total_volume"
                |"has_metadata"|"viewable"|"viewer_url"));
            size+=data.values().filter_map(Value::as_str).map(str::len).sum::<usize>();
            ensure!(size<=32<<20);
        }
        output.push(file);
    }
    result["files"]=Value::Array(output);
    Ok(result)
}

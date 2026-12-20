//! Filesystem membership is checked against the live allowlist even when
//! the database contains paths left by a disconnected or removed library.
use super::{Session,scope::Scope,wire};
use crate::shared;
use anyhow::{Context,Result,ensure};
use chrono::{DateTime,SecondsFormat,Utc};
use rusqlite::{Connection,OptionalExtension};
use std::{fs,path::{Path,PathBuf},time::SystemTime};
use unicode_normalization::UnicodeNormalization;

pub(super) const LISTS:[(&str,&str);5]=[
    ("recent-reading","최근 읽음"),("recent-added","최근 추가됨"),("recent-updated","최근 업데이트 됨"),
    ("want-to-read","읽고 싶은 책"),("collections","컬렉션"),
];

pub(super) fn ext(path:&Path)->String {
    path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

pub(super) fn image_mime(path:&Path)->Option<&'static str> {
    match ext(path).as_str() {
        "jpg"|"jpeg"=>Some("image/jpeg"),"png"=>Some("image/png"),"gif"=>Some("image/gif"),
        "webp"=>Some("image/webp"),"bmp"=>Some("image/bmp"),"avif"=>Some("image/avif"),
        _=>None,
    }
}

pub(super) fn book_type(path:&Path)->Option<(&'static str,&'static str)> {
    Some(match ext(path).as_str() {
        "zip"=>("application/zip","Archive"),"cbz"=>("application/x-cbz","Archive"),
        "rar"=>("application/vnd.rar","Archive"),"cbr"=>("application/x-cbr","Archive"),
        "7z"|"cb7"=>("application/x-7z-compressed","Archive"),
        "tar"=>("application/x-tar","Archive"),"gz"=>("application/gzip","Archive"),
        "epub"=>("application/epub+zip","EPUB"),"pdf"=>("application/pdf","PDF"),
        "txt"|"text"=>("text/plain","Text"),"mp3"=>("audio/mpeg","Audiobook"),
        "m4a"|"m4b"=>("audio/mp4","Audiobook"),"flac"=>("audio/flac","Audiobook"),
        _=>return None,
    })
}

pub(super) fn name(path:&Path)->String {
    path.file_name().unwrap_or_default().to_string_lossy().nfc().collect()
}

// Node exposes stat.birthtimeMs as a double. TimeClip truncates after the
// fractional millisecond has been added to the full epoch timestamp.
pub(super) fn millis(t: SystemTime) -> f64 {
    match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as f64 * 1000. + d.subsec_nanos() as f64 / 1e6,
        Err(e) => -e.duration().as_secs_f64() * 1000.,
    }
}

pub(super) fn date(t: SystemTime) -> String {
    DateTime::<Utc>::from_timestamp_millis(millis(t) as i64)
        .map(|date| date.to_rfc3339_opts(SecondsFormat::Millis, true)).unwrap_or_default()
}

#[test]
fn stat_dates_follow_node_at_a_sub_microsecond_boundary() {
    use std::time::Duration;
    let second = SystemTime::UNIX_EPOCH + Duration::from_secs(1_797_801_032);
    let timestamp = |ns| date(second + Duration::from_nanos(ns));
    assert_eq!(timestamp(822_999_810), "2026-12-20T21:10:32.822Z");
    assert_eq!(timestamp(822_999_900), "2026-12-20T21:10:32.823Z");
    assert_eq!(timestamp(999_999_999), "2026-12-20T21:10:33.000Z");
}

pub(super) fn iso(s:&str)->String {
    DateTime::parse_from_rfc3339(s).map(|d|d.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Millis,true)).unwrap_or_default()
}

pub(super) fn field(row:&rusqlite::Row<'_>,key:&str)->String {
    match row.get_ref(key) {
        Ok(rusqlite::types::ValueRef::Text(v))=>String::from_utf8_lossy(v).trim().to_owned(),
        Ok(rusqlite::types::ValueRef::Integer(v))=>v.to_string(),
        Ok(rusqlite::types::ValueRef::Real(v))=>v.to_string(),
        _=>String::new(),
    }
}

#[derive(Default)]
pub(super) struct Entry {
    pub path:PathBuf,
    pub directory:bool,
    pub title:String,
    pub summary:String,
    pub writer:String,
    pub bytes:u64,
    pub pages:u32,
    pub thumbnail:String,
    pub modified:String,
    pub created:String,
    pub read:String,
    pub list:String,
    pub collection:String,
}

impl Entry {
    pub fn get(db:&Connection,scope:&Scope,path:&Path)->Result<Self> {
        Self::get_for(db,scope,path,|p|book_type(p).is_some())
    }

    fn get_for(db:&Connection,scope:&Scope,path:&Path,valid:fn(&Path)->bool)->Result<Self> {
        let (_,real,meta)=scope.path(path)?;
        ensure!(meta.is_dir() || valid(&real),"지원하지 않는 형식");
        let file=scope.display(&real)?;
        let mut item=Self{
            title:name(&file),path:file,directory:meta.is_dir(),bytes:meta.len(),
            modified:meta.modified().map(date).unwrap_or_default(),created:meta.created().map(date).unwrap_or_default(),
            ..Self::default()
        };
        if meta.is_file() {
            let key=shared::file_key(db,&item.path)?.unwrap_or_else(||item.path.to_string_lossy().into_owned());
            db.prepare_cached("SELECT * FROM files WHERE path=?1")?.query_row([&key],|row|{
                let title=field(row,"title");
                if !title.is_empty() {item.title=title;}
                item.summary=field(row,"summary").chars().take(16_384).collect();
                item.writer=field(row,"writer");
                item.thumbnail=field(row,"cover_override_path");
                if item.thumbnail.is_empty() {item.thumbnail=field(row,"thumb_path");}
                item.pages=field(row,"page_count").parse().unwrap_or(0);
                Ok(())
            }).optional()?;
            item.read=db.prepare_cached("SELECT last_read_at FROM reading_states
                WHERE file_path=?1 AND coalesce(deleted_at,'')=''")?.query_row([key],|r|Ok(iso(&field(r,"last_read_at"))))
                .optional()?.unwrap_or_default();
        }
        Ok(item)
    }

    pub fn virtual_folder(id:&str,collection:&str,title:&str,created:&str)->Self {
        Self{title:title.into(),directory:true,list:id.into(),collection:collection.into(),created:iso(created),..Self::default()}
    }

    pub fn encoded(&self)->String {wire::encode(&self.path.to_string_lossy())}
}

pub(super) fn list_href(id:&str,collection:&str)->String {
    let mut href=format!("/opds?list={}",wire::encode(id));
    if !collection.is_empty() {href.push_str(&format!("&collection={}",wire::encode(collection)));}
    href
}

pub(super) fn dates(db:&Connection,scope:&Scope)->Result<std::collections::HashMap<PathBuf,String>> {
    let mut result=std::collections::HashMap::new();
    let mut query=db.prepare("SELECT file_path,last_read_at FROM reading_states
        WHERE coalesce(deleted_at,'')='' AND last_read_at!='' ORDER BY last_read_at DESC")?;
    let mut rows=query.query([])?;
    while let Some(row)=rows.next()? {
        let Ok((root,book))=scope.project(Path::new(&field(row,"file_path"))) else {continue;};
        let date=iso(&field(row,"last_read_at"));
        if date.is_empty() {continue;}
        for path in book.ancestors() {
            if result.contains_key(path) {break;}
            result.insert(path.to_owned(),date.clone());
            if path==scope.roots[root].path {break;}
        }
    }
    Ok(result)
}

fn with_dates(db:&Connection,scope:&Scope,mut entries:Vec<Entry>)->Result<Vec<Entry>> {
    if entries.iter().any(|e|e.directory) {
        let stamps=dates(db,scope)?;
        for item in entries.iter_mut().filter(|e|e.directory) {
            if let Ok((_,path))=scope.project(&item.path) && let Some(last)=stamps.get(&path) {
                item.read=last.clone();
            }
        }
    }
    Ok(entries)
}

fn descending(db:&Connection,id:&str,collection:&str)->Result<Vec<String>> {
    let (sql,arg)=match id {
        "recent-reading"=>("SELECT file_path FROM reading_states WHERE deleted_at=''
            ORDER BY last_read_at DESC, updated_at DESC LIMIT 50",None),
        "recent-added"|"recent-updated"=>{
            let cutoff=(Utc::now()-chrono::Duration::days(14)).to_rfc3339_opts(SecondsFormat::Millis,true);
            let query=if id=="recent-added" {
                "SELECT a.path FROM reading_file_activity a JOIN files f ON f.path=a.path WHERE a.added_at>=? ORDER BY a.added_at DESC,a.path"
            }else{
                "SELECT a.path FROM reading_file_activity a JOIN files f ON f.path=a.path WHERE a.updated_at>=? ORDER BY a.updated_at DESC,a.path"
            };
            (query,Some(cutoff))
        }
        "want-to-read"|"collections"=>("SELECT path FROM reading_list_members WHERE list_id=? ORDER BY added_at DESC,path",
            Some(if collection.is_empty() {id}else{collection}.to_owned())),
        _=>anyhow::bail!("없는 목록"),
    };
    Ok(db.prepare(sql)?.query_map(rusqlite::params_from_iter(arg),|row|row.get::<_,String>(0))?
        .take(300_000).collect::<rusqlite::Result<_>>()?)
}

pub(super) fn reading(db:&Connection,scope:&Scope,id:&str,collection:&str)->Result<(String,Vec<Entry>)> {
    reading_for(db,scope,id,collection,|p|book_type(p).is_some())
}

// Readive includes recordings, images and text formats not advertised in OPDS.
pub(super) fn reading_for(db:&Connection,scope:&Scope,id:&str,collection:&str,valid:fn(&Path)->bool)->Result<(String,Vec<Entry>)> {
    let mut title=LISTS.iter().find(|l|l.0==id).context("없는 목록")?.1.to_owned();
    ensure!(collection.is_empty() || id=="collections");
    if id=="collections" {
        if collection.is_empty() {
            let mut entries=db.prepare("SELECT id,name,created_at FROM reading_lists WHERE kind='collection' ORDER BY name_key")?
                .query_map([],|row|Ok(Entry::virtual_folder(id,&field(row,"id"),&field(row,"name"),&field(row,"created_at"))))?
                .take(10_000).collect::<rusqlite::Result<Vec<_>>>()?;
            let stamps=dates(db,scope)?;
            for item in &mut entries {
                let mut query=db.prepare_cached("SELECT path FROM reading_list_members WHERE list_id=?1")?;
                let mut rows=query.query([&item.collection])?;
                while let Some(row)=rows.next()? {
                    if let Ok((_,path))=scope.project(Path::new(&field(row,"path")))
                        && let Some(stamp)=stamps.get(&path) && stamp>&item.read {
                        item.read=stamp.clone();
                    }
                }
            }
            return Ok((title,entries));
        }
        title=db.query_row("SELECT name FROM reading_lists WHERE kind='collection' AND id=?",[collection],|r|r.get(0))?;
    }
    let max=if matches!(id,"recent-added"|"recent-updated") {1000}else{50_000};
    let entries=descending(db,id,collection)?.into_iter()
        .filter_map(|path|Entry::get_for(db,scope,Path::new(&path),valid).ok()).take(max).collect();
    Ok((title,with_dates(db,scope,entries)?))
}

pub(super) fn folder(db:&Connection,scope:&Scope,dir:Option<&Path>)->Result<Vec<Entry>> {
    let Some(dir)=dir else {
        return with_dates(db,scope,scope.roots.iter().filter_map(|root|{
            let mut entry=Entry::get(db,scope,&root.path).ok()?;
            entry.title=root.name.clone();
            Some(entry)
        }).collect());
    };
    let (index,dir,meta)=scope.path(dir)?;
    ensure!(meta.is_dir());
    let display=scope.display(&dir)?;
    let registered=&scope.roots[index].source;
    let indexed=db.query_row("SELECT EXISTS(SELECT 1 FROM library_folders WHERE library_path IN (?1,?2) AND folder_path IN (?3,?4))",
        rusqlite::params![registered.to_string_lossy(),registered.to_string_lossy().nfc().collect::<String>(),
            display.to_string_lossy(),display.to_string_lossy().nfc().collect::<String>()],|row|row.get::<_,bool>(0)).unwrap_or(false);
    let mut items=Vec::new();
    for child in fs::read_dir(&dir)?.flatten() {
        if !child.file_type().is_ok_and(|ty|ty.is_dir() || ty.is_file() && book_type(&child.path()).is_some()) {continue;}
        if let Ok(mut entry)=Entry::get(db,scope,&child.path()) {
            // Folder feeds fall back to filesystem titles until the folder has
            // been indexed. Lists and tag results always use database titles.
            if !indexed && !entry.directory {
                entry.title=name(&entry.path);
                entry.writer.clear();
                entry.summary.clear();
                entry.thumbnail.clear();
                entry.pages=0;
            }
            ensure!(items.len()<65_536,"항목이 너무 많습니다.");
            items.push(entry);
        }
    }
    items.sort_by(|a,b|b.directory.cmp(&a.directory).then_with(||leaf::comic::natural(&a.title,&b.title)));
    with_dates(db,scope,items)
}

pub(super) fn thumbnail(service:&Session,db:&Connection,path:&Path)->Option<wire::Reply> {
    let item=Entry::get(db,&service.scope,path).ok()?;
    if item.thumbnail.is_empty() {return None;}
    let target=Path::new(&item.thumbnail);
    let mime=image_mime(target)?;
    let file=service.link.shared_cover(target).or_else(|_|service.scope.open(target).map(|(_,file)|file)).ok()?;
    let mut data=Vec::new();
    use std::io::Read;
    let len=file.metadata().ok()?.len();
    if len==0 || len>32<<20 {return None;}
    file.take(len+1).read_to_end(&mut data).ok()?;
    if data.len() as u64!=len {return None;}
    Some(wire::reply(200,mime,data))
}

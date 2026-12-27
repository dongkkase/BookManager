//! Read extra information on demand. Rapid selection changes cancel pending
//! directory walks, and late results are checked against the selected entry.
use crate::{
    Desk, Entry, Menu, Route, library::number, publication::info::{self,Fields},
    shared::{Shared,file_key}, shelves::format_date, snapshot, style::*,
};
use anyhow::Result;
use gpui::{AppContext, Context};
use rusqlite::{Connection, types::ValueRef};
use std::{
    path::Path, sync::{Arc, atomic::{AtomicBool,Ordering}},
    time::{Duration,SystemTime},
};

mod folder;
mod panel;
pub(crate) use panel::external_link;

pub fn audio_format(ext:&str)->bool {
    crate::audio::EXTENSIONS.contains(&ext) || matches!(ext,"ape"|"mka")
}

fn extension(path:&Path)->String {
    path.extension().and_then(|s|s.to_str()).unwrap_or_default().to_ascii_lowercase()
}

fn seconds(raw:std::io::Result<SystemTime>)->i64 {
    raw.ok().and_then(|t|t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0,|d|d.as_secs() as i64)
}

pub(crate) fn read_row(db:&Connection,path:&Path,fields:&mut Fields)->Result<()> {
    const KEYS:&[&str]=&["title","series","series_group","volume","number","writer","creators","penciller",
        "inker","colorist","letterer","cover_artist","editor","publisher","imprint","genre","volume_count",
        "page_count","format","manga","language","rating","age_rating","publish_date","summary","characters",
        "teams","locations","story_arc","tags","notes","web","isbn","book_type","resolution","album","album_artist",
        "composer","duration_seconds","bitrate","sample_rate","codec","container","channels","track_number",
        "track_total","disc_number","disc_total","mime_type"];
    let Some(key)=file_key(db,path)? else {return Ok(());};
    let mut query=db.prepare("SELECT * FROM files WHERE path=?1")?;
    let columns:Vec<_>=KEYS.iter().filter_map(|&key|Some((key,query.column_index(key).ok()?))).collect();
    let mut rows=query.query([key])?;
    if let Some(row)=rows.next()? {
        for (name,index) in columns {
            match row.get_ref(index)? {
                ValueRef::Text(t)=>info::set(fields,name,std::str::from_utf8(t).unwrap_or_default()),
                ValueRef::Integer(n) if n>0=>info::set(fields,name,&n.to_string()),
                ValueRef::Real(n) if n.is_finite() && n>0.=>info::set(fields,name,&n.to_string()),
                _=>{}
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct Information {
    fields: Fields,
    folder: Option<folder::Summary>,
    notice: Option<&'static str>,
}

fn read(entry:Entry,path:&Path,link:Option<&Shared>,copy:Option<&Path>,cancel:&AtomicBool)->Information {
    let mut info=Information::default();
    let result=if let Some(link)=link {link.read().map(Some)}
        else if let Some(root)=copy {snapshot::open(root).map(Some)} else {Ok(None)};
    if result.is_err() {info.notice=Some("서재 DB에서 추가 정보를 가져오지 못했습니다.");}
    let db=result.ok().flatten();
    if matches!(entry,Entry::Folder(_)) {
        match folder::count(db.as_ref(),path,cancel) {
            Ok(summary)=>info.folder=Some(summary),
            Err(_)=>info.notice=Some("폴더를 집계하지 못했습니다. 연결과 접근 권한을 확인하세요."),
        }
        return info;
    }
    if let Some(db)=db && read_row(&db,path,&mut info.fields).is_err() {
        info.notice=Some("서재 DB의 상세 정보를 확인하지 못했습니다.");
    }
    if cancel.load(Ordering::Relaxed) {return info;}
    if let Ok((_,stat))=leaf::book_file::locate(path) {
        for (key,value) in [("created",seconds(stat.created())),("modified",seconds(stat.modified()))] {
            if value>0 {info::set(&mut info.fields,key,&format_date(value,true));}
        }
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||info::read_fields(path, &mut info.fields, true)));
        if !matches!(result,Ok(Ok(()))) {info.notice=Some("파일의 추가 정보를 읽지 못해 서재에 기록된 값을 표시합니다.");}
    } else {info.notice=Some("도서 원본에 연결할 수 없습니다. 서재에 기록된 값을 표시합니다.");}
    info
}

#[derive(Default)]
pub struct Inspector {
    target: Option<(Entry,usize,i64)>,
    token: Arc<AtomicBool>,
    data: Information,
    pub loading: bool,
    description: bool,
}

impl Drop for Inspector {
    fn drop(&mut self) {self.token.store(true,Ordering::Relaxed);}
}

impl Inspector {
    pub fn probe(&self)->serde_json::Value {
        let data=&self.data;
        serde_json::json!({
            "folder":data.folder.as_ref().map(|s|[s.files,s.folders,s.missing_pages,s.missing_time]),
            "pdf":data.fields.contains_key("pdf_version"),
            "audio":data.fields.contains_key("album_artist"),
            "identifier":data.fields.contains_key("identifier"),
        })
    }

    pub(crate) fn directory(&self, entry: Entry) -> Option<&folder::Summary> {
        if self.target.map(|t| t.0) != Some(entry) { return None; }
        self.data.folder.as_ref()
    }

    pub fn get(&self,entry:Entry,key:&str)->&str {
        if Some(entry)!=self.target.map(|v|v.0) {return "";}
        self.data.fields.get(key).map(String::as_str).unwrap_or_default()
    }
}

impl Desk {
    pub fn inspect_selection(&mut self,cx:&mut Context<Self>) {
        let active = match self.menu {
            Menu::Book(i)|Menu::Rating(i)|Menu::EditBook(i)|Menu::Context(i)|Menu::DetailActions(i)=>Some(Entry::Book(i)),
            _ if self.detail && !matches!(self.browser.route,Route::Dashboard|Route::Notes)
                && self.browser.selection.indices.len()<=1 =>self.browser.selection.active
                    .and_then(|i|self.browser.entries.get(i).copied()),
            _=>None,
        };
        let target=active.filter(|e|self.lib.local && match e {
            Entry::Book(_)=>true,
            Entry::Folder(i)=>!self.lib.folders[*i].transient,
            _=>false,
        })
            .map(|e|(e,self.generation,self.lib.catalog_revision));
        if self.inspector.target==target {return;}
        self.inspector=Inspector::default();
        self.inspector.target=target;
        let Some((entry,_,_))=target else {return;};
        let path=match entry {
            Entry::Book(i)=>self.lib.path(i),
            Entry::Folder(i)=>Some(self.lib.folders[i].path.clone()),
            _=>None,
        };
        let Some(path)=path.filter(|p|p.is_absolute()) else {return;};
        self.inspector.loading=true;
        let link=self.lib.shared.clone();
        let copy=self.lib.snapshot.as_ref().map(|s|s.root.clone());
        let cancel=self.inspector.token.clone();
        cx.spawn(async move |view,cx|{
            cx.background_executor().timer(Duration::from_millis(105)).await;
            if cancel.load(Ordering::Relaxed) {return;}
            let marker=cancel.clone();
            let data=cx.background_spawn(async move {read(entry,&path,link.as_ref(),copy.as_deref(),&marker)}).await;
            if cancel.load(Ordering::Relaxed) {return;}
            let _=view.update(cx,|s,cx|{
                if s.inspector.target==target && Arc::ptr_eq(&cancel,&s.inspector.token) {
                    s.inspector.data=data;
                    s.inspector.loading=false;
                    cx.notify();
                }
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an isolated read-only catalog snapshot"]
    fn imported_records_use_the_stored_spelling_and_keep_media_fields_separate() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
        anyhow::ensure!(root.join("library.db").metadata()?.permissions().readonly());
        let db = snapshot::open(&root)?;
        let mut groups = 0;
        let mut books = 0;
        let mut found = 0;
        for filter in ["'.epub'", "'.pdf'", "'.txt'", "'.cbz','.zip'", "'.7z','.cb7'",
            "'.m4a','.m4b','.mp3','.wav','.flac'"] {
            let mut stmt = db.prepare(&format!("SELECT path FROM files WHERE '.'||lower(ltrim(ext,'.')) IN ({filter}) LIMIT 35"))?;
            let paths = stmt.query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            groups += usize::from(!paths.is_empty());
            for path in paths {
                let mut fields = Fields::new();
                let path = Path::new(&path);
                read_row(&db,path,&mut fields)?;
                assert!(!fields.contains_key("path"));
                assert!(!fields.contains_key("thumb_path"));
                books += 1;
                found += usize::from(!fields.is_empty());
            }
        }
        eprintln!("상세 조회 유형 {groups} · 검사 {books} · 표시 항목 있는 책 {found}");
        assert!(found>0);
        Ok(())
    }
}

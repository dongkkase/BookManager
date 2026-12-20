use super::{Session,books,catalog,format,wire,Params,Query,Reply,Media};
use super::super::pages::Pages;
use crate::import::{identity,Identity};
use anyhow::{Context,Result,ensure};
use serde_json::{Value,json};
use std::{collections::HashMap,fs::File,io::Read,path::{Path,PathBuf},sync::Mutex,time::{Duration,Instant,SystemTime}};

#[derive(Clone)]
struct Book {
    path:PathBuf,
    media:Media,
    version:Identity,
    accessed:Instant,
}

#[derive(Default)]
pub(super) struct Sessions(Mutex<HashMap<String,Book>>);

impl Book {
    fn siblings(&self,service:&Session)->Result<(Vec<PathBuf>,usize)> {
        let (_,mut items)=books::paths(&service.scope,self.path.parent().context("폴더")?)?;
        let audio=self.media.kind=="audio";
        items.retain(|p|format(p).is_some_and(|kind|kind.viewable && (kind.kind=="audio")==audio));
        let pos=items.iter().position(|p|p==&self.path).context("도서가 없습니다.")?;
        Ok((items,pos))
    }

    fn handle(&self,service:&Session)->Result<File> {
        let (_,file)=service.scope.open(&self.path)?;
        ensure!(identity(&self.path)?.as_ref()==Some(&self.version));
        Ok(file)
    }
}

impl Sessions {
    fn create(&self,service:&Session,path:&Path)->Result<Value> {
        let (_,path,attrs)=service.scope.path(path)?;
        ensure!(attrs.is_file());
        let media=format(&path).filter(|m|m.viewable).context("지원되지 않는 형식")?;
        let version=identity(&path)?.context("파일")?;
        let item=Book{path:path.clone(),media,version,accessed:Instant::now()};
        let (items,i)=item.siblings(service)?;
        let id=uuid::Uuid::new_v4().simple().to_string();
        let data=json!({"id":id,"filePath":service.scope.display(&path)?,"fileName":catalog::name(&path),
            "extension":format!(".{}",catalog::ext(&path)),"type":media.kind,"webViewer":true,
            "adjacent":{"hasPrevious":i>0,"hasNext":i+1<items.len()},"createdAt":catalog::date(SystemTime::now())});
        let mut sessions=self.0.lock().map_err(|_|anyhow::anyhow!("세션"))?;
        sessions.retain(|_,s|s.accessed.elapsed()<Duration::from_secs(6*3600));
        if sessions.len()>=64 && let Some(key)=sessions.iter().min_by_key(|(_,s)|s.accessed).map(|(k,_)|k.clone()) {
            sessions.remove(&key);
        }
        sessions.insert(id,item);
        Ok(data)
    }

    fn get(&self,service:&Session,id:&str)->Result<Book> {
        let current={
            let mut sessions=self.0.lock().map_err(|_|anyhow::anyhow!("세션"))?;
            let s=sessions.get_mut(id).context("세션")?;
            ensure!(s.accessed.elapsed()<Duration::from_secs(6*3600));
            s.accessed=Instant::now();
            s.clone()
        };
        let (_,path,m)=service.scope.path(&current.path)?;
        ensure!(m.is_file() && path==current.path && identity(&path)?.as_ref()==Some(&current.version));
        Ok(current)
    }
}

fn text(file:File,encoding:&str)->Result<Value> {
    ensure!(file.metadata()?.len()<=96<<20);
    let mut data=Vec::new();
    file.take((96<<20)+1).read_to_end(&mut data)?;
    ensure!(data.len()<=96<<20);
    let text=if encoding=="auto" || encoding.is_empty() {leaf::epub::decode_text(data)?}else{
        let label=match encoding {"cp949"=>"euc-kr","utf16le"=>"utf-16le","utf16be"=>"utf-16be",other=>other};
        let charset=encoding_rs::Encoding::for_label(label.as_bytes()).context("인코딩")?;
        charset.decode(&data).0.into_owned()
    };
    Ok(json!({"text":text,"encoding":encoding}))
}

pub(super) fn handle(service:&Session,sessions:&Sessions,req:&Query,q:&Params,route:&str)->Result<Reply> {
    if route=="session" {
        let data=sessions.create(service,q.path("file").context("파일")?)?;
        return Ok(wire::json(200,data));
    }
    let mut parts=route.split('/');
    let action=parts.next().context("요청")?;
    let id=parts.next().context("세션")?;
    let s=sessions.get(service,id)?;
    let kind=s.media.kind;
    if action!="document" {ensure!(parts.next().is_none());}
    let data=match action {
        "adjacent"|"audio-queue-item"=>{
            let (items,i)=s.siblings(service)?;
            let path=if action=="audio-queue-item" {
                ensure!(kind=="audio");
                let name=q.get("fileName").context("트랙")?;
                items.iter().find(|p|catalog::name(p)==name)
            }else if q.get("direction").and_then(|s|s.parse::<i32>().ok()).is_some_and(|n|n<0) {
                i.checked_sub(1).and_then(|n|items.get(n))
            }else{items.get(i+1)};
            json!({"session":sessions.create(service,path.context("인접 도서")?)?})
        }
        "audio-queue" if kind=="audio"=>{
            let (items,i)=s.siblings(service)?;
            let items=items.iter().enumerate().map(|(n,p)|{
                json!({"index":n,"fileName":catalog::name(p),"title":p.file_stem().unwrap_or_default().to_string_lossy(),
                    "extension":format!(".{}",catalog::ext(p)),"current":n==i})
            }).collect::<Vec<_>>();
            json!({"currentIndex":i,"items":items})
        }
        "comic-pages" if kind=="comic"=>{
            let mut source=Pages::open(&service.scope,&s.path)?;
            let (direction,format)=source.info();
            let pages=source.entries.iter().enumerate().map(|(index,(name,slot))|{
                let mime=catalog::image_mime(Path::new(name));
                json!({"index":index,"name":name,"basename":catalog::name(Path::new(name)),"size":source.size(*slot),
                    "mime":mime,"pageUrl":format!("/api/viewer/comic-page/{id}?entry={}",wire::encode(name))})
            }).collect::<Vec<_>>();
            json!({"readingDirection":direction,"format":format,"pages":pages})
        }
        "comic-page" if kind=="comic"=>{
            let entry=q.get("entry").filter(|s|!s.is_empty()).context("페이지")?;
            return Pages::open(&service.scope,&s.path)?.select(Some(entry),None);
        }
        "document-data"|"audio-data" if matches!(kind,"pdf"|"epub"|"audio")=>{
            let url=format!("/api/viewer/document/{id}/{}",wire::encode(&catalog::name(&s.path)));
            let mut data=json!({"mime":s.media.mime,"documentUrl":url});
            if action=="audio-data" {
                ensure!(kind=="audio");
                data["metadata"]=super::audio::metadata(service,&s.path,s.handle(service)?)?;
            }
            data
        }
        "document" if matches!(kind,"pdf"|"epub"|"audio")=>{
            let raw=parts.next().context("파일명")?;
            ensure!(parts.next().is_none() && percent_encoding::percent_decode_str(raw).decode_utf8()?==catalog::name(&s.path));
            return Ok(wire::file(req,&s.path,s.handle(service)?,s.media.mime,false));
        }
        "text" if kind=="text"=>text(s.handle(service)?,q.get("encoding").unwrap_or("auto"))?,
        "epub" if kind=="epub"=>{
            let Ok(_guard)=service.searches.try_acquire() else{return Ok(super::error(429,"잠시 뒤 다시 시도하세요."));};
            super::epub::document(s.handle(service)?,id)?
        }
        "epub-asset" if kind=="epub"=>return super::epub::asset(req,s.handle(service)?,q.get("asset").context("리소스")?),
        _=>anyhow::bail!("지원하지 않는 요청"),
    };
    Ok(wire::json(200,data))
}

//! OPDS 1.x Atom feeds with Panels' page stream extension.
use super::{Session,catalog::{self,Entry,LISTS,list_href},pages::Pages,wire::*};
use anyhow::{Result,ensure};
use std::{fmt::Write,path::Path,time::SystemTime};

const XML:&str="application/xml; charset=utf-8";
const NAV:&str="application/atom+xml;profile=opds-catalog;kind=navigation";
const ACQ:&str="application/atom+xml;profile=opds-catalog;kind=acquisition";
const START:&str="/opds";

fn id(value:&str)->String {
    format!("urn:bookmanager:opds:{}",sha1_smol::Sha1::from(value.as_bytes()).digest())
}

fn start(title:&str,uid:&str,now:&str,href:&str,up:Option<&str>)->String {
    let mut body=format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opds="http://opds-spec.org/2010/catalog" xmlns:pse="http://vaemendis.net/opds-pse/ns" xmlns:p5="http://vaemendis.net/opds-pse/ns">
<id>{}</id><title>{}</title><updated>{}</updated><author><name>BookManager</name></author>
<link rel="self" type="{ACQ}" href="{}"/><link rel="start" type="{NAV}" href="/opds"/>"#,escape(uid),escape(title),escape(now),escape(href));
    if let Some(up)=up {
        body.push_str(&format!(r#"<link rel="up" type="{NAV}" href="{}" title="Up"/>"#,escape(up)));
    }
    body
}

fn thumbnail(out:&mut String,href:&str) {
    let href=escape(href);
    for rel in ["image/thumbnail","image"] {
        out.push_str(&format!(r#"<link rel="http://opds-spec.org/{rel}" href="{href}" type="image/jpeg"/>"#));
    }
}

fn entry(out:&mut String,item:&Entry,now:&str)->Result<()> {
    let updated=if item.modified.is_empty() {now}else{&item.modified};
    write!(out,"<entry><updated>{}</updated>",escape(updated))?;
    if !item.created.is_empty() {write!(out,"<published>{}</published>",escape(&item.created))?;}
    let read=if item.read.is_empty() {String::new()}else{format!(r#" pse:lastReadDate="{}""#,escape(&item.read))};
    if item.directory {
        let target=if item.list.is_empty() {format!("{START}?dir={}",item.encoded())}else{list_href(&item.list,&item.collection)};
        write!(out,r#"<title>{}</title><id>{}</id><link rel="subsection" type="{NAV}" href="{}"{read}/>"#,
            escape(&item.title),id(&target),escape(&target))?;
        if !item.collection.is_empty() {thumbnail(out,&format!("/reading-thumbnail?collection={}",encode(&item.collection)));}
    }else if let Some((mime,kind))=catalog::book_type(&item.path) {
        let file=item.encoded();
        let extent=format!("{:.2} MB",item.bytes as f64/1048576.);
        write!(out,r#"<id>{}</id><title>⭘ {}</title><summary>File Type: {mime} - {extent} Summary: {}</summary>
<extent xmlns="http://purl.org/dc/terms/">{extent}</extent><format xmlns="http://purl.org/dc/terms/format">{kind}</format>
<content type="text">{mime}</content>"#,id(&item.path.to_string_lossy()),escape(&item.title),escape(&item.summary))?;
        let stream=kind=="Archive";
        if stream || !item.thumbnail.is_empty() {thumbnail(out,&format!("/thumbnail?file={file}"));}
        let count=if stream && item.pages>0 {format!(r#" p5:count="{}""#,item.pages)}else{String::new()};
        write!(out,r#"<link rel="http://opds-spec.org/acquisition/open-access" type="{mime}" href="/download?file={file}"{count}{read}/>"#)?;
        if stream {
            write!(out,r#"<link rel="http://vaemendis.net/opds-pse/stream" type="image/jpeg" href="/page?file={file}&amp;page_num={{pageNumber}}"{count}/>"#)?;
        }
        let author=if item.writer.is_empty() {"Unknown".to_owned()}else{escape(&item.writer)};
        write!(out,"<author><name>{author}</name></author>")?;
    }
    out.push_str("</entry>\n");
    ensure!(out.len()<=48<<20,"목록이 너무 큽니다.");
    Ok(())
}

pub(super) fn search_results(items:&[Entry])->Result<String> {
    let now=catalog::date(SystemTime::now());
    let mut feed=start("BookManager","urn:bookmanager:opds:tag-search",&now,START,None);
    for item in items {entry(&mut feed,item,&now)?;}
    feed.push_str("</feed>");
    Ok(feed)
}

fn catalog_feed(service:&Session,q:&Params)->Result<Reply> {
    let scope=&service.scope;
    let db=service.link.read()?;
    let now=catalog::date(SystemTime::now());
    let (mut body,items)=if let Some(list)=q.get("list") {
        ensure!(q.get("dir").is_none());
        let collection=q.get("collection").unwrap_or_default();
        let (title,items)=catalog::reading(&db,scope,list,collection)?;
        let href=list_href(list,collection);
        let up=if collection.is_empty() {START.to_owned()}else{list_href("collections","")};
        (start(&title,&id(&href),&now,&href,Some(&up)),items)
    }else{
        ensure!(q.get("collection").is_none_or(str::is_empty));
        let dir=q.path("dir");
        let mut items=catalog::folder(&db,scope,dir)?;
        let (title,uid,query,up)=if let Some(dir)=dir {
            let (which,real,_)=scope.path(dir)?;
            let display=scope.display(&real)?;
            let up=if scope.roots[which].path==real {START.into()}
                else{format!("{START}?dir={}",encode(&display.parent().unwrap().to_string_lossy()))};
            (format!("Folder: {}",catalog::name(&display)),id(&display.to_string_lossy()),
                format!("?dir={}",encode(&display.to_string_lossy())),Some(up))
        }else{
            items.extend(LISTS.map(|(key,title)|Entry::virtual_folder(key,"",title,"")));
            ("BookManager Library".to_owned(),"urn:bookmanager:opds:root".to_owned(),String::new(),None)
        };
        let mut body=start(&title,&uid,&now,&format!("{START}{query}"),up.as_deref());
        write!(body,r#"<link rel="urn:readive:tag-filter" type="application/json" href="/opds/tags{query}"/>"#)?;
        (body,items)
    };
    for directory in [true,false] {
        for item in items.iter().filter(|e|e.directory==directory) {entry(&mut body,item,&now)?;}
    }
    body.push_str("</feed>");
    Ok(reply(200,XML,body))
}

fn pages_feed(pages:&Pages,path:&Path)->Result<Reply> {
    let now=catalog::date(SystemTime::now());
    let title=format!("{} - Pages",catalog::name(path));
    let file=path.to_string_lossy();
    let mut body=start(&title,&format!("urn:bookmanager:stream:{file}"),&now,&format!("/stream?file={}",encode(&file)),Some(START));
    let target=encode(&file);
    for (n,(name,_)) in pages.entries.iter().enumerate() {
        let mime=catalog::image_mime(Path::new(name)).unwrap_or("image/jpeg");
        write!(body,r#"<entry><id>{}</id><title>Page {}</title><updated>{now}</updated><link rel="http://opds-spec.org/acquisition" href="/page?file={target}&amp;page={}" type="{mime}"/></entry>"#,
            escape(&format!("urn:bookmanager:{file}:{name}")),n+1,encode(name))?;
        ensure!(body.len()<48<<20);
    }
    body.push_str("</feed>");
    Ok(reply(200,XML,body))
}

pub(super) fn preview(service:&Session,path:&Path)->Result<Reply> {
    let db=service.link.read()?;
    if let Some(res)=catalog::thumbnail(service,&db,path) {return Ok(res);}
    Pages::open(&service.scope,path)?.image(0)
}

fn read(service:&Session,req:&Query,q:&Params)->Result<Reply> {
    let route=req.uri().path();
    let scope=&service.scope;
    if route=="/" {return Ok(redirect(START));}
    if matches!(route,"/opds"|"/opds/") {return catalog_feed(service,q);}
    if route=="/reading-thumbnail" {
        let Some(id)=q.get("collection").filter(|s|!s.is_empty()) else{return Ok(text(404,"Not found"));};
        let db=service.link.read()?;
        let (_,items)=catalog::reading(&db,scope,"collections",id)?;
        let first=|row:&Entry|!row.directory && (!row.thumbnail.is_empty() ||
            catalog::book_type(&row.path).is_some_and(|(_,kind)|kind=="Archive"));
        if let Some(book)=items.iter().find(|i|first(i)) {
            return Ok(redirect(&format!("/thumbnail?file={}",book.encoded())));
        }
        for folder in items.iter().filter(|i|i.directory).take(50) {
            if let Ok(children)=catalog::folder(&db,scope,Some(&folder.path))
                && let Some(book)=children.iter().find(|i|first(i)) {
                return Ok(redirect(&format!("/thumbnail?file={}",book.encoded())));
            }
        }
        return Ok(text(404,"Not found"));
    }
    let Some(path)=q.path("file") else {return Ok(text(404,"Not found"));};
    match route {
        "/download"=>{
            let Some((mime,_))=catalog::book_type(path) else {return Ok(text(404,"Not found"));};
            let (path,handle)=scope.open(path)?;
            Ok(file(req,&path,handle,mime,true))
        }
        "/thumbnail"=>preview(service,path),
        "/page"=>Pages::open(scope,path)?.select(q.get("page"),q.get("page_num")),
        "/stream"=>pages_feed(&Pages::open(scope,path)?,path),
        _=>Ok(text(404,"Not found")),
    }
}

pub(super) fn serve(service:&Session,req:&Query)->Reply {
    let Some(q)=Params::new(req) else{return text(400,"Invalid parameters");};
    if req.uri().path()=="/opds/tags" && req.method()=="POST" {return super::tags::serve(service,req,&q);}
    if !matches!(req.method().as_str(),"GET"|"HEAD") {return text(405,"Method not allowed");}
    read(service,req,&q).unwrap_or_else(|_|text(404,"Not found"))
}

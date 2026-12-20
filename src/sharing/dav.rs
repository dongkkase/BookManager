//! Read-only WebDAV over the same library boundaries as the catalogue.
mod auth;
pub(super) use auth::Auth;
use super::{Options,scope::Scope,wire::*};
use std::{fs::{self,Metadata},path::PathBuf,time::UNIX_EPOCH};
use percent_encoding::percent_decode_str;
use chrono::{DateTime,Utc};

const XML:&str="application/xml; charset=utf-8";
const METHODS:&str="OPTIONS, GET, HEAD, PROPFIND, LOCK, UNLOCK";

struct Entry {
    path:Option<PathBuf>,
    name:String,
    href:String,
    meta:Option<Metadata>,
}

impl Entry {
    fn new(scope:&Scope,path:PathBuf)->Option<Self> {
        let (i,path,meta)=scope.path(&path).ok()?;
        let root=&scope.roots[i];
        let mut href=format!("/{}/",encode(&root.share));
        let mut name=root.share.clone();
        let mut parts=path.strip_prefix(&root.path).ok()?.iter().peekable();
        while let Some(part)=parts.next() {
            name=part.to_str()?.to_owned();
            href.push_str(&encode(&name));
            if parts.peek().is_some() || meta.is_dir() {href.push('/');}
        }
        Some(Self{path:Some(path),name,href,meta:Some(meta)})
    }

    fn parse(scope:&Scope,path:&str)->Option<Self> {
        if path=="/" {return Some(Self{path:None,name:"BookManager Library".into(),href:"/".into(),meta:None});}
        let names=path.strip_prefix('/')?.trim_end_matches('/').split('/')
            .map(|part|percent_decode_str(part).decode_utf8().ok()).collect::<Option<Vec<_>>>()?;
        let request=scope.share_path(&names.iter().map(|p|p.as_ref()).collect::<Vec<_>>()).ok()?;
        Self::new(scope,request)
    }

    fn children(&self,scope:&Scope)->std::io::Result<Vec<Self>> {
        let mut items=if let Some(path)=&self.path {
            if self.meta.as_ref().is_some_and(Metadata::is_file) {return Ok(Vec::new());}
            let mut items=Vec::new();
            for entry in fs::read_dir(path)?.flatten() {
                if let Some(child)=Self::new(scope,entry.path()) {
                    if items.len()>=50_000 {return Err(std::io::ErrorKind::FileTooLarge.into());}
                    items.push(child);
                }
            }
            items
        } else {
            scope.roots.iter().filter_map(|root|Self::new(scope,root.path.clone())).collect()
        };
        items.sort_by(|left,right|leaf::comic::natural(&left.name,&right.name));
        Ok(items)
    }

    fn xml(&self)->String {
        let attrs=self.meta.as_ref();
        let created=attrs.and_then(|m|m.created().ok()).unwrap_or(UNIX_EPOCH);
        let created=DateTime::<Utc>::from(created).to_rfc3339_opts(chrono::SecondsFormat::Millis,true);
        let modified=attrs.map_or_else(||httpdate::fmt_http_date(UNIX_EPOCH),date);
        let mut kind="<d:collection/>".to_owned();
        let mut extra=String::new();
        let mut length=0;
        if let Some(attrs)=attrs.filter(|m|m.is_file()) {
            kind.clear();
            length=attrs.len();
            extra=format!("<d:getetag>{}</d:getetag><d:getcontenttype>application/octet-stream</d:getcontenttype>",escape(&etag(attrs)));
        }
        let name=escape(&self.name);
        let href=escape(&self.href);
        format!("<d:response><d:href>{href}</d:href><d:propstat><d:prop><d:displayname>{name}</d:displayname>\
            <d:creationdate>{created}</d:creationdate><d:getcontentlength>{length}</d:getcontentlength>\
            <d:getlastmodified>{modified}</d:getlastmodified><d:resourcetype>{kind}</d:resourcetype>{extra}\
            <d:supportedlock/><d:lockdiscovery/></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>")
    }
}

fn handle(req:&Query,scope:&Scope,opts:&Options,auth:&Auth)->Reply {
    let method=req.method().as_str();
    if method=="OPTIONS" {return text(204,"");}
    if !auth.accepts(req,opts) {return auth.challenge();}
    if !matches!(method,"PROPFIND"|"LOCK"|"UNLOCK"|"GET"|"HEAD") {return text(405,"Read only");}
    if scope.roots.is_empty() {return text(503,"No libraries");}
    let Some(target)=Entry::parse(scope,req.uri().path()) else {return text(404,"Not found");};
    match method {
        "UNLOCK"=>text(204,""),
        "LOCK"=>{
            // Compatibility token only. It grants no write access.
            let token=format!("opaquelocktoken:{}",uuid::Uuid::new_v4());
            let body=format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><d:prop xmlns:d=\"DAV:\"><d:lockdiscovery>\
                <d:activelock><d:locktype><d:write/></d:locktype><d:lockscope><d:exclusive/></d:lockscope>\
                <d:depth>0</d:depth><d:timeout>Second-300</d:timeout><d:locktoken><d:href>{token}</d:href></d:locktoken>\
                <d:lockroot><d:href>{}</d:href></d:lockroot></d:activelock></d:lockdiscovery></d:prop>",escape(&target.href));
            let mut res=reply(200,XML,body);
            set(&mut res,"lock-token",&format!("<{token}>"));
            res
        }
        "PROPFIND"=>{
            let depth=header(req,"depth").unwrap_or("1").to_ascii_lowercase();
            if !matches!(depth.as_str(),"0"|"1"|"infinity") {return text(403,"Invalid depth");}
            let mut xml=String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?><d:multistatus xmlns:d=\"DAV:\">");
            xml.push_str(&target.xml());
            if depth!="0" {
                let Ok(items)=target.children(scope) else {return text(507,"Cannot list folder");};
                for item in items {
                    xml.push_str(&item.xml());
                    if xml.len()>32*1024*1024 {return text(507,"Too many items");}
                }
            }
            xml.push_str("</d:multistatus>");
            reply(207,XML,xml)
        }
        _ if target.meta.as_ref().is_some_and(Metadata::is_file)=>{
            let Some(path)=target.path else {return text(404,"Not found");};
            let Ok((path,opened))=scope.open(&path) else {return text(404,"Not found");};
            file(req,&path,opened,"application/octet-stream",true)
        }
        _=>{
            let Ok(items)=target.children(scope) else {return text(507,"Cannot list folder");};
            let mut html=format!("<!doctype html><meta charset=\"utf-8\"><title>BookManager</title><h1>{}</h1><ul>",escape(&target.name));
            for item in items {
                html.push_str(&format!("<li><a href=\"{}\">{}</a></li>",escape(&item.href),escape(&item.name)));
                if html.len()>16*1024*1024 {return text(507,"Too many items");}
            }
            html.push_str("</ul>");
            reply(200,"text/html; charset=utf-8",html)
        }
    }
}

pub(super) fn serve(req:&Query,scope:&Scope,opts:&Options,auth:&Auth)->Reply {
    let mut res=handle(req,scope,opts,auth);
    for (key,value) in [("dav","1,2"),("ms-author-via","DAV"),("allow",METHODS),("public",METHODS)] {set(&mut res,key,value);}
    res
}

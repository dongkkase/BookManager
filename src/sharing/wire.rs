//! Large books and multipart WebDAV ranges stream from the same open file.
use std::{collections::VecDeque,fs::{File,Metadata},io,path::Path,time::UNIX_EPOCH};
use futures_util::{TryStreamExt,stream};
use hyper::{Request,Response,body::{Bytes,Frame},header};
use http_body_util::{BodyExt,Full,StreamBody,combinators::UnsyncBoxBody};
use tokio::io::{AsyncReadExt,AsyncSeekExt};
use percent_encoding::{AsciiSet,NON_ALPHANUMERIC,utf8_percent_encode};

pub(super) type Query=Request<Bytes>;
pub(super) type Reply=Response<UnsyncBoxBody<Bytes,io::Error>>;

pub(super) fn reply(status:u16,mime:&str,body:impl Into<Bytes>)->Reply {
    let data=body.into();
    let length=data.len().to_string();
    let mut message=Response::new(Full::new(data).map_err(|never|match never {}).boxed_unsync());
    *message.status_mut()=hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    set(&mut message,"content-type",mime);
    set(&mut message,"content-length",&length);
    message
}

pub(super) fn text(status:u16,message:&str)->Reply {
    reply(status,"text/plain; charset=utf-8",message.to_owned())
}

pub(super) fn set(reply:&mut Reply,key:&'static str,value:&str) {
    if let Ok(v)=header::HeaderValue::from_str(value) {reply.headers_mut().insert(key,v);}
}

pub(super) fn header<'a>(req:&'a Query,key:&str)->Option<&'a str> {
    req.headers().get(key).and_then(|v|v.to_str().ok())
}

pub(super) fn encode(s:&str)->String {
    const RESERVED:&AsciiSet=&NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');
    utf8_percent_encode(s,RESERVED).to_string()
}

pub(super) fn escape(value:&str)->String {
    value.chars().filter(|c|!c.is_control() || matches!(c,'\t'|'\n'|'\r')).collect::<String>()
        .replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;")
}

pub(super) fn date(meta:&Metadata)->String {
    httpdate::fmt_http_date(meta.modified().unwrap_or(UNIX_EPOCH).max(UNIX_EPOCH))
}

pub(super) fn etag(meta:&Metadata)->String {
    let time=meta.modified().ok().and_then(|t|t.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    format!("\"{:x}-{:x}\"",meta.len(),time.as_millis())
}

fn ranges(raw:&str,size:u64)->Option<Vec<(u64,u64)>> {
    let (unit,intervals)=raw.trim().split_once('=')?;
    if !unit.eq_ignore_ascii_case("bytes") || size==0 {return None;}
    let number=|n:&str|n.bytes().all(|b|b.is_ascii_digit()).then(||n.parse::<u64>().ok()).flatten();
    let mut result=Vec::new();
    for segment in intervals.split(',') {
        if result.len()>=16 {return None;}
        let (start,end)=segment.trim().split_once('-')?;
        let span=if start.is_empty() {
            let suffix=number(end)?;
            if suffix==0 {return None;}
            (size.saturating_sub(suffix),size-1)
        } else {
            let start=number(start)?;
            let end=if end.is_empty() {size-1}else{number(end)?.min(size-1)};
            if start>end {return None;}
            (start,end)
        };
        result.push(span);
    }
    Some(result)
}

enum Part {
    Header(Bytes),
    File(u64,u64),
}

impl Part {
    fn len(&self)->u64 {
        match self {Self::Header(b)=>b.len() as u64,Self::File(_,n)=>*n}
    }
}

fn transfer(file:File,parts:VecDeque<Part>)->UnsyncBoxBody<Bytes,io::Error> {
    let state=(tokio::fs::File::from_std(file),parts,0u64);
    let chunks=stream::try_unfold(state,|(mut file,mut parts,mut left)|async move {
        while left==0 {
            match parts.pop_front() {
                None=>return Ok::<_,io::Error>(None),
                Some(Part::Header(bytes))=>return Ok(Some((bytes,(file,parts,0)))),
                Some(Part::File(offset,len))=>{
                    file.seek(io::SeekFrom::Start(offset)).await?;
                    left=len;
                }
            }
        }
        let mut bytes=vec![0u8;left.min(64*1024) as usize];
        let n=file.read(&mut bytes).await?;
        if n==0 {return Err(io::ErrorKind::UnexpectedEof.into());}
        bytes.truncate(n);
        Ok(Some((Bytes::from(bytes),(file,parts,left-n as u64))))
    });
    StreamBody::new(chunks.map_ok(Frame::data)).boxed_unsync()
}

pub(super) fn file(req:&Query,path:&Path,file:File,mime:&str,attachment:bool)->Reply {
    let Ok(meta)=file.metadata() else {return text(404,"Not found");};
    let size=meta.len();
    let tag=etag(&meta);
    let modified=date(&meta);
    if header(req,"if-none-match").is_some_and(|v|v.split(',').any(|e|e.trim()=="*" || e.trim()==tag)) {
        let mut res=text(304,"");
        set(&mut res,"etag",&tag);
        res.headers_mut().remove(header::CONTENT_LENGTH);
        return res;
    }
    let mut parts=VecDeque::new();
    let mut res=if let Some(range)=header(req,"range")
        .filter(|_|header(req,"if-range").is_none_or(|check|check==tag || check==modified)) {
        let Some(intervals)=ranges(range,size) else {
            let mut res=text(416,"");
            set(&mut res,"content-range",&format!("bytes */{size}"));
            return res;
        };
        if let [(start,end)]=intervals.as_slice() {
            let mut res=reply(206,mime,"");
            set(&mut res,"content-range",&format!("bytes {start}-{end}/{size}"));
            parts.push_back(Part::File(*start,end-start+1));
            res
        } else {
            let boundary=uuid::Uuid::new_v4().simple();
            for (start,end) in intervals {
                parts.push_back(Part::Header(format!("--{boundary}\r\nContent-Type: {mime}\r\nContent-Range: bytes {start}-{end}/{size}\r\n\r\n").into()));
                parts.push_back(Part::File(start,end-start+1));
                parts.push_back(Part::Header(Bytes::from_static(b"\r\n")));
            }
            parts.push_back(Part::Header(format!("--{boundary}--\r\n").into()));
            reply(206,&format!("multipart/byteranges; boundary={boundary}"),"")
        }
    } else {
        parts.push_back(Part::File(0,size));
        reply(200,mime,"")
    };
    let Some(length)=parts.iter().try_fold(0u64,|total,p|total.checked_add(p.len())) else {return text(416,"");};
    set(&mut res,"content-length",&length.to_string());
    set(&mut res,"last-modified",&modified);
    set(&mut res,"etag",&tag);
    set(&mut res,"accept-ranges","bytes");
    if attachment {
        let name=path.file_name().unwrap_or_default().to_string_lossy();
        let fallback:String=name.chars().map(|c|if c.is_ascii_graphic() && c!='"' && c!='\\' {c}else{'_'}).collect();
        set(&mut res,"content-disposition",&format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{}",encode(&name)));
    }
    if req.method()!=hyper::Method::HEAD {*res.body_mut()=transfer(file,parts);}
    res
}

pub(super) fn redirect(target:&str)->Reply {
    let mut res=text(302,"Redirect");
    set(&mut res,"location",target);
    res
}

pub(super) fn json(status:u16,value:serde_json::Value)->Reply {
    reply(status,"application/json; charset=utf-8",value.to_string())
}

pub(super) struct Params(std::collections::HashMap<String,String>);

impl Params {
    pub fn new(req:&Query)->Option<Self> {
        let mut result=std::collections::HashMap::new();
        for (key,value) in url::form_urlencoded::parse(req.uri().query().unwrap_or_default().as_bytes()) {
            if result.len()>=32 || key.len()>128 || value.contains('\0') || result.insert(key.into_owned(),value.into_owned()).is_some() {
                return None;
            }
        }
        Some(Self(result))
    }

    pub fn get(&self,key:&str)->Option<&str> {self.0.get(key).map(String::as_str)}

    pub fn path(&self,key:&str)->Option<&Path> {self.get(key).filter(|s|!s.is_empty()).map(Path::new)}

    pub fn only(&self,fields:&[&str])->bool {self.0.keys().all(|key|fields.contains(&key.as_str()))}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn range_limits_and_headers()->anyhow::Result<()> {
        assert_eq!(ranges("bytes=-2,3-6,4-,4-99",8),Some(vec![(6,7),(3,6),(4,7),(4,7)]));
        for value in ["bytes=-0","bytes=3-2","bytes=+2-","bytes=8-","bytes=-","unit=2-","bytes=1--1"] {
            assert!(ranges(value,8).is_none());
        }
        assert!(ranges("bytes=0-",0).is_none());
        let tmp=tempfile::tempdir()?;
        let path=tmp.path().join("책 1.txt");
        std::fs::write(&path,"abcdefgh")?;
        let mut req=Request::new(Bytes::new());
        req.headers_mut().insert("range","bytes=0-2,6-7".parse()?);
        let res=file(&req,&path,File::open(&path)?,"text/plain",true);
        assert_eq!(res.status(),206);
        assert!(res.headers()["content-disposition"].to_str()?.contains("%EC%B1%85%201.txt"));
        let length=res.headers()["content-length"].to_str()?.parse::<usize>()?;
        let runtime=tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let body=runtime.block_on(res.into_body().collect())?.to_bytes();
        assert_eq!(body.len(),length);
        let body=std::str::from_utf8(&body)?;
        assert!(body.contains("\r\n\r\nabc\r\n") && body.contains("\r\n\r\ngh\r\n"));
        Ok(())
    }
}

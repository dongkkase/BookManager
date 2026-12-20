//! Read-only WebDAV. Validate each request against the credentials in use at
//! server start. The client address alone is never authorization.
use super::super::{Options,wire::{header,Query,Reply,text}};
use base64::{engine::general_purpose::STANDARD,Engine as _};
use md5::{Digest,Md5};
use std::{collections::HashMap,sync::Mutex,time::{Duration,Instant}};
use subtle::ConstantTimeEq;

const REALM:&str="BookManager";
const TTL:Duration=Duration::from_secs(600);
const LIMIT:usize=256;

struct Challenge {
    issued:Instant,
    last:u32,
}

#[derive(Default)]
pub(in crate::sharing) struct Auth(Mutex<HashMap<String,Challenge>>);

fn md5(value:&str)->String {Md5::digest(value.as_bytes()).iter().map(|b|format!("{b:02x}")).collect()}

fn fields(mut raw:&str)->Option<HashMap<String,String>> {
    let mut fields=HashMap::new();
    while !raw.trim().is_empty() && fields.len()<20 {
        let (key,tail)=raw.trim_start().split_once('=')?;
        let key=key.trim().to_ascii_lowercase();
        if key.is_empty() || fields.contains_key(&key) {return None;}
        let tail=tail.trim_start();
        let value=if let Some(tail)=tail.strip_prefix('"') {
            let mut chars=tail.chars();
            let mut value=String::new();
            loop {
                match chars.next()? {
                    '"'=>break,
                    '\\'=>value.push(chars.next()?),
                    ch=>value.push(ch),
                }
            }
            raw=chars.as_str().trim_start();
            if !raw.is_empty() {raw=raw.strip_prefix(',')?;}
            value
        } else {
            let (value,rest)=tail.split_once(',').unwrap_or((tail,""));
            raw=rest;
            value.trim().to_owned()
        };
        fields.insert(key,value);
    }
    raw.trim().is_empty().then_some(fields)
}

impl Auth {
    fn digest(&self,req:&Query,config:&Options,raw:&str)->Option<bool> {
        let f=fields(raw)?;
        let get=|name:&str|f.get(name).map(String::as_str);
        let nonce=get("nonce")?;
        let nc=get("nc")?;
        let cnonce=get("cnonce")?;
        let uri=get("uri")?;
        if uri!=req.uri().path_and_query()?.as_str() || get("username")?!=config.username
            || get("realm")?!=REALM || !get("qop")?.eq_ignore_ascii_case("auth")
            || cnonce.is_empty() || nc.len()!=8 || !nc.bytes().all(|b|b.is_ascii_hexdigit()) {return Some(false);}
        let counter=u32::from_str_radix(nc,16).ok()?;
        let mut issued=self.0.lock().ok()?;
        let challenge=issued.get_mut(nonce)?;
        if challenge.issued.elapsed()>TTL || counter<=challenge.last {return Some(false);}
        let base=md5(&format!("{}:{REALM}:{}",config.username,config.password));
        let ha1=match get("algorithm").unwrap_or("MD5").to_ascii_uppercase().as_str() {
            "MD5"=>base,
            "MD5-SESS"=>md5(&format!("{base}:{nonce}:{cnonce}")),
            _=>return Some(false),
        };
        let ha2=md5(&format!("{}:{uri}",req.method()));
        let expected=md5(&format!("{ha1}:{nonce}:{nc}:{cnonce}:auth:{ha2}"));
        let ok=bool::from(expected.as_bytes().ct_eq(get("response")?.as_bytes()));
        if ok {challenge.last=counter;}
        Some(ok)
    }

    pub(super) fn accepts(&self,req:&Query,config:&Options)->bool {
        let Some((scheme,value))=header(req,"authorization").and_then(|s|s.split_once(' ')) else {return false;};
        if scheme.eq_ignore_ascii_case("Digest") {return self.digest(req,config,value).unwrap_or(false);}
        if !scheme.eq_ignore_ascii_case("Basic") {return false;}
        let Ok(raw)=STANDARD.decode(value.trim()) else {return false;};
        let expected=format!("{}:{}",config.username,config.password);
        let latin1=raw.iter().map(|&ch|char::from(ch)).collect::<String>();
        bool::from(expected.as_bytes().ct_eq(&raw)|expected.as_bytes().ct_eq(latin1.as_bytes()))
    }

    pub(super) fn challenge(&self)->Reply {
        let mut res=text(401,"Authentication required");
        let headers=res.headers_mut();
        headers.append("www-authenticate",hyper::header::HeaderValue::from_static("Basic realm=\"BookManager\""));
        if let Ok(mut issued)=self.0.lock() {
            issued.retain(|_,v|v.issued.elapsed()<TTL);
            if issued.len()>=LIMIT && let Some(name)=issued.iter().min_by_key(|(_,v)|v.issued).map(|(k,_)|k.clone()) {
                issued.remove(&name);
            }
            let nonce=uuid::Uuid::new_v4().simple().to_string();
            let value=format!("Digest realm=\"{REALM}\", nonce=\"{nonce}\", algorithm=MD5, qop=\"auth\"");
            if let Ok(v)=value.parse() {
                issued.insert(nonce,Challenge{issued:Instant::now(),last:0});
                headers.append("www-authenticate",v);
            }
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_is_bound_to_the_route_and_rejects_reused_nonce_counts() {
        let options=Options::read(&serde_json::json!({"webdav_username":"reader","webdav_password":"sample"}));
        let auth=Auth::default();
        let challenges=auth.challenge();
        let digest=challenges.headers().get_all("www-authenticate").iter().filter_map(|v|v.to_str().ok())
            .find_map(|s|s.strip_prefix("Digest ")).unwrap();
        let challenge=fields(digest).unwrap();
        let nonce=&challenge["nonce"];
        let ha1=md5("reader:BookManager:sample");
        let ha2=md5("PROPFIND:/books/");
        let request=|uri:&str,n:u32|{
            let response=md5(&format!("{ha1}:{nonce}:{n:08x}:client:auth:{ha2}"));
            hyper::Request::builder().method("PROPFIND").uri(uri)
                .header("authorization",format!("Digest username=\"reader\", realm=\"BookManager\", nonce=\"{nonce}\", qop=auth, nc={n:08x}, cnonce=\"client\", uri=\"/books/\", response=\"{response}\""))
                .body(hyper::body::Bytes::new()).unwrap()
        };
        assert!(!auth.accepts(&request("/other/",1),&options));
        assert!(auth.accepts(&request("/books/",1),&options));
        assert!(!auth.accepts(&request("/books/",1),&options));
        assert!(auth.accepts(&request("/books/",2),&options));
        let empty=hyper::Request::new(hyper::body::Bytes::new());
        assert!(!auth.accepts(&empty,&options));
    }
}

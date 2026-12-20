//! Readive uses its own TLS identity, pairing session and device grants.
//! Unauthenticated OPDS/Web requests cannot reach these handlers.
use super::{net,tls,wire::{self,Query,Reply}};
use crate::shared::Shared;
use anyhow::{Context,Result,ensure};
use chrono::{DateTime,Utc};
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use std::{net::{Ipv4Addr,SocketAddr},sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}}};
use subtle::ConstantTimeEq;

#[derive(Clone,Copy,Debug)]
struct Fault(u16,&'static str);
impl std::fmt::Display for Fault {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {f.write_str(self.1)}
}
impl std::error::Error for Fault {}

macro_rules! guard {
    ($test:expr,$status:expr,$code:expr)=>{if !$test {return Err(Fault($status,$code).into());}};
}

mod policy;
mod identity;
mod pair;
mod store;
mod devices;
mod files;
mod browse;
mod preview;
mod readers;
mod stream;
mod transfer;
mod destination;
mod exchange;
pub(crate) use destination::{FolderItem,Pending,Page};
pub(crate) use transfer::{inspect,Plan,Progress,Summary};

use pair::Pairing;
use store::Store;
pub(crate) use pair::Prompt;
pub(crate) use policy::{Network,networks};
pub(crate) use devices::{Device,Overview,OverviewSettings};

fn now()->i64 {Utc::now().timestamp_millis()}
fn iso(t:i64)->String {
    DateTime::<Utc>::from_timestamp_millis(t).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Millis,true)
}
fn hex(bytes:&[u8])->String {
    use std::fmt::Write as _;
    let mut s=String::with_capacity(bytes.len()*2);
    for b in bytes {let _=write!(s,"{b:02x}");}
    s
}
fn hash(input:impl AsRef<[u8]>)->String {hex(&Sha256::digest(input.as_ref()))}
fn equal(a:&str,b:&str)->bool {bool::from(a.as_bytes().ct_eq(b.as_bytes()))}
fn token_chars(s:&str)->bool {s.bytes().all(|c|c.is_ascii_alphanumeric() || matches!(c,b'_'|b'-'))}
fn token_format(s:&str)->bool {s.len()==43 && token_chars(s)}
fn token()->Result<String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine as _};
    use ring::rand::{SecureRandom,SystemRandom};
    let mut bytes=[0;32];
    SystemRandom::new().fill(&mut bytes).map_err(|_|anyhow::anyhow!("연결 키를 만들 수 없습니다."))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn string<'a>(v:&'a Value,key:&str)->&'a str {v[key].as_str().unwrap_or_default()}
fn array(v:&Value)->&[Value] {v.as_array().map_or(&[],Vec::as_slice)}
fn only(v:&Value,allowed:&[&str])->bool {
    v.as_object().is_some_and(|o|o.keys().all(|key|allowed.contains(&key.as_str())))
}

struct Session {
    db:Store,
    link:Shared,
    catalog:browse::Catalog,
    transfers:transfer::Transfers,
    destinations:Mutex<destination::Browser>,
    exchange:exchange::Exchange,
    name:String,
    net:Network,
    port:u16,
    active:AtomicBool,
    pairing:Mutex<Pairing>,
    events:crossbeam_channel::Sender<&'static str>,
}

pub(crate) struct Server {
    inner:Arc<Session>,
    listener:Mutex<Option<net::Listener>>,
    pub url:String,
    pub qr:image::RgbaImage,
    pub logo:bool,
    pub events:crossbeam_channel::Receiver<&'static str>,
}

impl Server {
    pub fn start(link:Shared,network:Network,port:u16,previous:&OverviewSettings)->Result<Self> {
        ensure!(network.active() && network.permits(network.ip),"선택한 네트워크를 사용할 수 없습니다.");
        ensure!(port>=1024,"1024부터 65535까지의 포트를 입력하세요.");
        let db=Store::open(link.readive_home()?,true)?.context("Readive 연결 정보를 열 수 없습니다.")?;
        let (tls,fingerprint)=identity::server(&db,network.ip)?;
        let name=sysinfo::System::host_name().filter(|s|!s.trim().is_empty()).unwrap_or_else(||"BookManager".into())
            .chars().filter(|c|!c.is_control()).take(100).collect::<String>();
        let context=json!({"version":1,"serverId":db.server_id,"serverName":name,
            "host":network.ip.to_string(),"port":port,"certificateSha256":fingerprint});
        let secret=token()?;
        let (qr,logo)=identity::qr(&context,&secret)?;
        let (tx,events)=crossbeam_channel::bounded(128);
        let inner=Arc::new(Session{active:AtomicBool::new(false),db,name,net:network,port,
            link:link.clone(),catalog:browse::Catalog::new()?,transfers:transfer::Transfers::default(),
            destinations:Mutex::new(destination::Browser::default()),exchange:exchange::Exchange::default(),
            pairing:Mutex::new(Pairing::new(context,&secret)),events:tx});
        let service=inner.clone();
        let listener=net::Listener::start_direct(inner.net.ip,port,tls,Arc::new(move|req,addr|service.serve(req,addr)))?;
        let url=format!("https://{}",listener.address);
        link.save_readive(previous,inner.net.ip,port)?;
        inner.active.store(true,Ordering::Release);
        Ok(Self{inner,listener:Mutex::new(Some(listener)),url,qr,logo,events})
    }

    pub fn running(&self)->bool {self.listener.lock().is_ok_and(|slot|slot.as_ref().is_some_and(net::Listener::running))}

    pub fn prompt(&self)->Option<Option<Prompt>> {Some(self.inner.pairing.try_lock().ok()?.prompt(now()))}
    pub fn decide(&self,prompt:&Prompt,approve:bool)->Result<()> {
        self.inner.pair()?.decide(prompt,approve,now()).context("만료되었거나 취소된 등록 요청입니다.")
    }
    pub fn stop(&self)->Result<()> {
        self.inner.active.store(false,Ordering::Release);
        let server=self.listener.lock().map_err(|_|anyhow::anyhow!("연결 상태를 확인하세요."))?.take();
        if let Some(listener)=server {listener.stop()?;}
        Ok(())
    }
}

impl Drop for Server {
    fn drop(&mut self) {self.inner.active.store(false,Ordering::Release);}
}

impl Session {
    fn pair(&self)->Result<std::sync::MutexGuard<'_,Pairing>> {
        self.pairing.lock().map_err(|_|anyhow::anyhow!("등록 상태를 확인하세요."))
    }
    fn live(&self)->Result<()> {
        guard!(self.active.load(Ordering::Acquire),409,"server_not_running");
        guard!(self.net.active(),403,"lan_only");
        Ok(())
    }

    fn serve(self:&Arc<Self>,req:Query,addr:SocketAddr)->Reply {
        let mut response=self.dispatch(&req,addr).unwrap_or_else(|error|{
            let &Fault(status,code)=error.downcast_ref::<Fault>().unwrap_or(&Fault(500,"internal_error"));
            if status>=500 {let _=self.events.try_send("Readive 요청을 처리하지 못했습니다.");}
            wire::json(status,json!({"error":code}))
        });
        wire::set(&mut response,"cache-control","no-store");
        wire::set(&mut response,"connection","close");
        response
    }

    fn dispatch(self:&Arc<Self>,req:&Query,addr:SocketAddr)->Result<Reply> {
        let SocketAddr::V4(source)=addr else{return Err(Fault(403,"lan_only").into());};
        guard!(self.net.permits(*source.ip()),403,"lan_only");
        self.live()?;
        let method=req.method().as_str();
        guard!(matches!(method,"GET"|"POST") && !req.headers().contains_key("origin"),403,"request_not_allowed");
        guard!(wire::header(req,"host")==Some(&format!("{}:{}",self.net.ip,self.port)),403,"request_not_allowed");
        let path=req.uri().path().strip_prefix("/readive/v1/").ok_or(Fault(404,"not_found"))?;
        guard!(req.uri().query().is_none() || (method=="GET" && path.starts_with("libraries/") &&
            path.ends_with("/entries")),400,"query_not_allowed");
        let body=if method=="POST" && !req.body().is_empty() {
            guard!(!req.headers().contains_key("content-encoding"),415,"unsupported_encoding");
            serde_json::from_slice(req.body()).map_err(|_|Fault(400,"invalid_json"))?
        }else{json!({})};
        let respond=|v|Ok(wire::json(200,v));
        if method=="POST" {
            match path {
                "manual-pair"=>return respond(self.pair()?.begin(&body,now())?),
                "pair"=>return respond(self.register(&body,*source.ip())?),
                _=>{}
            }
            if let Some((id,action))=path.strip_prefix("manual-pair/").and_then(|s|s.split_once('/'))
                && matches!(action,"status"|"cancel") {
                return respond(self.pair()?.check(id,&body,action=="cancel",now())?);
            }
        }
        let device=self.authenticate(req)?;
        if let Some(suffix)=path.strip_prefix("jobs/") {return self.job(req,&device,suffix,&body);}
        match (method,path) {
            ("GET","jobs")=>respond(self.jobs(&device)?),
            ("POST","opds-bind")=>respond(self.bind_download(req,&device,&body)?),
            ("POST","reading-activity")=>respond(self.activity(req,&device,&body)?),
            ("POST","reading")=>respond(self.readings(req,&device,&body)?),
            ("POST","ratings")=>respond(self.ratings(req,&device,&body)?),
            ("GET","destination-requests")=>respond(self.destinations.lock().map_err(|_|Fault(409,"destination_unavailable"))?.list(&device)),
            ("POST",p) if p.starts_with("destinations/")=>respond(self.destinations.lock().map_err(|_|Fault(409,"destination_unavailable"))?
                .answer(&device,p.trim_start_matches("destinations/"),&body)?),
            (_,p) if p=="libraries" || p.starts_with("libraries/") || p.starts_with("readers/")=>
                self.browse(req,&device,path,&body),
            _=>Err(Fault(404,"not_found").into()),
        }
    }
}

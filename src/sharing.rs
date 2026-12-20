//! Optional listeners are started explicitly from the sharing workspace.
//! Readers on the network have no direct access to application preferences.
mod config;
mod catalog;
mod opds;
mod pages;
mod tags;
mod dav;
pub(crate) mod direct;
mod net;
pub(crate) mod scope;
mod tls;
mod wire;
mod web;

pub(crate) use config::{Options,Protocol,Interface,interfaces};
use crate::{import::Identity,profile,shared::Shared};
use anyhow::{Result,ensure};
use std::sync::{Arc,Mutex};
use wire::{Query,Reply,text};

pub(crate) struct Log {
    pub kind:Protocol,
    pub method:&'static str,
    pub status:u16,
}

struct Session {
    options:Options,
    protocol:Protocol,
    scope:scope::Scope,
    link:Shared,
    version:Mutex<Identity>,
    auth:dav::Auth,
    client:Option<web::Client>,
    searches:tokio::sync::Semaphore,
    log:crossbeam_channel::Sender<Log>,
}

impl Session {
    fn current(&self)->Result<bool> {
        let mut last=self.version.lock().map_err(|_|anyhow::anyhow!("공유 상태를 확인하세요."))?;
        if self.link.sharing_version()?==*last {return Ok(true);}
        let (scope,policy,version)=self.link.sharing_scope()?;
        if scope.roots!=self.scope.roots || policy.address!=self.options.address || policy.tls!=self.options.tls
            || policy.ports[self.protocol as usize]!=self.options.ports[self.protocol as usize]
            || (self.protocol==Protocol::Dav && (policy.username!=self.options.username || policy.password!=self.options.password)) {
            return Ok(false);
        }
        *last=version;
        Ok(true)
    }

    fn allowed(&self,req:&Query)->bool {
        let ip=self.options.address;
        let port=self.options.ports[self.protocol as usize];
        let host=format!("{ip}:{port}");
        let local=format!("localhost:{port}");
        let Some(raw)=wire::header(req,"host") else {return req.version()==hyper::Version::HTTP_10;};
        if raw!=host && (!ip.is_loopback() || raw!=local) {return false;}
        let scheme=if self.options.tls {"https"}else{"http"};
        wire::header(req,"origin").is_none_or(|origin|origin==format!("{scheme}://{raw}"))
    }

    fn serve(&self,req:&Query)->Reply {
        let response=if !self.allowed(req) {text(403,"Forbidden")}
        else if !self.current().unwrap_or(false) {text(503,"Restart sharing to apply the new settings")}
        else {
            match self.protocol {
                Protocol::Dav=>dav::serve(req,&self.scope,&self.options,&self.auth),
                Protocol::Opds=>opds::serve(self,req),
                Protocol::Web=>web::serve(self,req),
            }
        };
        let method=match req.method().as_str() {
            "GET"=>"GET","POST"=>"POST","HEAD"=>"HEAD","PROPFIND"=>"PROPFIND","OPTIONS"=>"OPTIONS",
            "LOCK"=>"LOCK","UNLOCK"=>"UNLOCK",_=>"HTTP",
        };
        let _=self.log.try_send(Log{kind:self.protocol,method,status:response.status().as_u16()});
        response
    }
}

pub(crate) struct Server {
    listener:net::Listener,
    pub url:String,
}

impl Server {
    pub fn start(link:Shared,protocol:Protocol,expected:&Options,log:crossbeam_channel::Sender<Log>)->Result<Self> {
        let (scope,options,version)=link.sharing_scope()?;
        ensure!(&options==expected,"공유 설정이 바뀌었습니다. 다시 확인해 주세요.");
        ensure!(!scope.roots.is_empty(),"공유할 라이브러리 폴더가 없습니다.");
        options.check(protocol)?;
        let ip=options.address;
        ensure!(interfaces().iter().any(|device|device.ip==ip),"선택한 네트워크가 없습니다.");
        let port=options.ports[protocol as usize];
        let secure=options.tls;
        let tls=secure.then(||tls::acceptor(&profile::root().join("sharing"),ip)).transpose()
            .map_err(|_|anyhow::anyhow!("공유 인증서를 확인할 수 없습니다."))?;
        let client=(protocol==Protocol::Web).then(web::Client::load).transpose()?;
        let session=Session{protocol,scope,options,link,client,version:Mutex::new(version),auth:Default::default(),searches:tokio::sync::Semaphore::new(4),log};
        let listener=net::Listener::start(ip,port,tls,Arc::new(move|req,_|session.serve(&req)))?;
        let url=protocol.url(ip,listener.address.port(),secure);
        Ok(Self{listener,url})
    }

    pub fn running(&self)->bool {self.listener.running()}

    pub fn stop(self)->Result<()> {self.listener.stop()}
}

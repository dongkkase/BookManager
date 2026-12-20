//! The HTTP loop owns the listener and its connections. No work is performed
//! on the GPUI thread and a stopped server cannot accept another request.
use super::wire::{self,Query,Reply};
use anyhow::{Context,Result,ensure};
use http_body_util::{BodyExt,Limited};
use hyper::{Request,body::Incoming,server::conn::http1,service::service_fn};
use hyper_util::rt::{TokioIo,TokioTimer};
use std::{convert::Infallible,net::{Ipv4Addr,SocketAddr,TcpListener},sync::Arc,thread,time::Duration};
use tokio::{io::{AsyncRead,AsyncWrite},sync::oneshot,task::JoinSet,time::timeout};
use tokio_rustls::TlsAcceptor;

type Handler=Arc<dyn Fn(Query,SocketAddr)->Reply+Send+Sync>;

#[derive(Clone)]
struct Client(Arc<std::sync::atomic::AtomicBool>);

struct OnDisconnect(Client);
impl Drop for OnDisconnect {
    fn drop(&mut self){self.0.0.store(true,std::sync::atomic::Ordering::Release);}
}

pub(super) fn disconnected(req:&Query)->bool {
    req.extensions().get::<Client>().is_some_and(|flag|flag.0.load(std::sync::atomic::Ordering::Acquire))
}

pub(super) struct Listener {
    cancel:Option<oneshot::Sender<()>>,
    worker:Option<thread::JoinHandle<()>>,
    pub(super) address:SocketAddr,
}

impl Listener {
    pub fn start(ip:Ipv4Addr,port:u16,tls:Option<TlsAcceptor>,handler:Handler)->Result<Self> {
        Self::listen(ip,port,tls,handler,false)
    }

    pub fn start_direct(ip:Ipv4Addr,port:u16,tls:TlsAcceptor,handler:Handler)->Result<Self> {
        Self::listen(ip,port,Some(tls),handler,true)
    }

    fn listen(ip:Ipv4Addr,port:u16,tls:Option<TlsAcceptor>,handler:Handler,direct:bool)->Result<Self> {
        ensure!(!ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast(),"네트워크 주소를 선택하세요.");
        let listener=TcpListener::bind((ip,port)).map_err(|err|match err.kind() {
            std::io::ErrorKind::AddrInUse=>anyhow::anyhow!("{port} 포트를 이미 사용 중입니다."),
            std::io::ErrorKind::AddrNotAvailable=>anyhow::anyhow!("선택한 주소가 사라졌습니다. 네트워크를 다시 선택하세요."),
            _=>anyhow::anyhow!("선택한 네트워크와 포트로 서버를 열 수 없습니다."),
        })?;
        listener.set_nonblocking(true)?;
        let address=listener.local_addr()?;
        let (tx,rx)=oneshot::channel();
        let (ready,signal)=crossbeam_channel::bounded::<bool>(1);
        let worker=thread::Builder::new().name("book-share".to_owned()).spawn(move ||{
            let Ok(runtime)=tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(12).build() else {return;};
            runtime.block_on(async move {
                let Ok(listener)=tokio::net::TcpListener::from_std(listener) else {return;};
                if ready.send(true).is_err() {return;}
                serve(listener,handler,tls,rx,direct).await;
            });
            runtime.shutdown_timeout(Duration::from_secs(1));
        })?;
        signal.recv_timeout(Duration::from_secs(5)).context("공유 서버 시작을 확인하지 못했습니다.")?;
        Ok(Self{cancel:Some(tx),worker:Some(worker),address})
    }

    pub fn running(&self)->bool {self.worker.as_ref().is_some_and(|worker|!worker.is_finished())}

    pub fn stop(mut self)->Result<()> {
        if let Some(stop)=self.cancel.take() {let _=stop.send(());}
        if let Some(worker)=self.worker.take() {
            worker.join().map_err(|_|anyhow::anyhow!("공유 서버가 예기치 않게 종료되었습니다."))?;
        }
        Ok(())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some(stop)=self.cancel.take() {let _=stop.send(());}
    }
}

async fn serve(listener:tokio::net::TcpListener,handler:Handler,tls:Option<TlsAcceptor>,mut cancel:oneshot::Receiver<()>,direct:bool) {
    let mut clients=JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _=&mut cancel=>break,
            Some(_)=clients.join_next(),if !clients.is_empty()=>{},
            accepted=listener.accept(),if clients.len()<48=>{
                let (io,peer)=match accepted {
                    Ok(pair)=>pair,
                    Err(e) if e.kind()==std::io::ErrorKind::ConnectionAborted=>continue,
                    Err(_)=>break,
                };
                let service=handler.clone();
                let tls=tls.clone();
                clients.spawn(async move {
                    if let Some(acceptor)=tls {
                        if let Ok(Ok(tls))=timeout(Duration::from_secs(10),acceptor.accept(io)).await {
                            connection(tls,peer,service,direct).await;
                        }
                    } else {connection(io,peer,service,direct).await;}
                });
            }
        }
    }
    clients.shutdown().await;
}

async fn connection<T:AsyncRead+AsyncWrite+Unpin+'static>(socket:T,peer:SocketAddr,service:Handler,direct:bool) {
    let answer=service_fn(move|request|exchange(request,peer,service.clone(),direct));
    let mut builder=http1::Builder::new();
    builder.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(10)).max_buf_size(32*1024);
    let connection=builder.serve_connection(TokioIo::new(socket),answer);
    let _=timeout(Duration::from_secs(60*60),connection).await;
}

async fn exchange(req:Request<Incoming>,peer:SocketAddr,handler:Handler,direct:bool)->Result<Reply,Infallible> {
    if req.uri().path().len()>8192 {return Ok(wire::text(414,"URI too long"));}
    let (parts,body)=req.into_parts();
    let limit=if direct {4*1024*1024}else{512*1024};
    let body=match timeout(Duration::from_secs(20),Limited::new(body,limit).collect()).await {
        Ok(Ok(data))=>data.to_bytes(),
        Ok(Err(_)) if direct=>{
            let mut reply=wire::json(413,serde_json::json!({"error":"body_too_large"}));
            wire::set(&mut reply,"cache-control","no-store");
            return Ok(reply);
        }
        Ok(Err(_))=>return Ok(wire::text(413,"Payload too large")),
        Err(_)=>return Ok(wire::text(408,"Request timed out")),
    };
    let mut req=Request::from_parts(parts,body);
    // Dropping an HTTP future does not abort a spawn_blocking worker.
    let _client=direct.then(||{
        let flag=Client(Arc::new(std::sync::atomic::AtomicBool::new(false)));
        req.extensions_mut().insert(flag.clone());
        OnDisconnect(flag)
    });
    let result=tokio::task::spawn_blocking(move ||handler(req,peer)).await;
    let mut reply=result.unwrap_or_else(|_|wire::text(500,"Request failed"));
    wire::set(&mut reply,"x-content-type-options","nosniff");
    wire::set(&mut reply,"referrer-policy","no-referrer");
    if !reply.headers().contains_key("cache-control") {wire::set(&mut reply,"cache-control","private, no-store");}
    Ok(reply)
}

//! One native window per writable profile. Handoff starts before loading
//! the catalog, so a second launch can finish while the first is still busy.
//! Only a random endpoint and its capability go in the profile. Book names
//! travel over a private local connection and never go in a launch log.
use crate::profile;
use anyhow::{Context,Result,ensure};
use async_channel::Sender;
use std::{fs::{File,TryLockError},path::{Path,PathBuf},thread,time::Duration};
use tokio::{io::{AsyncRead,AsyncReadExt,AsyncWrite,AsyncWriteExt},runtime::Builder,sync::oneshot,time::timeout};
use uuid::Uuid;

const MAX_REQUEST:usize=1024*1024;
const MAX_PATHS:usize=2048;
const WAIT:Duration=Duration::from_secs(4);
type Requests=Sender<Vec<PathBuf>>;

#[cfg(unix)]
mod local {
    use super::*;
    use std::{fs,os::unix::fs::DirBuilderExt};
    use tokio::net::{UnixListener,UnixStream};

    // AF_UNIX limits the address length. The random directory is private
    // even if a user's application support path is hundreds of bytes long.
    fn directory(id:Uuid)->PathBuf {PathBuf::from("/tmp").join(format!("bm-{}",id.simple()))}
    pub(super) struct Listener {
        socket:UnixListener,
        folder:PathBuf,
    }

    impl Listener {
        pub(super) fn bind(id:Uuid)->Result<Self>{
            let folder=directory(id);
            fs::DirBuilder::new().mode(0o700).create(&folder)?;
            let socket=match UnixListener::bind(folder.join("open")) {
                Ok(s)=>s,
                Err(e)=>{let _=fs::remove_dir(&folder);return Err(e.into());}
            };
            Ok(Self{socket,folder})
        }
        pub(super) async fn accept(&mut self)->Result<UnixStream>{Ok(self.socket.accept().await?.0)}
    }
    impl Drop for Listener {
        fn drop(&mut self){
            let _=fs::remove_file(self.folder.join("open"));
            let _=fs::remove_dir(&self.folder);
        }
    }
    pub(super) async fn connect(id:Uuid)->Result<UnixStream>{
        Ok(UnixStream::connect(directory(id).join("open")).await?)
    }
}

#[cfg(windows)]
mod local {
    use super::*;
    use tokio::net::windows::named_pipe::{ClientOptions,NamedPipeClient,NamedPipeServer,ServerOptions};
    use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;

    fn name(id:Uuid)->String {format!(r"\\.\pipe\BookManager.Native.{}",id.simple())}

    pub(super) struct Listener {pipe:NamedPipeServer,addr:String}
    impl Listener {
        pub(super) fn bind(id:Uuid)->Result<Self>{
            let addr=name(id);
            let pipe=ServerOptions::new().first_pipe_instance(true).reject_remote_clients(true).create(&addr)?;
            Ok(Self{pipe,addr})
        }
        pub(super) async fn accept(&mut self)->Result<NamedPipeServer>{
            self.pipe.connect().await?;
            let next=ServerOptions::new().reject_remote_clients(true).create(&self.addr)?;
            Ok(std::mem::replace(&mut self.pipe,next))
        }
    }
    pub(super) async fn connect(id:Uuid)->Result<NamedPipeClient>{
        loop {
            match ClientOptions::new().open(name(id)) {
                Err(e) if e.raw_os_error()==Some(ERROR_PIPE_BUSY as i32)=>tokio::time::sleep(Duration::from_millis(20)).await,
                other=>return Ok(other?),
            }
        }
    }
}

#[derive(Clone,Copy)]
struct Endpoint {id:Uuid,ticket:Uuid}
impl Endpoint {
    fn encode(self)->[u8;32]{
        let mut bytes=[0;32];
        bytes[..16].copy_from_slice(self.id.as_bytes());
        bytes[16..].copy_from_slice(self.ticket.as_bytes());
        bytes
    }

    fn read(path:&Path)->Result<Self>{
        use std::io::Read;
        ensure!(!path.is_symlink(),"실행 중인 앱의 연결 정보를 확인하세요.");
        let mut bytes=[0;32];
        File::open(path)?.read_exact(&mut bytes)?;
        Ok(Self{id:Uuid::from_slice(&bytes[..16])?,ticket:Uuid::from_slice(&bytes[16..])?})
    }

    async fn forward(self,paths:&[PathBuf])->Result<()>{
        validate(paths)?;
        let payload=serde_json::to_vec(paths)?;
        ensure!(payload.len()<=MAX_REQUEST,"한 번에 전달할 수 있는 경로 길이를 초과했습니다.");
        let mut client=local::connect(self.id).await?;
        client.write_all(self.ticket.as_bytes()).await?;
        client.write_u32(payload.len() as u32).await?;
        client.write_all(&payload).await?;
        client.flush().await?;
        ensure!(client.read_u8().await?==1,"실행 중인 앱이 파일을 받지 못했습니다.");
        Ok(())
    }

    async fn receive(self,mut stream:impl AsyncRead+AsyncWrite+Unpin,tx:&Requests)->Result<()> {
        let mut ticket=[0;16];
        stream.read_exact(&mut ticket).await?;
        ensure!(&ticket==self.ticket.as_bytes(),"잘못된 실행 요청입니다.");
        let len=stream.read_u32().await? as usize;
        ensure!((2..=MAX_REQUEST).contains(&len),"잘못된 실행 요청 크기입니다.");
        let mut buf=vec![0;len];
        stream.read_exact(&mut buf).await?;
        let paths=serde_json::from_slice::<Vec<PathBuf>>(&buf)?;
        validate(&paths)?;
        tx.try_send(paths).map_err(|_|anyhow::anyhow!("열기 요청을 받을 수 없습니다."))?;
        stream.write_u8(1).await?;
        stream.flush().await?;
        Ok(())
    }
}

fn validate(paths:&[PathBuf])->Result<()>{
    ensure!(paths.len()<=MAX_PATHS,"선택한 파일이 너무 많습니다.");
    for path in paths {
        ensure!(path.is_absolute() && path.to_str().is_some_and(|s|!s.contains('\0')),"전체 경로를 확인하세요.");
    }
    Ok(())
}

pub(crate) struct Session {
    _owner:File,
    stop:Option<oneshot::Sender<()>>,
    thread:Option<thread::JoinHandle<()>>,
}

impl Drop for Session {
    fn drop(&mut self){
        if let Some(tx)=self.stop.take(){let _=tx.send(());}
        if let Some(worker)=self.thread.take(){let _=worker.join();}
    }
}

/// None means the primary process has accepted all paths (or a focus request).
pub(crate) fn register(root:&Path,tx:Requests,paths:&[PathBuf])->Result<Option<Session>>{
    profile::ensure_private(root)?;
    // Serialize publication too. A contender should not see a stale endpoint
    // while the new primary holds the lock but is still creating its listener.
    let gate=profile::open_private(&root.join("Launch.lock"))?;
    gate.lock()?;
    let owner=profile::open_private(&root.join("Session.lock"))?;
    let endpoint_file=root.join("Session.local");
    let runtime=Builder::new_current_thread().enable_io().enable_time().build()?;
    match owner.try_lock(){
        Ok(())=>{}
        Err(TryLockError::Error(e))=>return Err(e.into()),
        Err(TryLockError::WouldBlock)=>{
            let peer=Endpoint::read(&endpoint_file)?;
            runtime.block_on(async {timeout(WAIT,peer.forward(paths)).await})
                .context("실행 중인 BookManager에서 응답이 없습니다.")??;
            return Ok(None);
        }
    }
    let endpoint=Endpoint{id:Uuid::new_v4(),ticket:Uuid::new_v4()};
    let mut listener={
        let _entered=runtime.enter();
        local::Listener::bind(endpoint.id)?
    };
    profile::publish(&endpoint_file,&endpoint.encode())?;
    let (stop,mut shutdown)=oneshot::channel();
    let worker=thread::Builder::new().name("open-files".into()).spawn(move||runtime.block_on(async move{
        loop {
            let receive=async {
                match listener.accept().await {
                    Ok(stream)=>{let _=timeout(WAIT,endpoint.receive(stream,&tx)).await;}
                    Err(_)=>tokio::time::sleep(Duration::from_millis(200)).await,
                }
            };
            tokio::select!{
                _=&mut shutdown=>break,
                _=receive=>if tx.is_closed(){break;},
            }
        }
    })).context("파일 열기 요청을 받을 수 없습니다.")?;
    Ok(Some(Session{_owner:owner,stop:Some(stop),thread:Some(worker)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore="requires a private local socket or named pipe"]
    fn buffered_during_initialization_relative_paths_rejected_and_lock_released()->Result<()>{
        let dir=tempfile::tempdir()?;
        let root=dir.path().join("profile".repeat(22));
        let (tx,rx)=async_channel::bounded(16);
        let first=register(&root,tx.clone(),&[])?.unwrap();
        let paths=vec![root.join("제목 & space #.EPUB"),root.join("two.pdf")];
        assert!(register(&root,tx.clone(),&paths)?.is_none());
        assert!(register(&root,tx.clone(),&[])?.is_none());
        assert_eq!(rx.try_recv()?,paths);
        assert_eq!(rx.try_recv()?,Vec::<PathBuf>::new());
        let old=Endpoint::read(&root.join("Session.local"))?;
        assert!(register(&root,tx.clone(),&[PathBuf::from("a.pdf")]).is_err());
        assert!(rx.is_empty());
        drop(first);
        let _new=register(&root,tx,&[])?.unwrap();
        assert_ne!(old.id,Endpoint::read(&root.join("Session.local"))?.id);
        assert!(rx.is_empty());
        Ok(())
    }

    #[test]
    #[ignore="requires a private local socket or named pipe"]
    fn concurrent_launches_elect_one_owner_and_isolate_another_profile()->Result<()>{
        let dir=tempfile::tempdir()?;
        let root=dir.path().join("first");
        let (tx,rx)=async_channel::bounded(24);
        let launches=(0..12).map(|n|{
            let root=root.clone();
            let tx=tx.clone();
            thread::spawn(move ||register(&root,tx,&[root.join(format!("{n}.pdf"))]))
        }).collect::<Vec<_>>();
        let held=launches.into_iter().map(|t|t.join().unwrap()).collect::<Result<Vec<_>>>()?;
        assert_eq!(held.iter().flatten().count(),1);
        assert_eq!(rx.len(),11);
        let (other,isolated)=async_channel::bounded(1);
        let secondary=dir.path().join("second");
        let _second=register(&secondary,other.clone(),&[])?.unwrap();
        assert!(register(&secondary,other,&[secondary.join("other.txt")])?.is_none());
        assert_eq!(isolated.try_recv()?,vec![secondary.join("other.txt")]);
        assert_eq!(rx.len(),11);
        Ok(())
    }

    #[test]
    #[ignore="requires a private local socket or named pipe"]
    fn stale_or_oversized_requests_do_not_reach_the_app()->Result<()>{
        let root=tempfile::tempdir()?;
        let root=root.path().join("app");
        let (tx,rx)=async_channel::bounded(1);
        let _session=register(&root,tx.clone(),&[])?.unwrap();
        let good=Endpoint::read(&root.join("Session.local"))?;
        let old=Endpoint{ticket:Uuid::new_v4(),..good};
        Builder::new_current_thread().enable_all().build()?.block_on(async{
            assert!(old.forward(&[]).await.is_err());
            let mut socket=local::connect(good.id).await?;
            socket.write_all(good.ticket.as_bytes()).await?;
            socket.write_u32(u32::MAX).await?;
            assert!(socket.read_u8().await.is_err());
            anyhow::Ok(())
        })?;
        assert!(rx.is_empty());
        assert!(register(&root,tx,&[root.join("valid.PDF")])?.is_none());
        assert_eq!(rx.try_recv()?,vec![root.join("valid.PDF")]);
        Ok(())
    }
}

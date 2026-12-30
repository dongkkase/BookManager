//! Run the same executable from a private, same-volume directory. The helper
//! gets no destination from the command line. It must identify its own build,
//! verify the signed archive again and wait for both consent and process exit.
use super::*;
use super::transfer::{ARCHIVE,Proof};
use std::{
    io::{BufRead,BufReader,Read,Seek,Write},
    process::{Child,Command,Stdio},
    sync::mpsc,
    time::{Duration,Instant},
};
use sha2::{Sha256,Digest};

mod platform;

pub(super) const PREFIX:&str=".bookmanager-update-";
const RUNNER:&str=if cfg!(windows){"apply.exe"}else{"apply"};
const READY:&str="ready";
const CONFIRM:&str="install\n";
const WORKER:&str="--bookmanager-update-worker";

pub(crate) struct Pending{
    child:Option<Child>,
    stage:Option<tempfile::TempDir>,
}

impl Drop for Pending{
    fn drop(&mut self){
        if let Some(mut child)=self.child.take(){
            drop(child.stdin.take());
            let stage=self.stage.take();
            std::thread::spawn(move||{
                let _=child.wait();
                drop(stage);
            });
        }
    }
}

impl Pending {
    // A failed handoff in desktop checks must never spawn an updater.
    #[cfg(feature="visual-checks")]
    pub(crate) fn missing_worker() -> Self { Self { child:None,stage:None } }

    pub(crate) fn commit(mut self)->Result<()>{
        let mut child=self.child.take().ok_or(Issue::Launch)?;
        let pipe=child.stdin.take();
        self.child=Some(child);
        let mut pipe=pipe.ok_or(Issue::Launch)?;
        pipe.write_all(CONFIRM.as_bytes()).map_err(|_|Issue::Launch)?;
        drop(pipe);
        if let Some(dir)=self.stage.take(){let _=dir.keep();}
        self.child.take();
        Ok(())
    }
}

fn read_line(input:impl Read)->Result<String>{
    let mut line=String::new();
    BufReader::new(input.take(2049)).read_line(&mut line).map_err(|_|Issue::Launch)?;
    if line.len()>2048 || !line.ends_with('\n'){return Err(Issue::Launch);}
    Ok(line)
}

pub(super) fn prepare(stage:tempfile::TempDir,target:PathBuf,proof:Proof,signal:&Progress)->Result<Pending>{
    signal.mark("패키지 확인 및 압축 해제","",0,0);
    let runner=stage.path().join(RUNNER);
    let current=std::env::current_exe().map_err(|_|Issue::Target)?;
    if target.parent()!=stage.path().parent() {return Err(Issue::Target);}
    fs::copy(current,&runner).map_err(|_|Issue::Write)?;
    checkpoint(signal)?;
    let mut command=Command::new(runner);
    command.current_dir(stage.path()).arg(WORKER)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    let child=command.spawn().map_err(|_|Issue::Launch)?;
    let mut pending=Pending{stage:Some(stage),child:Some(child)};
    let child=pending.child.as_mut().ok_or(Issue::Launch)?;
    let pipe=child.stdin.as_mut().ok_or(Issue::Launch)?;
    let request=serde_json::to_string(&(std::process::id(),proof)).map_err(|_|Issue::Launch)?;
    writeln!(pipe,"{request}").map_err(|_|Issue::Launch)?;
    let output=child.stdout.take().ok_or(Issue::Launch)?;
    let (tx,rx)=mpsc::sync_channel(1);
    std::thread::spawn(move||{let _=tx.send(read_line(output));});
    let start=Instant::now();
    loop{
        checkpoint(signal)?;
        match rx.recv_timeout(Duration::from_millis(100)){
            Ok(response)=>{
                let ready:Result<()>=serde_json::from_str(&response?).map_err(|_|Issue::Launch)?;
                ready?;
                if !signal.finish(){return Err(Issue::Cancelled);}
                return Ok(pending);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if start.elapsed()<Duration::from_secs(240)=>{}
            Err(_)=>{
                let _=child.kill();
                return Err(Issue::Launch);
            }
        }
    }
}

fn digest(path:&Path)->Result<[u8;32]>{
    if !path.symlink_metadata().is_ok_and(|v|v.is_file() && v.len()>0 && v.len()<=format::MAX_SIZE){return Err(Issue::Target);}
    let mut input=fs::File::open(path).map_err(|_|Issue::Target)?;
    let mut hash=Sha256::new();
    let mut bytes=[0;64*1024];
    loop {
        let count=input.read(&mut bytes).map_err(|_|Issue::Target)?;
        if count==0 {break;}
        hash.update(&bytes[..count]);
    }
    Ok(hash.finalize().into())
}

fn executable(p:Platform,app:&Path)->PathBuf{
    match p{Platform::Mac=>app.join(format::BINARY),Platform::Windows=>app.to_path_buf()}
}

struct Verified {
    parent:platform::Parent,
    target:PathBuf,
    new:PathBuf,
    stage:PathBuf,
    old_hash:[u8;32],
    new_hash:[u8;32],
    platform:Platform,
    version:Version,
}

fn worker_stage()->Result<Verified>{
    if cfg!(feature="visual-checks") || cfg!(debug_assertions){return Err(Issue::Development);}
    let platform=Platform::current().ok_or(Issue::Unsupported)?;
    let key=format::public_key().ok_or(Issue::NoKey)?;
    let runner=std::env::current_exe().and_then(|p|p.canonicalize()).map_err(|_|Issue::Target)?;
    let stage=runner.parent().ok_or(Issue::Target)?;
    if runner.file_name()!=Some(RUNNER.as_ref()) || !stage.file_name().and_then(|p|p.to_str())
        .and_then(|p|p.strip_prefix(PREFIX)).is_some_and(|s|s.len()>=6 && s.bytes().all(|b|b.is_ascii_alphanumeric()))
    {return Err(Issue::Target);}
    let target=stage.parent().ok_or(Issue::Target)?.join(platform.entry());
    let source=executable(platform,&target);
    if package::installed(platform,&source)?!=target {return Err(Issue::Target);}
    let old_hash=digest(&source)?;
    if digest(&runner)?!=old_hash {return Err(Issue::Identity);}
    let (pid,proof):(u32,Proof)=serde_json::from_str(&read_line(std::io::stdin().lock())?).map_err(|_|Issue::Launch)?;
    let parent=platform::Parent::open(pid)?;
    let version=proof.verify(&key,platform.name().ok_or(Issue::Unsupported)?)?;
    let mut input=fs::File::open(stage.join(ARCHIVE)).map_err(|_|Issue::Archive)?;
    let progress=Progress::default();
    proof.read(&mut input,std::io::sink(),&progress,false)?;
    input.rewind().map_err(|_|Issue::Archive)?;
    let dest=stage.join(READY);
    package::unzip(platform,input,&dest,version,&progress)?;
    let new=dest.join(platform.entry());
    package::verify(&new,version)?;
    let new_hash=digest(&executable(platform,&new))?;
    Ok(Verified{target,new,stage:stage.into(),parent,old_hash,new_hash,platform,version})
}

impl Verified{
    fn apply(&self)->Result<()>{
        let source=executable(self.platform,&self.target);
        if package::installed(self.platform,&source)?!=self.target || digest(&source)?!=self.old_hash
            || digest(&executable(self.platform,&self.new))?!=self.new_hash{return Err(Issue::Stale);}
        package::verify(&self.new,self.version)?;
        let backup=platform::replace(&self.target,&self.new,&self.stage)?;
        if !launch(&source,false){
            platform::restore(&self.target,&backup)?;
            return Err(Issue::Launch);
        }
        Ok(())
    }
}

fn launch(path:&Path,restored:bool)->bool{
    let Some(parent)=path.parent() else{return false;};
    let mut cmd=Command::new(path);
    if restored{cmd.arg("--update-restored");}
    cmd.current_dir(parent).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

pub(crate) fn worker()->anyhow::Result<()>{
    let result=worker_stage();
    let status=result.as_ref().map(|_|()).map_err(|issue|*issue);
    writeln!(std::io::stdout().lock(),"{}",serde_json::to_string(&status)?)?;
    let Ok(prepared)=result else{return Ok(());};
    if read_line(std::io::stdin().lock()).as_deref()!=Ok(CONFIRM){return Ok(());}
    if prepared.parent.exited(){
        let result=prepared.apply();
        if let Err(issue)=result {
            let _=fs::write(prepared.stage.join("result.txt"),format!("{issue:?}\n"));
            let original=executable(prepared.platform,&prepared.target);
            if digest(&original)==Ok(prepared.old_hash){launch(&original,true);}
        }
    }
    let _=fs::remove_file(prepared.stage.join(ARCHIVE));
    let _=fs::remove_file(prepared.stage.join(RUNNER));
    Ok(())
}

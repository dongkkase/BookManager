//! One installation per application. Observe progress from reopened settings.
//! Only a private native model directory can be installed or repaired.
use crate::{net,profile};
use anyhow::{Context,Result,ensure};
use leaf::neural::model::FILES;
use sha2::{Digest,Sha256};
use std::{
    fs::{self,File},io::{Read,Write},path::Path,
    sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},time::Duration,
};

const URL:&str="https://github.com/dongkkase/BookManager-Models/releases/download/supertonic-3-724fb5a/bookmanager-supertonic-3-724fb5a.zip";
const LENGTH:u64=371_138_757;
const SHA:&str="0311e67fdee659e6b2468a6d7af79dabd9d853b2748d1a539f11d394b8c40fd9";
const REVISION:&str="724fb5abbf5502583fb520898d45929e62f02c0b";
const HOSTS:[&str;3]=["github.com","objects.githubusercontent.com","release-assets.githubusercontent.com"];

pub(crate) const fn archive_mib()->u64 {(LENGTH+(1<<19))>>20}

#[derive(Default,Clone,PartialEq)]
pub(crate) struct Status {
    pub busy:bool,
    pub valid:bool,
    pub unknown:bool,
    pub directory:Option<std::path::PathBuf>,
    pub corrupt:bool,
    pub percent:u8,
    pub message:String,
}

#[derive(Default)]
struct Task {
    cancel:Arc<AtomicBool>,
    status:Status,
}

static INSTALL:Mutex<Option<Task>>=Mutex::new(None);

pub(crate) fn status()->Status {
    let mut s=INSTALL.lock().unwrap().as_ref().map(|task|task.status.clone()).unwrap_or_default();
    if !s.busy {
        s.directory = if s.corrupt { None } else {
            super::model_status().unwrap_or_else(|_| {
                s.unknown = true;
                None
            })
        };
        s.valid=s.directory.is_some();
    }
    s
}

pub(crate) fn busy()->bool {
    INSTALL.lock().unwrap().as_ref().is_some_and(|task|task.status.busy)
}

pub(crate) fn cancel() {
    if let Some(t)=INSTALL.lock().unwrap().as_mut() && t.status.busy {
        t.cancel.store(true,Ordering::Relaxed);
        t.status.message="중단하고 임시 파일을 정리하는 중".into();
    }
}

pub(crate) fn start(download:bool)->Result<()> {
    let mut live=INSTALL.lock().unwrap();
    let t=live.get_or_insert_with(Task::default);
    if t.status.busy {return Ok(());}
    let stop=Arc::new(AtomicBool::new(false));
    t.status.percent=0;
    t.status.busy=true;
    t.status.message="준비 중".into();
    t.cancel=stop.clone();
    let job=std::thread::Builder::new().name("supertonic-install".into()).spawn(move||{
        let result=std::panic::catch_unwind(||{
            let report=|message:&str,percent:u8|->Result<()> {
                ensure!(!stop.load(Ordering::Relaxed),"중단했습니다.");
                if let Some(t)=INSTALL.lock().unwrap().as_mut() && t.status.percent!=percent {
                    t.status.message=message.into();
                    t.status.percent=percent;
                }
                Ok(())
            };
            if download {install(&profile::root().join("models"),&report)}
            else {verify(&super::model_dir(),&report)}
        }).unwrap_or_else(|_|Err(anyhow::anyhow!("음성 모델 확인 중 문제가 발생했습니다.")));
        if let Some(t)=INSTALL.lock().unwrap().as_mut() {
            let s=&mut t.status;
            s.busy=false;
            if result.is_ok() {
                s.valid=true;s.corrupt=false;s.percent=100;
                s.message=if download {"설치와 검증을 마쳤습니다."}else{"파일 17개를 모두 확인했습니다."}.into();
            } else if let Err(e)=result {
                if !download && !stop.load(Ordering::Relaxed) {s.valid=false;s.corrupt=true;}
                s.message=e.to_string();
            }
        }
    });
    if let Err(e)=job {t.status.busy=false;t.status.message.clear();return Err(e.into());}
    Ok(())
}

type Report<'a>=dyn Fn(&str,u8)->Result<()>+'a;

fn transfer(mut input:impl Read,mut out:impl Write,len:u64,digest:&str,progress:impl Fn(u64)->Result<()>)->Result<()> {
    let mut hash=Sha256::new();
    let mut buffer=vec![0;256<<10];
    let mut received=0u64;
    loop {
        progress(received)?;
        let n=input.read(&mut buffer)?;
        if n==0 {break;}
        received+=n as u64;
        ensure!(received<=len,"모델 파일이 예상 크기를 넘었습니다.");
        hash.update(&buffer[..n]);
        out.write_all(&buffer[..n])?;
    }
    ensure!(received==len && hash.finalize().iter().map(|b|format!("{b:02x}")).collect::<String>()==digest,
        "크기나 SHA-256이 일치하지 않습니다. 다시 시도하세요.");
    Ok(())
}

fn verify(dir:&Path,report:&Report<'_>)->Result<()> {
    for (i,(name,len,sha)) in FILES.iter().copied().enumerate() {
        let input=File::open(dir.join(name)).with_context(||format!("{name} 파일을 확인하세요."))?;
        transfer(input,std::io::sink(),len,sha,|n|report("모델 검증 중",((i*100+(n*100/len) as usize)/FILES.len()) as u8))?;
    }
    Ok(())
}

fn download(out:&mut File,report:&Report<'_>)->Result<()> {
    let agent=ureq::Agent::config_builder().https_only(true).max_redirects(0)
        .timeout_global(Some(Duration::from_secs(1800))).timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(20))).build().new_agent();
    let mut url=url::Url::parse(URL)?;
    for _ in 0..=4 {
        report("모델 내려받기",1)?;
        ensure!(net::allowed(url.as_str(),&HOSTS),"허용된 다운로드 주소가 아닙니다.");
        let mut response=agent.get(url.as_str()).call().map_err(|_|anyhow::anyhow!("모델을 내려받을 수 없습니다. 인터넷 연결을 확인하세요."))?;
        if response.status().is_redirection() {
            let location=response.headers().get("location").and_then(|v|v.to_str().ok()).context("다운로드 주소를 확인하세요.")?;
            url=url.join(location)?;
            continue;
        }
        ensure!(response.status().as_u16()==200,"모델 다운로드를 완료하지 못했습니다.");
        transfer(response.body_mut().as_reader(),&mut *out,LENGTH,SHA,|n|report("모델 내려받기",1+(n*74/LENGTH) as u8))?;
        out.sync_all()?;
        return Ok(());
    }
    anyhow::bail!("모델 다운로드 주소를 확인하세요.")
}

fn unpack(zip:File,temp:&Path,report:&Report<'_>)->Result<()> {
    let mut archive=zip::ZipArchive::new(zip).context("모델 압축을 읽지 못했습니다.")?;
    for (i,(key,len,sha)) in FILES.iter().copied().enumerate() {
        let mut entry=archive.by_name(&format!("supertonic-3/{key}")).with_context(||format!("{key} 파일이 없습니다."))?;
        ensure!(entry.is_file() && !entry.is_symlink() && entry.size()==len,"모델 압축 목록이 다릅니다.");
        let path=temp.join(key);
        profile::ensure_private(path.parent().unwrap())?;
        let mut file=File::create_new(&path)?;
        transfer(&mut entry,&mut file,len,sha,|n|{
            report("압축 해제 및 파일 검증",76+((i*22+(n*22/len) as usize)/FILES.len()) as u8)
        })?;
        file.sync_all()?;
    }
    Ok(())
}

fn publish(parent:&Path,temp:&Path)->Result<()> {
    let target=parent.join("supertonic-3");
    let previous=parent.join(format!("supertonic-3.previous-{}",uuid::Uuid::new_v4()));
    ensure!(!target.is_symlink(),"기존 Rust 모델 폴더가 링크입니다.");
    let old=target.try_exists()?;
    if old {
        ensure!(target.is_dir(),"기존 Rust 모델 경로가 폴더가 아닙니다.");
        fs::rename(&target,&previous)?;
    }
    if let Err(e)=fs::rename(temp,&target) {
        if old {fs::rename(&previous,&target).context("이전 모델을 복원할 수 없습니다. 모델 폴더를 확인하세요.")?;}
        return Err(e.into());
    }
    Ok(())
}

fn install(parent:&Path,report:&Report<'_>)->Result<()> {
    profile::ensure_private(&profile::root())?;
    profile::ensure_private(parent)?;
    let lock=profile::open_private(&parent.join(".voice-install"))?;
    lock.try_lock().context("다른 창에서 모델을 설치하고 있습니다.")?;
    let need=LENGTH+FILES.iter().map(|f|f.1).sum::<u64>();
    ensure!(crate::shared::metadata::tags::space(parent)?>=need,"설치에 약 800 MB의 여유 공간이 필요합니다.");
    let work=tempfile::Builder::new().prefix(".supertonic-").tempdir_in(parent)?;
    let archive=work.path().join("package.zip");
    let temp=work.path().join("ready");
    download(&mut File::create_new(&archive)?,report)?;
    unpack(File::open(archive)?,&temp,report)?;
    profile::publish(&temp.join(".bookmanager-model.json"),&serde_json::to_vec_pretty(&serde_json::json!({
        "model":"Supertonic 3","sourceRevision":REVISION,"archiveSha256":SHA,"installedAt":chrono::Utc::now().to_rfc3339()
    }))?)?;
    report("설치 마무리",99)?;
    publish(parent,&temp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use leaf::neural::model;

    #[test]
    fn missing_unreadable_and_shared_models_have_distinct_statuses() -> Result<()> {
        use super::super::locate_model;
        use std::io::ErrorKind;
        use std::path::PathBuf;

        let local = PathBuf::from("native");
        let linked = PathBuf::from("linked");
        let roots = || [local.clone(), linked.clone()];
        assert_eq!(locate_model(roots(), |_| Ok(false))?, None);
        let blocked = locate_model(roots(), |root| {
            if root == local { Err(ErrorKind::PermissionDenied.into()) } else { Ok(false) }
        });
        assert_eq!(blocked.unwrap_err().kind(), ErrorKind::PermissionDenied);
        assert_eq!(locate_model(roots(), |root| {
            if root == local { Err(ErrorKind::PermissionDenied.into()) } else { Ok(true) }
        })?, Some(linked.clone()));
        assert_eq!(locate_model(roots(), |_| Ok(true))?, Some(local.clone()));

        let dir = tempfile::tempdir()?;
        assert!(!model::installation_status(dir.path())?);
        fs::write(dir.path().join(FILES[0].0), b"incomplete")?;
        assert!(!model::installation_status(dir.path())?);
        Ok(())
    }

    #[test]
    fn mismatch_cancel_and_off_origin_never_publish()->Result<()> {
        let digest=model::hash(b"audio");
        assert!(transfer(&b"aud"[..],std::io::sink(),5,&digest,|_|Ok(())).is_err());
        assert!(transfer(&b"audix"[..],std::io::sink(),5,&digest,|_|Ok(())).is_err());
        assert!(transfer(&b"audio"[..],std::io::sink(),5,&digest,|_|anyhow::bail!("취소")).is_err());
        transfer(&b"audio"[..],std::io::sink(),5,&digest,|_|Ok(()))?;
        assert!(net::allowed(URL,&HOSTS));
        for url in ["http://github.com","https://github.com.invalid/path","https://github.com@other.example"] {
            assert!(!net::allowed(url,&HOSTS));
        }
        let parent=tempfile::tempdir()?;
        let dir=parent.path().join("supertonic-3");
        std::fs::create_dir(&dir)?;
        std::fs::write(dir.join("initial"),b"keep")?;
        assert!(publish(parent.path(),&parent.path().join("missing")).is_err());
        assert_eq!(std::fs::read(dir.join("initial"))?,b"keep");
        Ok(())
    }

    #[test]
    #[ignore="Repack an explicitly selected model in a private temporary directory"]
    fn installed_files_and_offline_installer()->Result<()> {
        use zip::{ZipWriter,write::SimpleFileOptions,CompressionMethod};
        let source=std::path::PathBuf::from(std::env::var_os("BM_AUDIT_MODEL").context("BM_AUDIT_MODEL에 검사할 모델 폴더를 지정하세요.")?);
        let parent=tempfile::tempdir()?;
        let container=parent.path().join("test.zip");
        let mut zip=ZipWriter::new(File::create_new(&container)?);
        for (name,..) in FILES {
            let options=SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zip.start_file(format!("supertonic-3/{name}"),options)?;
            std::io::copy(&mut File::open(source.join(name))?,&mut zip)?;
        }
        drop(zip.finish()?);
        let staging=parent.path().join("check");
        assert!(unpack(File::open(&container)?,&parent.path().join("interrupted"),&|_,_|anyhow::bail!("cancel")).is_err());
        assert!(!parent.path().join("supertonic-3").exists());
        unpack(File::open(&container)?,&staging,&|_,_|Ok(()))?;
        publish(parent.path(),&staging)?;
        let model=parent.path().join("supertonic-3");
        assert!(model::installed(&model));
        verify(&model,&|_,_|Ok(()))?;
        std::fs::write(model.join("onnx/tts.json"),vec![0;8253])?;
        assert!(verify(&model,&|_,_|Ok(())).is_err());
        Ok(())
    }
}

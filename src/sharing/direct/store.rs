//! Shares the original version 1 file without rewriting unrelated fields.
//! The old app replaces it by rename, so check the identity again before publish.
use super::*;
use crate::{import::{identity,Identity},profile};
use std::{fs,io::{Read,Write},path::{Path,PathBuf}};

const MAX:u64=128*1024*1024;
const CHANGED:&str="다른 앱에서 Readive 연결 정보가 바뀌었습니다. 연결 상태를 다시 확인하세요.";
const INVALID:&str="기존 Readive 연결 정보를 확인하세요.";

pub(super) struct Store {
    pub home:PathBuf,
    pub server_id:String,
    cache:Mutex<(Identity,Arc<Value>)>,
}

fn check(path:&Path)->Result<()> {
    ensure!(path.is_absolute() && !path.is_symlink() && !path.parent().is_some_and(Path::is_symlink),INVALID);
    if path.try_exists()? {
        ensure!(path.is_dir(),INVALID);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(path.metadata()?.permissions().mode()&0o077==0,"Readive 폴더의 접근 권한을 확인하세요.");
        }
    }
    Ok(())
}

pub(super) fn read(path:&Path,limit:u64)->Result<Vec<u8>> {
    let before=identity(path)?.context(INVALID)?;
    ensure!(before.size<=limit,INVALID);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let stat=path.symlink_metadata()?;
        ensure!(stat.nlink()==1 && stat.mode()&0o077==0,"Readive 연결 파일의 접근 권한을 확인하세요.");
    }
    let mut bytes=Vec::new();
    fs::File::open(path)?.take(limit+1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==before.size && identity(path)?==Some(before),CHANGED);
    Ok(bytes)
}

pub(super) fn create(path:&Path,bytes:&[u8])->Result<()> {
    let mut stage=tempfile::NamedTempFile::new_in(path.parent().context(INVALID)?)?;
    stage.write_all(bytes)?;
    stage.as_file().sync_all()?;
    stage.persist_noclobber(path)?;
    Ok(())
}

fn valid(state:&Value)->Result<&str> {
    let id=state["serverId"].as_str().filter(|s|!s.is_empty() && s.len()<=128).context(INVALID)?;
    ensure!(state["version"]==1 && state["devices"].is_array() && state["jobs"].is_array(),INVALID);
    for key in ["items","reading","appliedReadings"] {
        ensure!(state.get(key).is_none_or(Value::is_object),INVALID);
    }
    Ok(id)
}

fn load(path:&Path)->Result<(Identity,Arc<Value>)> {
    let id=identity(path)?.context(INVALID)?;
    let state=serde_json::from_slice(&read(path,MAX)?).context(INVALID)?;
    valid(&state)?;
    ensure!(identity(path)?.as_ref()==Some(&id),CHANGED);
    Ok((id,Arc::new(state)))
}

impl Store {
    pub fn open(home:PathBuf,initialize:bool)->Result<Option<Self>> {
        check(&home)?;
        let path=home.join("state.json");
        if identity(&path)?.is_none() {
            if !initialize {return Ok(None);}
            profile::ensure_private(&home)?;
            let init=json!({"version":1,"serverId":uuid::Uuid::new_v4().to_string(),"devices":[],"jobs":[],
                "items":{},"reading":{},"appliedReadings":{}});
            create(&path,&serde_json::to_vec(&init)?)?;
        }
        let current=load(&path)?;
        let server_id=valid(&current.1)?.to_owned();
        Ok(Some(Self{home,server_id,cache:Mutex::new(current)}))
    }

    fn current(&self)->Result<std::sync::MutexGuard<'_,(Identity,Arc<Value>)>> {
        check(&self.home)?;
        let path=self.home.join("state.json");
        let mut cache=self.cache.lock().map_err(|_|anyhow::anyhow!(INVALID))?;
        if identity(&path)?.as_ref()!=Some(&cache.0) {
            let updated=load(&path)?;
            ensure!(updated.1["serverId"]==self.server_id,CHANGED);
            *cache=updated;
        }
        Ok(cache)
    }

    pub fn snapshot(&self)->Result<Arc<Value>> {Ok(self.current()?.1.clone())}

    pub fn inspect<T>(&self,action:impl FnOnce(&Value)->Result<T>)->Result<T> {
        let guard=self.current()?;
        action(&guard.1)
    }

    pub fn edit<T>(&self,change:impl FnOnce(&mut Value)->Result<T>)->Result<T> {
        let mut guard=self.current()?;
        let lock=profile::open_private(&self.home.join(".bookmanager.lock"))?;
        lock.try_lock().context(CHANGED)?;
        let path=self.home.join("state.json");
        ensure!(identity(&path)?.as_ref()==Some(&guard.0),CHANGED);
        let mut next=guard.1.as_ref().clone();
        let result=change(&mut next)?;
        if next==*guard.1 {return Ok(result);}
        ensure!(valid(&next)?==self.server_id,INVALID);
        let bytes=serde_json::to_vec(&next)?;
        ensure!((bytes.len() as u64)<=MAX,"Readive 연결 파일이 너무 큽니다.");
        let mut stage=tempfile::NamedTempFile::new_in(&self.home)?;
        stage.write_all(&bytes)?;
        stage.as_file().sync_all()?;
        ensure!(identity(&path)?.as_ref()==Some(&guard.0),CHANGED);
        stage.persist(&path)?;
        let after=identity(&path)?.context(CHANGED)?;
        ensure!(read(&path,MAX)?==bytes,CHANGED);
        *guard=(after,Arc::new(next));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewing_does_not_create_and_interleaved_updates_are_not_overwritten()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let home=tmp.path().join("link");
        assert!(Store::open(home.clone(),false)?.is_none());
        assert!(!home.exists());
        let data=Store::open(home.clone(),true)?.unwrap();
        let path=home.join("state.json");
        let mut changed=data.snapshot()?.as_ref().clone();
        changed["other"]=42.into();
        let write=|state:&mut Value| {
            state["other"]=1.into();
            profile::publish(&path,&serde_json::to_vec(&changed)?)
        };
        assert!(data.edit(write).is_err());
        assert_eq!(data.snapshot()?["other"],42);
        data.edit(|state|{state["ok"]=true.into();Ok(())})?;
        assert_eq!(Store::open(home.clone(),false)?.unwrap().snapshot()?["other"],42);
        profile::publish(&path,b"{}")?;
        assert!(data.snapshot().is_err() && Store::open(home,true).is_err());
        assert_eq!(fs::read(path)?,b"{}");
        Ok(())
    }
}

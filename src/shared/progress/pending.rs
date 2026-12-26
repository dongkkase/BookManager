//! A busy legacy writer is recoverable. Never replay an old position over a
//! newer revision, a different file or a reset activity log.
use super::*;
use serde::{Deserialize,Serialize};

const WAIT:Duration=Duration::from_millis(180);
const MAX_RECORDS:usize=4096;
const MAX_BYTES:usize=8*1024*1024;

#[derive(Debug)]
pub(crate) struct ProgressChanged;

impl std::fmt::Display for ProgressChanged {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        f.write_str("독서 기록이 변경되었습니다. 책을 다시 열어 주세요.")
    }
}

impl std::error::Error for ProgressChanged {}

fn busy(error:&anyhow::Error)->bool {
    use rusqlite::ErrorCode::{DatabaseBusy,DatabaseLocked};
    matches!(error.downcast_ref::<rusqlite::Error>().and_then(|e|e.sqlite_error_code()),
        Some(DatabaseBusy | DatabaseLocked))
}

#[derive(Clone,Serialize,Deserialize)]
struct Turn {
    state:Value,
    elapsed:f64,
}

#[derive(Clone,Serialize,Deserialize)]
pub(super) struct Buffer {
    binding:Option<[u8;32]>,
    turns:Vec<Turn>,
    #[serde(skip)]
    checkpoint:String,
}

impl Progress {
    fn binding(&self,kind:&str)->Option<[u8;32]> {
        use sha2::{Digest,Sha256};
        let mut digest=Sha256::new();
        digest.update(self.link.profile_scope());
        #[cfg(unix)]
        {
            digest.update(self.link.0.file.0.to_le_bytes());
            digest.update(self.link.0.file.1.to_le_bytes());
        }
        digest.update(serde_json::to_vec(&(kind,&self.path,&self.version,self.indexed,self.retain,
            self.activity_epoch.as_ref()?,self.file.as_ref()?)).ok()?);
        Some(digest.finalize().into())
    }

    pub(crate) fn waiting(&self)->bool { self.pending.is_some() }

    pub(crate) fn checkpoint(&self)->Option<&str> {
        self.pending.as_ref().map(|data|data.checkpoint.as_str())
    }

    // Only a reader opened for this very book can resume an interrupted save.
    pub(crate) fn recover(&mut self,kind:&str,raw:&str)->Option<Value> {
        if raw.len()>MAX_BYTES {return None;}
        let mut data:Buffer=serde_json::from_str(raw).ok()?;
        if data.binding!=Some(self.binding(kind)?) || data.turns.len()>MAX_RECORDS {return None;}
        for turn in &data.turns {
            let state=&turn.state;
            let end=state["updatedAt"].as_i64()?;
            if !(0.0..=60.0).contains(&turn.elapsed) || DateTime::<Utc>::from_timestamp_millis(end).is_none()
                || state["pageIndex"].as_u64()? >= state["pageCount"].as_u64()?
                || state["pageCount"].as_u64()? > u32::MAX as u64 || !state["completed"].is_boolean() {
                return None;
            }
        }
        let state=data.turns.last()?.state.clone();
        data.checkpoint=raw.to_owned();
        self.pending=Some(Arc::new(data));
        Some(state)
    }

    // Keep an independent interval for each turn. A clock gap or a pause in
    // the background must not turn into extra reading time on retry.
    pub(crate) fn queue_turn(&mut self,kind:&str,state:&Value,elapsed:f64)->Result<()> {
        if self.pending.is_none() {
            match self.commit(kind,[(state,elapsed)],Some(WAIT)) {
                Ok(())=>return Ok(()),
                Err(e) if busy(&e)=>{},
                Err(e)=>return Err(e),
            }
            self.pending=Some(Arc::new(Buffer {binding:self.binding(kind),turns:Vec::new(),checkpoint:String::new()}));
        }
        let data=Arc::make_mut(self.pending.as_mut().unwrap());
        ensure!(data.turns.len()<MAX_RECORDS,"저장 대기 중인 독서 기록이 너무 많습니다.");
        data.turns.push(Turn {state:state.clone(),elapsed:elapsed.clamp(0.,60.)});
        let raw=serde_json::to_string(&*data)?;
        if raw.len()>MAX_BYTES {
            data.turns.pop();
            anyhow::bail!("저장할 독서 기록이 너무 큽니다.");
        }
        data.checkpoint=raw;
        Ok(())
    }

    pub(crate) fn retry(&mut self,kind:&str)->Result<Option<String>> {
        let Some(data)=self.pending.clone() else {return Ok(None)};
        let turns=data.turns.iter().map(|v|(&v.state,v.elapsed));
        match self.commit(kind,turns,Some(WAIT)) {
            Ok(())=>{
                self.pending=None;
                Ok(Some(Arc::unwrap_or_clone(data).checkpoint))
            }
            Err(e) if busy(&e)=>Ok(None),
            Err(e)=>Err(e),
        }
    }
}

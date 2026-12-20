use super::*;
use std::{collections::HashSet,path::PathBuf};

#[derive(Clone,PartialEq,Eq)]
pub(crate) struct Progress {
    pub id:String,
    pub device:String,
    pub title:String,
    pub state:String,
    pub total:usize,
    pub saved:usize,
    pub failed:usize,
    pub destination:String,
    pub mobile:bool,
    pub size:u64,
    pub created:String,
}

impl Progress {
    pub fn done(&self)->bool {matches!(self.state.as_str(),"failed"|"cancelled"|"completed")}
    pub fn status(&self)->&'static str {
        match self.state.as_str() {
            "accepted" if self.failed>0=>"일부 파일 확인 필요",
            "accepted"=>"수신 중",
            "completed"=>"수신 완료",
            "cancelled"=>"취소됨",
            "failed"=>"전송 실패",
            _=>"수신 확인 대기",
        }
    }
}

pub(in crate::sharing::direct) fn jobs(state:&Value,tracking:Option<&Transfers>)->Vec<Progress> {
    let issues=tracking.and_then(|t|t.failed.lock().ok());
    array(&state["jobs"]).iter().rev().map(|j|{
        let id=string(j,"id");
        let count=issues.as_ref().and_then(|f|f.get(id)).map_or(0,HashSet::len);
        Progress{id:id.into(),device:string(j,"deviceId").into(),title:string(j,"title").into(),state:string(j,"state").into(),
            total:array(&j["manifest"]["files"]).len(),saved:array(&j["completedFileIds"]).len(),
            failed:count.max(array(&j["failedEntryIds"]).len()),destination:string(&j["destination"],"name").into(),
            mobile:j["libraryScope"].is_object(),size:j["manifest"]["totalBytes"].as_u64().unwrap_or(0),created:string(j,"createdAt").into()}
    }).collect()
}

pub(crate) fn inspect(link:&Shared,paths:Vec<PathBuf>,stop:&AtomicBool)->Result<Plan> {
    plan::scan(link,paths,None,1,&||{
        guard!(!stop.load(Ordering::Acquire),409,"scan_cancelled");
        Ok(())
    })
}

impl Server {
    pub fn send_plan(&self,plan:&Plan,device:&Device,exclude:&HashSet<usize>,dest:&Value,large:bool)->Result<String> {
        guard!(plan.scope.is_null(),409,"invalid_roots");
        let check=||self.inner.destinations.lock().map_err(|_|MISSING)?.check(device,dest);
        check()?;
        let result=self.inner.enqueue(plan,device,exclude,dest,large,&check)?;
        Ok(string(&result,"id").to_owned())
    }

    pub fn cancel_transfer(&self,job:&Progress)->Result<()> {
        let devices=self.devices()?;
        let owner=devices.iter().find(|dev|dev.id==job.device).ok_or(MISSING)?;
        self.inner.cancel_job(owner,&job.id)
    }

    pub fn history(&self)->Result<Vec<Progress>> {
        let state=self.inner.db.snapshot()?;
        Ok(jobs(&state,Some(&self.inner.transfers)))
    }
}

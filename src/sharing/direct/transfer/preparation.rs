use super::*;
use crate::sharing::catalog;
use std::path::PathBuf;

pub(super) struct Scan {
    pub device:Device,
    pub live:Arc<AtomicBool>,
    id:String,
    library:String,
    key:String,
    at:i64,
    state:State,
    scope:Value,
}
enum State {Scanning,Ready(String),Failed(&'static str)}

impl Scan {
    fn owns(&self,lib:&str,device:&Device)->bool {self.library==lib && self.device.same(device)}
    fn stop(&mut self) {
        self.live.store(false,Ordering::Release);
        self.state=State::Failed("scan_cancelled");
    }
}

impl Transfers {
    fn scans(&self)->Result<std::sync::MutexGuard<'_,Vec<Scan>>> {
        let mut items=self.scans.lock().map_err(|_|MISSING)?;
        let at=now();
        items.retain_mut(|s|{
            let elapsed=at-s.at;
            if elapsed>=600000 && matches!(s.state,State::Scanning) {
                s.live.store(false,Ordering::Release);
                s.state=State::Failed("scan_timeout");
            }
            elapsed<1800000
        });
        Ok(items)
    }
}

fn mobile_selection(shelf:&files::Shelf,db:&rusqlite::Connection,server:&str,lib:&str,paths:&[Value])->Result<(Vec<PathBuf>,Value)> {
    let mut sources=Vec::new();
    let mut approvals=Vec::new();
    let mut include=|entry:files::Entry|->Result<()> {
        if !approvals.contains(&entry.root.permission) {approvals.push(entry.root.permission);}
        if !sources.contains(&entry.path) {sources.push(entry.path);}
        guard!(sources.len()<=1300,413,"transfer_hard_limit");
        Ok(())
    };
    for path in paths {
        let rel=path.as_str().ok_or(files::INVALID)?;
        match browse::resolve(shelf,db,server,lib,rel)? {
            browse::Target::Single(item)=>include(*item)?,
            browse::Target::Group(items)=>{
                for item in items {
                    if !item.collection.is_empty() && item.path.as_os_str().is_empty() {
                        for row in catalog::reading_for(db,&shelf.scope,"collections",&item.collection,|p|files::kind(p).is_some())?.1 {
                            if let Ok(entry)=shelf.locate(&row.path){include(entry)?;}
                        }
                    }else if let Ok(entry)=shelf.locate(&item.path){include(entry)?;}
                }
            }
        }
    }
    guard!(!sources.is_empty(),400,"empty_transfer");
    let scope=if let Ok(root)=shelf.get(lib){root.permission.clone()}else{
        json!({"libraryId":lib,"approvalId":hash(serde_json::to_vec(&approvals)?),"sourceScopes":approvals})
    };
    Ok((sources,scope))
}

impl Session {
    pub(in crate::sharing::direct) fn prepare(self:&Arc<Self>,device:&Device,lib:&str,body:&Value)->Result<Value> {
        let version=if body.get("manifestVersion").is_none(){1}else{body["manifestVersion"].as_u64().unwrap_or(0)};
        guard!(matches!(version,1|2),400,"invalid_manifest_version");
        let id=if body.get("scanId").is_none(){uuid()}else{string(body,"scanId").into()};
        guard!(pair::uuid4(&id),400,"invalid_scan_id");
        let paths=array(&body["paths"]);
        guard!(!paths.is_empty() && paths.len()<=1300 && paths.iter().all(|v|v.as_str().is_some_and(files::relative)),400,"invalid_library_path");
        let key=hash(serde_json::to_vec(&(paths,version))?);
        let result=json!({"scanId":id});
        {
            let scans=self.transfers.scans()?;
            if let Some(scan)=scans.iter().find(|s|s.id==id) {
                guard!(scan.owns(lib,device) && (scan.key==key || !scan.live.load(Ordering::Acquire)),409,"preparation_mismatch");
                return Ok(result);
            }
        }
        let slot=self.transfers.scanning.clone().try_acquire_owned().map_err(|_|Fault(409,"scan_in_progress"))?;
        let shelf=self.shelf()?;
        let (targets,scope)=mobile_selection(&shelf,&self.link.read()?,&self.db.server_id,lib,paths)?;
        self.authorized(device)?;
        let at=now();
        let live=Arc::new(AtomicBool::new(true));
        {
            let mut scans=self.transfers.scans()?;
            if let Some(scan)=scans.iter().find(|s|s.id==id) {
                guard!(scan.owns(lib,device),409,"preparation_mismatch");
                return Ok(result);
            }
            while scans.iter().filter(|s|s.live.load(Ordering::Acquire)).count()>=20 {
                let old=scans.iter().position(|s|s.live.load(Ordering::Acquire) && !matches!(s.state,State::Scanning))
                    .ok_or(Fault(409,"too_many_jobs"))?;
                scans.remove(old);
            }
            scans.push(Scan{device:device.clone(),live:live.clone(),at,state:State::Scanning,
                id:id.clone(),library:lib.into(),key,scope:scope.clone()});
        }
        let owner=device.clone();
        let service=self.clone();
        let worker_id=id.clone();
        let worker=std::thread::Builder::new().name("readive-scan".into()).spawn(move||{
            let _slot=slot;
            let check=||{
                guard!(live.load(Ordering::Acquire) && service.active.load(Ordering::Acquire),409,"scan_cancelled");
                guard!(now()-at<600000,409,"scan_timeout");
                Ok(())
            };
            let task=||->Result<Value>{
                let plan=plan::scan(&service.link,targets,Some((&shelf,scope)),version as u8,&check)?;
                service.enqueue(&plan,&owner,&Default::default(),&Value::Null,true,&check)
            };
            let out=task();
            let mut cancel=None;
            if let Ok(mut scans)=service.transfers.scans() {
                let owned=scans.iter_mut().find(|s|s.id==worker_id && Arc::ptr_eq(&s.live,&live));
                if let Some(s)=owned && live.load(Ordering::Acquire) {
                    s.state=match out {
                        Ok(job)=>State::Ready(string(&job,"id").to_owned()),
                        Err(error)=>State::Failed(error_code(&error)),
                    };
                }else if let Ok(job)=out && job["duplicate"]!=true {cancel=Some(string(&job,"id").to_owned());}
            }
            if let Some(job)=cancel {let _=service.cancel_job(&owner,&job);}
        });
        if worker.is_err(){
            self.transfers.scans()?.retain(|s|s.id!=id);
            return Err(Fault(503,"scan_in_progress").into());
        }
        Ok(result)
    }

    pub(in crate::sharing::direct) fn preparation(&self,device:&Device,lib:&str,id:&str,cancel:bool)->Result<Value> {
        guard!(pair::uuid4(id),400,"invalid_scan_id");
        self.authorized(device)?;
        let mut scans=self.transfers.scans()?;
        let Some(scan)=scans.iter_mut().find(|s|s.id==id) else{
            guard!(cancel,404,"not_found");
            guard!(scans.len()<256,429,"too_many_jobs");
            if self.shelf()?.get(lib).is_err() && !catalog::LISTS.iter().any(|(list,_)|
                files::id(&self.db.server_id,&format!("reading:{list}"))==lib){return Err(files::OFFLINE.into());}
            scans.push(Scan{device:device.clone(),id:id.to_owned(),library:lib.into(),live:Arc::new(AtomicBool::new(false)),
                at:now(),key:String::new(),state:State::Failed("scan_cancelled"),scope:Value::Null});
            return Ok(success());
        };
        guard!(scan.owns(lib,device),404,"not_found");
        if cancel {
            let job=if let State::Ready(job)=&scan.state{Some(job.to_owned())}else{None};
            scan.stop();
            drop(scans);
            if let Some(job)=job {self.cancel_job(device,&job)?;}
            return Ok(success());
        }
        if let State::Failed(error)=scan.state {return Ok(json!({"state":"failed","error":error}));}
        self.permission(&scan.scope)?;
        if let State::Ready(key)=&scan.state {
            let data=self.db.snapshot()?;
            let job=locate(&data,key,device)?;
            return Ok(json!({"state":"ready","job":devices::public_job(job),"manifest":job["manifest"]}));
        }
        Ok(json!({"state":"scanning"}))
    }
}

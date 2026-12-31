use super::*;
use std::path::Path;

fn file<'a>(job:&'a Value,id:&str)->Result<&'a Value> {
    array(&job["manifest"]["files"]).iter().find(|f|f["id"]==id).ok_or_else(||ASSET.into())
}
fn asset<'a>(job:&'a Value,id:&str,cover:bool)->Result<&'a Value> {
    let key=if cover {"cover"}else{"file"};
    let asset_id=job["fileAssets"][id][key].as_str().ok_or(ASSET)?;
    let asset=&job["assets"][asset_id];
    guard!(asset.is_object() && asset["kind"]==key,404,"asset_not_found");
    Ok(asset)
}

fn accepted(job:&Value)->Result<()> {
    guard!(job["state"]!="cancelled",409,"job_cancelled");
    guard!(matches!(string(job,"state"),"accepted"|"completed"),409,"accept_required");
    Ok(())
}

impl Store {
    pub(super) fn cancel_job(&self, device: &Device, id: &str) -> Result<()> {
        self.edit(|state| {
            device.index(state)?;
            let job=state["jobs"].as_array_mut().ok_or(MISSING)?.iter_mut()
                .find(|j|j["id"]==id && j["deviceId"]==device.id).ok_or(MISSING)?;
            if job["state"]!="completed"{job["state"]="cancelled".into();}
            Ok(())
        })
    }
}

impl Session {
    pub(super) fn cancel_job(&self,device:&Device,id:&str)->Result<()> {
        self.db.cancel_job(device, id)?;
        if let Ok(mut locks)=self.transfers.connections.lock() && let Some(group)=locks.remove(id) {group.close();}
        let _=self.events.try_send("전송 취소 요청을 처리했습니다.");
        Ok(())
    }

    fn accept(&self,device:&Device,id:&str,body:&Value)->Result<()> {
        self.db.edit(|state|{
            self.live()?;
            let job=edit(state,id,device)?;
            guard!(body["manifestId"].is_string() && job["manifest"]["id"]==body["manifestId"],409,"manifest_mismatch");
            let summary=&job["summary"];
            guard!(body["largeConfirmed"]==true || (summary["files"].as_u64().unwrap_or(0)<=100 &&
                summary["folders"].as_u64().unwrap_or(0)<=30 && summary["bytes"].as_u64().unwrap_or(0)<=2<<30),409,"large_confirmation_required");
            let shelf=self.permission(&job["libraryScope"])?;
            for asset in job["assets"].as_object().ok_or(ASSET)?.values() {
                plan::open(&self.link,shelf.as_ref(),asset)?;
            }
            self.live()?;
            if job["state"]!="completed"{job["state"]="accepted".into();}
            Ok(())
        })?;
        let _=self.events.try_send("기기가 전송을 수락했습니다.");
        Ok(())
    }

    fn ack(&self,device:&Device,id:&str,body:&Value)->Result<()> {
        self.db.edit(|state|{
            self.live()?;
            let job=edit(state,id,device)?;
            accepted(job)?;
            self.permission(&job["libraryScope"])?;
            if body["complete"]==true {
                let done=array(&job["completedFileIds"]);
                let files=array(&job["manifest"]["files"]);
                guard!(files.len()==done.len() && files.iter().all(|f|done.contains(&f["id"])),409,"incomplete_transfer");
                job["state"]="completed".into();
            }else{
                let file_id=string(body,"fileId");
                guard!(file(job,file_id).is_ok(),404,"unknown_file");
                guard!(asset(job,file_id,false)?["sha256"].is_string(),409,"file_not_ready");
                let got=job["completedFileIds"].as_array_mut().ok_or(MISSING)?;
                if !got.contains(&body["fileId"]) {got.push(body["fileId"].clone());}
            }
            Ok(())
        })?;
        if let Ok(mut failed)=self.transfers.failed.lock() && let Some(items)=failed.get_mut(id) {
            items.remove(string(body,"fileId"));
        }
        if body["complete"]==true {let _=self.events.try_send("기기가 수신 완료를 확인했습니다.");}
        Ok(())
    }

    fn send(self:&Arc<Self>,req:&Query,device:&Device,job:&Value,file_id:&str,cover:bool)->Result<Reply> {
        let source=asset(job,file_id,cover)?;
        guard!(source["sha256"].is_string(),409,"file_not_ready");
        let control=self.transfers.gate(string(job,"id"),device)?;
        let permit=control.slots.clone().try_acquire_owned().map_err(|_|Fault(429,"too_many_transfers"))?;
        let shelf=self.permission(&job["libraryScope"])?;
        let file=plan::open(&self.link,shelf.as_ref(),source)?;
        let version=string(source,"sha256").to_owned();
        let mime=string(source,"mimeType").to_owned();
        let server=self.clone();
        let key=string(job,"id").to_owned();
        let selected=source.clone();
        let id=file_id.to_owned();
        stream::Transfer{file,permit,size:source["size"].as_u64().ok_or(ASSET)?,version,
            active:control.active.clone(),mime}.response(req,move|handle|{
                server.live()?;
                control.check()?;
                let db=server.db.snapshot()?;
                let current=locate(&db,&key,&control.device)?;
                accepted(current)?;
                let fresh=asset(current,&id,cover)?;
                guard!(fresh==&selected,409,"source_changed");
                let shelf=server.permission(&current["libraryScope"])?;
                plan::open(&server.link,shelf.as_ref(),fresh)?;
                let current=files::revision(Path::new(string(fresh,"sourcePath")),&handle.metadata()?)?;
                guard!(files::matches(&fresh["identity"],&current),409,"source_changed");
                Ok(())
            })
    }

    fn resolve_file(self:&Arc<Self>,device:&Device,job:&Value,file_id:&str)->Result<Value> {
        let item=file(job,file_id)?;
        let source=asset(job,file_id,false)?;
        let resolved=&job["resolvedFiles"][file_id];
        let shelf=self.permission(&job["libraryScope"])?;
        let mut handle=plan::open(&self.link,shelf.as_ref(),source)?;
        if resolved.is_object() || item["sha256"].is_string() {
            let mut result=json!({"state":"ready","file":if resolved.is_object(){resolved}else{item}});
            if !item["sourceVersion"].is_null(){result["sourceVersion"]=item["sourceVersion"].clone();}
            return Ok(result);
        }
        let id=string(job,"id").to_owned();
        let file_id=file_id.to_owned();
        let key=(id.clone(),file_id.clone());
        {
            let mut pending=self.transfers.hashes.lock().map_err(|_|CANCELLED)?;
            if let Some(value)=pending.get(&key).copied() {
                if let Some(code)=value {
                    pending.remove(&key);
                    return Ok(json!({"state":"failed","error":code}));
                }
                return Ok(json!({"state":"scanning"}));
            }
            pending.retain(|_,code|code.is_none());
            guard!(pending.len()<4,429,"too_many_transfers");
            pending.insert(key.clone(),None);
        }
        let service=self.clone();
        let group=self.transfers.gate(&id,device)?;
        let source=source.clone();
        let token=key.clone();
        let worker=std::thread::Builder::new().name("readive-verify".into()).spawn(move||{
            let start=now();
            let owner=&group.device;
            let check=||{
                group.check()?;
                guard!(service.active.load(Ordering::Acquire) && now()-start<600000,409,"scan_cancelled");
                Ok(())
            };
            let mut resolve=||->Result<()>{
                let sha=plan::digest(&mut handle,source["size"].as_u64().ok_or(ASSET)?,&check)?;
                let catalog=service.link.read()?;
                service.db.edit(|state|{
                    check()?;
                    service.live()?;
                    let current=locate(state,&id,owner)?;
                    guard!(current["state"]=="accepted",409,"job_cancelled");
                    let scope=service.permission(&current["libraryScope"])?;
                    let current_asset=asset(current,&file_id,false)?;
                    guard!(current_asset==&source,409,"source_changed");
                    plan::open(&service.link,scope.as_ref(),current_asset)?;
                    let mut confirmed=file(current,&file_id)?.clone();
                    let mut saved=source.clone();
                    saved["sha256"]=sha.clone().into();
                    confirmed["itemId"]=manifest::register(&catalog,state,&saved,string(&confirmed,"format"),owner)?;
                    confirmed["sha256"]=sha.into();
                    if let Some(map)=confirmed.as_object_mut(){map.remove("sourceVersion");}
                    let job=edit(state,&id,owner)?;
                    let asset_id=string(&saved,"id").to_owned();
                    job["assets"][asset_id]=saved;
                    if job["resolvedFiles"].is_null(){job["resolvedFiles"]=json!({});}
                    job["resolvedFiles"][&file_id]=confirmed;
                    check()
                })
            };
            let result=resolve();
            if let Ok(mut pending)=service.transfers.hashes.lock(){
                if let Err(e)=result {pending.insert(token,Some(error_code(&e)));}
                else{pending.remove(&token);}
            }
        });
        if worker.is_err(){
            self.transfers.hashes.lock().map_err(|_|CANCELLED)?.remove(&key);
            return Err(Fault(503,"scan_in_progress").into());
        }
        Ok(json!({"state":"scanning"}))
    }

    pub(in crate::sharing::direct) fn job(self:&Arc<Self>,req:&Query,device:&Device,path:&str,body:&Value)->Result<Reply> {
        let mut parts=path.split('/');
        let id=parts.next().ok_or(MISSING)?;
        let (action,entry)=(parts.next().unwrap_or(""),parts.next().unwrap_or(""));
        guard!(parts.next().is_none() && pair::uuid4(id),404,"not_found");
        let data=self.db.snapshot()?;
        let job=locate(&data,id,device)?;
        let method=req.method().as_str();
        if method=="GET" && action.is_empty() {
            self.permission(&job["libraryScope"])?;
            return Ok(wire::json(200,json!({"job":devices::public_job(job),"manifest":job["manifest"]})));
        }
        if method=="POST" && action=="cancel" && entry.is_empty(){
            self.cancel_job(device,id)?;
            return Ok(wire::json(200,success()));
        }
        guard!(job["state"]!="cancelled",409,"job_cancelled");
        self.permission(&job["libraryScope"])?;
        if method=="POST" && action=="accept" && entry.is_empty(){
            self.accept(device,id,body)?;
            return Ok(wire::json(200,success()));
        }
        accepted(job)?;
        match (method,action) {
            ("GET","files"|"covers")=>{
                let reply=self.send(req,device,job,entry,action=="covers");
                if let Err(e)=&reply && error_code(e)=="source_changed" && let Ok(mut failed)=self.transfers.failed.lock() {
                    if failed.len()>=100 && !failed.contains_key(id){failed.clear();}
                    failed.entry(id.into()).or_default().insert(entry.into());
                }
                reply
            }
            ("POST","resolve")=>Ok(wire::json(200,self.resolve_file(device,job,entry)?)),
            ("POST","ack") if entry.is_empty()=>{self.ack(device,id,body)?;Ok(wire::json(200,success()))}
            _=>Err(MISSING.into()),
        }
    }
}

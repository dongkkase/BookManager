use super::*;

#[derive(Clone,Default,PartialEq,Eq)]
pub(crate) struct OverviewSettings {
    pub address:String,
    pub port:u16,
}

impl OverviewSettings {
    pub fn read(v:&Value)->Self {
        let port=v["readive_port"].as_u64().and_then(|n|u16::try_from(n).ok()).filter(|n|*n>=1024).unwrap_or(19421);
        Self{address:string(v,"readive_address").to_string(),port}
    }
}

#[derive(Clone,PartialEq,Eq)]
pub(crate) struct Device {
    pub id:String,
    pub name:String,
    pub last_seen:String,
    grant:String,
}

impl Device {
    fn new(raw:&Value)->Self {
        Self{id:string(raw,"id").into(),name:string(raw,"name").into(),last_seen:string(raw,"lastSeenAt").into(),
            grant:string(raw,"tokenHash").into()}
    }
    pub(crate) fn same(&self,other:&Self)->bool {self.id==other.id && equal(&self.grant,&other.grant)}
    pub(super) fn index(&self,state:&Value)->Result<usize> {
        Ok(array(&state["devices"]).iter().position(|d|d["id"]==self.id &&
            equal(string(d,"tokenHash"),&self.grant)).ok_or(Fault(401,"unauthorized"))?)
    }
}

pub(crate) struct Overview {
    pub settings:OverviewSettings,
    pub choices:Vec<Network>,
    pub devices:Vec<Device>,
    pub jobs:Vec<Progress>,
}

impl Overview {
    pub fn load(link:&Shared)->Result<Self> {
        let settings=link.readive_options()?;
        let mut devices=vec![];
        let mut jobs=vec![];
        if let Some(store)=Store::open(link.readive_home()?,false)? {
            let data=store.snapshot()?;
            jobs=transfer::jobs(&data,None);
            devices=array(&data["devices"]).iter().map(Device::new).collect();
        }
        Ok(Self{settings,choices:networks(),devices,jobs})
    }

    pub fn revoke(link:&Shared,device:&Device)->Result<Vec<Progress>> {
        let db=Store::open(link.readive_home()?,false)?.context("연결 정보가 없습니다.")?;
        remove(&db,device)?;
        Ok(transfer::jobs(db.snapshot()?.as_ref(), None))
    }
}

fn remove(db:&Store,device:&Device)->Result<()> {
    db.edit(|state|{
        let index=device.index(state).context("기기 등록이 바뀌었습니다. 목록을 새로 고쳐 주세요.")?;
        state["devices"].as_array_mut().context("기기 목록을 확인하세요.")?.remove(index);
        if let Some(jobs)=state["jobs"].as_array_mut() {
            for job in jobs {
                if job["deviceId"]==device.id && job["state"]!="completed" {job["state"]="cancelled".into();}
            }
        }
        if let Some(items)=state["items"].as_object_mut() {
            for item in items.values_mut() {
                if let Some(ids)=item.get_mut("deviceIds").and_then(Value::as_array_mut) {
                    ids.retain(|d|d!=&device.id);
                }
            }
        }
        Ok(())
    })
}

impl Server {
    pub fn status(&self) -> Result<(Vec<Device>, Vec<Progress>)> {
        let state = self.inner.db.snapshot()?;
        let devices = array(&state["devices"]).iter().map(Device::new).collect();
        Ok((devices, transfer::jobs(&state, Some(&self.inner.transfers))))
    }

    pub fn revoke(&self,device:&Device)->Result<()> {
        let mut pair=self.inner.pair()?;
        remove(&self.inner.db,device)?;
        pair.forget(&device.id);
        self.inner.catalog.readers.close_device(&device.id);
        self.inner.transfers.close_device(&device.id);
        if let Ok(mut grants)=self.inner.destinations.lock(){grants.clear(&device.id);}
        Ok(())
    }
}

pub(super) fn public_job(job:&Value)->Value {
    let manifest=&job["manifest"];
    json!({"id":job["id"],"title":job["title"],"state":job["state"],"createdAt":job["createdAt"],
        "fileCount":array(&manifest["files"]).len(),"directoryCount":array(&manifest["directories"]).len(),
        "totalBytes":manifest["totalBytes"],"completedFileIds":job["completedFileIds"],
        "origin":if job["libraryScope"].is_object(){"mobile-browse"}else{"desktop-push"},"destination":job["destination"]})
}

impl Session {
    pub(super) fn register(&self,body:&Value,source:Ipv4Addr)->Result<Value> {
        let mut pair=self.pair()?;
        pair.consume(body,source,now())?;
        let (id,name)=(string(body,"deviceId"),string(body,"deviceName").trim());
        let bearer=token()?;
        self.db.edit(|state|{
            self.live()?;
            let devices=state["devices"].as_array_mut().context("기기 목록을 확인하세요.")?;
            devices.retain(|dev|dev["id"]!=id);
            guard!(devices.len()<32,409,"too_many_devices");
            let stamp=iso(now());
            devices.push(json!({"id":id,"name":name,"tokenHash":hash(&bearer),"pairedAt":stamp,"lastSeenAt":stamp}));
            Ok(())
        })?;
        pair.forget(id);
        self.catalog.readers.close_device(id);
        self.transfers.close_device(id);
        if let Ok(mut grants)=self.destinations.lock(){grants.clear(id);}
        let _=self.events.try_send("Readive 기기를 등록했습니다.");
        Ok(json!({"serverId":self.db.server_id,"serverName":self.name,"deviceId":id,"token":bearer}))
    }

    pub(super) fn authenticate(&self,req:&Query)->Result<Device> {
        let token=wire::header(req,"authorization").and_then(|s|s.strip_prefix("Bearer ")).filter(|s|token_format(s))
            .ok_or(Fault(401,"unauthorized"))?;
        let digest=hash(token);
        let state=self.db.snapshot()?;
        let device=array(&state["devices"]).iter().find(|d|equal(string(d,"tokenHash"),&digest))
            .ok_or(Fault(401,"unauthorized"))?;
        Ok(Device::new(device))
    }

    pub(super) fn jobs(&self,device:&Device)->Result<Value> {
        let stamp=now();
        let seen=DateTime::parse_from_rfc3339(&device.last_seen).map_or(0,|t|t.timestamp_millis());
        if !(0..60000).contains(&(stamp-seen)) {
            self.db.edit(|state|{
                self.live()?;
                let index=device.index(state)?;
                state["devices"][index]["lastSeenAt"]=iso(stamp).into();
                Ok(())
            })?;
        }
        let state=self.db.snapshot()?;
        device.index(&state)?;
        let jobs=array(&state["jobs"]).iter().filter(|j|j["deviceId"]==device.id).map(public_job).collect::<Vec<_>>();
        Ok(json!({"jobs":jobs}))
    }
}

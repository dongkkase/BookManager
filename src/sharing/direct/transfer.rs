use super::*;
use std::collections::HashMap;
use tokio::sync::Semaphore;

pub(super) mod plan;
mod desktop;
pub(super) mod manifest;
mod preparation;
mod jobs;

pub(crate) use plan::{Plan,Summary};
pub(crate) use desktop::{Progress,inspect};
pub(super) use desktop::jobs;

const MISSING:Fault=Fault(404,"not_found");
const ASSET:Fault=Fault(404,"asset_not_found");
const CANCELLED:Fault=Fault(409,"job_cancelled");

fn uuid()->String {uuid::Uuid::new_v4().to_string()}
fn success()->Value {json!({"success":true})}
fn error_code(e:&anyhow::Error)->&'static str {
    e.downcast_ref::<Fault>().map_or("internal_error",|f|f.1)
}

fn locate<'a>(state:&'a Value,id:&str,device:&Device)->Result<&'a Value> {
    device.index(state)?;
    array(&state["jobs"]).iter().find(|j|j["id"]==id && j["deviceId"]==device.id).ok_or_else(||MISSING.into())
}

fn edit<'a>(state:&'a mut Value,id:&str,device:&Device)->Result<&'a mut Value> {
    device.index(state)?;
    let job=state["jobs"].as_array_mut().ok_or(MISSING)?.iter_mut()
        .find(|j|j["id"]==id && j["deviceId"]==device.id).ok_or(MISSING)?;
    guard!(job["state"]!="cancelled",409,"job_cancelled");
    Ok(job)
}

struct Gate {
    device:Device,
    active:Arc<AtomicBool>,
    slots:Arc<Semaphore>,
}
impl Gate {
    fn check(&self)->Result<()> {
        guard!(self.active.load(Ordering::Acquire),409,"job_cancelled");
        Ok(())
    }
    fn close(&self) {self.active.store(false,Ordering::Release);}
}

pub(super) struct Transfers {
    scans:Mutex<Vec<preparation::Scan>>,
    scanning:Arc<Semaphore>,
    connections:Mutex<HashMap<String,Arc<Gate>>>,
    failed:Mutex<HashMap<String,std::collections::HashSet<String>>>,
    hashes:Mutex<HashMap<(String,String),Option<&'static str>>>,
}

impl Default for Transfers {
    fn default()->Self {
        Self{scans:Mutex::new(Vec::new()),scanning:Arc::new(Semaphore::new(1)),
            connections:Mutex::new(HashMap::new()),failed:Mutex::new(HashMap::new()),hashes:Mutex::new(HashMap::new())}
    }
}

impl Transfers {
    pub fn close_device(&self,id:&str) {
        if let Ok(mut scans)=self.scans.lock(){
            scans.retain(|s|{
                if s.device.id!=id{return true;}
                s.live.store(false,Ordering::Release);
                false
            });
        }
        if let Ok(mut active)=self.connections.lock(){
            active.retain(|_,gate|{
                if gate.device.id!=id{return true;}
                gate.close();
                false
            });
        }
    }

    fn gate(&self,id:&str,device:&Device)->Result<Arc<Gate>> {
        let mut locks=self.connections.lock().map_err(|_|CANCELLED)?;
        if locks.len()>128 {locks.retain(|_,g|Arc::strong_count(g)>1);}
        let gate=locks.entry(id.to_owned()).or_insert_with(||Arc::new(Gate{device:device.clone(),
            active:Arc::new(AtomicBool::new(true)),slots:Arc::new(Semaphore::new(4))}));
        guard!(gate.device.same(device),401,"unauthorized");
        gate.check()?;
        Ok(gate.clone())
    }
}

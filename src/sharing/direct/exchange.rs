//! Only the authenticated, private Readive listener can bind an OPDS
//! download or exchange personal data. Never identify an edition by title.
use super::*;
use std::{collections::{HashMap,HashSet},path::{Path,PathBuf}};
use rusqlite::{Connection,OptionalExtension,params};

mod ratings;
mod reading;
mod position;
mod activity;

const MAX_SAFE:u64=9_007_199_254_740_991;
const UNREGISTERED:Fault=Fault(403,"unshared_reading_item");
const INTERRUPTED:Fault=Fault(409,"catalog_cancelled");

#[derive(Default)]
pub(crate) struct Changes {
    pub ratings:HashMap<PathBuf,u8>,
    pub progress:bool,
}

#[derive(Default)]
pub(super) struct Exchange {
    binding:Mutex<()>,
    changes:Mutex<Changes>,
}

impl Server {
    pub fn changes(&self)->Option<Changes> {
        let mut value=self.inner.exchange.changes.try_lock().ok()?;
        if value.ratings.is_empty() && !value.progress {return None;}
        Some(std::mem::take(&mut *value))
    }
}

fn digest(s:&str)->bool {
    s.len()==64 && s.bytes().all(|c|c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn number(v:&Value)->Option<u64> {v.as_u64().filter(|&n|n<=MAX_SAFE)}

fn identifier(value:&Value)->bool {
    value.as_str().is_some_and(|id|!id.is_empty() && id.encode_utf16().count()<=100)
}

fn selection(ids:&Value,invalid:Fault)->Result<HashSet<&str>> {
    let list=ids.as_array().filter(|v|v.len()<=500).ok_or(invalid)?;
    let mut seen=HashSet::with_capacity(list.len());
    for v in list {
        if !identifier(v) || !seen.insert(v.as_str().unwrap_or_default()){return Err(invalid.into());}
    }
    Ok(seen)
}

fn allowed(state:&Value,device:&Device,selection:Option<&HashSet<&str>>)->HashMap<String,Value> {
    state["items"].as_object().into_iter().flat_map(|m|m.values()).filter_map(|v|{
        let id=v.get("itemId")?.as_str()?;
        (selection.is_none_or(|s|s.contains(id)) && array(&v["deviceIds"]).iter().any(|d|d==&device.id))
            .then(||(id.to_owned(),v.clone()))
    }).collect()
}

fn current(link:&Shared,item:&Value,rating:bool)->bool {
    let identity=if rating && item["ratingIdentity"].is_object(){&item["ratingIdentity"]}else{&item["identity"]};
    if !identity.is_object() || !identity["size"].is_number() {return false;}
    let asset=json!({"sourcePath":item["sourcePath"],"identity":identity,"size":identity["size"]});
    transfer::plan::open(link,None,&asset).is_ok()
}

fn writer_order(left:&str,right:&str)->std::cmp::Ordering {
    // Device identifiers use the URL-safe alphabet. Compare the base
    // characters first, then case, as in the desktop's localeCompare.
    let weight=|c:u8|match c {b'_'=>0,b'-'=>1,_=>c.to_ascii_lowercase()};
    left.bytes().map(weight).cmp(right.bytes().map(weight)).then_with(||right.cmp(left))
}

impl Session {
    fn notify_reading(&self) {
        if let Ok(mut changes)=self.exchange.changes.lock(){changes.progress=true;}
        let _=self.events.try_send("연결된 기기와 독서 기록을 갱신했습니다.");
    }

    fn connected(&self,req:&Query)->Result<()> {
        guard!(self.active.load(Ordering::Acquire) && !net::disconnected(req),409,"catalog_cancelled");
        Ok(())
    }

    pub(super) fn bind_download(&self,req:&Query,device:&Device,v:&Value)->Result<Value> {
        let name=string(v,"path");
        let path=Path::new(name);
        let sha=string(v,"sha256");
        guard!(only(v,&["path","size","sha256"]) && digest(sha) && number(&v["size"]).is_some() &&
            name.encode_utf16().count()<=4096 && path.is_absolute() && !name.chars().any(char::is_control),400,"invalid_opds_binding");
        let _single=self.exchange.binding.try_lock().map_err(|_|Fault(429,"opds_binding_busy"))?;
        let shelf=self.shelf()?;
        let entry=shelf.locate(path).map_err(|_|UNREGISTERED)?;
        let fmt=files::kind(&entry.path).ok_or(files::CHANGED)?;
        guard!(entry.meta.is_file() && v["size"]==entry.meta.len(),409,"source_changed");
        guard!(entry.meta.len()<=files::MAX_BYTES,413,"transfer_hard_limit");
        let mut file=entry.open(&shelf)?;
        let check=||{
            guard!(self.active.load(Ordering::Acquire) && !net::disconnected(req),409,"opds_binding_cancelled");
            Ok(())
        };
        let actual=transfer::plan::digest(&mut file,entry.meta.len(),&check)?;
        guard!(equal(&actual,sha),409,"source_changed");
        let catalog=self.link.read().map_err(|_|files::OFFLINE)?;
        self.db.edit(|state|{
            self.live()?;
            device.index(state)?;
            entry.verify(&self.shelf()?)?;
            guard!(files::revision(&entry.path,&file.metadata()?)?==entry.rev,409,"source_changed");
            let asset=json!({"sourcePath":entry.path,"sha256":sha,"size":entry.meta.len(),
                "identity":transfer::plan::file_key(&entry.rev)});
            let id=transfer::manifest::register(&catalog,state,&asset,&fmt,device)?;
            check()?;
            Ok(json!({"serverId":state["serverId"],"itemId":id,"sha256":sha,"size":entry.meta.len()}))
        })
    }
}

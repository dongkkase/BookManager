use super::*;
use super::position::Position;

const BAD_KNOWN:Fault=Fault(400,"invalid_known_reading");
const BAD_TIME:Fault=Fault(400,"invalid_reading_time");

fn revision(v:&Value)->u64 {number(&v["revision"]).unwrap_or_default()}

fn newer(incoming:&Value,prev:&Value)->bool {
    if !prev.is_object(){return true;}
    let device=string(incoming,"deviceId");
    let other=string(prev,"deviceId");
    if device==other{return revision(incoming)>revision(prev);}
    let stamp=|v:&Value|DateTime::parse_from_rfc3339(string(v,"updatedAt")).ok().map(|t|t.timestamp_millis());
    stamp(incoming).cmp(&stamp(prev)).then_with(||writer_order(device,other)).is_gt()
}

fn signature(v:&Value)->Value {
    json!({"itemId":v["itemId"],"deviceId":v["deviceId"],"contentHash":v["contentHash"],"revision":v["revision"]})
}

fn record(v:&Value,device:&Device,now:i64)->Result<Value> {
    guard!(identifier(&v["itemId"]) && v["deviceId"]==device.id && digest(string(v,"contentHash")) &&
        revision(v)>0 && matches!(string(v,"readStatus"),"unread"|"reading"|"completed"),400,"invalid_reading_record");
    let normalize=|s:&Value|->Result<String>{
        let t=DateTime::parse_from_rfc3339(s.as_str().ok_or(BAD_TIME)?).map_err(|_|BAD_TIME)?.timestamp_millis();
        if t>now+300000 {return Err(BAD_TIME.into());}
        Ok(iso(t))
    };
    let mut data=signature(v);
    data["updatedAt"]=normalize(&v["updatedAt"])?.into();
    data["lastReadAt"]=match v.get("lastReadAt") {
        Some(Value::Null)=>Value::Null,
        Some(t)=>normalize(t)?.into(),
        None=>return Err(BAD_TIME.into()),
    };
    data["readStatus"]=v["readStatus"].clone();
    position::validate(&v["locator"])?;
    data["locator"]=v["locator"].clone();
    Ok(data)
}

struct Batch {
    items:Vec<Value>,
    incoming:Vec<Value>,
    known:HashMap<String,Value>,
}

impl Batch {
    fn validate(state:&Value,device:&Device,body:&Value)->Result<Self> {
        let records=body["records"].as_array().filter(|v|v.len()<=2000).ok_or(Fault(400,"invalid_reading_batch"))?;
        let ids=body.get("itemIds").map(|v|selection(v,Fault(400,"invalid_reading_selection"))).transpose()?;
        let allowed=allowed(state,device,ids.as_ref());
        guard!(allowed.len()<=2000,409,"too_many_reading_items");
        let permitted=|v:&Value|->Result<bool>{
            let id=string(v,"itemId");
            if let Some(ids)=&ids {
                if !ids.contains(id){return Err(UNREGISTERED.into());}
                if !allowed.contains_key(id){return Ok(false);}
            }
            if allowed.get(id).is_none_or(|item|item["contentHash"]!=v["contentHash"]) {return Err(UNREGISTERED.into());}
            Ok(true)
        };
        let now=now();
        let mut incoming=Vec::new();
        for v in records {
            let next=record(v,device,now)?;
            if permitted(&next)?{incoming.push(next);}
        }
        let mut known=HashMap::new();
        if let Some(list)=body.get("knownReadings"){
            let mut seen=HashSet::new();
            for v in list.as_array().filter(|a|a.len()<=500).ok_or(BAD_KNOWN)? {
                let id=string(v,"itemId");
                if !only(v,&["itemId","deviceId","contentHash","revision"]) || !identifier(&v["itemId"])
                    || !identifier(&v["deviceId"]) || !digest(string(v,"contentHash")) || revision(v)==0 ||
                    !seen.insert(id) {return Err(BAD_KNOWN.into());}
                if permitted(v)?{known.insert(id.to_owned(),v.clone());}
            }
        }
        let items=if ids.is_some() {
            array(&body["itemIds"]).iter().filter_map(|id|allowed.get(id.as_str()?).cloned()).collect()
        }else{
            state["items"].as_object().into_iter().flat_map(|v|v.values())
                .filter(|v|allowed.contains_key(string(v,"itemId"))).cloned().collect()
        };
        Ok(Self{items,incoming,known})
    }

    fn merge(&self,state:&mut Value)->Vec<Value> {
        let mut acknowledgments=Vec::new();
        for next in &self.incoming {
            let key=format!("{}:{}",string(next,"itemId"),string(next,"deviceId"));
            if revision(next)>revision(&state["reading"][&key]){state["reading"][key]=next.clone();}
        }
        let mut seen=HashSet::new();
        for next in &self.incoming {
            let id=string(next,"itemId");
            let stored=&state["reading"][format!("{id}:{}",string(next,"deviceId"))];
            if revision(next)==revision(stored) && next["contentHash"]==stored["contentHash"] && seen.insert(id){
                acknowledgments.push(signature(stored));
            }
        }
        acknowledgments
    }

    fn winners(&self,state:&Value)->HashMap<String,Value> {
        let ids=self.items.iter().map(|v|(string(v,"itemId"),string(v,"contentHash"))).collect::<HashMap<_,_>>();
        let mut winners=HashMap::new();
        for v in state["reading"].as_object().into_iter().flat_map(|m|m.values()){
            let id=string(v,"itemId");
            if ids.get(id)==Some(&string(v,"contentHash")) && winners.get(id).is_none_or(|prior|newer(v,prior)){
                winners.insert(id.to_string(),v.clone());
            }
        }
        winners
    }
}

impl Session {
    pub(in crate::sharing::direct) fn readings(&self,req:&Query,device:&Device,body:&Value)->Result<Value> {
        let mut refresh=false;
        let result=self.db.edit(|state|{
            device.index(state)?;
            self.connected(req)?;
            let batch=Batch::validate(state,device,body)?;
            let server=string(state,"serverId").to_string();
            let shelf=self.shelf()?;
            let mut available=HashSet::new();
            for item in &batch.items {
                self.connected(req)?;
                let path=Path::new(string(item,"sourcePath"));
                if shelf.scope.project(path).is_ok() && current(&self.link,item,false) {
                    available.insert(string(item,"itemId"));
                }
            }
            self.link.write(|tx|{
                let mut positions=HashMap::new();
                for item in &batch.items {
                    let id=string(item,"itemId");
                    if !available.contains(id){continue;}
                    let row=Position::read(tx,Path::new(string(item,"sourcePath")))?;
                    if let Some(local)=row.local(item,&state["appliedReadings"][id],&server){
                        let key=format!("{id}:{server}");
                        if revision(&local)>revision(&state["reading"][&key]){
                            state["reading"][key]=local;
                            refresh=true;
                        }
                        if let Some(source)=state["items"][string(item,"contentHash")].as_object_mut(){source.remove("localReadingBaseline");}
                    }
                    positions.insert(id,row);
                }
                let acks=batch.merge(state);
                let chosen=batch.winners(state);
                let mut reply=Vec::new();
                for item in &batch.items {
                    let id=string(item,"itemId");
                    let Some(winner)=chosen.get(id) else{continue;};
                    if batch.known.get(id)!=Some(&signature(winner)){reply.push(winner);}
                    if let Some(row)=positions.get(id) && winner["deviceId"]!=server &&
                        newer(winner,&state["appliedReadings"][id]["record"]){
                        self.connected(req)?;
                        guard!(current(&self.link,item,false),409,"source_changed");
                        let version=row.apply(tx,item,winner)?;
                        state["appliedReadings"][id]=json!({"record":winner,"localRevision":version});
                        refresh=true;
                    }
                }
                self.live()?;
                self.connected(req)?;
                Ok(json!({"records":reply,"acknowledged":acks}))
            })
        })?;
        if refresh {self.notify_reading();}
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_source_compares_revisions_and_other_sources_compare_time_then_device() {
        let r=|d:&str,rev:u32,s:u32|json!({"deviceId":d,"revision":rev,"updatedAt":iso((s*1000).into())});
        assert!(newer(&r("phone",2,1),&r("phone",1,3)));
        assert!(!newer(&r("phone",2,8),&r("phone",2,3)));
        assert!(newer(&r("phone",1,7),&r("other",999,6)));
        assert!(newer(&r("phone",1,7),&r("other",999,7)));
        assert!(!newer(&r("aaa",9,7),&r("other",1,7)));
    }
}

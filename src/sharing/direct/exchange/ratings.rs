use super::*;

const BAD:Fault=Fault(400,"invalid_ratings");

fn uploads<'a>(body:&'a Value,ids:&HashSet<&str>)->Result<HashMap<&'a str,&'a Value>> {
    let records=body["records"].as_array().filter(|a|a.len()<=ids.len()).ok_or(BAD)?;
    let mut input=HashMap::new();
    let valid=|x:&Value|number(x).is_some_and(|n|(1..=10).contains(&n));
    for r in records {
        let id=string(r,"itemId");
        let op=string(r,"mutationId");
        guard!(only(r,&["itemId","contentHash","rating","baseRating","mutationId"])
            && ids.contains(id) && digest(string(r,"contentHash")) && valid(&r["rating"])
            && r.get("baseRating").is_some_and(|x|x.is_null() || valid(x))
            && op.len()==36 && op.bytes().all(|c|c.is_ascii_digit() || matches!(c,b'-'|b'a'..=b'f'))
            && input.insert(id,r).is_none(),400,"invalid_ratings");
    }
    Ok(input)
}

fn score(db:&Connection,path:&str)->Result<Option<Value>> {
    Ok(db.query_row("SELECT cast(coalesce(rating,0) AS REAL) FROM files WHERE path=?1",[path],|r|{
        let value=r.get::<_,f64>(0)?;
        Ok(if value.is_finite() && value>0. {json!(value.round().clamp(1.,10.) as u8)} else {Value::Null})
    }).optional()?)
}

impl Session {
    pub(in crate::sharing::direct) fn ratings(&self,req:&Query,device:&Device,body:&Value)->Result<Value> {
        guard!(only(body,&["itemIds","records"]),400,"invalid_ratings");
        let ids=selection(&body["itemIds"],BAD)?;
        let input=uploads(body,&ids)?;
        let mut updates=HashMap::new();
        let result=self.db.edit(|state|{
            device.index(state)?;
            self.connected(req)?;
            let items=allowed(state,device,Some(&ids));
            let mut pending=Vec::new();
            for raw in array(&body["itemIds"]) {
                let id=raw.as_str().ok_or(BAD)?;
                let Some(item)=items.get(id) else{continue;};
                if let Some(r)=input.get(id){
                    guard!(r["contentHash"]==item["contentHash"],403,"unshared_rating_item");
                }
                if current(&self.link,item,true){pending.push((id,item));}
            }
            let mut apply=|db:&Connection|->Result<Value>{
                let mut records=Vec::new();
                for &(id,item) in &pending {
                    self.connected(req)?;
                    let path=Path::new(string(item,"sourcePath"));
                    let Some(key)=crate::shared::file_key(db,path)? else{continue;};
                    let Some(mut rating)=score(db,&key)? else{continue;};
                    let mut ack=Value::Null;
                    let mut conflict=false;
                    if let Some(r)=input.get(id){
                        let mutation=&r["mutationId"];
                        let receipt=format!("{}:{id}",device.id);
                        let receipts=array(&state["ratingReceipts"][&receipt]);
                        if receipts.contains(mutation){ack=mutation.clone();}
                        else if rating!=r["baseRating"] && rating!=r["rating"] {conflict=true;}
                        else {
                            let mut next=receipts.to_vec();
                            next.push(mutation.clone());
                            if next.len()>64 {next.drain(..next.len()-64);}
                            guard!(current(&self.link,item,true),409,"source_changed");
                            let value=r["rating"].as_u64().ok_or(BAD)? as u8;
                            db.execute("UPDATE files SET rating=?1,rating_override=?1 WHERE path=?2",
                                params![value.to_string(),key])?;
                            if r["rating"]!=rating {crate::shared::mark_metadata(db,&key)?;}
                            updates.insert(PathBuf::from(&key),value*10);
                            rating=r["rating"].clone();
                            ack=mutation.clone();
                            if state["ratingReceipts"].is_null(){state["ratingReceipts"]=json!({});}
                            state["ratingReceipts"].as_object_mut().ok_or(INTERRUPTED)?.insert(receipt,Value::Array(next));
                        }
                    }
                    records.push(json!({"itemId":id,"rating":rating,"acknowledgedMutationId":ack,"conflict":conflict}));
                }
                self.connected(req)?;
                self.live()?;
                Ok(json!({"records":records}))
            };
            if input.is_empty(){apply(&self.link.read()?)}else{self.link.write(|tx|apply(tx))}
        })?;
        if !updates.is_empty(){
            if let Ok(mut changes)=self.exchange.changes.lock(){changes.ratings.extend(updates);}
            let _=self.events.try_send("기기에서 변경한 평점을 서재에 반영했습니다.");
        }
        Ok(result)
    }
}

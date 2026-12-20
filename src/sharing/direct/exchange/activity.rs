//! A day is a device's cumulative total. Relayed snapshots are never
//! added to the local counters and old generations remain recoverable.
use super::*;
use base64::{Engine as _,engine::general_purpose::URL_SAFE_NO_PAD};
use std::collections::{BTreeMap,BTreeSet};
use unicode_normalization::UnicodeNormalization;

const INVALID:Fault=Fault(400,"invalid_reading_activity");
const CURSOR:Fault=Fault(400,"invalid_reading_activity_cursor");
const UNAVAILABLE:Fault=Fault(503,"reading_activity_unavailable");
const RESET:&str="reading_statistics_reset";
const SOURCE:&str="reading_activity_source";
const LIMIT:usize=50;

fn id(v:&Value)->Result<String> {
    let s=v.as_str().ok_or(INVALID)?;
    if s.trim().is_empty() || s.encode_utf16().count()>512 || s.contains('\0'){return Err(INVALID.into());}
    Ok(s.trim().nfc().collect())
}

fn timestamp(v:&Value)->bool {
    let Some(s)=v.as_str() else{return false;};
    matches!(s.len(),20|24) && s.ends_with('Z') && s.as_bytes()[10]==b'T' && (s.len()==20 || s.as_bytes()[19]==b'.')
        && DateTime::parse_from_rfc3339(s).is_ok()
}

fn date(v:&Value)->Result<&str> {
    let s=v.as_str().ok_or(INVALID)?;
    if s.len()!=10 || !chrono::NaiveDate::parse_from_str(s,"%Y-%m-%d").is_ok_and(|d|d.to_string()==s) {
        return Err(INVALID.into());
    }
    Ok(s)
}

fn validate(v:&Value,reset:bool)->Result<Value> {
    let mut record=v.clone();
    let deleted=v.get("deletedAt").ok_or(INVALID)?;
    if number(&v["revision"]).is_none_or(|n|n==0) || !timestamp(&v["updatedAt"]) ||
        (!deleted.is_null() && !timestamp(deleted)) {return Err(INVALID.into());}
    record["epochId"]=id(&v["epochId"])?.into();
    record["writerDeviceId"]=id(&v["writerDeviceId"])?.into();
    if reset {
        if !only(v,&["deletedAt","epochId","id","resetAt","revision","updatedAt","writerDeviceId"])
            || !deleted.is_null() || v["id"]!=RESET || !timestamp(&v["resetAt"]) {return Err(INVALID.into());}
        return Ok(record);
    }
    record["deviceId"]=id(&v["deviceId"])?.into();
    if !only(v,&["bookKeys","deletedAt","deviceId","durationSeconds","epochId","localDate",
        "pageTurnCount","revision","updatedAt","writerDeviceId"])
        || record["deviceId"]!=record["writerDeviceId"] || number(&v["durationSeconds"]).is_none()
        || number(&v["pageTurnCount"]).is_none(){return Err(INVALID.into());}
    date(&v["localDate"])?;
    let mut keys=Vec::new();
    for raw in v["bookKeys"].as_array().filter(|s|s.len()<=256).ok_or(INVALID)? {
        let key=id(raw)?;
        if !key.strip_prefix("reading_book_").is_some_and(digest) || keys.last().is_some_and(|p|p>=&key){
            return Err(INVALID.into());
        }
        keys.push(key);
    }
    record["bookKeys"]=json!(keys);
    Ok(record)
}

fn newer(v:&Value,last:&Value)->bool {
    !last.is_object() || number(&v["revision"]).cmp(&number(&last["revision"]))
        .then_with(||last["deletedAt"].is_null().cmp(&v["deletedAt"].is_null()))
        .then_with(||writer_order(string(v,"writerDeviceId"),string(last,"writerDeviceId")))
        .then_with(||string(v,"updatedAt").cmp(string(last,"updatedAt"))).is_gt()
}

fn cursor(v:&Value)->Result<(String,String)> {
    if v.is_null(){return Ok(Default::default());}
    let text=v.as_str().filter(|s|!s.is_empty() && s.len()<=2048 && token_chars(s)).ok_or(CURSOR)?;
    let raw=URL_SAFE_NO_PAD.decode(text).map_err(|_|CURSOR)?;
    let [device,day]:[Value;2]=serde_json::from_slice(&raw).map_err(|_|CURSOR)?;
    Ok((id(&device).map_err(|_|CURSOR)?,date(&day).map_err(|_|CURSOR)?.to_owned()))
}

fn day(row:&rusqlite::Row<'_>)->rusqlite::Result<Value> {
    let raw=row.get_ref("book_keys_json")?.as_str()?;
    let keys=serde_json::from_str::<Vec<String>>(raw).map_err(|e|rusqlite::Error::FromSqlConversionFailure(
        4,rusqlite::types::Type::Text,Box::new(e)))?;
    Ok(json!({"bookKeys":keys,"deletedAt":row.get::<_,Option<String>>("deleted_at")?,
        "deviceId":row.get_ref("device_id")?.as_str()?,"durationSeconds":row.get::<_,i64>("duration_seconds")?,
        "epochId":row.get_ref("epoch_id")?.as_str()?,"localDate":row.get_ref("local_date")?.as_str()?,
        "pageTurnCount":row.get::<_,i64>("page_turn_count")?,"revision":row.get::<_,i64>("revision")?,
        "updatedAt":row.get_ref("updated_at")?.as_str()?,"writerDeviceId":row.get_ref("writer_device_id")?.as_str()?}))
}

fn get(tx:&Connection,source:&str,label:&str)->Result<Value>{
    Ok(tx.prepare_cached("SELECT * FROM synced_reading_activity_days WHERE device_id=?1 AND local_date=?2")?
        .query_row([source,label],day).optional()?.unwrap_or_default())
}

fn put(tx:&Connection,v:&Value)->Result<()> {
    let n=|key:&str|v[key].as_i64().ok_or(INVALID);
    tx.prepare_cached("INSERT INTO synced_reading_activity_days
        (device_id,local_date,duration_seconds,page_turn_count,book_keys_json,epoch_id,revision,writer_device_id,updated_at,deleted_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
        ON CONFLICT(device_id,local_date) DO UPDATE SET duration_seconds=excluded.duration_seconds,
        page_turn_count=excluded.page_turn_count,book_keys_json=excluded.book_keys_json,epoch_id=excluded.epoch_id,
        revision=excluded.revision,writer_device_id=excluded.writer_device_id,updated_at=excluded.updated_at,deleted_at=excluded.deleted_at")?
        .execute(params![string(v,"deviceId"),string(v,"localDate"),n("durationSeconds")?,n("pageTurnCount")?,
            v["bookKeys"].to_string(),string(v,"epochId"),n("revision")?,string(v,"writerDeviceId"),
            string(v,"updatedAt"),v["deletedAt"].as_str()])?;
    Ok(())
}

fn capture(tx:&Connection,source:&str,epoch:&str,now:&str)->Result<bool> {
    let mut daily=BTreeMap::<String,(f64,BTreeSet<String>)>::new();
    let mut statement=tx.prepare("SELECT date,path,seconds FROM reading_daily_activity
        WHERE reading_epoch_id=?1 ORDER BY date,path")?;
    let mut rows=statement.query([epoch])?;
    while let Some(row)=rows.next()? {
        let (seconds,keys)=daily.entry(row.get(0)?).or_default();
        *seconds=(*seconds+row.get::<_,f64>(2)?).min(MAX_SAFE as f64);
        let path=row.get_ref(1)?.as_str()?;
        let h=hash(format!("deviceBook\0{source}\0{path}"));
        keys.insert(format!("reading_book_{h}"));
        if keys.len()>256 {keys.pop_last();}
    }
    let mut changed=false;
    for (date,(seconds,keys)) in daily {
        let last=get(tx,source,&date)?;
        let keys=json!(keys);
        let seconds=seconds.floor() as u64;
        if last["epochId"]==epoch && last["deletedAt"].is_null() && last["durationSeconds"]==seconds &&
            last["pageTurnCount"]==0 && last["bookKeys"]==keys {continue;}
        let revision=number(&last["revision"]).unwrap_or_default()+1;
        put(tx,&json!({"bookKeys":keys,"deletedAt":null,"deviceId":source,"durationSeconds":seconds,"epochId":epoch,
            "localDate":date,"pageTurnCount":0,"revision":revision,"updatedAt":now,"writerDeviceId":source}))?;
        changed=true;
    }
    Ok(changed)
}

fn last_reset(tx:&Connection)->Result<Value>{
    Ok(tx.query_row("SELECT epoch_id,reset_at,revision,writer_device_id,updated_at FROM synced_reading_statistics_resets
        WHERE id=?1",[RESET],|row|Ok(json!({"id":RESET,"epochId":row.get_ref(0)?.as_str()?,
            "resetAt":row.get_ref(1)?.as_str()?,"revision":row.get::<_,i64>(2)?,
            "writerDeviceId":row.get_ref(3)?.as_str()?,"updatedAt":row.get_ref(4)?.as_str()?,"deletedAt":null})))
        .optional()?.unwrap_or_default())
}

fn apply_reset(tx:&Connection,v:&Value)->Result<()> {
    tx.execute("INSERT INTO synced_reading_statistics_resets(id,epoch_id,reset_at,revision,writer_device_id,updated_at,deleted_at)
        VALUES(?1,?2,?3,?4,?5,?6,NULL) ON CONFLICT(id) DO UPDATE SET epoch_id=excluded.epoch_id,reset_at=excluded.reset_at,
        revision=excluded.revision,writer_device_id=excluded.writer_device_id,updated_at=excluded.updated_at",
        params![RESET,string(v,"epochId"),string(v,"resetAt"),v["revision"].as_i64().ok_or(INVALID)?,
            string(v,"writerDeviceId"),string(v,"updatedAt")])?;
    ensure!(tx.execute("UPDATE local_reading_activity_identity SET current_epoch_id=?1 WHERE id=?2",
        [string(v,"epochId"),SOURCE])?==1,"통계 구분을 확인하세요.");
    Ok(())
}

fn page(tx:&Connection,epoch:&str,reset:&Value,after:&(String,String))->Result<Value>{
    let mut statement=tx.prepare("SELECT * FROM synced_reading_activity_days
        WHERE device_id>?1 OR (device_id=?1 AND local_date>?2) ORDER BY device_id,local_date LIMIT ?3")?;
    let mut records=statement.query_map(params![after.0,after.1,LIMIT+1],day)?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut next=None;
    if records.len()>LIMIT {
        records.truncate(LIMIT);
        let last=&records[LIMIT-1];
        next=Some(URL_SAFE_NO_PAD.encode(serde_json::to_vec(&[&last["deviceId"],&last["localDate"]])?));
    }
    Ok(json!({"records":records,"reset":reset,"epochId":epoch,"nextCursor":next}))
}

impl Session {
    pub(in crate::sharing::direct) fn activity(&self,req:&Query,device:&Device,body:&Value)->Result<Value>{
        if !only(body,&["records","cursor","reset"]) {return Err(INVALID.into());}
        let input=body["records"].as_array().filter(|v|v.len()<=200).ok_or(INVALID)?;
        let days=input.iter().map(|v|validate(v,false)).collect::<Result<Vec<_>>>()?;
        let change=body.get("reset").filter(|v|!v.is_null()).map(|v|validate(v,true)).transpose()?;
        let after=cursor(&body["cursor"])?;
        let mut changed=false;
        let result=self.db.inspect(|state|{
            device.index(state)?;
            self.connected(req)?;
            self.link.write(|tx|{
                let (source,mut epoch)=tx.query_row("SELECT source_id,current_epoch_id FROM local_reading_activity_identity WHERE id=?1",
                    [SOURCE],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|_|UNAVAILABLE)?;
                let mut reset=last_reset(tx)?;
                changed= !tx.query_row("SELECT EXISTS(SELECT 1 FROM library_meta WHERE key='readive_reading_activity_synced_at')",
                    [],|r|r.get::<_,bool>(0))?;
                if let Some(v)=change && newer(&v,&reset){
                    apply_reset(tx,&v)?;
                    epoch=string(&v,"epochId").to_string();
                    reset=v;
                    changed=true;
                }
                for v in &days {
                    let writer=string(v,"deviceId");
                    if writer!=source && newer(v,&get(tx,writer,string(v,"localDate"))?){
                        put(tx,v)?;
                        changed=true;
                    }
                }
                let stamp=iso(now());
                changed|=capture(tx,&source,&epoch,&stamp)?;
                let result=page(tx,&epoch,&reset,&after)?;
                tx.execute("INSERT OR REPLACE INTO library_meta(key,value) VALUES('readive_reading_activity_synced_at',?1)",[stamp])?;
                self.live()?;
                self.connected(req)?;
                Ok(result)
            })
        })?;
        if changed {self.notify_reading();}
        Ok(result)
    }
}

//! Restrict the locator on the wire to Readive fields. Native-only
//! anchors, scroll details and local paths stay in the catalog.
use super::*;
use crate::shared::{ReadingRecord,progress_key,save_record};

const BAD:Fault=Fault(400,"invalid_reading_locator");
const KINDS:[&str;5]=["page","normalized","audio-time","text-offset","epub-text"];
const FIELDS:[&str;8]=["kind","normalizedPosition","pageIndex","pageCount","positionSeconds","durationSeconds","sourceOffset","sectionHref"];

pub(super) fn validate(locator:&Value)->Result<()> {
    let kind=string(locator,"kind");
    if !only(locator,&FIELDS) || !KINDS.contains(&kind){return Err(BAD.into());}
    for k in &FIELDS[1..] {
        if let Some(v)=locator.get(*k) {
            let valid=match *k {
                "sectionHref"=>v.as_str().is_some_and(|s|s.encode_utf16().count()<=2048),
                "pageIndex"|"pageCount"|"sourceOffset"=>number(v).is_some(),
                "normalizedPosition"=>v.as_f64().is_some_and(|x|(0.0..=1.0).contains(&x)),
                _=>v.as_f64().is_some_and(|x|(0.0..=MAX_SAFE as f64).contains(&x)),
            };
            if !valid{return Err(BAD.into());}
        }
    }
    let required=match kind {"page"=>"pageIndex","normalized"=>"normalizedPosition","audio-time"=>"positionSeconds",_=>return Ok(())};
    if locator.get(required).is_none(){return Err(BAD.into());}
    Ok(())
}

fn millis(v:&str)->Option<i64> {DateTime::parse_from_rfc3339(v).ok().map(|t|t.timestamp_millis())}

fn decimal(n:f64)->Value {
    if n.fract()==0. {json!(n as i64)}else{json!(n)}
}

pub(super) struct Position {
    key:String,
    format:String,
    raw:Value,
    page:i64,
    count:i64,
    scroll:f64,
    seconds:f64,
    duration:f64,
    status:String,
    stamp:String,
    last:String,
    pub revision:i64,
    deleted:bool,
}

impl Position {
    pub fn read(db:&Connection,path:&Path)->Result<Self> {
        let key=progress_key(db,path)?;
        let current=db.prepare_cached("SELECT format,locator_json,page_index,page_count,scroll_percent,
            position_seconds,duration_seconds,status,updated_at,last_read_at,revision,deleted_at
            FROM reading_states WHERE file_path=?1")?.query_row([&key],|r|Ok(Self{
                key:key.clone(),format:r.get(0)?,raw:serde_json::from_str(r.get_ref(1)?.as_str().unwrap_or("")).unwrap_or_default(),
                page:r.get(2)?,count:r.get(3)?,scroll:r.get(4)?,seconds:r.get(5)?,duration:r.get(6)?,status:r.get(7)?,
                stamp:r.get(8)?,last:r.get(9)?,revision:r.get(10)?,deleted:!r.get_ref(11)?.as_str()?.is_empty(),
            })).optional()?;
        Ok(current.unwrap_or_else(||Self{key,format:String::new(),raw:Value::Null,page:0,count:0,scroll:0.,seconds:0.,duration:0.,
            status:String::new(),stamp:String::new(),last:String::new(),revision:0,deleted:false}))
    }

    fn locator(&self)->Value {
        if self.format=="audio"{
            return json!({"kind":"audio-time","positionSeconds":decimal(self.seconds.max(0.)),"durationSeconds":decimal(self.duration.max(0.))});
        }
        let kind=string(&self.raw,"kind");
        if KINDS.contains(&kind) && kind!="page" {
            let mut out=json!({"kind":kind});
            for &key in &FIELDS[1..] {
                let Some(v)=self.raw.get(key).filter(|v|!v.is_null()) else{continue;};
                if key=="sectionHref" {
                    if v.as_str().is_some_and(|s|s.encode_utf16().count()<=2048) {out[key]=v.clone();}
                    continue;
                }
                let x=v.as_f64().or_else(||v.as_str()?.parse().ok()).unwrap_or_default().max(0.);
                out[key]=decimal(match key{
                    "pageIndex"|"pageCount"|"sourceOffset"=>x.floor(),"normalizedPosition"=>x.min(1.),_=>x,
                });
            }
            return out;
        }
        if kind!="page" && matches!(self.format.as_str(),"epub"|"text"){
            let fraction=if self.count>1 {self.page as f64/(self.count-1) as f64}else{0.};
            return json!({"kind":"normalized","normalizedPosition":fraction.clamp(0.,1.)});
        }
        json!({"kind":"page","pageIndex":self.page.max(0),"pageCount":self.count.max(0)})
    }

    fn project<'a>(&self,record:&'a Value,kind:&'a str,stamp:&'a str)->ReadingRecord<'a> {
        let locator=&record["locator"];
        let total=locator["pageCount"].as_i64().unwrap_or(self.count).max(0);
        let fraction=locator["normalizedPosition"].as_f64().unwrap_or_default();
        let page=locator["pageIndex"].as_i64().unwrap_or_else(||(fraction*(total-1).max(0) as f64).round() as i64);
        let last_read=record["lastReadAt"].as_str().unwrap_or_else(||string(record,"updatedAt"));
        ReadingRecord{kind,locator,page,total,scroll:100.*fraction,
            position:locator["positionSeconds"].as_f64().unwrap_or_default(),
            duration:locator["durationSeconds"].as_f64().unwrap_or(self.duration),status:string(record,"readStatus"),
            last_read,timestamp:stamp,retain:false,was_complete:self.status=="completed"}
    }

    pub fn local(&self,item:&Value,applied:&Value,server:&str)->Option<Value> {
        if self.revision<=0 || self.deleted{return None;}
        if let Some(base)=item.get("localReadingBaseline"){
            let signature=json!([self.page,decimal(self.scroll),decimal(self.seconds),self.status]).to_string();
            if self.revision<=base["revision"].as_i64().unwrap_or_default() || base["signature"]==signature{return None;}
        }
        if let Some(record)=applied.get("record") {
            let prev=self.project(record,"","");
            if self.page==prev.page && self.seconds==prev.position && self.status==prev.status &&
                (self.scroll-prev.scroll).abs()<0.00001{return None;}
        }
        Some(json!({"itemId":item["itemId"],"contentHash":item["contentHash"],"deviceId":server,
            "revision":self.revision,"updatedAt":iso(millis(&self.stamp)?),"lastReadAt":millis(&self.last).map(iso),
            "readStatus":self.status,"locator":self.locator()}))
    }

    pub fn apply(&self,db:&Connection,item:&Value,record:&Value)->Result<i64> {
        validate(&record["locator"])?;
        guard!(matches!(string(record,"readStatus"),"reading"|"unread"|"completed"),400,"invalid_reading_record");
        let stamp=iso(now());
        let value=self.project(record,string(item,"format"),&stamp);
        save_record(db,&self.key,value)?;
        Ok(self.revision+1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_supported_locator_fields_leave_the_pc() {
        for v in [json!({"kind":"normalized","normalizedPosition":1.01}),json!({"kind":"page"}),
            json!({"kind":"audio-time","positionSeconds":-1}),json!({"kind":"text-offset","sourceOffset":2.4}),
            json!({"kind":"epub-text","nativeAnchor":[4,6]}),json!({"kind":"page","pageIndex":1,"src":"test"})]{
            assert!(validate(&v).is_err());
        }
        for v in [json!({"kind":"normalized","normalizedPosition":1}),json!({"kind":"page","pageIndex":0,"pageCount":1}),
            json!({"kind":"audio-time","positionSeconds":1.5}),json!({"kind":"text-offset","sourceOffset":12}),
            json!({"kind":"epub-text","sourceOffset":32,"sectionHref":"c2.html"})]{
            validate(&v).unwrap();
        }
    }
}

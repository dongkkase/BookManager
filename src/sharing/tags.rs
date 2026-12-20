//! Remote filters use the same field splitting and normalization as the
//! library. Only books inside the requested scope contribute to the result.
use super::{Session,catalog::{self,Entry},opds,scope::Scope,wire::*};
use crate::find::tags::values;
use anyhow::{Context,Result,ensure};
use rusqlite::Connection;
use serde_json::{Value,json as value};
use std::{collections::{HashMap,HashSet},path::Path};
use unicode_normalization::UnicodeNormalization;

const KEYS:[&str;6]=["genres","tags","publishers","authors","characters","years"];
type Index=[HashSet<String>;6];
type Counts=[HashMap<String,(String,u32)>;6];

fn key(s:&str)->String {s.trim().nfkc().collect::<String>().to_lowercase()}

#[derive(Default)]
pub(super) struct Filter {
    criteria:Index,
    any:bool,
}

fn valid(s:&str)->bool {!s.trim().is_empty() && s.encode_utf16().count()<=256 && !s.chars().any(char::is_control)}

impl Filter {
    pub fn parse(value:&Value)->Option<Self> {
        if value.is_null() {return Some(Self::default());}
        if value.as_object()?.keys().any(|k|k!="match" && !KEYS.contains(&k.as_str())) {return None;}
        let any=match value["match"].as_str()? {"all"=>false,"any"=>true,_=>return None};
        let mut criteria=Index::default();
        for (i,k) in KEYS.iter().enumerate() {
            if i>1 && value.get(k).is_none() {continue;}
            let items=value[k].as_array()?;
            if items.len()>50 {return None;}
            for item in items {
                let raw=item.as_str()?;
                if !valid(raw) || (i==5 && (raw.len()!=4 || raw.starts_with('0') || !raw.bytes().all(|b|b.is_ascii_digit()))) {return None;}
                criteria[i].insert(key(raw));
            }
        }
        criteria.iter().any(|s|!s.is_empty()).then_some(Self{criteria,any})
    }

    fn matches(&self,labels:&Index)->bool {
        if self.any {return self.criteria.iter().zip(labels).any(|(c,v)|!c.is_disjoint(v));}
        self.criteria.iter().any(|c|!c.is_empty()) && self.criteria.iter().zip(labels).all(|(c,v)|c.is_subset(v))
    }
}

fn add(counts:&mut Counts,values_by_field:&mut Index,row:&rusqlite::Row<'_>)->Result<()> {
    for (i,category,field) in [(0,0,"genre"),(1,1,"tags"),(2,3,"publisher"),(3,4,"writer"),(3,5,"penciller"),
        (3,6,"inker"),(3,7,"colorist"),(4,13,"characters"),(5,14,"publish_date")] {
        let raw=catalog::field(row,field);
        for label in values(category,&raw).filter(|s|valid(s)) {
            let normalized=key(label);
            if values_by_field[i].insert(normalized.clone()) {
                counts[i].entry(normalized).or_insert_with(||(label.into(),0)).1+=1;
                ensure!(counts[i].len()<=10_000,"catalog_too_large");
            }
        }
    }
    Ok(())
}

pub(super) fn read(db:&Connection,scope:&Scope,dir:Option<&Path>,filter:&Filter)->Result<(Value,Vec<Entry>)> {
    let root=if let Some(dir)=dir {
        let (_,real,meta)=scope.path(dir)?;
        ensure!(meta.is_dir(),"directory_not_found");
        Some(real)
    }else{None};
    let mut counts=Counts::default();
    let mut total=0_usize;
    let mut matches=Vec::new();
    let mut query=db.prepare("SELECT path,genre,tags,publisher,writer,penciller,inker,colorist,characters,publish_date FROM files
        WHERE genre!='' OR tags!='' OR publisher!='' OR writer!='' OR penciller!='' OR inker!='' OR colorist!=''
        OR characters!='' OR publish_date!='' ORDER BY path")?;
    let mut rows=query.query([])?;
    while let Some(row)=rows.next()? {
        let raw=row.get_ref(0)?.as_str().context("invalid_path")?;
        let path=Path::new(raw);
        if catalog::book_type(path).is_none() || path.file_name().is_none_or(|n|n.to_string_lossy().starts_with('.')) {continue;}
        if !scope.project(path).is_ok_and(|(_,p)|root.as_ref().is_none_or(|r|p.starts_with(r))) {continue;}
        total+=1;
        ensure!(total<=100_000,"catalog_too_large");
        let mut labels=Index::default();
        add(&mut counts,&mut labels,row)?;
        if filter.matches(&labels) && let Ok(entry)=Entry::get(db,scope,path) && !entry.directory {
            ensure!(matches.len()<10_000,"catalog_too_large");
            matches.push(entry);
        }
    }
    matches.sort_by(|a,b|leaf::comic::natural(&a.path.to_string_lossy(),&b.path.to_string_lossy()));
    let mut data=value!({});
    for (k,counts) in KEYS.iter().zip(counts) {
        let mut items=counts.into_iter().collect::<Vec<_>>();
        items.sort_by(|a,b|a.0.cmp(&b.0));
        data[k]=Value::Array(items.into_iter().map(|(id,(label,count))|value!({"id":id,"label":label,"count":count})).collect());
    }
    Ok((data,matches))
}

pub(super) fn serve(service:&Session,req:&Query,q:&Params)->Reply {
    let error=|status:u16,msg:&str|json(status,value!({"error":msg}));
    if req.body().len()>65536 {return error(413,"catalog_too_large");}
    if !q.only(&["dir"]) || !header(req,"content-type").is_some_and(|h|h.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("application/json")) {
        return error(400,"invalid_tag_filter");
    }
    let Ok(body)=serde_json::from_slice::<Value>(req.body()) else {return error(400,"invalid_tag_filter");};
    if !body.as_object().is_some_and(|o|o.keys().all(|k|k=="filter")) {return error(400,"invalid_tag_filter");}
    let Some(filter)=Filter::parse(&body["filter"]) else{return error(400,"invalid_tag_filter");};
    let Ok(_lock)=service.searches.try_acquire() else{return error(429,"busy");};
    let Ok(db)=service.link.read() else{return error(503,"library_unavailable");};
    let dir=q.path("dir");
    if dir.is_some_and(|path|!service.scope.path(path).is_ok_and(|(_,_,m)|m.is_dir())) {return error(404,"directory_not_found");}
    match read(&db,&service.scope,dir,&filter) {
        Ok((mut result,entries))=>{
            let Ok(feed)=opds::search_results(&entries) else {return error(413,"catalog_too_large");};
            result["feed"]=Value::String(feed);
            json(200,result)
        }
        Err(e) if e.to_string()=="catalog_too_large"=>error(413,"catalog_too_large"),
        Err(_)=>error(500,"tag_search_failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_and_values_require_supported_names_and_counts() {
        for invalid in [value!({}),value!({"genres":[],"tags":[],"match":"all"}),
            value!({"genres":["hi"],"tags":[],"match":"other"}),value!({"genres":[],"tags":["a"],"match":"any","unknown":[]}),
            value!({"genres":[],"tags":[],"years":["01"],"match":"any"})] {
            assert!(Filter::parse(&invalid).is_none());
        }
        let mut data=value!({"genres":["단편"],"tags":["Ａ"],"match":"all"});
        let mut labels=Index::default();
        labels[1].insert("a".into());
        assert!(!Filter::parse(&data).unwrap().matches(&labels));
        data["match"]=value!("any");
        assert!(Filter::parse(&data).unwrap().matches(&labels));
    }
}

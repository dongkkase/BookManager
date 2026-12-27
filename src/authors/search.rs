use super::{key,store::{Profile,plain}};
use crate::net;
use anyhow::{Context,Result,ensure};
use serde_json::Value;
use std::{collections::HashSet,sync::atomic::{AtomicBool,Ordering}};
use url::Url;

mod knowledge;
mod catalogs;
mod pages;
mod naver;

pub const SOURCES:&[(&str,&str)]=&[
    ("all","전체 소스"),("wikidata","Wikidata"),("wikipedia","Wikipedia"),("openlibrary","Open Library"),
    ("google","Google"),("namuwiki","나무위키"),
    ("aladin","알라딘"),("kyobo","교보문고"),("cartoon","한국만화가협회"),("kmas","한국웹툰"),
    ("naver","네이버"),
];
const HOSTS:&[&str]=&["namu.wiki","www.google.com","www.wikidata.org","ko.wikipedia.org","ja.wikipedia.org","en.wikipedia.org",
    "commons.wikimedia.org","openlibrary.org","www.aladin.co.kr","store.kyobobook.co.kr","docs.google.com","www.kmas.or.kr"];
const PHOTOS:&[&str]=&["i.namu.wiki","namu.wiki","covers.openlibrary.org","upload.wikimedia.org","thumb.wikimedia.org",
    "image.aladin.co.kr","contents.kyobobook.co.kr","www.kmas.or.kr","kmas.or.kr"];

pub fn label(source:&str)->&'static str {
    SOURCES.iter().find_map(|(k,v)|(*k==source).then_some(*v)).unwrap_or("직접 입력")
}

pub fn reference(value:&str)->bool {
    net::allowed(value,HOSTS) || net::allowed(value,PHOTOS) ||
        net::allowed(value,&["www.cartoon.or.kr","namu.wiki","search.naver.com","www.google.com"])
}

pub fn web(source:&str,query:&str,photo:bool)->Option<String> {
    let (base,key)=match source {
        "namuwiki"=>("https://namu.wiki/Search?target=title","q"),
        "google" if photo=>("https://www.google.com/search?hl=ko&udm=2","q"),
        "google"=>("https://www.google.com/search?hl=ko","q"),
        "naver" if photo=>("https://search.naver.com/search.naver?where=image","query"),
        _=>return None,
    };
    Some(query_url(base,&[(key,query)]))
}

pub fn profile_reference(p:&Profile)->bool {
    reference(&p.source_url) || matches!(p.provider.as_str(),"google"|"naver")
        && crate::work::image_origin(&p.source_url).is_some()
}

fn preview_allowed(url:&str)->bool {
    if net::allowed(url,PHOTOS) {return true;}
    let Ok(parsed)=Url::parse(url) else {return false;};
    parsed.host_str().is_some_and(|host|[".gstatic.com",".googleusercontent.com",".naver.net",".pstatic.net"].iter()
        .any(|suffix|host.ends_with(suffix)) && net::allowed(url,&[host]))
}

pub fn photo(url:&str)->Result<Vec<u8>> {
    ensure!(preview_allowed(url),"허용된 사진 제공처가 아닙니다.");
    if net::allowed(url,PHOTOS) {net::get(url,PHOTOS,super::photo::MAX)}
    else {crate::work::image_bytes(url)}
}

fn query_url(base:&str,pairs:&[(&str,&str)])->String {
    let mut url=Url::parse(base).expect("provider URL");
    url.query_pairs_mut().extend_pairs(pairs);
    url.into()
}

fn text(value:&Value)->String {plain(value.as_str().unwrap_or_default(),1000)}

fn field_list(value:&Value)->Vec<String> {
    value.as_array().into_iter().flatten().take(32).map(text).filter(|v|!v.is_empty()).collect()
}

fn fetch(url:&str,cancel:&AtomicBool)->Result<String> {
    ensure!(!cancel.load(Ordering::Relaxed),"검색을 취소했습니다.");
    let data=net::get(url,HOSTS,5*1024*1024)?;
    if let Ok(body)=std::str::from_utf8(&data) {return Ok(body.to_owned());}
    let (body,_,error)=encoding_rs::EUC_KR.decode(&data);
    ensure!(!error,"응답의 문자 형식을 확인하지 못했습니다.");
    Ok(body.into_owned())
}

pub(super) fn open_library(data:&Value)->Result<Vec<Profile>> {
    let records=data["docs"].as_array().context("도서관 응답을 읽을 수 없습니다.")?;
    let mut found=vec![];
    for row in records.iter().take(16) {
        let k=text(&row["key"]);
        let id=k.trim_start_matches("/authors/");
        let Some(n)=id.strip_prefix("OL").and_then(|v|v.strip_suffix('A')) else {continue;};
        let name=text(&row["name"]);
        if name.is_empty() || n.is_empty() || n.len()>15 || !n.bytes().all(|c|c.is_ascii_digit()) {continue;}
        let work=text(&row["top_work"]);
        found.push(Profile {
            name,provider:"openlibrary".into(),id:id.to_owned(),alternate_names:field_list(&row["alternate_names"]),
            birth_date:text(&row["birth_date"]),death_date:text(&row["death_date"]),
            works:(!work.is_empty()).then_some(work.clone()).into_iter().collect(),top_work:work,
            photo_url:format!("https://covers.openlibrary.org/a/olid/{id}-M.jpg?default=false"),
            source_url:format!("https://openlibrary.org/authors/{id}"),..Default::default()
        });
    }
    Ok(found)
}

fn candidates(source:&str,query:&str,cancel:&AtomicBool)->Result<Vec<Profile>> {
    let request=|url:&str|fetch(url,cancel);
    match source {
        "openlibrary"=>{
            let url=query_url("https://openlibrary.org/search/authors.json",&[("q",query),("limit","16")]);
            open_library(&serde_json::from_str(&request(&url)?)?)
        }
        "wikipedia"|"wikidata"=>knowledge::profiles(source,query,request),
        _=>catalogs::profiles(source,query,request),
    }
}

#[derive(Default)]
pub struct Report {
    pub items:Vec<Profile>,
    pub failures:Vec<&'static str>,
    pub originals:std::collections::HashMap<String,String>,
    pub next:Option<usize>,
    pub missing_key:bool,
    pub query:String,
}

impl Report {
    fn missing_key()->Self {Self{missing_key:true,..Self::default()}}

    fn extend(&mut self,source:&str,result:Result<Vec<Profile>>) {
        match result {
            Ok(items)=>self.items.extend(items),
            Err(_)=>self.failures.push(label(source)),
        }
    }

    pub fn combine(&mut self,other:Self) {
        self.items.extend(other.items);
        self.originals.extend(other.originals);
        for source in other.failures {
            if !self.failures.contains(&source) {self.failures.push(source);}
        }
        self.next=other.next.or(self.next);
        self.missing_key|=other.missing_key;
    }

    fn finish(&mut self,query:&str,photos:bool) {
        let target=key(query);
        let mut seen=HashSet::new();
        self.query=query.to_owned();
        self.items.retain(|p| !p.name.is_empty() && profile_reference(p)
            && if photos {preview_allowed(&p.photo_url) && seen.insert(p.photo_url.clone())}
            else {seen.insert(format!("{}:{}",p.provider,p.id))});
        self.items.sort_by_key(|p|(!matches_name(p,&target),p.photo_url.is_empty()));
        self.items.truncate(if photos {200}else{80});
        if self.items.len()>=200 {self.next=None;}
        self.originals.retain(|k,_|self.items.iter().any(|p|p.photo_url==*k));
    }

    pub fn append_photos(&mut self,other:Self) {
        let query=self.query.clone();
        self.next=None;
        self.combine(other);
        self.finish(&query,true);
    }
}

fn selected(source:&str,photos:bool)->Vec<&'static str> {
    SOURCES.iter().map(|&(s,_)|s).filter(|&s|s!="all" && (photos || s!="naver") &&
        match source {
            "automatic"=>matches!(s,"wikidata"|"wikipedia"|"openlibrary"),
            "all"=>!photos || s!="google",
            _=>s==source,
        }).collect()
}

pub fn more(query:&str,start:usize,link:Option<&crate::shared::Shared>,cancel:&AtomicBool)->Result<Report> {
    let mut page=naver::photos(link,query,start,cancel)?;
    page.finish(query,true);
    Ok(page)
}

pub fn lookup(query:&str,source:&str,photos:bool,link:Option<&crate::shared::Shared>,cancel:&AtomicBool)->Report {
    let mut report=Report::default();
    for group in selected(source,photos).chunks(3) {
        if cancel.load(Ordering::Relaxed) {break;}
        std::thread::scope(|scope|{
            let workers=group.iter().map(|&s| (s,scope.spawn(move ||match s {
                "google"|"namuwiki"=>pages::search(s,query,photos,cancel),
                "naver"=>naver::photos(link,query,1,cancel),
                _=>{
                    let mut out=Report::default();
                    out.extend(s,candidates(s,query,cancel));
                    Ok(out)
                }
            }))).collect::<Vec<_>>();
            for (s,worker) in workers {
                match worker.join() {
                    Ok(Ok(batch))=>report.combine(batch),
                    _=>report.failures.push(label(s)),
                }
            }
        });
    }
    report.finish(query,photos);
    report
}

fn matches_name(p:&Profile,target:&str)->bool {
    key(&p.name)==target || p.alternate_names.iter().any(|n|key(n)==target)
}

pub fn automatic(report:&Report,name:&str,books:&HashSet<String>)->Option<Profile> {
    let target=key(name);
    let mut matching:Vec<_>=report.items.iter().filter(|p| matches_name(p,&target)
        && (p.provider=="openlibrary" || matches!(p.provider.as_str(),"wikidata"|"wikipedia") && p.verified==Some(true))).collect();
    let known=|p:&&Profile|p.works.iter().chain(std::iter::once(&p.top_work)).any(|w|!w.is_empty() && books.contains(&key(w)));
    if matching.iter().any(known) {matching.retain(known);}
    matching.sort_by_key(|p|(p.photo_url.is_empty(),match p.provider.as_str() {"wikidata"=>0,"wikipedia"=>1,_=>2}));
    let preferred=*matching.first()?;
    let multiple=matching.iter().any(|p| if preferred.provider=="openlibrary" {
        p.provider=="openlibrary" && p.id!=preferred.id
    } else {p.provider!="openlibrary" && p.entity_id!=preferred.entity_id});
    (!multiple).then(||preferred.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ambiguous_names_are_rejected_and_partial_results_are_usable() {
        let mut report=Report::default();
        let rows=json!({"docs":[{"name":"Lee","key":"/authors/OL1A","top_work":"First"},
            {"name":"Lee","key":"OL2A","top_work":"Second"},{"name":"Lee","key":"../unsafe"}]});
        report.extend("wikidata",Err(anyhow::anyhow!("offline")));
        report.extend("openlibrary",open_library(&rows));
        report.finish("lee",false);
        assert_eq!(report.failures,["Wikidata"]);
        assert_eq!(report.items.len(),2);
        assert!(automatic(&report,"lee",&HashSet::new()).is_none());
        assert_eq!(automatic(&report,"LEE",&HashSet::from(["second".into()])).unwrap().id,"OL2A");
        assert!(web("google","a & b",true).unwrap().contains("udm=2&q=a+%26+b"));
        assert!(web("naver","A",false).is_none());
        assert!(photo("https://example.com/image.jpg").is_err());
    }
}

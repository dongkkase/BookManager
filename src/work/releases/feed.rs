//! Public releases use a fixed repository endpoint. The private profile can
//! provide a last successful reading copy, never an install authorization.
use super::markup::{self,Article};
use crate::{profile,reader};
use chrono::{DateTime,NaiveDate};
use serde_json::Value;
use std::{collections::HashSet,fs,path::Path,time::{Duration,Instant}};

const ENDPOINT:&str="https://api.github.com/repos/dongkkase/BookManager/releases?per_page=10";
pub(super) const ROOT:&str="https://github.com/dongkkase/BookManager/releases";
const PAGE:&str="releases.json";
const READ:&str="releases-seen.json";
const LEGACY:&str="bookmanager:release-notes-seen:v1";
const MAX:u64=4<<20;
const WEEK:i64=7*24*60*60*1000;
const FOCUS:Duration=Duration::from_secs(5*60);
const INTERVAL:Duration=Duration::from_secs(30*60);

#[derive(Debug)]
pub(super) struct Note {
    pub id:String,
    pub name:String,
    pub tag:String,
    pub published:Option<i64>,
    pub date:String,
    pub source:Option<String>,
    pub preview:bool,
    pub article:Article,
    pub offer:Option<super::update::Offer>,
}

impl Note {
    pub fn key(&self)->Option<String>{Some(format!("{}:{}",self.id,self.published?))}
    pub fn title(&self)->&str {if self.tag.is_empty(){&self.name}else{&self.tag}}
}

fn date(text:&str)->Option<i64>{
    if let Ok(date)=DateTime::parse_from_rfc3339(text) {return Some(date.timestamp_millis());}
    Some(NaiveDate::parse_from_str(text,"%Y-%m-%d").ok()?.and_hms_opt(0,0,0)?.and_utc().timestamp_millis())
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Problem {Offline,Limit,Invalid,Restricted}

impl Problem {
    pub fn message(self)->&'static str {
        match self {
            Self::Offline=>"업데이트 목록을 가져오지 못했습니다. 네트워크 연결을 확인하세요.",
            Self::Limit=>"GitHub의 요청 한도에 도달했습니다. 잠시 후 다시 시도하세요.",
            Self::Invalid=>"업데이트 응답을 읽지 못했습니다. 잠시 후 다시 시도하세요.",
            Self::Restricted=>"이 실행 환경에서는 자동으로 업데이트를 조회하지 않습니다.",
        }
    }
}

pub(super) type Page=Result<Vec<Note>,Problem>;

pub(super) fn parse(bytes:&[u8])->Page{
    if bytes.len() as u64>MAX{return Err(Problem::Invalid);}
    let json:Value=serde_json::from_slice(bytes).map_err(|_|Problem::Invalid)?;
    if json.get("error").is_some_and(|e|!e.is_null() && e.as_str()!=Some("")){return Err(Problem::Invalid);}
    let rows=json.as_array().or_else(||json.get("releases")?.as_array()).ok_or(Problem::Invalid)?;
    let mut keys=HashSet::new();
    let mut notes=Vec::new();
    for (i,row) in rows.iter().take(10).enumerate() {
        if !row.is_object(){return Err(Problem::Invalid);}
        if row["draft"].as_bool()==Some(true){continue;}
        let string=|fields:&[&str]|->&str {
            fields.iter().find_map(|field|row[*field].as_str().filter(|v|!v.trim().is_empty())).unwrap_or("")
        };
        let tag=string(&["tag_name","tag"]);
        let name=string(&["name","tag_name","tag"]);
        let name=if name.is_empty() {"Release"}else{name};
        let raw=string(&["published_at","publishedAt","date"]);
        let published=date(raw);
        let id=row["id"].as_u64().map(|v|v.to_string()).unwrap_or_else(||string(&["id","tag_name","tag","name"]).to_owned());
        let id=if id.is_empty(){format!("release-{i}")}else{id.chars().take(150).collect()};
        if !keys.insert((id.clone(),published)){continue;}
        let source=markup::web(string(&["html_url","url"])).filter(|u|{
            u.scheme()=="https" && u.host_str()==Some("github.com") &&
                (u.path()=="/dongkkase/BookManager/releases" || u.path().starts_with("/dongkkase/BookManager/releases/"))
        }).map(String::from);
        let body=string(&["body"]);
        if body.len()>256*1024 {return Err(Problem::Invalid);}
        let offer=super::update::Offer::read(row,tag,name,&id);
        notes.push(Note{offer,id,name:name.chars().take(280).collect(),tag:tag.chars().take(100).collect(),
            date:if published.is_some(){raw.chars().take(10).collect()}else{String::new()},
            published,source,preview:row["prerelease"].as_bool()==Some(true),article:markup::parse(body)});
    }
    notes.sort_by_key(|n|std::cmp::Reverse(n.published));
    Ok(notes)
}

fn load(path:&Path,max:u64)->Option<Vec<u8>>{
    let attr=path.symlink_metadata().ok()?;
    if !attr.is_file() || attr.len()>max{return None;}
    fs::read(path).ok().filter(|data|data.len() as u64<=max)
}

fn strings(list:&Value)->Vec<String>{
    let Some(rows)=list.as_array() else{return vec![];};
    let mut seen=HashSet::new();
    let mut keys=rows.iter().rev().filter_map(Value::as_str)
        .filter(|s|!s.is_empty() && s.len()<=640 && !s.chars().any(char::is_control) && seen.insert(*s))
        .take(200).map(String::from).collect::<Vec<_>>();
    keys.reverse();
    keys
}

pub(super) fn restore(root:&Path,import:bool)->(Option<Vec<Note>>,Vec<String>) {
    let saved=load(&root.join(READ),160*1024).and_then(|data|serde_json::from_slice::<Value>(&data).ok());
    let keys=if let Some(value)=saved {strings(&value)}
        else if import && let Ok([legacy])=reader::legacy::named_preferences([LEGACY]) {strings(&legacy)}
        else {Vec::new()};
    let notes=load(&root.join(PAGE),MAX).and_then(|bytes|parse(&bytes).ok());
    (notes,keys)
}

pub(super) fn save_seen(root:&Path,keys:&[String])->bool{
    serde_json::to_vec(keys).ok().is_some_and(|body|profile::publish(&root.join(READ),&body).is_ok())
}

fn download()->Result<Vec<u8>,Problem>{
    let mut response=crate::net::agent().get(ENDPOINT)
        .header("Accept","application/vnd.github+json").call().map_err(|err|match err {
            ureq::Error::StatusCode(403|429)=>Problem::Limit,
            _=>Problem::Offline,
        })?;
    if !response.status().is_success(){return Err(Problem::Offline);}
    response.body_mut().with_config().limit(MAX).read_to_vec().map_err(|_|Problem::Invalid)
}

pub(super) fn fetch()->Page{
    let bytes=download()?;
    let notes=parse(&bytes)?;
    let _=profile::publish(&profile::root().join(PAGE),&bytes);
    Ok(notes)
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Request {Start,Timer,Focus,Manual}

#[derive(Default)]
pub(super) struct Feed {
    pub notes:Vec<Note>,
    pub ready:bool,
    pub cached:bool,
    pub error:Option<Problem>,
    pub busy:bool,
    pub unread:HashSet<String>,
    pub highlight:HashSet<String>,
    pub seen:Vec<String>,
    pub dirty:bool,
    recorded:bool,
    last:Option<Instant>,
    epoch:u64,
}

impl Feed {
    pub fn restore(&mut self,saved:(Option<Vec<Note>>,Vec<String>),now:i64) {
        if let Some(notes)=saved.0{
            self.notes=notes;
            self.ready=true;
            self.cached=true;
        }
        self.seen=saved.1;
        self.age(now);
    }

    pub fn begin(&mut self,reason:Request,now:Instant)->Option<u64>{
        if self.busy {return None;}
        if let Some(last)=self.last {
            let elapsed=now.saturating_duration_since(last);
            let min=match reason {Request::Focus=>FOCUS,Request::Timer=>INTERVAL,Request::Manual=>Duration::ZERO,Request::Start=>return None};
            if elapsed<min{return None;}
        }
        self.epoch=self.epoch.wrapping_add(1);
        self.last=Some(now);
        self.busy=true;
        Some(self.epoch)
    }

    #[cfg(feature="visual-checks")]
    pub fn manual_fixture(&mut self)->u64 {
        if self.busy {self.epoch}else{self.begin(Request::Manual,Instant::now()).unwrap()}
    }

    pub fn complete(&mut self,ticket:u64,result:Page,now:i64)->bool{
        if self.epoch!=ticket || !self.busy{return false;}
        self.busy=false;
        match result{
            Ok(notes)=>{
                self.ready=true;
                self.notes=notes;
                self.cached=false;
                self.error=None;
            }
            Err(error)=>{
                self.error=Some(error);
                self.cached=self.ready;
            }
        }
        self.age(now);
        true
    }

    pub fn age(&mut self,now:i64) {
        self.recorded=false;
        self.unread=self.notes.iter().filter(|n|n.published.is_some_and(|t|t<=now && t>=now.saturating_sub(WEEK)))
            .filter_map(Note::key).filter(|key|!self.seen.contains(key)).collect();
    }

    pub fn viewed(&mut self,tab:bool,active:bool,visible:bool,now:i64) {
        if !tab {self.highlight.clear();return;}
        if !active || !visible || !self.ready || self.recorded {return;}
        self.recorded=true;
        self.highlight.extend(self.unread.drain());
        for key in self.notes.iter().filter(|n|n.published.is_some_and(|t|t<=now)).filter_map(Note::key){
            if !self.seen.contains(&key){self.seen.push(key);self.dirty=true;}
        }
        if self.seen.len()>200 {self.seen.drain(..self.seen.len()-200);}
    }
}

#[cfg(test)]
mod tests;

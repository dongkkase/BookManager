//! Native metadata catalogue search. Search, individual details, image
//! downloads and optional AI requests are separate user operations.
use crate::publication::{info::Fields,metadata::{get,Media,Key}};
use anyhow::{Result,ensure,Context};
use serde_json::{Value,json};
use std::{collections::HashSet,sync::atomic::{AtomicBool,Ordering}};

mod policy;
pub mod ai;
mod rank;
mod settings;
mod draft;
pub(crate) use draft::Draft;
mod guides;
pub use guides::NAVER_PHOTO;
mod http;
mod service;
mod catalog;
mod audio;
mod web;
pub(crate) use web::search_url;
mod korea;
mod comics;
mod common;
#[cfg(test)]
mod tests;

pub use policy::{Provider,Policy,Access,TYPES,type_key,type_name,FILTER_NAMES,FILTER_LABELS,PROVIDER_KEYS,PROVIDER_OPTIONS,ALL};
pub use service::{Batch,search,detail,clear,purge,thumbnail};
pub use rank::query_title;
use http::Client;
use common::*;
use policy::normalized;
pub use policy::{append_exclusions,split_tags};
pub use settings::{Changes,API_FIELDS};

#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub struct Hit {
    pub provider:Provider,
    pub id:String,
    pub title:String,
    pub aliases:Vec<String>,
    #[serde(deserialize_with = "service::decode_fields")]
    pub fields:Fields,
    pub covers:Vec<String>,
    pub link:String,
    pub score:String,
    pub issue:String,
    pub credits:bool,
}

impl Hit {
    pub fn new(provider:Provider,title:&str)->Self {
        let title=plain(title,2048);
        Self{provider,id:String::new(),title:title.clone(),aliases:Vec::new(),
            fields:Fields::from([("title",title)]),covers:Vec::new(),link:String::new(),score:String::new(),
            issue:String::new(),credits:false}
    }

    fn put(&mut self,key:Key,value:&str) {
        let value=plain(value,if key=="summary" {65536} else {4096});
        if !value.is_empty() {self.fields.insert(key,value);}
    }

    pub fn tags(&self)->Vec<String> {
        split_tags(&format!("{}, {}",get(&self.fields,"genre"),get(&self.fields,"tags")))
    }

    pub fn edits(&self,media:Media,term:&str,policy:&Policy,manual:bool)->Fields {
        rank::edits(self,media,term,policy,manual)
    }

    fn identity(&self)->(Provider,String) {
        let id=if !self.id.is_empty() {self.id.clone()}
            else if !self.link.is_empty() {self.link.clone()}
            else {format!("{}\n{}\n{}",self.title,get(&self.fields,"writer"),get(&self.fields,"publisher"))};
        (self.provider,id)
    }
}

#[derive(Clone,Default,serde::Serialize,serde::Deserialize)]
struct Page {
    items:Vec<Hit>,
    next:bool,
}

impl Page {
    fn new(items:Vec<Hit>,has_next:Option<bool>)->Self {
        let next=has_next.unwrap_or(items.len()>=20);
        Self{items,next}
    }
}

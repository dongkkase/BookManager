use super::{LIMIT,volume::clean};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

pub const RECORD: &str = "bookmanager.dashboard.dailyRecommendation";
pub const PREFERENCES: &str = "bookmanager.dashboard.recommendationPreferences";
pub const TYPES: [&str;5] = ["epub","pdf","text","comic","audio"];
pub const LABELS: [&str;5] = ["EPUB","PDF","텍스트","만화","오디오북"];

pub fn normalized(s: &str) -> String { clean(s).to_lowercase() }

pub fn path_key(s: &str) -> String {
    let value=s.nfc().collect::<String>().replace('\\',"/");
    let value=value.trim_end_matches('/');
    if cfg!(windows) {value.to_lowercase()} else {value.to_owned()}
}

pub fn reading_key(s: &str) -> String {
    if cfg!(target_os="macos") {s.nfc().collect()} else {s.to_owned()}
}

#[derive(Clone,Default,Serialize,Deserialize,PartialEq,Eq,Debug)]
#[serde(default)]
pub struct Exclusion {
    pub path: String,
    pub title: String,
    pub key: String,
}

#[derive(Clone,Default,Serialize,Deserialize,PartialEq,Eq,Debug)]
#[serde(default,rename_all="camelCase")]
pub struct Preferences {
    pub revision: String,
    pub libraries: Vec<String>,
    pub genres: Vec<String>,
    pub formats: Vec<String>,
    pub excluded_books: Vec<Exclusion>,
    pub excluded_series: Vec<Exclusion>,
}

fn values(list:&Value) -> impl Iterator<Item=&Value> {
    list.as_array().into_iter().flatten()
}

impl Preferences {
    fn read(v:&Value) -> Self {
        let strings=|key:&str,fold:bool| {
            let mut seen=HashSet::new();
            values(&v[key]).filter_map(Value::as_str).map(str::trim).filter(|s|!s.is_empty())
                .map(|s|if fold {normalized(s)} else {s.to_owned()}).filter(|s|seen.insert(s.clone())).collect()
        };
        let mut result=Self {
            revision:v["revision"].as_str().unwrap_or_default().chars().take(100).collect(),
            libraries:strings("libraries",false),
            genres:strings("genres",true),
            formats:strings("formats",false),
            ..Self::default()
        };
        result.formats.retain(|s| TYPES.contains(&s.as_str()));
        for item in values(&v["excludedBooks"]) {
            let Some(path)=item["path"].as_str().filter(|s|!s.is_empty()) else {continue};
            let fallback=path.rsplit(['/','\\']).next().unwrap_or(path);
            let title=clean(item["title"].as_str().filter(|s|!s.trim().is_empty()).unwrap_or(fallback)).into_owned();
            result.exclude_book(path.to_owned(),title);
        }
        for item in values(&v["excludedSeries"]) {
            let title=clean(item["title"].as_str().unwrap_or_default()).into_owned();
            let key=normalized(item["key"].as_str().filter(|s|!s.trim().is_empty()).unwrap_or(&title));
            if !key.is_empty() { result.exclude_series(key,title); }
        }
        result
    }

    pub fn exclude_book(&mut self,path:String,title:String) {
        let key=path_key(&path);
        let mut entry=Exclusion {path,title,key};
        if let Some(old)=self.excluded_books.iter_mut().find(|x|x.key==entry.key) {
            std::mem::swap(old,&mut entry);
        } else { self.excluded_books.push(entry); }
    }

    pub fn exclude_series(&mut self,key:String,title:String) {
        self.excluded_series.retain(|x|x.key!=key);
        self.excluded_series.push(Exclusion {
            path:String::new(),title:if title.is_empty() {key.clone()} else {title},key,
        });
    }

    pub fn key(&self) -> String {
        fn sorted(mut a:Vec<&str>)->Vec<&str> {
            a.sort_by(|a,b|a.encode_utf16().cmp(b.encode_utf16()));
            a
        }
        json!([
            sorted(self.libraries.iter().map(String::as_str).collect()),
            sorted(self.genres.iter().map(String::as_str).collect()),
            sorted(self.formats.iter().map(String::as_str).collect()),
            sorted(self.excluded_books.iter().map(|e|e.path.as_str()).collect()),
            sorted(self.excluded_series.iter().map(|e|e.key.as_str()).collect()),
            self.revision,
        ]).to_string()
    }

    pub fn active(&self) -> bool {
        !(self.libraries.is_empty() && self.genres.is_empty() && self.formats.is_empty()
            && self.excluded_books.is_empty() && self.excluded_series.is_empty())
    }
}

#[derive(Default,Debug,Clone,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="camelCase")]
pub struct Record {
    pub version: u8,
    pub day: String,
    pub path: String,
    pub previous_path: String,
    pub seed: u32,
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Default,Debug,Clone,Serialize,Deserialize,PartialEq,Eq)]
#[serde(default)]
pub struct Saved {
    pub preferences: Preferences,
    pub record: Option<Record>,
    pub custom: bool,
}

impl Saved {
    pub fn remap(&mut self,map:&crate::files::engine::Remap) {
        let rewrite=|v:&mut String| {
            if let Some(next)=map.find(std::path::Path::new(v)) {*v=next.to_string_lossy().into_owned();}
        };
        for folder in &mut self.preferences.libraries {rewrite(folder);}
        for book in &mut self.preferences.excluded_books {
            rewrite(&mut book.path);
            book.key=path_key(&book.path);
        }
        if let Some(record)=&mut self.record {
            rewrite(&mut record.path);
            rewrite(&mut record.previous_path);
            for path in &mut record.paths {rewrite(path);}
        }
    }

    pub fn imported(prefs:Value,record:Value) -> Self {
        let preferences=Preferences::read(&prefs);
        let current=record["preferencesKey"].as_str().filter(|s|!s.is_empty())
            .unwrap_or("[[],[],[],[],[],\"\"]")==preferences.key();
        let single=record.get("paths").is_none();
        let record=serde_json::from_value::<Record>(record).ok().and_then(|mut r|{
            if single && !r.path.is_empty() { r.paths.push(r.path.clone()); }
            let valid=current && r.version==1 && r.day.len()==10 && chrono::NaiveDate::parse_from_str(&r.day,"%Y-%m-%d").is_ok()
                && r.paths.len()<=LIMIT && r.paths.iter().all(|s|!s.is_empty())
                && r.paths.iter().collect::<HashSet<_>>().len()==r.paths.len()
                && if r.paths.is_empty() {r.path.is_empty()} else {r.paths.contains(&r.path)};
            valid.then_some(r)
        });
        Self {preferences,record,custom:false}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_single_book_dates_and_preference_changes() {
        let mut v=json!({"version":1,"day":"2024-02-29","path":"a","previousPath":"b","seed":4294967295u32});
        assert_eq!(Saved::imported(Value::Null,v.clone()).record.unwrap().paths,["a"]);
        for paths in [json!([]),json!(["b"]),json!(["a","a"]),json!([null]),json!(["a",""])] {
            v["paths"]=paths;
            assert!(Saved::imported(json!({}),v.clone()).record.is_none());
        }
        v["paths"]=json!(["a","c"]);
        let filters=json!({"libraries":["/b","/a","/b"],"genres":["SF","ＳＦ"],"formats":["pdf","test"],
            "excludedSeries":[{"title":"연작"}],"excludedBooks":[{"path":"/a/test"}],"revision":"v"});
        let saved=Saved::imported(filters.clone(),v.clone());
        assert!(saved.record.is_none());
        assert_eq!(saved.preferences.key(),r#"[["/a","/b"],["sf"],["pdf"],["/a/test"],["연작"],"v"]"#);
        v["preferencesKey"]=Value::String(saved.preferences.key());
        assert!(Saved::imported(filters,v).record.is_some());
    }
}

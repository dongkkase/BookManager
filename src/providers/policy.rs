use super::*;
use std::collections::{BTreeMap,BTreeSet};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Hash,Debug,serde::Serialize,serde::Deserialize)]
pub enum Provider {
    Library,Unified,Ridi,Munpia,Kmas,Yes24,Google,Anilist,MangaBaka,Vine,Goodreads,Hardcover,
    OpenLibrary,Itunes,Kobo,Lubimy,Ranobe,Amazon,Audible,AudNexus,Libro,
}

pub const ALL:[Provider;19]={
    use Provider::*;
    [Ridi,Munpia,Kmas,Yes24,Google,Anilist,MangaBaka,Vine,Goodreads,Hardcover,
        OpenLibrary,Itunes,Kobo,Lubimy,Ranobe,Amazon,Audible,AudNexus,Libro]
};

impl Provider {
    pub fn name(self)->Key {
        match self {
            Self::Library=>"내 서재",Self::Unified=>"통합검색",Self::Ridi=>"리디북스",Self::Munpia=>"문피아",
            Self::Kmas=>"한국웹툰",Self::Yes24=>"YES24",Self::Google=>"Google Books",Self::Anilist=>"Anilist",
            Self::MangaBaka=>"MangaBaka",Self::Vine=>"Vine",Self::Goodreads=>"Goodreads",Self::Hardcover=>"Hardcover",
            Self::OpenLibrary=>"Open Library",Self::Itunes=>"iTunes",Self::Kobo=>"Kobo",Self::Lubimy=>"LubimyCzytac",
            Self::Ranobe=>"RanobeDB",Self::Amazon=>"Amazon",Self::Audible=>"Audible",Self::AudNexus=>"AudNexus",
            Self::Libro=>"Libro.fm",
        }
    }

    // The legacy config stores "Anilist" and "Vine" even though their labels differ.
    pub fn display_name(self)->Key {
        match self {
            Self::Anilist=>"AniList",
            Self::Vine=>"Comic Vine",
            _=>self.name(),
        }
    }

    pub fn key(self)->Option<Key> {
        match self {
            Self::Yes24=>Some("yes24"),Self::Google=>Some("google"),
            Self::Vine=>Some("vine"),Self::Hardcover=>Some("hardcover"),_=>None,
        }
    }

    pub fn allows(self,media:Media)->bool {
        match self {
            Self::Kmas|Self::Anilist|Self::Vine=>media==Media::Comic,
            Self::MangaBaka=>media!=Media::Audio,
            Self::Amazon=>media!=Media::Comic,
            Self::Audible|Self::AudNexus|Self::Libro=>media==Media::Audio,
            _=>true,
        }
    }
}

pub const FILTER_LABELS:[(&str,&str);3]=[
    ("제목에 포함된 단어","예: 특별 세트 — 제목에 이 문구가 포함된 검색 결과를 숨깁니다."),
    ("결과의 장르·태그","예: 연재 — 등록한 장르·태그와 일치하는 항목이 있는 검색 결과를 숨깁니다."),
    ("적용하지 않을 장르·태그","등록한 장르·태그는 검색 결과를 편집기에 불러올 때 제외합니다."),
];

pub const TYPES:[Media;5]=[Media::Comic,Media::Book,Media::Text,Media::Pdf,Media::Audio];
pub const FILTER_NAMES:[Key;3]=["excludedTitleTerms","excludedResultTags","excludedTags"];
pub const PROVIDER_KEYS:[Key;5]=["itunes_country","itunes_cover_resolution","kobo_country","kobo_language","audible_region"];
pub const PROVIDER_OPTIONS:[&[Key];5]=[
    &["US","GB","CA","AU","NZ","KR","JP","DE","FR","IT","ES","NL","PT","BR","IN","MX"],
    &["high","standard"],
    &["us","ca","gb","au","nz","de","fr","it","es","nl","pt","br","jp"],
    &["en","fr","de","it","es","nl","pt","ja","all"],
    &["us","uk","de","fr","it","es","ca","au","jp","in"],
];

pub fn type_key(media:Media)->Key {
    match media {Media::Text=>"txt",Media::Book=>"epub",_=>media.kind()}
}

pub fn type_name(media:Media)->Key {
    match media {Media::Comic=>"만화",Media::Text=>"TXT",Media::Book=>"EPUB",Media::Pdf=>"PDF",Media::Audio=>"오디오북"}
}

pub fn normalized(v:&str)->String {v.trim().nfkc().collect::<String>().to_lowercase()}

pub fn split_tags(v:&str)->Vec<String> {
    let mut seen=BTreeSet::new();
    v.split([',',';','\n','，','、']).map(str::trim).filter(|s|!s.is_empty() && seen.insert(normalized(s)))
        .map(str::to_owned).collect()
}

#[derive(Clone,Default,PartialEq)]
pub struct Filters(pub [Vec<String>;3]);

// Only ASCII commas and newlines separate search terms. Punctuation in a
// title (including Japanese commas) and terms already stored as an array survive.
pub fn append_exclusions(terms: &mut Vec<String>, draft: &str) {
    let mut seen: BTreeSet<_> = terms.iter().map(|term| normalized(term)).collect();
    terms.extend(draft.split([',', '\n']).map(str::trim)
        .filter(|term| !term.is_empty() && seen.insert(normalized(term))).map(str::to_owned));
}

impl Filters {
    pub fn from_json(v:&Value)->Self {
        Self(FILTER_NAMES.map(|key|{
            if let Some(text) = v[key].as_str() {
                let mut terms = Vec::new();
                append_exclusions(&mut terms, text);
                return terms;
            }
            let mut seen=BTreeSet::new();
            v[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::trim)
                .filter(|v|!v.is_empty() && seen.insert(normalized(v))).map(str::to_owned).collect()
        }))
    }

    pub fn excluded(&self,slot:usize,tag:&str)->bool {
        let tag=normalized(tag);
        self.0[slot].iter().any(|v|normalized(v)==tag)
    }

    pub fn visible(&self,item:&Hit)->bool {
        let title=normalized(&item.title);
        let original=normalized(get(&item.fields,"title"));
        if self.0[0].iter().any(|v|{
            let term=normalized(v);
            title.contains(&term) || original.contains(&term)
        }) {return false;}
        !item.tags().iter().any(|v|self.excluded(1,v))
    }

    pub fn toggle(&mut self,i:usize,text:&str) {
        let key=normalized(text);
        if key.is_empty() {return;}
        if let Some(j)=self.0[i].iter().position(|v|normalized(v)==key) {self.0[i].remove(j);}
        else {self.0[i].push(text.trim().to_owned());}
    }

    pub fn clean_tags(&self,source:&str,rules:&BTreeMap<String,String>)->String {
        let mut values=Vec::new();
        let mut seen=BTreeSet::new();
        for tag in split_tags(source) {
            let id=normalized(&tag);
            if self.excluded(2,&tag) {continue;}
            let after=rules.get(&id).unwrap_or(&tag);
            for v in split_tags(after) {
                if seen.insert(normalized(&v)) && !self.excluded(2,&v) {values.push(v);}
            }
        }
        values.join(", ")
    }
}

#[derive(Clone,PartialEq)]
pub struct Policy {
    pub disabled:BTreeSet<Provider>,
    pub configured:BTreeSet<Provider>,
    pub preferences:BTreeMap<Key,Provider>,
    pub filters:BTreeMap<Key,Filters>,
    pub rules:BTreeMap<String,String>,
    pub options:[String;5],
    pub ai:Key,
    pub ai_ready:bool,
    pub tag_rules:String,
    pub models:[String;2],
    pub keys_present:BTreeSet<Key>,
    pub(super) keys_version:[u8;32],
}

impl Default for Policy {
    fn default()->Self {Self::read(&Value::Null)}
}

fn stored_key(keys:&Value,k:Key)->&str {
    let alias=if keys["ai_provider"]=="OpenAI" {"ai_openai_key"} else {"ai_gemini_key"};
    let legacy=k==alias && keys.get("ai_gemini_key").is_none() && keys.get("ai_openai_key").is_none();
    keys[if legacy {"ai_key"} else {k}].as_str().unwrap_or_default().trim()
}

fn secret(keys:&Value,k:Key)->&str {
    let token = stored_key(keys, k);
    if k=="hardcover" && token.split_whitespace().next().is_some_and(|s|s.eq_ignore_ascii_case("Bearer")) {
        token[6..].trim()
    } else {token}
}

impl Policy {
    // The protected settings fields show exactly what was saved, including
    // an optional Bearer prefix. Only requests strip that prefix.
    pub(crate) fn editor_keys(value: &Value) -> [String; API_FIELDS.len()] {
        API_FIELDS.map(|(key, _)| stored_key(&value["api_keys"], key).to_owned())
    }

    pub fn read(v:&Value)->Self {
        let keys=&v["api_keys"];
        let mut rules=BTreeMap::new();
        for line in keys["tag_rules"].as_str().unwrap_or_default().lines() {
            if let Some((list,value))=line.split_once("->") {
                for k in split_tags(list) {rules.insert(normalized(&k),value.trim().into());}
            }
        }
        let ai=if keys["ai_provider"]=="OpenAI" {"OpenAI"} else {"Gemini"};
        let mut result=Self{
            disabled:ALL.into_iter().filter(|s|v["metadata_api_enabled"][s.name()]==false).collect(),
            configured:ALL.into_iter().filter(|s|s.key().is_none_or(|k|!secret(keys,k).is_empty())).collect(),
            preferences:BTreeMap::new(),
            filters:TYPES.map(|m|{
                let key=type_key(m);
                (key,Filters::from_json(&v["metadata_search_settings"][key]))
            }).into(),
            rules,
            options:std::array::from_fn(|i|{
                let raw=v["metadata_providers"][PROVIDER_KEYS[i]].as_str().unwrap_or_default().trim();
                if i==0 && raw.len()==2 && raw.bytes().all(|c|c.is_ascii_alphabetic()) {return raw.to_ascii_uppercase();}
                PROVIDER_OPTIONS[i].iter().copied().find(|opt|raw.eq_ignore_ascii_case(opt))
                    .unwrap_or(PROVIDER_OPTIONS[i][0]).to_string()
            }),
            ai,ai_ready:!secret(keys,if ai=="OpenAI" {"ai_openai_key"} else {"ai_gemini_key"}).is_empty(),
            tag_rules:keys["tag_rules"].as_str().unwrap_or_default().to_string(),
            models:["ai_gemini_model","ai_openai_model"].map(|k|secret(keys,k).to_owned()),
            keys_present:API_FIELDS.iter().map(|a|a.0).filter(|&k|!secret(keys,k).is_empty()).collect(),
            keys_version:super::settings::revision(keys),
        };
        for media in TYPES {
            let key=format!("preferred_meta_api_{}",media.kind());
            let old=v[&key].as_str().filter(|t|!t.is_empty())
                .or_else(||if media==Media::Audio {v["preferred_meta_api_book"].as_str()} else {None})
                .or_else(||v["last_meta_api"].as_str()).unwrap_or_default();
            let source=result.list(media).into_iter().find(|s|s.name()==old)
                .or_else(||result.usable(media).into_iter().next()).unwrap_or(Provider::Unified);
            result.preferences.insert(media.kind(),source);
        }
        result
    }

    pub fn list(&self,media:Media)->Vec<Provider> {
        let mut sources=vec![Provider::Unified];
        let mut list=ALL.into_iter().filter(|s|!self.disabled.contains(s) && s.allows(media)).collect::<Vec<_>>();
        if media!=Media::Comic && let Some(i)=list.iter().position(|s|*s==Provider::Amazon) {
            let after=list.iter().position(|s|matches!(s,Provider::MangaBaka|Provider::Goodreads)).unwrap_or(i);
            if after<i {let item=list.remove(i);list.insert(after,item);}
        }
        sources.extend(list);
        sources
    }

    pub fn usable(&self,media:Media)->Vec<Provider> {
        self.list(media).into_iter().filter(|s|self.configured.contains(s)).collect()
    }

    pub fn targets(&self,media:Media,source:Provider)->Result<Vec<Provider>> {
        ensure!(source!=Provider::Library,"서재 검색은 별도 경로를 사용합니다.");
        ensure!(source.allows(media) && !self.disabled.contains(&source),"이 자료 유형에서 사용할 수 없는 검색원입니다.");
        if source==Provider::Unified {
            let usable=self.usable(media);
            ensure!(!usable.is_empty(),"사용 가능한 검색원이 없습니다. 설정에서 검색원과 인증 정보를 확인하세요.");
            return Ok(usable);
        }
        ensure!(self.configured.contains(&source),"{}에 필요한 API 키를 설정하세요.",source.name());
        Ok(vec![source])
    }

    pub fn filter(&self,media:Media)->&Filters {&self.filters[type_key(media)]}
}

// Only construct this in the worker. Never serialize, log or include tokens
// in the public settings model, saved search history, or cache identifiers.
pub struct Access {
    pub policy:Policy,
    pub(crate) scope:[u8;32],
    keys:BTreeMap<Key,String>,
}

impl Access {
    pub fn read(value:&Value)->Self {
        let keys=&value["api_keys"];
        let mut values=BTreeMap::new();
        for k in ALL.into_iter().filter_map(Provider::key)
            .chain(["ai_openai_key","ai_gemini_key","ai_openai_model","ai_gemini_model","ai_model","naver_client_id","naver_client_secret"]) {
            values.insert(k,secret(keys,k).to_owned());
        }
        Self{policy:Policy::read(value),scope:[0;32],keys:values}
    }

    pub fn get(&self,k:Key)->&str {self.keys.get(k).map(String::as_str).unwrap_or("")}
}

#[cfg(test)]
mod tests {
    use super::*;
    use Provider::*;

    #[test]
    fn sources_follow_the_existing_format_order_and_explicit_disabled_flags() {
        let p=Policy::read(&json!({"metadata_api_enabled":{"리디북스":false},
            "api_keys":{"hardcover":"Bearer  "},"preferred_meta_api_book":"알라딘","preferred_meta_api_audio":"Vine"}));
        assert_eq!(p.list(Media::Comic).len(),15);
        assert_eq!(p.list(Media::Text).len(),13);
        assert_eq!(p.list(Media::Audio).len(),15);
        assert!(!p.usable(Media::Book).contains(&Hardcover));
        assert_eq!(p.preferences["audio"],Munpia);
        assert_eq!(p.preferences["book"],Munpia);
        assert!(p.targets(Media::Pdf,Yes24).is_err());
        assert!(p.targets(Media::Comic,Ridi).is_err());
        assert!(p.targets(Media::Audio,MangaBaka).is_err());
        assert!(p.targets(Media::Comic,Amazon).is_err());
        let a=Access::read(&json!({"api_keys":{"hardcover":"Bearer token"}}));
        assert_eq!(a.get("hardcover"),"token");
        assert_eq!(a.policy.list(Media::Book)[5],Amazon);
    }

    #[test]
    fn exclusions_accept_legacy_strings_and_retain_punctuation_in_existing_terms() {
        let mut f = Filters::from_json(&json!({
            "excludedTitleTerms": " 完結、続編, SＦ;雑誌\r\nsf;雑誌 , , 完結、続編 ",
            "excludedResultTags": ["Love, Death", "ＳＦ", "sf", 1, null],
        }));
        assert_eq!(f.0[0], ["完結、続編", "SＦ;雑誌"]);
        append_exclusions(&mut f.0[1], "Ｓf, 외전，완결\n SF \n외전，완결");
        assert_eq!(f.0[1], ["Love, Death", "ＳＦ", "외전，완결"]);
        assert!(f.0[2].is_empty());
    }

    #[test]
    fn hidden_results_and_omitted_tags_are_independent_and_format_specific() {
        let p=Policy::read(&json!({"metadata_search_settings":{"txt":{"excludedResultTags":["종료"],
            "excludedTitleTerms":["연재"],"excludedTags":["액션","추리"]}},"api_keys":{"tag_rules":"action -> 액션\n추리 -> 미스터리"}}));
        let mut hit=Hit::new(Google,"꽃");
        hit.put("genre","종료일");
        hit.put("tags","Action, 추리, 모험");
        let f=p.filter(Media::Text);
        assert!(f.visible(&hit));
        assert_eq!(f.clean_tags(get(&hit.fields,"tags"),&p.rules),"모험");
        hit.put("genre","종료");
        assert!(!f.visible(&hit));
        assert!(p.filter(Media::Book).visible(&hit));
    }
}

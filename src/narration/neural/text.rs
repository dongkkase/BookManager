use super::{Part,Settings,Quotes};
use regex::Regex;
use serde::{Serialize,Deserialize};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const LANGUAGES:[&str;31]=[
    "en","ko","ja","ar","bg","cs","da","de","el","es","et","fi","fr","hi","hr","hu",
    "id","it","lt","lv","nl","pl","pt","ro","ru","sk","sl","sv","tr","uk","vi",
];

pub fn language(text:&str,fallback:&str)->&'static str {
    if text.chars().any(|c|matches!(c,'가'..='힣'|'ᄀ'..='ᇿ')) {return "ko";}
    if text.chars().any(|c|matches!(c,'\u{3040}'..='\u{30ff}')) {return "ja";}
    let fallback=LANGUAGES.iter().copied().find(|s|*s==fallback).unwrap_or("en");
    if matches!(fallback,"ko"|"ja") && text.contains(|c:char|c.is_ascii_alphabetic()) {"en"} else {fallback}
}

pub(super) fn prepare(text:&str,lang:&str)->String {
    static EXTRA:LazyLock<Regex>=LazyLock::new(||Regex::new(r" ([,.!?;:'])").unwrap());
    let mut clean=String::with_capacity(text.len());
    for c in text.nfkd() {
        match c {
            '\u{1f1e6}'..='\u{1f1ff}'|'\u{1f300}'..='\u{1faff}'|'\u{2600}'..='\u{27bf}'|'©'|'\\'=>(),
            '–'|'‑'|'—'=>clean.push('-'),
            '_'|'['|']'|'|'|'/'|'#'|'→'|'←'=>clean.push(' '),
            '“'|'”'=>clean.push('"'),
            '‘'|'’'|'´'|'\x60'=>clean.push('\''),
            '@'=>clean.push_str(" at "),
            _=>clean.push(c),
        }
    }
    let expanded=clean.replace("e.g.,","for example, ").replace("i.e.,","that is, ");
    let mut result=format!("<{lang}>");
    let mut space=false;
    for c in EXTRA.replace_all(&expanded,"$1").trim().chars() {
        if c.is_whitespace() {space=true;continue;}
        if space {result.push(' ');space=false;}
        if !matches!(c,'"'|'\'') || !result.ends_with(c) {result.push(c);}
    }
    if !result.ends_with(|c|".!?;:,'\")]}…。」』】〉》›»".contains(c)) {result.push('.');}
    result.push_str(&format!("</{lang}>"));
    result
}

fn pieces(text:&str,limit:usize)->Vec<String> {
    static PARAS:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\n\s*\n+").unwrap());
    static END:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[.!?。！？]\s+").unwrap());
    let mut chunks=vec![];
    for p in PARAS.split(text.trim()) {
        let mut current=String::new();
        let mut from=0;
        for n in END.find_iter(p).map(|m|m.end()).chain(std::iter::once(p.len())) {
            let mut s=p[from..n].trim();
            from=n;
            if s.is_empty() {continue;}
            let size=s.encode_utf16().count();
            if !current.is_empty() && current.encode_utf16().count()+1+size>limit {
                chunks.push(std::mem::take(&mut current));
            }
            if size<=limit {
                if !current.is_empty() {current.push(' ');}
                current.push_str(s);
                continue;
            }
            while !s.is_empty() {
                let mut units=0;
                let mut cut=None;
                let mut end=0;
                for (i,c) in s.char_indices() {
                    if units+c.len_utf16()>limit {break;}
                    end=i+c.len_utf8();
                    if units>=limit*55/100 && (c.is_whitespace() || ",;:。！？.!?".contains(c)) {cut=Some(end);}
                    units+=c.len_utf16();
                }
                if end<s.len() {end=cut.unwrap_or(end);}
                chunks.push(s[..end].trim().to_owned());
                s=s[end..].trim_start();
            }
        }
        if !current.is_empty() {chunks.push(current);}
    }
    chunks
}

#[derive(Serialize,Deserialize,Debug)]
pub struct Request {
    pub part:Part,
    pub lang:String,
    pub steps:u8,
    pub trailing:f64,
}

impl Settings {
    pub fn requests(&self,text:&str,default_voice:&str,language_hint:&str,quotes:&mut Quotes)->Vec<Request> {
        let lang=language(text,language_hint);
        let limit=if matches!(lang,"ko"|"ja") {120} else {300};
        let plan=self.plan(text,default_voice,quotes);
        let mut requests=Vec::new();
        for (i,part) in plan.iter().enumerate() {
            let chunks=pieces(&part.text,limit);
            let count=chunks.len();
            for (n,text) in chunks.into_iter().enumerate() {
                let trailing=if n+1<count {part.pause}
                    else if i+1<plan.len() {part.pause_after.unwrap_or(part.pause)}
                    else {part.pause_after.unwrap_or_default()};
                requests.push(Request{part:Part{text,..part.clone()},lang:lang.into(),steps:self.total_step,trailing});
            }
        }
        requests
    }
}

impl Request {
    pub(super) fn valid(&self)->bool {
        let p=&self.part;
        (2..=12).contains(&self.steps) && LANGUAGES.contains(&self.lang.as_str()) && super::VOICES.contains(&p.voice.as_str())
            && !p.text.is_empty() && p.text.encode_utf16().count()<=300 && (0.5..=2.).contains(&p.speed)
            && (0.1..=1.).contains(&p.volume) && (0.0..=1.5).contains(&self.trailing)
            && p.max_seconds.is_none_or(|n|(0.5..=5.).contains(&n))
            && p.custom_style.as_ref().is_none_or(|c|[(&c.data.style_ttl,[1,50,256]),(&c.data.style_dp,[1,8,16])]
                .iter().all(|(t,d)|t.dims==*d && t.data.len()==d.iter().product::<usize>() && t.data.iter().all(|v|v.abs()<=1e4)))
    }
}

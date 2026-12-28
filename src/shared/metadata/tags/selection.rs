use super::*;
use regex::Regex;
use std::{collections::HashMap,sync::LazyLock};

pub(crate) const LABELS:[Key;2]=["genre","tags"];
pub(crate) const NUMBERS:[Key;3]=["volume","number","volume_count"];

fn normalized(value:&str)->String {value.trim().nfkc().collect::<String>().to_lowercase()}

fn split(value:&str)->impl Iterator<Item=&str> {
    value.split([',','\n','\r']).map(str::trim).filter(|v|!v.is_empty())
}

pub(crate) fn merge(old:&str,added:&str)->String {
    let mut seen=HashSet::new();
    split(old).chain(split(added)).filter(|v|seen.insert(normalized(v)))
        .map(|v|v.nfc().collect::<String>()).collect::<Vec<_>>().join(", ")
}

pub(crate) fn remove(old:&str,selected:&HashSet<String>)->String {
    let mut changed=false;
    let keep=split(old).filter(|v|{
        let discard=selected.contains(&v.nfc().collect::<String>());
        changed|=discard;
        !discard
    }).collect::<Vec<_>>();
    if changed {keep.join(", ")} else {old.to_owned()}
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum Input {
    Remove([HashSet<String>;2]),
    Add{values:[String;2],auto:bool},
}

impl Input {
    pub fn checked(mut self)->Result<Self> {
        match &mut self {
            Self::Remove(keys)=>ensure!(keys.iter().any(|s|!s.is_empty()),"제거할 장르나 태그를 선택하세요."),
            Self::Add{values,auto}=>{
                for value in values.iter_mut() {
                    ensure!(value.encode_utf16().count()<=20_000 && !value.chars().any(|c|
                        c.is_control() && !matches!(c,'\t'|'\r'|'\n') || matches!(c,'\u{fffe}'|'\u{ffff}')),
                        "장르와 태그는 제어문자 없이 각각 20,000자까지 입력할 수 있습니다.");
                    *value=merge("",value);
                    ensure!(split(value).count()<=200,"장르와 태그는 각각 최대 200개입니다.");
                }
                ensure!(*auto || values.iter().any(|s|!s.is_empty()),"추가할 값을 입력하거나 자동 수정을 선택하세요.");
            }
        }
        Ok(self)
    }

    pub(super) fn edits(&self,fields:&Fields,mut numbers:Fields)->Fields {
        for (i,key) in LABELS.into_iter().enumerate() {
            let old=get(fields,key);
            let new=match self {
                Input::Remove(keys)=>remove(old,&keys[i]),
                Input::Add{values,..} if !values[i].is_empty()=>merge(old,&values[i]),
                _=>continue,
            };
            numbers.insert(key,new);
        }
        numbers.retain(|k,v|get(fields,k)!=v);
        numbers
    }
}

#[derive(Clone,Debug)]
pub(crate) struct Label {
    pub text:String,
    pub count:usize,
}

pub(super) fn summarize<'a>(books:impl Iterator<Item=&'a Fields>)->[Vec<Label>;2] {
    let mut counts=[HashMap::new(),HashMap::new()];
    for fields in books {
        for (i,key) in LABELS.into_iter().enumerate() {
            let mut seen=HashSet::new();
            for value in split(get(fields,key)) {
                let text=value.nfc().collect::<String>();
                if seen.insert(text.clone()) {*counts[i].entry(text).or_insert(0)+=1;}
            }
        }
    }
    counts.map(|map|{
        let mut items=map.into_iter().map(|(text,count)|Label{text,count}).collect::<Vec<_>>();
        items.sort_by_cached_key(|v|{
            let first=v.text.chars().next().unwrap_or(' ');
            let group=match first {'ㄱ'..='ㅎ'|'가'..='힣'=>1,'0'..='9'=>0,_=>2};
            (group, Name(normalized(&v.text), v.text.clone()))
        });
        items
    })
}

#[derive(PartialEq,Eq)]
struct Name(String, String);

impl PartialOrd for Name {
    fn partial_cmp(&self,other:&Self)->Option<std::cmp::Ordering> {Some(self.cmp(other))}
}

impl Ord for Name {
    fn cmp(&self,other:&Self)->std::cmp::Ordering {
        leaf::comic::natural(&self.0, &other.0)
            .then_with(|| self.0.cmp(&other.0))
            .then_with(|| self.1.chars().map(char::is_uppercase).cmp(other.1.chars().map(char::is_uppercase)))
            .then_with(|| self.1.cmp(&other.1))
    }
}

struct Number {
    series:String,
    fields:Fields,
    volume:bool,
    value:f64,
}

fn infer(path:&Path)->Option<Number> {
    static PATTERNS:LazyLock<[Regex;7]>=LazyLock::new(||[
        r"(?i)\s*(?:[\[(（【]\s*)?(?:완결|完結|완|complete(?:d)?)\s*[\])）】]?\s*$",
        r"[0-9]\s*(?:권|화)?\s*[~～–-]\s*[0-9]",
        r"(?i)(?:^|[\s_\-(\[])(?:vol(?:ume)?\.?|v\.?)\s*([0-9]+)(?:[^0-9.]|$)",
        r"(?:제\s*)?([0-9]+)\s*(?:권|巻)",
        r"(?i)(?:^|[\s_\-(\[])(?:ch(?:apter)?\.?|c\.?)\s*([0-9]+(?:\.[0-9]+)?)",
        r"(?:제\s*)?([0-9]+(?:\.[0-9]+)?)\s*(?:화|話)",
        r"(?:^|[\s_-])([0-9]+)\s*[\])）】]?$",
    ].map(|v|Regex::new(v).unwrap()));
    let raw=path.file_stem()?.to_str()?.nfc().collect::<String>();
    let stem=PATTERNS[0].replace(&raw,"");
    let stem=stem.trim();
    if PATTERNS[1].is_match(stem) {return None;}
    let find=|i:usize|PATTERNS[i].captures_iter(stem).find_map(|captures|{
        let pos=captures.get(0)?.start();
        if matches!(i,3|5) && stem[..pos].ends_with(|c:char|c=='.' || c.is_ascii_digit()) {return None;}
        Some((pos,captures.get(1)?.as_str().parse::<f64>().ok()?))
    });
    let chapter=find(4).or_else(||find(5));
    let vol=find(2).or_else(||find(3)).or_else(||if chapter.is_none(){find(6)}else{None});
    let (_,value)=vol.or(chapter)?;
    let mut fields=Fields::new();
    let mut start=stem.len();
    for (key,entry) in [("volume",vol),("number",chapter)] {
        if let Some((pos,n))=entry {
            if !n.is_finite() || n>i32::MAX as f64 {return None;}
            fields.insert(key,n.to_string());
            start=start.min(pos);
        }
    }
    let series=stem[..start].trim_end_matches(|c:char|c.is_whitespace() || "_-([（【".contains(c)).trim().to_owned();
    Some(Number{series,fields,volume:vol.is_some(),value})
}

enum Group {
    Unknown,
    Known(bool,f64),
}

pub(super) fn numbers<'a>(rows:impl Iterator<Item=(&'a Path,&'a Fields)>)->(Vec<Fields>,usize) {
    let mut entries=Vec::new();
    let mut groups=HashMap::new();
    for (file,fields) in rows {
        let hit=infer(file);
        let series=hit.as_ref().map(|m|m.series.as_str()).filter(|s|!s.is_empty()).unwrap_or_else(||get(fields,"series"));
        let key=if !series.trim().is_empty() {format!("series:{}",normalized(series))}
            else if hit.is_some() {format!("folder:{}",file.parent().unwrap_or(file).display())}
            else {format!("file:{}",file.display())};
        groups.entry(key.clone()).and_modify(|g|match (&mut *g,&hit) {
            (Group::Known(vol,max),Some(n)) if *vol==n.volume=>*max=max.max(n.value),
            _=>*g=Group::Unknown,
        }).or_insert_with(||hit.as_ref().map_or(Group::Unknown,|n|Group::Known(n.volume,n.value)));
        entries.push((key,hit));
    }
    let mut skipped=0;
    let edits=entries.into_iter().map(|(key,n)|{
        let mut fields=n.map(|v|v.fields).unwrap_or_default();
        if let Group::Known(_,max)=groups[&key] && max>0. && max.fract()==0. {
            fields.insert("volume_count",max.to_string());
        } else {skipped+=1;}
        fields
    }).collect();
    (edits,skipped)
}

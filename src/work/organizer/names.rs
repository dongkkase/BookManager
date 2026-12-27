//! Organizer naming works on stems. Only execution adds an extension.
use std::{path::Path,sync::LazyLock};
use regex::{Regex,Captures};
use unicode_normalization::UnicodeNormalization;

pub const ACTIONS: [&str;8] = [
    "일괄: 권", "일괄: 화", "일괄: 기존파일명", "일괄: 폴더명 추출",
    "일괄: 제목추출", "일괄: 폴더명 + 자동순번", "일괄: 폴더명 + 자동순번 + 화", "일괄: 폴더명 + 자동순번 + 권",
];

static NUMBER:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[0-9]+(?:\.[0-9]+)?").unwrap());
static TOKEN:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"((?:제\s*)?[0-9]+(?:\.[0-9]+)?(?:\s*권)?\s*[~～\-–—]\s*(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*권|(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*권)").unwrap());
static ENDS:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)^(.*?)\s*(?:v|c)?([0-9.\-~]+)\s*(?:권|화|巻|話|vol\.?|ch\.?|volume|chapter)?(?:\s*(외전|번외|side\s*story|spin[\s-]*off|special|특별편|한정판|limited(?:\s+edition)?))?\s*$").unwrap());
static PART:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)(시즌|season|part)\s*[0-9]+(?:[.,][0-9]+)?$").unwrap());
static END_NUMBER:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)^(.*?)\s*[_-]?\s*(?:제\s*|(?:v|vol\.?|volume|c|ch\.?|chapter)\s*)?([0-9]+(?:\.[0-9]+)?(?:\s*[~～\-–—]\s*[0-9]+(?:\.[0-9]+)?)?)\s*(권|화|巻|話|장|편)?\s*$").unwrap());
static TRAILING:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)(?:\s*(?:\((?:완결|완|미완|完)\)|\[(?:완결|완|미완|完)\]|[0-9]+(?:\.[0-9]+)?\s*(?:px|pt|mb|gb|kb|k|p)|완결|완|完))+$").unwrap());
static SPECIAL:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)프롤로그|prologue|에필로그|epilogue|특별편|special|특장판|외전|side\s*story|번외|한정판|limited").unwrap());

pub fn safe(value:&str)->String {
    value.replace(['\\','/',':','*','?','"','<','>','|'],"_")
        .trim_start_matches(|c:char|c.is_whitespace() || matches!(c,'.'|'_'|'-')).trim().nfc().collect()
}

pub fn stem(path:&Path)->String {
    path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect()
}

pub fn folder(path:&Path)->String {
    path.file_name().unwrap_or_default().to_string_lossy().nfc().collect()
}

fn clean(value:&str)->String {
    let name=value.nfc().collect::<String>();
    let without=TRAILING.replace_all(name.trim(),"");
    without.trim_matches(|c:char|c.is_whitespace() || matches!(c,'_'|'-')).to_owned()
}

fn usable(value:&str)->bool {
    let plain=value.trim();
    !plain.is_empty() && plain.chars().any(char::is_alphabetic)
        && !matches!(plain.to_ascii_lowercase().as_str(),"제"|"권"|"화"|"장"|"편"|"vol"|"v"|"c"|"ch"|"chapter"|"volume"|"root_files")
        && !(plain.len()>25 && plain.chars().all(|c|c.is_ascii_hexdigit() || matches!(c,'-'|'_')))
}

fn core(value:&str)->String {
    let value=clean(value);
    let simple=SPECIAL.replace_all(&value,"");
    let title=if PART.is_match(simple.trim()) {simple.to_string()}
        else if let Some(cap)=END_NUMBER.captures(simple.trim()) {cap[1].to_owned()}
        else {simple.to_string()};
    let title=title.trim_matches(|c:char|c.is_whitespace() || matches!(c,'_'|'-'|'.'));
    if usable(title) {title.to_owned()} else {String::new()}
}

pub fn series(path:&Path)->String {
    let title=core(&stem(path));
    if title.is_empty() {path.parent().map(|p|core(&folder(p))).unwrap_or_default()} else {title}
}

fn unit(name:&str,chapter:bool)->String {
    let value=name.nfc().collect::<String>();
    let Some(cap)=ENDS.captures(&value) else {return value.trim().to_string();};
    let tail=cap.get(3).map_or("",|m|m.as_str());
    let title=format!("{} {tail}",cap[1].trim());
    format!("{} {}{}",title.trim(),&cap[2],if chapter {'화'} else {'권'}).trim().to_string()
}

fn pad(text:&str,width:usize)->String {
    NUMBER.replace_all(text,|c:&Captures<'_>|{
        let v=&c[0];
        let n=v.split('.').next().unwrap_or(v).len();
        format!("{}{v}","0".repeat(width.saturating_sub(n)))
    }).into_owned()
}

fn token(name:&str)->Option<&str> {
    TOKEN.find_iter(name).filter(|m|!name[m.end()..].starts_with(|c:char|c.is_ascii_alphanumeric() || ('가'..='힣').contains(&c)))
        .last().map(|m|m.as_str())
}

fn numeric_key(token:&str)->Vec<String> {
    NUMBER.find_iter(token).map(|m|m.as_str().parse::<f64>().map(|v|v.to_string()).unwrap_or_default()).collect()
}

fn from_parent(source:&Path,original:&str,count:usize)->String {
    let parent=source.parent().map(folder).unwrap_or_default().replace("(미완)","");
    if parent.trim().is_empty() {return String::new();}
    let path=stem(source);
    let original=original.nfc().collect::<String>();
    let value=token(&original).or_else(||if count==1 || original=="Root_Files" {token(&path)} else {None});
    let prev=token(&parent);
    let width=count.to_string().len().max(2);
    if let Some(value)=value && prev.is_none_or(|old|numeric_key(value)!=numeric_key(old)) {
        let gap=if parent.ends_with(char::is_whitespace) {""} else {" "};
        return format!("{parent}{gap}{}",pad(value,width));
    }
    if let Some(old)=prev && let Some(i)=parent.rfind(old) {
        return format!("{}{}{}",&parent[..i],pad(old,width),&parent[i+old.len()..]);
    }
    parent
}

pub fn suggested(series:&str,leaf:&str,index:usize,count:usize)->String {
    let name=clean(leaf);
    let note=SPECIAL.find(&name).map_or("",|m|m.as_str());
    let simple=SPECIAL.replace_all(&name,"");
    let mut title=core(&name);
    if title.is_empty() || series.to_lowercase()==title.to_lowercase() {title=series.to_owned();}
    if !note.is_empty() {title=format!("{title} {note}").trim().to_owned();}
    let width=count.to_string().len().max(2);
    let number=END_NUMBER.captures(simple.trim()).filter(|_|!PART.is_match(simple.trim()));
    let (digits,chapter)=if let Some(values)=number {
        let chapter=values.get(3).is_some_and(|m|matches!(m.as_str(),"화"|"話"|"장"|"편")) ||
            simple.to_ascii_lowercase().contains("chapter");
        (pad(&values[2].replace(' ',""),width),chapter)
    } else if count>1 && note.is_empty() { (format!("{:0width$}",index+1),false) }
    else {return if title.is_empty() {"제목없음_수정필요".into()} else {title};};
    let unit=if chapter {'화'} else {'권'};
    format!("{title} {digits}{unit}").trim().to_owned()
}

pub fn apply(action:usize,source:&Path,original:&str,current:&str,extracted:&str,count:usize,sequence:(&Path,usize,usize))->String {
    match action {
        0|1=>unit(current,action==1),
        2 if original=="Root_Files"=>stem(source),
        2=>original.rsplit('/').next().unwrap_or(original).to_string(),
        3=>from_parent(source,original,count),
        4=>extracted.to_string(),
        5..=7=>{
            let (folder_path,n,total)=sequence;
            let name=folder(folder_path);
            if name.is_empty() {return current.into();}
            let width=total.to_string().len().max(2);
            let suffix=match action {6=>"화",7=>"권",_=>""};
            format!("{name} {n:0width$}{suffix}")
        }
        _=>current.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_actions_share_korean_names_and_output_sequence_width() {
        let path=Path::new("/shelf/(미완)작품/이전 3권.cbz");
        let value=|id|apply(id,path,"Root_Files","시리즈 2 외전","제목 03권",1,(Path::new("/target/이번"),7,105));
        assert_eq!((0..8).map(value).collect::<Vec<_>>(),["시리즈 외전 2권","시리즈 외전 2화","이전 3권","작품 03권",
            "제목 03권","이번 007","이번 007화","이번 007권"]);
        assert_eq!(from_parent(path,"내부/제1권～제3권",3),"작품 제01권～제03권");
        assert_eq!(from_parent(path,"작품 2.5권/스캔본",3),"작품 02.5권");
        assert_eq!(from_parent(Path::new("/a/작품 07권/파일.zip"),"내부 7권",2),"작품 07권");
    }

    #[test]
    fn automatic_series_strips_units_but_not_seasons() {
        assert_eq!(series(Path::new("/a/씨앗 여행 013권 (완결).cbz")),"씨앗 여행");
        assert_eq!(series(Path::new("/a/씨앗 여행 시즌 2.zip")),"씨앗 여행 시즌 2");
        assert_eq!(suggested("씨앗 여행","3",0,12),"씨앗 여행 03권");
        assert_eq!(suggested("씨앗 여행","씨앗 여행 6화",0,1),"씨앗 여행 06화");
    }
}

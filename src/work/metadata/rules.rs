use super::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static VOLUME:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)(?:(?:^|[\s_-])(?:vol(?:ume)?\.?|v\.?)\s*([0-9]+(?:\.[0-9]+)?)|제?\s*([0-9]+(?:\.[0-9]+)?)\s*권)").unwrap());
static NUMBER:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)(?:(?:^|[\s_-])(?:ch\.?|chapter|c)\s*([0-9]+(?:\.[0-9]+)?)|제?\s*([0-9]+(?:\.[0-9]+)?)\s*화)").unwrap());
static END:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?:^|[\s_-])([0-9]+(?:\.[0-9]+)?)\s*$").unwrap());
static DECIMAL:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)$").unwrap());
static DECORATION:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^(?:\[.*?\]|\(.*?\))\s*").unwrap());

fn plain(value:&str)->String {
    let (whole,fraction)=value.split_once('.').unwrap_or((value,""));
    let whole=whole.trim_start_matches('0');
    let mut value=if whole.is_empty() {"0".into()} else {whole.to_owned()};
    if !fraction.is_empty() {value.push('.');value.push_str(fraction);}
    value
}

pub fn infer(source:&Source,auto:bool)->Fields {
    let path=&source.path;
    let media=Media::of(path);
    let stem=path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect::<String>();
    let clean=DECORATION.replace(stem.trim(),"");
    let number=|pattern:&Regex|pattern.captures(&clean).map(|cap|(cap.get(0).unwrap().start(),
        cap.iter().skip(1).flatten().next().unwrap().as_str().to_string()));
    let chapter=number(&NUMBER);
    let volume=number(&VOLUME).or_else(||if chapter.is_none() {number(&END)} else {None});
    let first=volume.iter().chain(chapter.iter()).map(|v|v.0).min().unwrap_or(clean.len());
    let mut series=clean[..first].trim_end_matches(|c:char|c.is_whitespace() || matches!(c,'_'|'-'));
    if series.is_empty() {series=&clean;}
    let mut fields=Fields::new();
    let title = if !auto {
        stem.trim().to_owned()
    } else if let Some((_, n)) = volume.as_ref().or(chapter.as_ref()) {
        match (interface::current() == interface::language("en"), volume.is_some()) {
            (true, true) => format!("{series} Vol. {n}"),
            (true, false) => format!("{series} Ch. {n}"),
            (false, true) => format!("{series} {n}권"),
            (false, false) => format!("{series} {n}화"),
        }
    } else {
        clean.to_string()
    };
    fields.insert("title",title);
    fields.insert("language","ko".into());
    if media!=Media::Audio {
        fields.insert("series",series.to_owned());
        if let Some((_,n))=volume {
            let value = match media {
                Media::Comic if n.contains('.') => String::new(),
                Media::Comic if !auto => n,
                _ => plain(&n),
            };
            fields.insert("volume",value);
        }
        if let Some((_,n))=chapter {fields.insert("number",plain(&n));}
    }
    let count=source.members.iter().filter(|v|v.image).count();
    if count>0 {fields.insert("page_count",count.to_string());}
    else if let Some(n)=source.fields.get("page_count") {fields.insert("page_count",n.clone());}
    let format=match media {Media::Book|Media::Text=>"Novel",Media::Pdf=>"PDF",Media::Audio=>"Audiobook",Media::Comic=>""};
    if !format.is_empty() {fields.insert("format",format.to_owned());}
    fields
}

pub fn date(media:Media,fields:&Fields)->String {
    let keys:&[Key]=match media {Media::Comic=>&["modified"],Media::Pdf=>&["pdf_metadata","pdf_modified"],_=>&[]};
    for &key in keys {
        let value=get(fields,key).trim();
        if value.is_empty() {continue;}
        if let Ok(date)=chrono::DateTime::parse_from_rfc3339(value)
            .or_else(|_|chrono::DateTime::parse_from_str(value,"%Y-%m-%dT%H:%M:%S%.f%z")) {
            return date.with_timezone(&chrono::FixedOffset::east_opt(9*3600).unwrap()).format("%Y-%m-%d %H:%M:%S").to_string();
        }
        return value.to_owned();
    }
    "No Data".into()
}

pub fn sequence(media:Media,k:Key)->bool {
    matches!(k,"number"|"alternate_number"|"story_arc_number") || k=="volume" && media!=Media::Comic
}

pub fn numeric(media:Media,k:Key)->bool {
    sequence(media,k) || matches!(k,"year"|"month"|"day"|"volume_count"|"page_count"|"volume"|"alternate_count"|
        "track_number"|"disc_number"|"track_total"|"disc_total")
}

pub fn clamp(k:Key,value:i64)->String {
    let (min,max)=match k {"year"=>(1800,2100),"month"=>(1,12),"day"=>(1,31),_=>(0,i32::MAX as i64)};
    value.clamp(min,max).to_string()
}

pub fn step(media:Media,k:Key,value:&str,up:bool)->Option<String> {
    let direction=if up {1} else {-1};
    if value.trim().is_empty() && matches!(k,"year"|"month"|"day") {
        use chrono::Datelike;
        let today=chrono::Local::now();
        let base=match k {"year"=>i64::from(today.year()),"month"=>i64::from(today.month()),_=>i64::from(today.day())};
        return Some(clamp(k,base+direction));
    }
    let text=if value.trim().is_empty() {"0"} else {value.trim()};
    if !sequence(media,k) {return Some(clamp(k,text.parse::<i64>().ok()?.saturating_add(direction)));}
    if !DECIMAL.is_match(text) {return None;}
    let negative=text.starts_with('-');
    let plain=plain(text.trim_start_matches(['+','-']));
    let (whole,frac)=plain.split_once('.').unwrap_or((&plain,""));
    if negative {
        if !up || whole!="0" {return Some("0".into());}
        if !frac.bytes().any(|c|c!=b'0') {return Some(plain.replacen('0',"1",1));}
        let mut digits=Vec::new();
        let mut carry=1;
        for digit in frac.bytes().rev() {
            let n=9-(digit-b'0')+carry;
            digits.push(char::from(b'0'+n%10));
            carry=n/10;
        }
        return Some(format!("0.{}",digits.into_iter().rev().collect::<String>()));
    }
    if !up && whole=="0" {return Some("0".into());}
    let mut digits=Vec::new();
    let mut carry=direction;
    for ch in whole.bytes().rev() {
        let n=i64::from(ch-b'0')+carry;
        digits.push(char::from(b'0'+n.rem_euclid(10) as u8));
        carry=n.div_euclid(10);
    }
    if carry>0 {digits.push('1');}
    while digits.len()>1 && digits.last()==Some(&'0') {digits.pop();}
    let mut n=digits.into_iter().rev().collect::<String>();
    if n=="0" && !frac.bytes().any(|b|b!=b'0') {return Some("0".into());}
    if !frac.is_empty() {n.push('.');n.push_str(frac);}
    Some(n)
}

pub fn tags(value:&str)->Vec<String> {
    let mut seen=HashSet::new();
    value.split([',',';','\n','，','、']).map(str::trim).filter(|s|!s.is_empty())
        .filter(|s|seen.insert(s.to_lowercase())).map(str::to_owned).collect()
}

pub fn toggle(fields:&mut Fields,k:Key,tag:&str,combined:bool) {
    let mut items=tags(&if combined {format!("{}, {}",get(fields,"genre"),get(fields,"tags"))} else {get(fields,k).into()});
    if let Some(i)=items.iter().position(|v|v.eq_ignore_ascii_case(tag)) {items.remove(i);}
    else {items.push(tag.to_string());}
    if combined {
        fields.insert("genre",items.first().cloned().unwrap_or_default());
        fields.insert("tags",items.iter().skip(1).cloned().collect::<Vec<_>>().join(", "));
    } else {fields.insert(k,items.join(", "));}
}

pub fn apply(fields:&mut Fields,merging:&Fields,keys:impl Iterator<Item=Key>,empty:bool) {
    for k in keys {
        let value=get(merging,k);
        if empty || !value.trim().is_empty() {fields.insert(k,value.to_string());}
    }
}

pub fn complete(source:&mut Source,key:Option<Key>,bulk:bool) {
    let inferred=infer(source,true);
    let preserve=key.is_none() && Media::of(&source.path)==Media::Text;
    let single=[key.unwrap_or_default()];
    let keys:&[Key]=match key {
        None=>&["title","volume","number","page_count"],
        Some("title")=>&["title","volume","number"],
        Some(_)=>&single,
    };
    let fields=if bulk {&mut source.meta.as_mut().unwrap().bulk} else {&mut source.fields};
    let keep_number = preserve && fields.contains_key("number");
    apply(fields,&inferred,keys.iter().copied().filter(|&k|!keep_number || k!="number"),false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn decimal_and_date_steps_keep_precision_and_limit_inputs() {
        let number=|n:&str,up|step(Media::Comic,"number",n,up);
        assert_eq!(number("0009.040",true).as_deref(),Some("10.040"));
        assert_eq!(number("1.20",false).as_deref(),Some("0.20"));
        assert_eq!(number("-.25",true).as_deref(),Some("0.75"));
        assert_eq!(number("99999999999999999999.0",true).as_deref(),Some("100000000000000000000.0"));
        assert_eq!(number("1.00",false).as_deref(),Some("0"));
        assert_eq!(number("외전",true),None);
        assert_eq!(step(Media::Book,"month","12",true).as_deref(),Some("12"));
        assert_eq!(step(Media::Text,"volume","2.20",true).as_deref(),Some("3.20"));
    }
}

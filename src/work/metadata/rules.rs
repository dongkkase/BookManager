use super::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

// metadataTask.js seeds an unopened file differently from the explicit
// automatic title/series commands in metadataPolicy.js.
static FILE_VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:v|vol\.?|volume|\s)([0-9]+(?:\.[0-9]+)?)").unwrap());
static FILE_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)\s*(?:v|vol\.?|volume)?\s*[0-9]+(?:\.[0-9]+)?권?\s*$").unwrap());
static ARCHIVE_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.(zip|cbz|cbr|rar|7z)$").unwrap());
static VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:^|[\s_-])(?:vol\.?|v\.?)\s*([0-9]+(?:\.[0-9]+)?)").unwrap());
static KOREAN_VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"제?\s*([0-9]+(?:\.[0-9]+)?)\s*권").unwrap());
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:^|[\s_-])(?:ch\.?|chapter|c)\s*([0-9]+(?:\.[0-9]+)?)").unwrap());
static KOREAN_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"제?\s*([0-9]+(?:\.[0-9]+)?)\s*화").unwrap());
static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)([0-9]+(?:\.[0-9]+)?)\s*$").unwrap());
static SERIES_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:\s*제?[0-9]+(?:\.[0-9]+)?\s*(?:권|화|편).*|[\s_-]*(?:vol\.?|v\.?|ch\.?|chapter|c)\s*[0-9]+(?:\.[0-9]+)?.*|\s*-\s*[0-9]+(?:\.[0-9]+)?\s*)$").unwrap());
static DECIMAL:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)$").unwrap());
static DECORATION:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^(?:\[.*?\]|\(.*?\))\s*").unwrap());

// Keep the volume visible when only the beginning of a queue title fits.
// This display split is independent of title and series extraction.
pub(super) fn display_stem(stem: &str) -> (&str, &str) {
    static SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
        r"(?i)[ \t._-]*(?:(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*(?:권|화)|(?:v|vol\.?|volume)\s*[0-9]+(?:\.[0-9]+)?|[0-9]+(?:\.[0-9]+)?)\s*[\])）】}]*$"
    ).unwrap());
    stem.split_at(SUFFIX.find(stem).map_or(stem.len(), |suffix| suffix.start()))
}

fn plain(value:&str)->String {
    let (whole,fraction)=value.split_once('.').unwrap_or((value,""));
    let whole=whole.trim_start_matches('0');
    let mut value=if whole.is_empty() {"0".into()} else {whole.to_owned()};
    if !fraction.is_empty() {value.push('.');value.push_str(fraction);}
    value
}

fn first_number<'a>(pattern: &Regex, title: &'a str) -> Option<&'a str> {
    pattern.captures(title)?.get(1).map(|m| m.as_str())
}

fn auto_fields(stem: &str, media: Media) -> Fields {
    let name = DECORATION.replace(stem, "");
    let clean = name.trim();
    let chapter = first_number(&NUMBER, clean).or_else(|| first_number(&KOREAN_NUMBER, clean));
    let volume = first_number(&VOLUME, clean).or_else(|| first_number(&KOREAN_VOLUME, clean))
        .or_else(|| if chapter.is_none() { first_number(&END, clean) } else { None });
    let base = SERIES_END.replace(clean, "");
    let series = if base.trim().is_empty() { clean } else { base.trim() };
    let title = match (volume, chapter, interface::current() == interface::language("en")) {
        (Some(n), _, true) => format!("{series} Vol. {n}"),
        (Some(n), _, false) => format!("{series} {n}권"),
        (_, Some(n), true) => format!("{series} Ch. {n}"),
        (_, Some(n), false) => format!("{series} {n}화"),
        _ => clean.to_owned(),
    };
    let mut fields = Fields::from([("title", title), ("series", series.to_owned())]);
    if let Some(n) = volume.filter(|v| media != Media::Comic || !v.contains('.')) {
        fields.insert("volume", plain(n));
    }
    if let Some(n) = chapter { fields.insert("number", plain(n)); }
    fields
}

fn initial_fields(stem: &str, media: Media) -> Fields {
    let title = ARCHIVE_SUFFIX.replace(stem, "");
    let title = title.trim();
    let language = if media == Media::Comic { "ko" } else { interface::LANGUAGES[interface::current()].0 };
    let format = match media {
        Media::Book | Media::Text => "Novel",
        Media::Pdf => "PDF",
        Media::Audio => "Audiobook",
        Media::Comic => "Manga",
    };
    let mut fields = Fields::from([("title", title.to_owned()), ("language", language.into()), ("format", format.into())]);
    if media == Media::Audio { return fields; }
    let series = FILE_SUFFIX.replace(title, "");
    fields.insert("series", if series.trim().is_empty() { title } else { series.trim() }.to_owned());
    if let Some(n) = first_number(&FILE_VOLUME, stem) {
        if media != Media::Comic {
            let mut volume = plain(n);
            if volume.contains('.') {
                volume.truncate(volume.trim_end_matches('0').trim_end_matches('.').len());
            }
            fields.insert("volume", volume);
        } else if !n.contains('.') {
            fields.insert("volume", n.to_owned());
        }
    }
    fields
}

pub fn infer(source: &Source, auto: bool) -> Fields {
    let media = Media::of(&source.path);
    let stem = source.path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect::<String>();
    let mut fields = if auto { auto_fields(&stem, media) } else { initial_fields(&stem, media) };
    let count = source.members.iter().filter(|v| v.image).count();
    if count > 0 { fields.insert("page_count", count.to_string()); }
    else if let Some(n) = source.fields.get("page_count") { fields.insert("page_count", n.clone()); }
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

// Number inputs in the editor are text fields. Preserve a partial value until blur.
fn integer_prefix(value: &str) -> Option<i64> {
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    if end == 0 { return None; }
    value[..value.len() - digits.len() + end].parse().ok()
}

pub(super) fn blurred_number(media: Media, key: Key, value: &str) -> Option<String> {
    if !numeric(media, key) { return None; }
    let value = value.trim();
    if key == "volume" && media == Media::Comic {
        return Some(value.parse::<i32>().map_or_else(|_| value.to_owned(), |n| n.to_string()));
    }
    if sequence(media, key) {
        if media == Media::Comic { return None; }
        if !DECIMAL.is_match(value) { return Some(value.to_owned()); }
        let sign = if value.starts_with('-') { "-" } else { "" };
        return Some(format!("{sign}{}", plain(value.trim_start_matches(['+', '-']))));
    }
    Some(integer_prefix(value).map(|n| clamp(key, n)).unwrap_or_default())
}

pub fn step(media:Media,k:Key,value:&str,up:bool)->Option<String> {
    let direction=if up {1} else {-1};
    if !sequence(media, k) {
        let base = integer_prefix(value.trim()).unwrap_or_else(|| {
            use chrono::Datelike;
            if !matches!(k, "year" | "month" | "day") { return 0; }
            let today = chrono::Local::now();
            match k {
                "year" => i64::from(today.year()),
                "month" => i64::from(today.month()),
                _ => i64::from(today.day()),
            }
        });
        return Some(clamp(k, base.saturating_add(direction)));
    }
    let text=if value.trim().is_empty() {"0"} else {value.trim()};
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
    fn numeric_blur_follows_the_field_and_preserves_free_form_comic_issues() {
        let value = |kind, key, text| blurred_number(kind, key, text);
        assert_eq!(value(Media::Comic, "number", "001.050"), None);
        assert_eq!(value(Media::Comic, "alternate_number", "Special A"), None);
        assert_eq!(value(Media::Comic, "volume", " +0007 ").as_deref(), Some("7"));
        assert_eq!(value(Media::Comic, "volume", "2147483648").as_deref(), Some("2147483648"));
        assert_eq!(value(Media::Comic, "volume", " 02.50 ").as_deref(), Some("02.50"));
        assert_eq!(value(Media::Book, "volume", " +002.50 ").as_deref(), Some("2.50"));
        assert_eq!(value(Media::Text, "number", "-.050").as_deref(), Some("-0.050"));
        assert_eq!(value(Media::Audio, "year", "2501").as_deref(), Some("2100"));
        assert_eq!(value(Media::Book, "month", "0").as_deref(), Some("1"));
        assert_eq!(value(Media::Book, "day", "41일").as_deref(), Some("31"));
        assert_eq!(value(Media::Comic, "volume_count", "외전").as_deref(), Some(""));
        assert_eq!(step(Media::Comic, "volume_count", " 08권", true).as_deref(), Some("9"));
        assert_eq!(step(Media::Audio, "track_number", "", false).as_deref(), Some("0"));
    }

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

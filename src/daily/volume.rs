//! Entry volumes follow the scanner's series hints as well as the displayed title.
use regex::Regex;
use std::{borrow::Cow,sync::LazyLock};
use unicode_normalization::{UnicodeNormalization,is_nfkc};

pub(super) fn clean(value: &str) -> Cow<'_,str> {
    let value=value.trim();
    if is_nfkc(value) { Cow::Borrowed(value) } else { Cow::Owned(value.nfkc().collect()) }
}

static SINGLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:단권|단독권|one[ -]?shot|standalone)$").unwrap());
static VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^(?:(?:vol(?:ume)?|v|book)\.?\s*|제\s*)?([+-]?[0-9]+(?:\.[0-9]+)?)(?:\s*[권巻卷])?(?:\s*[~–-]\s*[0-9]+(?:\.[0-9]+)?(?:\s*[권巻卷])?)?$"
).unwrap());
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\((?:19|20)[0-9]{2}\)|\[(?:19|20)[0-9]{2}\]").unwrap());
static ENGLISH: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:^|[\s_(\[\{-])(?:vol(?:ume)?|v|book|part|ch(?:apter)?)\.?\s*([0-9]+(?:\.[0-9]+)?|[ivxlcdm]+)(?:$|[^\p{L}\p{N}])"
).unwrap());
static EAST_ASIAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?:제\s*)?([0-9]+(?:\.[0-9]+)?)(?:\s*[~–-]\s*[0-9]+(?:\.[0-9]+)?)?\s*[권巻卷화話]"
).unwrap());
static BRACKET: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"\S\s*[\[(]([0-9]+(?:\.[0-9]+)?)(?:\s*[~–-]\s*[0-9]+(?:\.[0-9]+)?)?[\])]\s*(?:\[.*?\]|\(.*?\))?$"
).unwrap());
static END_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*(?:\[.*?\]|\(.*?\))\s*$").unwrap());
static SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]+(?:\.[0-9]+)?)(?:\s*[~–-]\s*[0-9]+(?:\.[0-9]+)?)?$").unwrap());
static NUMERIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]+(?:\p{L}+[0-9]+)*$").unwrap());

fn first(value: &str) -> bool {
    value.eq_ignore_ascii_case("i") || value.parse::<f64>()==Ok(1.)
}

fn title_ok(text: &str, series: &str) -> bool {
    let stripped=YEAR.replace_all(text,"");
    let text=stripped.trim();
    for re in [&*ENGLISH,&*EAST_ASIAN,&*BRACKET] {
        if let Some(m)=re.captures(text) { return first(&m[1]); }
    }
    if series.is_empty() || text.len()<=series.len() || !text.to_lowercase().starts_with(&series.to_lowercase()) {
        return true;
    }
    let suffix=text.get(series.len()..).unwrap_or("").trim_start_matches(|c:char|c.is_whitespace() || "_.-".contains(c));
    SUFFIX.captures(&END_TAG.replace(suffix,"")).is_none_or(|m|first(&m[1]))
}

pub(super) fn entry(name: &str, title: &str, series: &str, volume: &str, inferred: bool) -> bool {
    let volume=clean(volume);
    let file=clean(name);
    let title=clean(title);
    let series=clean(series);
    if !volume.is_empty() && !SINGLE.is_match(&volume) && !VOLUME.captures(&volume).is_some_and(|m|first(&m[1])) {
        if !inferred || file!=title || !NUMERIC.is_match(&file) { return false; }
        let stem=file.trim_end_matches(|c:char| c.is_ascii_digit());
        return stem==series && volume.parse::<f64>().ok()==file[stem.len()..].parse::<f64>().ok();
    }
    title_ok(&file,&series) && (title==file || title_ok(&title,&series))
}

#[cfg(test)]
mod tests {
    use super::entry;

    #[test]
    fn numeric_titles_collections_and_missing_first_volumes() {
        for s in ["단독권","Book Volume I","Book Vol. 1","작품 1권-3권","작품 1~551(완)","本 第１巻",
            "작품 001","작품 [01]","작품 (2024)","작품 [1999]","제1권","전집 01~02화"] {
            assert!(entry(s,s,"작품","",false),"{s}");
        }
        for s in ["Book Vol. 02","Book Volume II","작품 03권","작품 2~8권","작품 2권-8권","작품 [3]",
            "작품 003(완결)","작품 2권 (2024)","작품 1.5권","작품 20화","작품 02","작품 第２巻"] {
            assert!(!entry(s,"단권","작품","1",false),"{s}");
        }
        for v in ["단권","단독권","standalone","one-shot","Vol. 01","001.0","1~551"] {
            assert!(entry("작품","작품","작품",v,false),"{v}");
        }
        for v in ["2","invalid","0","-1","1.5","I"] {
            assert!(!entry("작품","작품","작품",v,false),"{v}");
        }
        assert!(entry("1984","1984","","1984",true));
        assert!(entry("1Q84","1Q84","1Q","84",true));
        assert!(!entry("1Q84","1Q84","1Q","84",false));
        assert!(!entry("1984","1984","","2",true));
        assert!(!entry("작품003","작품003","작품","3",true));
        assert!(!entry("장","작품 20화","","",true));
    }
}

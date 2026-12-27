//! Keep series grouping and number extraction separate, as in legacy2's
//! folderUtils.js. A title containing digits must not supply its own volume.
use regex::Regex;
use std::{borrow::Cow, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

static QUALITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?-u:\b)(?:1080p|720p|480p|1440p|4k|2k|x264|x265)(?-u:\b)"
).unwrap());
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"\[(?:19|20)[0-9]{2}\]|\((?:19|20)[0-9]{2}\)"
).unwrap());
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]|\([^)]*\)").unwrap());
static BEFORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?-u:\b)(?:vol|v|권|화|장|편|부|제|chapter|ch|#)\s*\.?\s*[0-9]"
).unwrap());
static AFTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)[0-9]+(?:\.[0-9]+)?(?:\s*[~-]\s*[0-9]+(?:\.[0-9]+)?)?\s*(?:권|화|장|편|부|vol|ch|ep)"
).unwrap());
static TRAILING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+(?:\.[0-9]+)?\s*$").unwrap());

static RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"([0-9]+)(?:\.[0-9]+)?\s*[권화장편부]\s*[~-]\s*([0-9]+)(?:\.[0-9]+)?\s*([권화장편부])"
).unwrap());
static SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"([0-9]+)(?:\.[0-9]+)?(?:\s*[~-]\s*([0-9]+)(?:\.[0-9]+)?)?\s*([권화장편부])"
).unwrap());
static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(vol|v|권|화|제|chapter|ch|#)\s*\.?\s*([0-9]+)(?:\.[0-9]+)?(?:\s*[~-]\s*([0-9]+)(?:\.[0-9]+)?)?"
).unwrap());
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"([0-9]+)(?:\.[0-9]+)?(?:\s*[~-]\s*([0-9]+)(?:\.[0-9]+)?)?(?:$|[^가-힣a-zA-Z])"
).unwrap());

fn core_title(stem: &str) -> String {
    let text = BRACKETS.replace_all(stem, "");
    let mut title = text.as_ref();
    for re in [&*BEFORE, &*AFTER, &*TRAILING] {
        if let Some(m) = re.find(title) { title = title[..m.start()].trim_end(); }
    }
    title.trim().replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_")
}

// Avoid compiling a different regex for each book. Whitespace between series
// words is optional, and only the first occurrence is removed for this step.
fn without_series<'a>(name: &'a str, series: &str) -> Cow<'a, str> {
    if let Some(rest) = name.strip_prefix(series) { return Cow::Borrowed(rest); }
    let mut words = series.split_whitespace();
    let Some(first) = words.next() else { return Cow::Borrowed(name); };
    let starts = |text: &str, word: &str| text.get(..word.len()).is_some_and(|s| s.eq_ignore_ascii_case(word));
    for (offset, _) in name.char_indices() {
        if !starts(&name[offset..], first) { continue; }
        let mut rest = &name[offset + first.len()..];
        if words.clone().all(|word| {
            rest = rest.trim_start();
            if !starts(rest, word) { return false; }
            rest = &rest[word.len()..];
            true
        }) {
            if offset == 0 { return Cow::Borrowed(rest); }
            return Cow::Owned(format!("{}{rest}", &name[..offset]));
        }
    }
    Cow::Borrowed(name)
}

fn numbers(c: &regex::Captures<'_>, index: usize) -> Option<(u32, u32)> {
    let start = c[index].parse().ok()?;
    let end = c.get(index + 1).and_then(|v| v.as_str().parse().ok())
        .filter(|&n| n >= start && n - start < 150).unwrap_or(start);
    Some((start, end))
}

pub(super) fn parse(name: &str, series: Option<&str>, folder: &str) -> Option<(String, char, u32, u32)> {
    let name = name.nfc().collect::<String>();
    let clean = QUALITY.replace_all(&name, "");
    let clean = YEAR.replace_all(&clean, "");
    let mut title = match series.filter(|s| !s.is_empty()) {
        Some(s) => s.trim().nfc().collect(),
        // The title uses the stem. The number parser receives the entire
        // filename, including the extension, as in missingVolumesPolicy.js.
        None => core_title(clean.rsplit_once('.').map_or(clean.as_ref(), |(stem, _)| stem)),
    };
    if title.is_empty() { title = folder.nfc().collect(); }
    if title.is_empty() { return None; }
    if let Some(c) = RANGE.captures(&clean) {
        let start = c[1].parse::<u32>().ok()?;
        if let Ok(end) = c[2].parse::<u32>() && end >= start && end - start < 150 {
            return Some((title, c[3].chars().next()?, start, end));
        }
    }
    let (unit, (start, end)) = if let Some(c) = SUFFIX.captures(&clean) {
        (c[3].chars().next()?, numbers(&c, 1)?)
    } else if let Some(c) = PREFIX.captures(&clean) {
        let unit = if matches!(c[1].to_ascii_lowercase().as_str(), "화" | "chapter" | "ch") { '화' } else { '권' };
        (unit, numbers(&c, 2)?)
    } else {
        let plain = BRACKETS.replace_all(&clean, "");
        let suffix = without_series(&plain, &title);
        let c = DIGITS.captures_iter(&suffix).last()?;
        ('권', numbers(&c, 1)?)
    };
    Some((title, unit, start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_volumes_follow_folder_utils() {
        for (stem, title, unit, from, to) in [
            ("소설 1", "소설", '권', 1, 1),
            ("이야기 01화~03화", "이야기", '화', 1, 3),
            ("여행 [개정판] 제 5-7권 (완결)", "여행  제", '권', 5, 7),
            ("Title Vol. 014", "Title", '권', 14, 14),
            ("시리즈 2권 [1080p]", "시리즈", '권', 2, 2),
            ("책 2025", "책", '권', 2025, 2025),
            ("모음 1-201권", "모음", '권', 1, 1),
            ("책 [12화] (2024)", "책", '화', 12, 12),
            ("03", "폴더", '권', 3, 3),
        ] {
            assert_eq!(parse(&format!("{stem}.cbz"), None, "폴더"), Some((title.to_owned(), unit, from, to)), "{stem}");
        }
        assert_eq!(parse("낭독 01.mp3", None, ""), Some(("낭독".into(), '권', 3, 3)));
        assert_eq!(parse("낭독 01권.mp3", None, ""), Some(("낭독".into(), '권', 1, 1)));
        assert!(parse("모음 42949672960권", None, "").is_none());
        assert!(parse("교실2026 [1080p]", Some("교실 2026"), "").is_none());
        assert_eq!(parse("3권 1화", Some("어떤 작품"), ""), Some(("어떤 작품".into(), '권', 3, 3)));
        assert_eq!(parse("제목 002_개정판", Some("제목"), ""), Some(("제목".into(), '권', 2, 2)));
    }
}

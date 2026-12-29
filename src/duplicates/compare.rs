//! Keep the file-name comparison used by the original folder scanner.
//! The matcher works on UTF-16 code units, just like the original JS strings.
use regex::Regex;
use std::{path::Path, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

static NUMBERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+(?:\.[0-9]+)?").unwrap());
static TERMS: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"만화책|만화|코믹스|e북|완결|합본|웹툰|단행본|시리즈|총집편|풀컬러|미완|(?-u:\b)(?:ebook|in|the|of|a|an)(?-u:\b)"
).unwrap());
static SYNONYMS: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?-u:\b)(?:블랙|black|화이트|white|레드|red|블루|blue|그린|green|love|hell|hero|heroes|king|god|dark|다크|new|super|dragon|hunter|master|legend|world|sword)(?-u:\b)"
).unwrap());
static SEPARATORS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}]+").unwrap());

pub(super) fn stem(path: &Path) -> Option<&str> {
    path.file_stem()?.to_str()
}

pub(super) fn numbers(stem: &str) -> String {
    let mut key = String::new();
    for token in NUMBERS.find_iter(stem) {
        let (whole, decimal) = token.as_str().split_once('.').unwrap_or((token.as_str(), ""));
        let digits = whole.trim_start_matches('0');
        key.push_str(if digits.is_empty() { "0" } else { digits });
        let fraction = decimal.trim_end_matches('0');
        if !fraction.is_empty() {
            key.push('.');
            key.push_str(fraction);
        }
        key.push('|');
    }
    key
}

pub(super) fn title(stem: &str) -> Vec<u16> {
    let lower = stem.nfc().collect::<String>().to_lowercase();
    let inside = |c: char| c.is_ascii_lowercase() || ('가'..='힣').contains(&c);
    let trimmed = TERMS.replace_all(&lower, |cap: &regex::Captures<'_>| {
        let term = cap.get(0).unwrap();
        if !term.as_str().is_ascii() && (lower[..term.start()].chars().next_back().is_some_and(inside)
            || lower[term.end()..].chars().next().is_some_and(inside)) {
            term.as_str().to_owned()
        } else {
            String::new()
        }
    });
    let mapped = SYNONYMS.replace_all(&trimmed, |cap: &regex::Captures<'_>| match &cap[0] {
        "블랙" | "black" => "검은",
        "화이트" | "white" => "흰",
        "레드" | "red" => "빨간",
        "블루" | "blue" => "파란",
        "그린" | "green" => "녹색",
        "love" => "사랑",
        "hell" => "지옥",
        "hero" | "heroes" => "영웅",
        "king" => "왕",
        "god" => "신",
        "dark" | "다크" => "어둠",
        "new" => "새로운",
        "super" => "슈퍼",
        "dragon" => "드래곤",
        "hunter" => "헌터",
        "master" => "마스터",
        "legend" => "전설",
        "world" => "세계",
        "sword" => "검",
        _ => unreachable!(),
    });
    SEPARATORS.replace_all(&mapped, "").encode_utf16().collect()
}

// Sum non-overlapping longest common blocks. Break ties by the first start
// position on each side. Use a single scratch row for the whole comparison.
pub(crate) fn matched(a: &[u16], b: &[u16], row: &mut [usize]) -> usize {
    if a.is_empty() || b.is_empty() { return 0; }
    row[..=b.len()].fill(0);
    let (mut left, mut right, mut longest) = (0, 0, 0);
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let len = if x == y { diagonal + 1 } else { 0 };
            diagonal = std::mem::replace(&mut row[j + 1], len);
            if len > longest {
                (left, right, longest) = (i + 1 - len, j + 1 - len, len);
            }
        }
    }
    if longest == 0 { return 0; }
    longest + matched(&a[..left], &b[..right], row)
        + matched(&a[left + longest..], &b[right + longest..], row)
}

fn score(count: usize, a: usize, b: usize) -> f64 {
    let min = a.min(b);
    let ratio = (2 * count) as f64 / (a + b) as f64;
    let contained = count as f64 / min as f64;
    let mut result = (ratio + contained) * 0.5;
    if contained >= 0.9 {
        result = result.max(0.75);
        if min <= 3 && ratio < 0.4 { result *= 0.8; }
    }
    result
}

pub(super) struct Title {
    pub units: Vec<u16>,
    sorted: Vec<u16>,
}

impl Title {
    pub fn new(units: Vec<u16>) -> Self {
        let mut sorted = units.clone();
        sorted.sort_unstable();
        Self { units, sorted }
    }

    // Only called for the same number tokens and at least one shared bigram.
    pub fn similarity(&self, other: &Self, row: &mut Vec<usize>) -> Option<u16> {
        if self.units == other.units { return Some(1000); }
        let (a, b) = (self.units.len(), other.units.len());
        let (mut left, mut right, mut common) = (0, 0, 0);
        while left < a && right < b {
            match self.sorted[left].cmp(&other.sorted[right]) {
                std::cmp::Ordering::Less => left += 1,
                std::cmp::Ordering::Greater => right += 1,
                std::cmp::Ordering::Equal => { left += 1; right += 1; common += 1; }
            }
        }
        if score(common, a, b) < 0.7 { return None; }
        row.resize(b + 1, 0);
        let ratio = score(matched(&self.units, &other.units, row), a, b);
        (ratio >= 0.7).then(|| (ratio * 1000.).round() as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_tokens_retain_boundaries_and_fractional_volumes() {
        assert_eq!(numbers("제002권 01.500화"), numbers("2권 1.5화"));
        assert_eq!(numbers("0권"), numbers("000.00권"));
        assert_ne!(numbers("12권"), numbers("1권 2권"));
        assert_ne!(numbers("제2권"), numbers("제2.5권"));
        assert_ne!(numbers("2화"), numbers(""));
    }

    #[test]
    fn normalization_and_matching_follow_legacy_rules() {
        assert_eq!(title("모험 1권 (완결)"), title(&"모험 1권".nfd().collect::<String>()));
        assert_eq!(title("The Black Sword 2"), title("검은 검 2"));
        assert_ne!(title("만화가 이야기"), title("가 이야기"));
        assert_eq!(title("東京の雪・2"), title("東京の雪 2"));
        let similarity = |a, b| Title::new(title(a)).similarity(&Title::new(title(b)), &mut vec![]);
        assert_eq!(similarity("여행 이야기 1", "여행 이야기 1"), Some(1000));
        assert!(similarity("모험 이야기(화질개선) 17권", "모험 이야기(스캔) 17권").is_some());
        assert!(similarity("여행 1권", "우주 탐험 1권").is_none());
        assert!(similarity("전설", "어느 바다의 아주 긴 전설").is_none());
    }
}

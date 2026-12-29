//! Keep the series used for grouping separate from a volume's number and extra edition.
use super::{folder, pad, stem};
use regex::{Captures, Regex};
use std::{path::Path, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

static PROCESSING: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:^|[\s_.-]|([0-9]))(?:waifu2x|(?:de)?noise[0-9]+|scale[\s_.-]*x?[0-9]+(?:[\s_.-][0-9]+)?)(?:$|[\s_.-])"
).unwrap());
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[(]([^\])]*)[\])]").unwrap());
static DECORATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
    r"(?i)\.(?:zip|cbz|cbr|rar|7z)$|[0-9]{4}(?:-[0-9]{2}-[0-9]{2}|년\s*[0-9]{1,2}월\s*[0-9]{1,2}일)",
    r"|(?:업로드|\+\s*[0-9]+)\s*$|[0-9]{3,5}\s*[x×]\s*[0-9]{3,5}(?:\s*px)?",
    r"|[0-9]+(?:\.[0-9]+)?\s*(?:px|pt|mb|gb|kb|k|p)(?-u:\b)",
    r"|(?:^|\s)[가-힣a-z]+(?:\s*(?:원작|그림|지음|작화|스토리|번역)|\s+글)(?:\s|$)",
    r"|(?-u:\be-?book\b)|e북|지원\s*사격|완결은\s*무료|\s외\s*[0-9]+편|(?:19|15)(?:금|\+|\))|N새글",
    r"|(?:고|저)화질판?|무료|워터마크(?:없음)?|단권|연재본|화질보정|확인불가|합본|단행본|스캔(?:\s*(?:단면|양면)|본|판)",
    r"|(?:^|[\s._-])(?:복사본|사본|copy(?:\s*[0-9]+)?)\s*$|완결[!?.~]*|完",
)).unwrap());
static NOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
    r"(?i)(프롤로그|prologue)|(에필로그|epilogue)|(특별편?|(?-u:\bspecial(?:\s+edition)?\b)|특장판)",
    r"|(외전|번외편?|side\s*story)|(스핀오프|spin[\s-]*off)|",
    r"(한정판|(?-u:\blimited(?:\s+edition)?\b))|(단편(?:\s*만화)?|short\s+story)"
)).unwrap());
static SEASON: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)((?:시즌|season|part)\s*[0-9]+(?:[.,][0-9]+)?)\s*[-_]\s*([0-9])"
).unwrap());
static STRUCTURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:시즌|season|part)\s*[0-9]+(?:[.,][0-9]+)?$|(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*(?:부|장|편)$"
).unwrap());
static PART_RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?:제\s*)?[0-9]+\s*(?:부|장|편)?\s*[~～–—-]\s*(?:제\s*)?[0-9]+\s*(?:부|장|편)(?:$|[\s._-])"
).unwrap());
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
    r"(?i)(?:(?:^|[\s._-])(?:(?<prefix>v|vol\.?|volume|c|ch\.?|chapter)|제)\s*|第)?",
    r"(?<number>[0-9]+(?:\.[0-9]+)?)(?:\s*[권화巻話]?\s*(?<dash>[~～–—-])\s*(?:제\s*|第)?(?<end>[0-9]+(?:\.[0-9]+)?))?",
    r"(?:\s*(?<unit>[권화巻話]))?"
)).unwrap());
static DELIMITER: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"[0-9]+(?:\.[0-9]+)?(?:\s*[:：]\s*[0-9]+(?:\.[0-9]+)?)+|[：:—/_+-]+"
).unwrap());

pub fn spinoff(name: &str) -> bool {
    static SPINOFF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)외전|번외|side\s*story|spin[\s-]*off").unwrap());
    SPINOFF.is_match(&name.nfc().collect::<String>())
}

#[derive(Default)]
struct Parsed {
    core: String,
    number: Option<(String, char)>,
    note: &'static str,
}

fn garbage(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("gigafile") || lower.starts_with("download")
        || (name.len() > 20 && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        || (name.len() > 15 && name.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, '-' | '_')))
}

// A trailing season, a ratio or a digit in X1999/SeriesX2 is part of the title.
pub(super) fn bare_number(title: &str, before: &str, number: &str) -> bool {
    !STRUCTURE.is_match(title) && !before.trim_end().ends_with([':', '：'])
        && (before.is_empty() || before.ends_with([' ', '-', '_', '.'])
            || number.starts_with('0') && number.len() > 1)
}

// Prefer a real unit or a volume/chapter prefix. A bare number must end the title.
fn extract_number(plain: &mut String, bracket: Option<&str>) -> Option<(String, char)> {
    let number = NUMBERED.captures_iter(plain).find(|c| {
        let m = c.get(0).unwrap();
        let rest = &plain[m.end()..];
        if c.name("unit").is_some() { return !rest.starts_with(|ch| ('가'..='힣').contains(&ch)); }
        if c.name("prefix").is_some() { return !rest.starts_with(char::is_alphanumeric); }
        rest.is_empty() && bare_number(plain, &plain[..m.start()], &c["number"])
    });
    let range = number.as_ref().map(|c| c.get(0).unwrap().range());
    let c = number.or_else(|| bracket.and_then(|value| NUMBERED.captures(value)))?;
    let mut value = c["number"].to_owned();
    if let Some(separator) = c.name("dash") {
        value.push_str(separator.as_str());
        value.push_str(&c["end"]);
    }
    let chapter = c.name("unit").map_or_else(
        || c.name("prefix").is_some_and(|p| p.as_str().starts_with(['c', 'C'])),
        |unit| matches!(unit.as_str(), "화" | "話"),
    );
    if let Some(range) = range { plain.replace_range(range, " "); }
    Some((value, if chapter { '화' } else { '권' }))
}

fn parse(name: &str) -> Parsed {
    let mut result = Parsed::default();
    let mut bracket = None;
    let plain = BRACKETS.replace_all(name, |c: &Captures<'_>| {
        let value = c[1].trim();
        if NOTE.is_match(value) {
            return format!(" {value} ");
        }
        if NUMBERED.find(value).is_some_and(|m| m.as_str() == value) {
            bracket = Some(value.to_owned());
        }
        " ".to_string()
    });
    let plain = DECORATION.replace_all(plain.trim(), " ");
    let plain = if let Some(c) = PROCESSING.captures(&plain) {
        let end = c.get(1).map_or_else(|| c.get(0).unwrap().start(), |digit| digit.end());
        &plain[..end]
    } else { &plain };
    // A short number followed by a long processing suffix is not a download ID.
    if garbage(plain.trim()) { return Parsed::default(); }
    let plain = NOTE.replace_all(plain, |c: &Captures<'_>| {
        let m = c.get(0).unwrap();
        if matches!(m.as_str(), "단편" | "특별" | "외전" | "번외")
            && plain[m.end()..].starts_with(|c| ('가'..='힣').contains(&c)) {
            return &plain[m.range()];
        }
        let labels = ["프롤로그", "에필로그", "특별편", "외전", "스핀오프", "한정판", "단편"];
        result.note = labels[c.iter().skip(1).position(|v| v.is_some()).unwrap()];
        " "
    });
    let plain = SEASON.replace_all(&plain, "$1 $2");
    let plain = PART_RANGE.replace_all(&plain, " ");
    let mut base = plain.trim_end_matches([' ', '.', '_', '-']).trim_end_matches(" 완").trim().to_owned();
    result.number = extract_number(&mut base, bracket.as_deref());
    let core = DELIMITER.replace_all(&base, |c: &Captures<'_>| {
        if c[0].starts_with(|c: char| c.is_ascii_digit()) { c[0].to_owned() } else { " ".into() }
    });
    let core = core.split_whitespace().filter(|s| !matches!(*s, "완" | "미완")).collect::<Vec<_>>().join(" ");
    if core.chars().any(char::is_alphabetic) && !matches!(core.to_ascii_lowercase().as_str(),
        "제" | "권" | "화" | "장" | "편" | "vol" | "v" | "c" | "ch" | "chapter" | "volume" | "root files")
    {
        result.core = core;
    }
    result
}

fn similar(a: &str, b: &str, threshold: f64) -> bool {
    if a.is_empty() || b.is_empty() { return false; }
    if a == b { return true; }
    // Ignore Latin release labels for a Korean match. English-only titles need the original text.
    let non_latin = |s: &str| s.chars().any(|ch| !ch.is_ascii() && ch.is_alphabetic());
    let strip_latin = non_latin(a) && non_latin(b);
    let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace() && !(strip_latin && c.is_ascii_alphabetic()))
        .collect::<String>().to_ascii_lowercase();
    let (left, right) = (compact(a), compact(b));
    // Archive members can exceed normal file-name limits. Bound the quadratic comparison.
    if left == right { return true; }
    let (left, right) = (left.encode_utf16().collect::<Vec<_>>(), right.encode_utf16().collect::<Vec<_>>());
    if left.len().max(right.len()) > 255 { return false; }
    let matches = crate::duplicates::matching_units(&left, &right, &mut vec![0; right.len() + 1]);
    (2 * matches) as f64 >= threshold * (left.len() + right.len()) as f64
}

fn directory_title(path: &Path) -> Option<String> {
    let core = parse(&folder(path)).core;
    (!matches!(core.to_ascii_lowercase().as_str(), "" | "temp" | "downloads" | "다운로드" |
        "새 폴더" | "새폴더" | "new folder" | "tmp" | "desktop" | "바탕 화면" | "바탕화면")).then_some(core)
}

pub struct BookTitle {
    pub series: String,
    pub base: String,
    source: Parsed,
}

impl BookTitle {
    pub fn resolve(path: &Path, first_member: Option<&str>) -> Self {
        let source = parse(&stem(path));
        let mut folders = path.ancestors().skip(1).take(2).filter_map(directory_title);
        let base = if source.core.is_empty() {
            static PAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
                r"(?i)^(?:p(?:age)?|img|image|scan|dsc|표지|앞표지|cover|frontcover|front|페이지)[ _.-]*[0-9]*$"
            ).unwrap());
            let inner = first_member.map(|m| stem(Path::new(m))).filter(|s| !PAGE.is_match(s))
                .map(|s| parse(&s).core).unwrap_or_default();
            match folders.next() {
                Some(parent) if inner.is_empty() || similar(&parent, &inner, 0.4) => parent,
                _ if !inner.is_empty() => inner,
                _ => "제목없음_수정필요".into(),
            }
        } else {
            // A shelving folder can resemble a book (e.g. "books" and "Works").
            // Accept its spelling only if it contains the actual name.
            let key = |s: &str| s.split_whitespace().collect::<String>().to_lowercase();
            let title = key(&source.core);
            folders.find(|folder| key(folder).contains(&title) && similar(&source.core, folder, 0.5))
                .unwrap_or_else(|| source.core.clone())
        };
        let series = if source.core.is_empty() { base.clone() } else { source.core.clone() };
        Self { series, base, source }
    }

    pub fn distinct_leaf(&self, original: &str) -> Option<String> {
        let leaf = original.rsplit('/').next().unwrap_or(original).nfc().collect::<String>();
        let inner = parse(&leaf);
        (!inner.core.is_empty() && inner.number.is_none() && inner.note.is_empty()
            && !similar(&inner.core, &self.base, 0.5)).then_some(inner.core)
    }

    pub fn suggested(&self, original: Option<&str>, count: usize) -> String {
        let mut inner;
        let parsed = if let Some(original) = original {
            let path = original.nfc().collect::<String>();
            let (parent, leaf) = path.rsplit_once('/').unwrap_or(("", &path));
            inner = parse(leaf);
            if !parent.is_empty() && !STRUCTURE.is_match(&inner.core) {
                let top = parse(parent.rsplit('/').next().unwrap()).core;
                if STRUCTURE.is_match(&top) && (inner.core.is_empty() || similar(&top, &inner.core, 0.5)) {
                    inner.core = top;
                }
            }
            if count == 1 && inner.number.is_none() && inner.note.is_empty() && !STRUCTURE.is_match(&inner.core) {
                &self.source
            } else { &inner }
        } else { &self.source };
        let structure = STRUCTURE.find(&parsed.core);
        let mut title = if structure.is_some_and(|m| m.start() == 0) {
            if self.base.ends_with(&parsed.core) { self.base.clone() }
            else { format!("{} {}", self.base, parsed.core) }
        } else if !parsed.core.is_empty()
            && (structure.is_some() || parsed.number.is_some() && !similar(&parsed.core, &self.base, 0.5))
        {
            parsed.core.clone()
        } else { self.base.clone() };
        let note = if count == 1 && parsed.note.is_empty() { self.source.note } else { parsed.note };
        let number = if count == 1 && parsed.number.is_none() { &self.source.number } else { &parsed.number };
        if !note.is_empty() && (note != "단편" || number.is_some()) {
            title.push(' ');
            title.push_str(match (crate::interface::current(), note) {
                (1, "프롤로그") => "Prologue",
                (1, "에필로그") => "Epilogue",
                (1, "특별편") => "Special",
                (1, "외전") => "Side Story",
                (1, "스핀오프") => "Spin-off",
                (1, "한정판") => "Limited Edition",
                (1, "단편") => "Short Story",
                _ => note,
            });
        }
        if let Some((number, unit)) = number {
            title.push(' ');
            let number = pad(number, count.to_string().len().max(2));
            title.push_str(&super::numbered(&number, *unit == '화'));
        }
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(source: &str) -> BookTitle {
        BookTitle::resolve(&Path::new("/books").join(source), None)
    }

    #[test]
    fn series_removes_release_markers_and_volume_numbers_only() {
        for (name, series) in [
            ("씨앗 여행 013권 (완결).cbz", "씨앗 여행"),
            ("씨앗 여행 시즌 2.zip", "씨앗 여행 시즌 2"),
            ("작품01.zip", "작품"), ("작품 03.zip", "작품"), ("작품 Vol. 4.zip", "작품"),
            ("만화 외전 1화 [릴리즈그룹].cbr", "만화"),
            ("[황성] 혈로행 1-2부 完 (UP) (1080px) - 복사본.zip", "혈로행"),
            ("황천의 츠가이 1~10.zip", "황천의 츠가이"),
            ("0.5인분의 연인 01권.cbz", "0.5인분의 연인"),
            ("86 에이티식스 01권.zip", "86 에이티식스"),
            ("북두의 권 세기말 드라마 촬영전 제1권.zip", "북두의 권 세기말 드라마 촬영전"),
            ("「어서 와, 아빠」 01권.cbz", "「어서 와, 아빠」"),
            ("작품명 홍길동 그림 2024-01-02 1~3권 합본.zip", "작품명"),
            ("작품 01권 2부.zip", "작품 2부"),
            ("원피스 07권 1920x1080.zip", "원피스"),
            ("원피스 08권 1200 × 1800px.cbz", "원피스"),
            ("Series 01 (Special Edition).zip", "Series"),
            ("쉬운 문제1권.zip", "쉬운 문제"),
            ("어쩌다 보니 특별한 하루 03권.zip", "어쩌다 보니 특별한 하루"),
        ] {
            assert_eq!(book(name).series, series, "{name}");
        }
        for text in ["에녹 제2부대의 배고픈 원정 밥", "Re 제로부터 시작하는 이세계 생활 제5장",
            "북두의 권", "사이코 메트러 2부", "시리즈 시즌 2", "단편선", "Noise", "Raw Story",
            "A Different Scale", "Series X2", "SeriesX2", "X1999"]
        {
            let source = book(&format!("{text}.cbz"));
            assert_eq!(source.series, text);
            assert_eq!(source.suggested(None, 1), text);
        }
    }

    #[test]
    fn numbers_in_a_ratio_are_never_volumes_even_with_decomposed_korean() {
        for ratio in ["1：5", "1:5", "1 ： 5", "1.5：2.5"] {
            let base = format!("남녀비 {ratio} 세계에서도 평범하게 살 수 있을 줄 알았어？");
            for (input, expected) in [("", ""), (" 2.5권", " 02.5권"), (" 1~3권", " 01~03권"),
                (" 12화", " 12화"), (" 02", " 02권"), (" (03)", " 03권")]
            {
                let title = book(&format!("{base}{input}.zip").nfd().collect::<String>());
                assert_eq!(title.series, base);
                assert_eq!(title.suggested(None, 1), format!("{base}{expected}"));
            }
        }
    }

    #[test]
    fn unnumbered_leaves_use_the_archive_title_and_localized_special_label() {
        let series = book("Series.zip");
        assert_eq!(series.suggested(Some("One"), 2), "Series");
        assert_eq!(series.suggested(Some("Two"), 2), "Series");
        assert_eq!(series.suggested(Some("단편"), 2), "Series");
        assert_eq!(series.suggested(Some("One 외전"), 2), "Series 외전");
        crate::interface::with_language(1, || {
            assert_eq!(series.suggested(Some("One 외전"), 2), "Series Side Story");
            assert_eq!(series.suggested(Some("프롤로그"), 2), "Series Prologue");
            assert_eq!(series.suggested(Some("단편 2권"), 2), "Series Short Story v02");
        });
    }

    #[test]
    fn volume_names_keep_parts_and_ignore_image_processing_parameters() {
        let title = book("프랑켄 프랑 번역본.zip");
        for (leaf, expected) in [
            ("프랑켄프랑 01waifu2x_noise2", "프랑켄 프랑 번역본 01권"),
            ("프랑켄프랑 05_waifu2x_noise2_scale_x0_8", "프랑켄 프랑 번역본 05권"),
            ("05_waifu2x_noise2_scale_x0_8", "프랑켄 프랑 번역본 05권"),
            ("프랑켄프랑 08_WAIFU2X_NOISE2_SCALE_X1_4", "프랑켄 프랑 번역본 08권"),
            ("다른 작품 03권_noise2_scale_x0_7", "다른 작품 03권"),
            ("다른 작품 03권 waifu2x scale x0 7", "다른 작품 03권"),
            ("다른 작품 03권_scale_x0_7", "다른 작품 03권"),
            ("마린블루스 시즌2,5-1_waifu2x_noise2", "마린블루스 시즌2,5 01권"),
            ("마린블루스 시즌2.5-2권_waifu2x_scale_x0_7", "마린블루스 시즌2.5 02권"),
            ("Series Season 2-3_waifu2x_noise2", "Series Season 2 03권"),
            ("3", "프랑켄 프랑 번역본 03권"), ("chapter 3", "프랑켄 프랑 번역본 03화"),
            ("외전", "프랑켄 프랑 번역본 외전"), ("제1권～제3권", "프랑켄 프랑 번역본 01～03권"),
        ] {
            assert_eq!(title.suggested(Some(leaf), 12), expected, "{leaf}");
        }
        assert_eq!(book("씨앗 여행.zip").suggested(Some("씨앗 여행 6화"), 1), "씨앗 여행 06화");
        assert_eq!(book("혈로행.zip").suggested(Some("혈로행 2부 01-14권 完/01권"), 2), "혈로행 2부 01권");
        assert_eq!(book("혈로행.zip").suggested(Some("2부/01권"), 2), "혈로행 2부 01권");
        assert_eq!(book("혈로행 2부.zip").suggested(Some("2부/01권"), 2), "혈로행 2부 01권");
        assert_eq!(book("시리즈 1권.zip").suggested(Some("외전"), 1), "시리즈 외전 01권");
        assert_eq!(book("작품 01권 2부.zip").suggested(None, 1), "작품 2부 01권");
        assert_eq!(book("Series 01 (Special Edition).zip").suggested(None, 1), "Series 특별편 01권");
        assert_eq!(book("Works Vol 1.zip").suggested(None, 1), "Works 01권");
    }

    #[test]
    fn numbered_or_opaque_archives_look_inside_and_skip_generic_folders() {
        for (path, inner, expected) in [
            ("/books/숫자권 시리즈/01.cbz", "001.jpg", "숫자권 시리즈"),
            ("/서가/원작/다운로드/02.cbz", "page_0001.jpg", "원작"),
            ("/서가/다운로드/02.cbz", "내부 제목 001.jpg", "내부 제목"),
            ("/서가/씨앗 여행/01.zip", "씨앗여행 001.jpg", "씨앗 여행"),
            ("/서가/모음/abcdef0123456789abcdef0123456789.zip", "새 작품 01권.cbz", "새 작품"),
        ] {
            let title = BookTitle::resolve(Path::new(path), Some(inner));
            assert_eq!(title.series, expected, "{path}");
        }
    }
}

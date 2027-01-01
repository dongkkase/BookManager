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
    r"|(?:^|[\s._-])(?:복사본|사본|copy(?:\s*[0-9]+)?)\s*$",
)).unwrap());
static COMPLETION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[\s._+-])(?:완결|완|完)").unwrap());
static NOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
    r"(?i)(프롤로그|prologue)|(에필로그|epilogue)|(특별편?|(?-u:\bspecial(?:\s+edition)?\b)|특장판)",
    r"|(외전|번외편?|side\s*story)|(스핀오프|spin[\s-]*off)|",
    r"(한정판|(?-u:\blimited(?:\s+edition)?\b))|(단편(?:\s*만화)?|short\s+story)"
)).unwrap());
static SEASON: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)((?:시즌|season)\s*([0-9]+(?:[.,][0-9]+)?))\s*([-_])\s*([0-9]+(?:\.[0-9]+)?)"
).unwrap());
static SEASON_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:시즌|season|part)\s*[0-9]+(?:[.,][0-9]+)?$"
).unwrap());
static STRUCTURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*(?:부|장|편)$"
).unwrap());
static PART_RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"([0-9]+(?:\.[0-9]+)?)\s*([부장편])?(\s*[~～–—-]\s*)(제\s*)?[0-9]+(?:\.[0-9]+)?\s*[부장편](?:$|[\s._-])"
).unwrap());
static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?:^|[\s._-])(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*부(?:$|[\s._-])"
).unwrap());
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
    r"(?i)(?:(?:^|[\s._-])(?:(?<prefix>v|vol\.?|volume|c|ch\.?|chapter)|제)\s*|第)?",
    r"(?<number>[0-9]+(?:\.[0-9]+)?)(?:\s*(?<first_unit>[권화巻話])?\s*(?<dash>[~～–—-])\s*(?:제\s*|第)?(?<end>[0-9]+(?:\.[0-9]+)?))?",
    r"(?:\s*(?<unit>[권화巻話]))?"
)).unwrap());
static SERIES_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)\s+(?:(?:v|vol\.?|volume|c|ch\.?|chapter)\s*)?[0-9]+(?:\.[0-9]+)?$"
).unwrap());
static BARE_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)^(?:제|v|vol|ch|chapter|part|권|화|장|편|부)\.?\s*[0-9]*$"
).unwrap());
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
    // The group drops unmarked trailing numbers. The original title used
    // for the volume suggestion can still contain them.
    display: Option<String>,
    season_volume: bool,
    number: Option<(String, char)>,
    note: &'static str,
}

impl Parsed {
    fn title(&self) -> &str {
        self.display.as_deref().unwrap_or(&self.core)
    }

    fn series(&self) -> &str {
        if SEASON_END.is_match(self.title()) { return self.title(); }
        // Only the series loses a final " v3" or " Vol. 2". Keep it
        // for comparison with the parent and for the proposed filename.
        let title = self.title();
        let title = SERIES_SUFFIX.find(title).map_or(title, |m| &title[..m.start()]);
        if let Some((number, _)) = &self.number
            && let Some(prefix) = title.strip_suffix(number)
            && prefix.ends_with(char::is_alphabetic) && number.starts_with('0') && number.len() > 1 {
            return prefix;
        }
        title
    }
}

fn garbage(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("gigafile") || lower.starts_with("download")
        || (name.len() > 20 && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        || (name.len() > 15 && name.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, '-' | '_')))
}

fn season_label(before: &str) -> bool {
    let prefix = before.trim_end().to_ascii_lowercase();
    ["season", "part", "시즌", "파트"].iter().any(|s| prefix.ends_with(s))
}

// An explicit unit change accepts 모험1. For extraction a season
// number stays in the title while also supplying a fallback number.
pub(super) fn bare_number(title: &str, before: &str, number: &str, change_unit: bool) -> bool {
    if change_unit && (season_label(before) || PROCESSING.is_match(title)
        || before.split_whitespace().next_back().is_some_and(|word|
            matches!(word.to_ascii_lowercase().as_str(), "ch" | "chapter" | "vol" | "volume"))) {
        return true;
    }
    if SEASON_END.is_match(title) { return false; }
    !STRUCTURE.is_match(title) && !after_ratio_delimiter(before)
        && (!before.ends_with(char::is_alphanumeric) || number.starts_with('0') && number.len() > 1
            || change_unit && before.ends_with(|c| ('가'..='힣').contains(&c)))
}

fn after_ratio_delimiter(before: &str) -> bool {
    before.trim_end().strip_suffix([':', '：']).is_some_and(|left| left.trim_end().ends_with(|c: char| c.is_ascii_digit()))
}

// Explicit units take precedence over a prefix such as v3 and bare numbers.
fn volume_token(plain: &str) -> Option<Captures<'_>> {
    let mut fallback = None;
    for c in NUMBERED.captures_iter(plain) {
        let m = c.get(0).unwrap();
        let rest = &plain[m.end()..];
        if c.name("first_unit").is_some()
            || c.name("unit").is_some() && !rest.starts_with(|ch| ('가'..='힣').contains(&ch)) {
            return Some(c);
        }
        if fallback.is_some() || rest.trim_start().starts_with(['부', '장', '편']) { continue; }
        let before = &plain[..m.start()];
        if c.name("unit").is_some()
            || c.name("dash").is_some_and(|m| matches!(m.as_str(), "-" | "~")) && !after_ratio_delimiter(before)
            || c.name("prefix").is_some() && !rest.starts_with(char::is_alphanumeric)
            || rest.is_empty() && bare_number(plain, before, &c["number"], false) {
            fallback = Some(c);
        }
    }
    fallback
}

fn extract_number(plain: &mut String, bracket: Option<&str>) -> Option<(String, char)> {
    let number = volume_token(plain);
    let mut range = number.as_ref().map(|c| {
        let m = c.get(0).unwrap();
        // The dot before 제1권 or Vol. 1 belongs to the title.
        let mut start = m.start() + usize::from(m.as_str().starts_with('.'));
        let before = &plain[..start];
        if c.name("unit").is_some() && let Some(prefix) = before.trim_end().strip_suffix('제')
            && !prefix.ends_with(|c| ('가'..='힣').contains(&c)) {
            start = prefix.len();
        }
        start..m.end()
    });
    let c = number.or_else(|| bracket.and_then(|value| NUMBERED.captures(value)))?;
    // Separate units are independent matches. With 제1권~제3권,
    // the first supplies the number and only the separator survives.
    if let Some(first) = c.name("first_unit").filter(|m| matches!(m.as_str(), "권" | "화")) {
        let result = (c["number"].to_owned(), if first.as_str() == "화" { '화' } else { '권' });
        if let Some(span) = range {
            if c.name("unit").is_some() {
                plain.replace_range(span, &format!(" {} ", &c["dash"]));
            } else {
                plain.replace_range(span.start..first.end(), " ");
            }
        }
        return Some(result);
    }
    // A Korean word joined to 권 or 화 prevents a unit match in formatLeafName.
    let attached = range.as_ref().is_some_and(|span|
        plain[span.end..].starts_with(|ch| ('가'..='힣').contains(&ch)));
    let mut value = c["number"].to_owned();
    if let Some(separator) = c.name("dash") {
        // The range syntax accepts only ASCII tilde/hyphen and digits
        // immediately after the separator. In 제5~제8권 only 제8권 matches.
        let end = c.name("end").unwrap();
        let joined = matches!(separator.as_str(), "~" | "-")
            && (range.is_none() || plain[separator.end()..end.start()].trim().is_empty());
        if !joined {
            if c.name("unit").is_some() {
                value = end.as_str().to_owned();
                if let Some(span) = range.as_mut() { span.start = separator.end(); }
            } else {
                if c.name("prefix").is_none() { value = end.as_str().to_owned(); }
                range = None;
            }
        } else {
            if let Some(span) = range.as_mut() { span.start = c.name("number").unwrap().start(); }
            if c.name("prefix").is_none() && (c.name("unit").is_none() || attached) {
                value = end.as_str().to_owned();
            } else {
                value.push_str(separator.as_str());
                value.push_str(end.as_str());
            }
        }
    } else if c.name("prefix").is_some() {
        if c.name("unit").is_some() {
            if let Some(span) = range.as_mut() { span.start = c.name("number").unwrap().start(); }
        } else {
            range = None;
        }
    }
    let chapter = c.name("unit").map_or_else(
        || c.name("prefix").is_some_and(|p| p.as_str().starts_with(['c', 'C'])),
        |unit| matches!(unit.as_str(), "화" | "話") && !attached,
    );
    if let Some(range) = range { plain.replace_range(range, " "); }
    Some((value, if chapter { '화' } else { '권' }))
}

fn core_words(text: &str) -> String {
    static START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^완결[!?.~]*").unwrap());
    let clean = COMPLETION.replace_all(text, |c: &Captures<'_>| {
        let m = c.get(0).unwrap();
        let tail = &text[m.end()..];
        if tail.is_empty() || tail.starts_with(|ch: char| ch.is_whitespace() || "._-+".contains(ch)) {
            " "
        } else { &text[m.range()] }
    });
    let plain = clean.trim().replace("完", "");
    let plain = match plain.find("완결") {
        Some(0) => START.replace(&plain, ""),
        Some(at) => std::borrow::Cow::Borrowed(&plain[..at]),
        None => std::borrow::Cow::Borrowed(plain.as_str()),
    };
    let words = DELIMITER.replace_all(&plain, |c: &Captures<'_>| {
        if c[0].starts_with(|c: char| c.is_ascii_digit()) { c[0].to_owned() } else { " ".into() }
    });
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse(name: &str) -> Parsed {
    let mut result = Parsed::default();
    let mut bracket = None;
    let plain = BRACKETS.replace_all(name, |c: &Captures<'_>| {
        let value = c[1].trim();
        if value == "한정판" {
            result.note = "한정판";
            return " ".to_owned();
        }
        if NOTE.is_match(value) && value != "특별판" {
            return format!(" {value} ");
        }
        let value = value.strip_prefix('#').unwrap_or(value);
        if NUMBERED.find(value).is_some_and(|m| m.as_str() == value) {
            bracket = Some(value.to_owned());
        }
        " ".to_string()
    });
    let plain = DECORATION.replace_all(plain.trim(), |c: &Captures<'_>| match &c[0] {
        token if token.starts_with('+') => {
            bracket = Some(token[1..].trim().to_owned());
            " "
        }
        "단행본" | "단권" | "연재본" | "고화질" | "저화질" => "",
        _ => " ",
    });
    let plain = if let Some(c) = PROCESSING.captures(&plain) {
        let end = c.get(1).map_or_else(|| c.get(0).unwrap().start(), |digit| digit.end());
        &plain[..end]
    } else { &plain };
    // A short number followed by a long processing suffix is not a download ID.
    if garbage(plain.trim()) { return Parsed::default(); }
    // Extract the number before removing completion markers. A marker
    // can terminate the title even when the number follows it.
    let plain = NOTE.replace_all(plain, |c: &Captures<'_>| {
        let m = c.get(0).unwrap();
        if m.as_str() == "특별" && plain[m.end()..].starts_with('판') { return ""; }
        if m.as_str() == "단편" && plain[m.end()..].starts_with('선') { return &plain[m.range()]; }
        if matches!(m.as_str(), "특별" | "외전" | "번외")
            && plain[m.end()..].starts_with(|c| ('가'..='힣').contains(&c)) {
            return &plain[m.range()];
        }
        let labels = ["프롤로그", "에필로그", "특별편", "외전", "스핀오프", "한정판", "단편"];
        let label = labels[c.iter().skip(1).position(|v| v.is_some()).unwrap()];
        if label != "스핀오프" { result.note = label; }
        if m.as_str() == "한정판" { &plain[m.range()] } else { "" }
    });
    // The title keeps the season. An explicit unit after a hyphen
    // makes the original pair a range in formatLeafName.
    let mut season_range = None;
    let plain = SEASON.replace_all(&plain, |c: &Captures<'_>| {
        result.season_volume = true;
        let rest = plain[c.get(0).unwrap().end()..].trim_start();
        if &c[3] == "-" && let Some(unit @ ('권' | '화')) = rest.chars().next()
            && !rest[unit.len_utf8()..].starts_with(|c| ('가'..='힣').contains(&c)) {
            let start = c[2].rsplit(',').next().unwrap();
            season_range = Some((format!("{start}-{}", &c[4]), unit));
        }
        format!("{} {}", &c[1], &c[4])
    });
    // The legacy parser strips structural numbers separately from the
    // title. In 1~3부 only 3부 is stripped, so 1 remains as a fallback.
    let mut part_number = None;
    let plain = PART_RANGE.replace_all(&plain, |c: &Captures<'_>| {
        let first = c.get(2).map(|m| m.as_str());
        let separator = &c[3];
        if first.is_none() || !separator.starts_with(char::is_whitespace) && !separator.starts_with('-') {
            part_number = Some((c[1].to_owned(), '권'));
        }
        if c.get(4).is_none() && (first.is_none() && matches!(separator.trim(), "-" | "~")
            || first == Some("부") && separator.trim() == "~") {
            " "
        } else {
            &plain[c.get(0).unwrap().range()]
        }
    });
    let raw = plain.trim_end_matches([' ', '_', '-']).trim();
    let mut base = raw.to_owned();
    result.number = season_range.or(extract_number(&mut base, bracket.as_deref())).or(part_number);
    if result.number.is_none() && !STRUCTURE.is_match(raw) {
        // An unmarked number can precede a subtitle or a trailing dot.
        // Ignore ratios, image processing flags and digits in words.
        if let Some(m) = super::NUMBER.find_iter(raw).filter(|m| {
            let head = &raw[..m.start()];
            let tail = &raw[m.end()..];
            !after_ratio_delimiter(head) && !tail.trim_start().starts_with([':', '：'])
                && (!head.ends_with(char::is_alphanumeric)
                    || tail.is_empty() && head.ends_with(|c| ('가'..='힣').contains(&c))
                    || season_label(head))
                && !tail.starts_with(char::is_alphabetic)
        }).last() {
            result.number = Some((m.as_str().into(), '권'));
        }
    }
    // An attached numeric marker may have been skipped in favour of a
    // later unit (제1권부터 제3권). Neither marker belongs in the title.
    static REMAINING: LazyLock<Regex> = LazyLock::new(|| Regex::new(
        r"(?:^제\s*|[\s._-]제\s*)?[0-9]+(?:\.[0-9]+)?\s*[권화]"
    ).unwrap());
    let core = if base.contains(['권', '화']) && result.number.is_some() {
        core_words(&REMAINING.replace_all(&base, " "))
    } else { core_words(&base) };
    if core.chars().any(char::is_alphabetic) && !core.eq_ignore_ascii_case("root files")
        && (result.number.is_none() || !matches!(core.as_str(), "권" | "화" | "장" | "편"))
    {
        if let Some((number, _)) = &result.number && matches!(result.note, "" | "외전") && raw.ends_with(number)
            && !result.season_volume && !number.contains(['~', '-'])
            && !DELIMITER.find_iter(raw).any(|m| m.as_str().starts_with(|c: char| c.is_ascii_digit()))
            && raw.strip_suffix(number).is_some_and(|prefix| prefix.trim_end() == base.trim_end()) {
            result.display = Some(core_words(raw));
        }
        result.core = core;
    }
    result
}

fn similar(a: &str, b: &str, threshold: f64) -> bool {
    if a.is_empty() || b.is_empty() { return false; }
    if a == b { return true; }
    // Match getSimilarity, including its case-sensitive fallback when
    // removing Latin letters leaves either title empty.
    let compact = |s: &str| BRACKETS.replace_all(s, "").chars()
        .filter(|c| !c.is_whitespace() && !c.is_ascii_alphabetic()).collect::<String>();
    let (mut left, mut right) = (compact(a), compact(b));
    if left.is_empty() || right.is_empty() {
        left = a.split_whitespace().collect();
        right = b.split_whitespace().collect();
    }
    // Archive members can exceed normal file-name limits. Bound the quadratic comparison.
    if left == right { return true; }
    let (left, right) = (left.encode_utf16().collect::<Vec<_>>(), right.encode_utf16().collect::<Vec<_>>());
    if left.len().max(right.len()) > 255 { return false; }
    let matches = crate::duplicates::matching_units(&left, &right, &mut vec![0; right.len() + 1]);
    (2 * matches) as f64 >= threshold * (left.len() + right.len()) as f64
}

fn directory_title(path: &Path) -> Option<String> {
    let parsed = parse(&folder(path));
    let core = parsed.display.unwrap_or(parsed.core);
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
        let stem_name = stem(path);
        let source = parse(&stem_name);
        // If cleaning leaves only a unit (제1권) or an edition marker
        // and no usable core, legacy2 compares the original stem instead.
        static UNIT_TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
            r"^(?:제\s*)?[0-9]+(?:\.[0-9]+)?(?:(?:\s*[권화]?\s*-\s*(?:제\s*)?|\s*~\s*)[0-9]+(?:\.[0-9]+)?)?\s*[권화]$"
        ).unwrap());
        if source.core.is_empty() && source.number.is_some() && !garbage(&stem_name)
            && (BRACKETS.is_match(&stem_name) || !source.note.is_empty()
                || UNIT_TITLE.is_match(&stem_name))
            && BRACKETS.replace_all(&stem_name, "").chars().any(char::is_alphabetic) {
            return Self { series: String::new(), base: stem_name, source };
        }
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
            // A folder match is based on the complete title, before the
            // series loses its trailing number. Try the nearest folder first.
            let title = source.title();
            let compare = if title.is_ascii() && NUMBERED.captures(&stem_name)
                .is_some_and(|c| c.name("prefix").is_some()) {
                stem_name.as_str()
            } else { title };
            folders.find(|folder| similar(compare, folder, 0.5)).unwrap_or_else(|| title.to_owned())
        };
        let series = if source.core.is_empty() { base.clone() } else { source.series().to_owned() };
        Self { series, base, source }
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
            &inner
        } else if count == 1 {
            &self.source
        } else {
            // Top-level pages have no leaf title when there are also subfolders.
            inner = Parsed::default();
            &inner
        };
        let structure = parsed.number.as_ref().and_then(|_| STRUCTURE.find(&parsed.core));
        // Compare the complete title first. Only a space, hyphen or underscore
        // separates a repeated number from a different series. A dot stays
        // with the number, as in “모험.01 01권” inside a collection.
        let display = parsed.title();
        let season = SEASON_END.find(display);
        let part_only = BARE_PREFIX.is_match(display) || season.is_some_and(|m|
            m.start() == 0 && display.to_ascii_lowercase().starts_with("part"));
        let mut title = if structure.is_some_and(|m| m.start() == 0) {
            if self.base.ends_with(&parsed.core) { self.base.clone() }
            else { format!("{} {}", self.base, parsed.core) }
        } else if parsed.number.is_some() && PART.is_match(display) && !PART.is_match(&self.base)
            && similar(display, &self.base, 0.5) {
            display.to_owned()
        } else if !parsed.core.is_empty()
            && (parsed.season_volume
                || parsed.number.is_some() && !part_only && !similar(display, &self.base, 0.5))
        {
            if !parsed.season_volume && let Some((n, _)) = &parsed.number
                && let Some(prefix) = display.strip_suffix(n) && !prefix.trim().is_empty() && prefix.ends_with(char::is_whitespace) {
                prefix.trim_end().to_owned()
            } else if parsed.number.as_ref().is_some_and(|(n, _)| display.strip_suffix(n)
                .is_some_and(|prefix| !prefix.ends_with(char::is_whitespace))) {
                display.to_owned()
            } else { parsed.core.clone() }
        } else { self.base.clone() };
        let note = parsed.note;
        let number = &parsed.number;
        // formatLeafName appends the special label first. applyLangFormat
        // only moves the suffixes it recognises in the selected language.
        let convert = number.is_some() || title.ends_with(['.', '~'])
            || self.source.display.is_some() && title == self.base;
        if let Some((number, unit)) = number {
            let width = count.to_string().len().max(2);
            // A decimal in a range is padded as a whole, not by its integer part.
            let number = if let Some((i, sep)) = number.match_indices(['~', '-']).next() {
                format!("{:0>width$}{sep}{:0>width$}", &number[..i], &number[i + 1..])
            } else { pad(number, width) };
            title.push(' ');
            if crate::interface::current() == 1 {
                title.push_str(if *unit == '화' { "Ch " } else { "v" });
                title.push_str(&number);
            } else {
                title.push_str(&number);
                title.push(*unit);
            }
        }
        if !note.is_empty() && (note != "단편" || number.is_some()) {
            title.push(' ');
            title.push_str(match (crate::interface::current(), note) {
                (1, "프롤로그") => "Prologue",
                (1, "에필로그") => "Epilogue",
                (1, "특별편") => "Special",
                (1, "외전") => "Side Story",
                (1, "한정판") => "Limited Edition",
                (1, "단편") => "Short Story",
                _ => note,
            });
        }
        if convert { super::localized(&title, None) } else { title }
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
            "북두의 권", "사이코 메트러 2부", "단편선", "Noise", "Raw Story",
            "A Different Scale", "Series X2", "SeriesX2", "X1999"]
        {
            let source = book(&format!("{text}.cbz"));
            assert_eq!(source.series, text);
            assert_eq!(source.suggested(None, 1), text);
        }
    }

    #[test]
    fn season_number_supplies_the_legacy_suffix_without_changing_the_series() {
        for (stem, expected) in [("시즌2", "시즌2 02권"), ("시리즈 시즌 2", "시리즈 시즌 2 02권"),
            ("Series Season 3", "Series Season 3 03권"), ("Part 1", "Part 1 01권")] {
            let source = book(&format!("{stem}.cbz"));
            assert_eq!(source.series, stem);
            assert_eq!(source.suggested(None, 1), expected);
        }
        let bundle = book("00 모험 묶음.zip");
        for (name, expected) in [
            ("시즌2", "시즌2 02권"), ("시즌 2", "시즌 02권"), ("시즌 1 외전", "시즌 외전 01권"),
            ("모험 시즌2 03권", "모험 시즌2 03권"), ("모험 시즌2-3", "모험 시즌2 03권"),
            ("모험 시즌3-01권", "모험 시즌3 03-01권"), ("여름1~5", "여름 05권"),
            ("겨울 제1권~제3권", "겨울 ~ 01권"), ("여름1권~5권", "여름 ~ 01권"),
            ("겨울 2화-5화", "겨울 02화"), ("모험 1부", "00 모험 묶음"),
            ("모험 제2부", "00 모험 묶음"), ("겨울 1편", "00 모험 묶음"),
            ("봄 1~3부", "봄 01권"), ("봄 1부~3부", "봄 01권"),
            ("봄 1~3부 04권", "봄 04권"), ("봄 제1부~제3부", "봄 제1부~제3부 01권"),
            ("여름제1권~제5권", "여름제 ~ 01권"), ("겨울 1~3권", "겨울 01~03권"),
            ("여름1-5 미완", "여름 미완 05권"), ("여름 1.5~2.5권", "여름 1.5~2.5권"),
        ] {
            assert_eq!(bundle.suggested(Some(name), 12), expected, "{name}");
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
            assert_eq!(series.suggested(Some("단편 2권"), 2), "Series v02 Short Story");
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
            ("마린블루스 시즌2.5-2권_waifu2x_scale_x0_7", "마린블루스 시즌2.5 2.5-02권"),
            ("Series Season 2-3_waifu2x_noise2", "Series Season 2 03권"),
            ("3", "프랑켄 프랑 번역본 03권"), ("chapter 3", "프랑켄 프랑 번역본 03화"),
            ("외전", "프랑켄 프랑 번역본 외전"), ("제1권～제3권", "프랑켄 프랑 번역본 01권"),
        ] {
            assert_eq!(title.suggested(Some(leaf), 12), expected, "{leaf}");
        }
        assert_eq!(book("씨앗 여행.zip").suggested(Some("씨앗 여행 6화"), 1), "씨앗 여행 06화");
        assert_eq!(book("혈로행.zip").suggested(Some("혈로행 2부 01-14권 完/01권"), 2), "혈로행 2부 01권");
        assert_eq!(book("혈로행.zip").suggested(Some("2부/01권"), 2), "혈로행 2부 01권");
        assert_eq!(book("혈로행 2부.zip").suggested(Some("2부/01권"), 2), "혈로행 2부 01권");
        assert_eq!(book("시리즈 1권.zip").suggested(Some("외전"), 1), "시리즈 외전");
        assert_eq!(book("작품 01권 2부.zip").suggested(None, 1), "작품 2부 01권");
        assert_eq!(book("Series 01 (Special Edition).zip").suggested(None, 1), "Series 특별편 01권");
        assert_eq!(book("Works Vol 1.zip").suggested(None, 1), "Works Vol 1 01권");
    }

    #[test]
    fn keep_initial_lowercase_letters_and_a_title_ending_in_je() {
        // Avoid a similar parent ("books") overriding "book".
        let resolve = |name: &str| BookTitle::resolve(&Path::new("/자료/보관함").join(format!("{name}.zip")), None);
        for (name, expected) in [
            ("book", "book"), ("book 1권", "book 01권"), ("flower 02권", "flower 02권"),
            ("쉬운 문제1권", "쉬운 문제 01권"), ("쉬운 문제 1권", "쉬운 문제 01권"),
            ("쉬운 문제 제1권", "쉬운 문제 01권"), ("어제2화", "어제 02화"),
            ("쉬운 문제1권~제3권", "쉬운 문제 ~ 01권"),
        ] {
            let title = resolve(name);
            assert_eq!(title.suggested(None, 1), expected, "{name}");
        }
        let book = resolve("book");
        assert_eq!(book.suggested(Some("1권"), 2), "book 01권");
        assert_eq!(book.suggested(Some("2권"), 2), "book 02권");
    }

    #[test]
    fn parent_similarity_uses_the_complete_title_before_series_grouping() {
        for (path, expected) in [
            ("/서고/보관함/서울 01권.zip", "서고 01권"),
            ("/서고/서울시/서울 01권.zip", "서울시 01권"),
            ("/서고/보관함/서울 01.zip", "서울 01 01권"),
            ("/서고/보관함/서울.01.zip", "서울.01 01권"),
            ("/자료/모험/모험.01.zip", "모험 01권"),
            ("/.tmpAbcd/보관함/모험..zip", ".tmpAbcd"),
            ("/.tmpA123/보관함/모험..zip", "모험 .권"),
            ("/자료/모험 02/모험 02권.zip", "모험 02 02권"),
        ] {
            let title = BookTitle::resolve(Path::new(path), None);
            assert_eq!(title.suggested(None, 1), expected, "{path}");
        }
    }

    #[test]
    fn nested_page_folder_retains_the_english_prefix_of_a_matching_ancestor() {
        for (dir, expected) in [
            ("bm-interop-5j2AtN", "bm interop 5j2AtN"),
            ("bm-interop-書庫試驗用-5j2AtN", "Series 02권"),
        ] {
            let path = Path::new(dir).join("books/Series 02.zip");
            let title = BookTitle::resolve(&path, Some("Three/003.png"));
            assert_eq!(title.suggested(Some("Three"), 1), expected);
        }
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

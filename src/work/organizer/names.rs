//! Organizer naming works on stems. Only execution adds an extension.
use std::{path::{Path, PathBuf},sync::LazyLock};
use regex::{Regex,Captures};
use unicode_normalization::UnicodeNormalization;

static NUMBER:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[0-9]+(?:\.[0-9]+)?").unwrap());
static TOKEN:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"((?:제\s*)?[0-9]+(?:\.[0-9]+)?(?:\s*권)?\s*[~～\-–—]\s*(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*권|(?:제\s*)?[0-9]+(?:\.[0-9]+)?\s*권)").unwrap());
mod title;
pub(super) use title::{BookTitle, spinoff};

pub fn safe(value:&str)->String {
    value.replace(['\\','/',':','*','?','"','<','>','|'],"_")
        .trim_start_matches(|c:char|c.is_whitespace() || matches!(c,'.'|'_'|'-')).trim().nfc().collect()
}

// The filename extension protects title punctuation. A generated directory
// has no extension, so a terminal dot would fail the Windows path checks.
pub(super) fn output_folder(title: &str) -> String {
    safe(title).trim_end_matches(['.', ' ']).to_owned()
}

pub fn stem(path:&Path)->String {
    path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect()
}

pub fn folder(path:&Path)->String {
    path.file_name().unwrap_or_default().to_string_lossy().nfc().collect()
}

// The editable field accepts either separator, even before its path exists.
pub(super) fn action_folder_name(path: &Path) -> Option<&str> {
    let tail = path.to_str()?.trim().trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next()?.trim();
    let drive = matches!(tail.as_bytes(), [letter, b':'] if letter.is_ascii_alphabetic());
    (!drive && !matches!(tail, "" | "." | "..")).then_some(tail)
}

fn numbered(value: &str, chapter: bool) -> String {
    match crate::interface::current() {
        1 => format!("{}{value}", if chapter { 'c' } else { 'v' }),
        2 => format!("{value}{}", if chapter { '話' } else { '巻' }),
        _ => format!("{value}{}", if chapter { '화' } else { '권' }),
    }
}

// Only the final unit is changed in a two-unit range (제1권~제3권).
// Keep the permissive fallback for punctuation such as "모험 .권".
fn localized(name: &str, chapter: Option<bool>) -> String {
    static SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
        r"(?i)^(?<base>.*?)(?<prefix>(?:^|\s+)(?:vol(?:ume)?\.?|ch(?:apter)?\.?|[vc제])\s*|第\s*)?\s*",
        r"(?<number>(?<start>[0-9]+(?:\.[0-9]+)?)\s*(?<dash>[~～–—-])\s*[제第vc]?\s*(?<end>[0-9]+(?:\.[0-9]+)?)|[0-9.~-]+)\s*",
        r"(?<unit>권|화|巻|話|vol\.?|ch\.?|volume|chapter)?",
        r"(?:\s*(?<note>외전|번외|side\s*story|spin[\s-]*off|special|특별편|한정판|limited(?:\s+edition)?))?\s*$"
    )).unwrap());
    let Some(c) = SUFFIX.captures(name) else { return name.trim().to_owned(); };
    if chapter.is_some() && c.name("prefix").is_none() && c.name("unit").is_none()
        && c["number"].starts_with(|ch: char| ch.is_ascii_digit()) {
        let stem = c.name("note").map_or(name, |note| name[..note.start()].trim_end());
        let before = &name[..c.name("number").unwrap().start()];
        if !title::bare_number(stem, before, &c["number"], true) { return name.trim().to_owned(); }
    }
    let is_chapter = chapter.unwrap_or_else(|| c.name("unit").is_some_and(|m|
        matches!(m.as_str().to_ascii_lowercase().as_str(), "화" | "話" | "ch" | "ch." | "chapter")));
    let mut title = c["base"].trim().to_owned();
    if let Some(note) = c.name("note") { title.push(' '); title.push_str(note.as_str()); }
    let number = if let Some(dash) = c.name("dash") {
        format!("{}{}{}", &c["start"], dash.as_str(), &c["end"])
    } else { c["number"].to_owned() };
    format!("{} {}", title.trim(), numbered(&number, is_chapter)).trim_start().to_owned()
}

// Only split a manually changed ending when its unit is explicit. Bare
// numbers can be part of a title (for instance, "1984").
pub(super) fn edited_title<'a>(name: &'a str, extracted_suffix: &str) -> Option<&'a str> {
    static UNIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
        r"(?i)(?:(?:(?:^|\s)제\s*|第\s*)?[0-9]+(?:\.[0-9]+)?(?:\s*[~～–—-]\s*[0-9]+(?:\.[0-9]+)?)?\s*[권화巻話]",
        r"|(?:^|\s)[vc][0-9]+(?:\.[0-9]+)?(?:[~～–—-][0-9]+(?:\.[0-9]+)?)?)$"
    )).unwrap());
    let base = name[..UNIT.find(name)?.start()].trim_end();
    let edition = extracted_suffix.rsplit_once(' ').map_or(extracted_suffix, |(prefix, _)| prefix);
    Some(base.strip_suffix(edition).unwrap_or(base).trim_end())
}

fn unit(name: &str, chapter: bool) -> String {
    let value = name.trim().nfc().collect::<String>();
    localized(&value, Some(chapter))
}

fn pad(text:&str,width:usize)->String {
    NUMBER.replace_all(text,|c:&Captures<'_>|{
        let v=&c[0];
        let n=v.split('.').next().unwrap_or(v).len();
        format!("{}{v}","0".repeat(width.saturating_sub(n)))
    }).into_owned()
}

fn token(name: &str) -> Option<regex::Match<'_>> {
    TOKEN.find_iter(name).filter(|m|!name[m.end()..].starts_with(|c:char|c.is_ascii_alphanumeric() || ('가'..='힣').contains(&c)))
        .last()
}

fn numeric_key(token: &str) -> impl Iterator<Item = (&str, &str)> {
    NUMBER.find_iter(token).map(|m| {
        let (whole, decimal) = m.as_str().split_once('.').unwrap_or((m.as_str(), ""));
        (whole.trim_start_matches('0'), decimal.trim_end_matches('0'))
    })
}

fn from_parent(source: &Path, member: Option<&str>, count: usize) -> String {
    let mut parent=source.parent().map(folder).unwrap_or_default().replace("(미완)","");
    if parent.trim().is_empty() {return String::new();}
    let path=stem(source);
    let original = member.unwrap_or_default().nfc().collect::<String>();
    let leaf = original.rsplit('/').next().unwrap_or(&original);
    let value = token(leaf).or_else(|| token(&original)).or_else(|| {
        if count == 1 || member.is_none() || original.ends_with("/Root_Files") { token(&path) } else { None }
    });
    let prev=token(&parent);
    let width=count.to_string().len().max(2);
    if let Some(value) = value && prev.is_none_or(|old| numeric_key(value.as_str()).ne(numeric_key(old.as_str()))) {
        let gap=if parent.ends_with(char::is_whitespace) {""} else {" "};
        return format!("{parent}{gap}{}",pad(value.as_str(),width));
    }
    if let Some(old) = prev {
        parent.replace_range(old.range(), &pad(old.as_str(), width));
    }
    parent
}

pub(super) fn sequence_key(path: &Path) -> PathBuf {
    // Path comparison also ignores repeated separators and internal "." components.
    crate::work::intake::combined(path.to_string_lossy().trim(), false).into()
}

pub(super) fn apply(action: usize, source: &Path, volume: &super::plan::Volume, count: usize,
    sequence: (&Path, usize, usize)) -> String {
    match action {
        0 | 1 => unit(&volume.name, action == 1),
        2 => {
            // The original-name command treats a literal Root_Files directory
            // like the root pages. A nested Root_Files.cbz has its own name.
            let member = volume.member_name().filter(|&name| name != "Root_Files" || volume.nested.is_some());
            let name = member.map_or_else(|| stem(source), |member| folder(Path::new(member)));
            if safe(&name).is_empty() { volume.extracted.clone() } else { name.trim().to_owned() }
        }
        3 => from_parent(source, volume.member_name(), count),
        4 => volume.extracted.clone(),
        5..=7 => {
            let (folder_path, n, total) = sequence;
            let normalized = folder_path.to_string_lossy().replace('\\', "/");
            let folder = folder(Path::new(normalized.trim()));
            let name = folder.trim();
            if name.is_empty() || name.len() == 2 && name.as_bytes()[0].is_ascii_alphabetic() && name.ends_with(':') {
                return volume.name.clone();
            }
            let width = total.to_string().len().max(2);
            let number = format!("{n:0width$}");
            let label = if action == 5 { number } else { numbered(&number, action == 6) };
            format!("{name} {label}")
        }
        _ => volume.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_unit_changes_the_final_suffix_and_preserves_a_single_unit_range() {
        for title in ["SeriesX2", "X1999", "남녀비 1：5"] {
            assert_eq!(unit(title, false), title);
            assert_eq!(unit(title, true), title);
        }
        for (input, expected) in [
            ("작품 제1권～제3권", "작품 제1권～제 3화"), ("작품 02.5—03.5권", "작품 02.5—03.5화"),
            ("시즌2", "시즌 2화"), ("작품 시즌 2", "작품 시즌 2화"), ("시즌 1 외전", "시즌 외전 1화"),
            ("Season 3", "Season 3화"), ("Part 1", "Part 1화"), ("Part2", "Part 2화"),
            ("시즌 2 01권", "시즌 2 01화"), ("작품.1권~제3권", "작품.1권~제 3화"), ("Series Vol. 02", "Series 02화"),
            ("Series Chapter 10.5", "Series 10.5화"), ("작품 제5~제8권", "작품 5~8화"),
            ("Classic 2 외전", "Classic 외전 2화"), ("작품 1~3권", "작품 1~3화"),
            ("모험 .01권", "모험 .01화"), ("모험.01 01권", "모험.01 01화"),
            ("The End.", "The End .화"), ("미정 -", "미정 -화"), ("모험.제1권", "모험.제 1화"),
            ("여름1권~5권", "여름1권 ~5화"), ("겨울 제1권~제3권", "겨울 제1권~제 3화"),
            ("여름1 ~ 5", "여름 1~5화"), ("모험1", "모험 1화"), ("모험1.5", "모험 1.5화"), ("모험.1~5", "모험 .1~5화"),
            ("모험.01", "모험 .01화"), ("모험 01.권", "모험 01.화"), ("작품#2", "작품# 2화"),
        ] {
            assert_eq!(unit(input, true), expected, "{input}");
            assert_eq!(unit(expected, true), expected);
        }
        crate::interface::with_language(1, || assert_eq!(unit("작품 02권–제03권", true), "작품 02권–제 c03"));
        crate::interface::with_language(2, || assert_eq!(unit("作品 c01～02", false), "作品 01～02巻"));
    }

    #[test]
    fn batch_sequence_keys_match_equivalent_destinations() {
        for (a, b) in [
            ("/서재/작품", "/서재//./작품/"), ("C:/Books/Series", r"c:\books\SERIES\"),
            (r"\\?\UNC\NAS\Books\Series", "//nas/books/series/"),
        ] {
            assert_eq!(sequence_key(Path::new(a)), sequence_key(Path::new(b)));
        }
        assert_ne!(sequence_key(Path::new("/a/작품")), sequence_key(Path::new("/b/작품")));
    }

    #[test]
    fn eight_actions_share_korean_names_and_output_sequence_width() {
        let path=Path::new("/shelf/(미완)작품/이전 3권.cbz");
        let volume = super::super::plan::Volume {
            original: "Root_Files".into(), root: true, name: "시리즈 2 외전".into(), extracted: "제목 03권".into(),
            title_end: "제목".len(), naming: super::super::plan::Naming::Extracted,
            spinoff: false, suffix: "cbz".into(), pages: 1, nested: None, slots: Vec::new(), prefix: String::new(),
        };
        let value = |id| apply(id, path, &volume, 1, (Path::new("/target/이번"), 7, 105));
        assert_eq!((0..8).map(value).collect::<Vec<_>>(),["시리즈 외전 2권","시리즈 외전 2화","이전 3권","작품 03권",
            "제목 03권","이번 007","이번 007화","이번 007권"]);
        assert_eq!(from_parent(path, Some("내부/제1권～제3권"), 3), "작품 제01권～제03권");
        assert_eq!(from_parent(path, Some("작품 2.5권/스캔본"), 3), "작품 02.5권");
        assert_eq!(from_parent(path, None, 3), "작품 03권");
        assert_eq!(from_parent(path, Some("Root_Files"), 3), "작품");
        assert_eq!(from_parent(path, Some("Part 1/Root_Files"), 3), "작품 03권");
        assert_eq!(from_parent(Path::new("/a/작품 07권/파일.zip"), Some("내부 7권"), 2), "작품 07권");
        assert_eq!(from_parent(Path::new("/a/작품 1권 1권역/파일.zip"), Some("1권"), 2), "작품 01권 1권역");
        for root in ["", "/", "C:/", r"C:\"] {
            assert_eq!(apply(5, path, &volume, 1, (Path::new(root), 1, 1)), volume.name);
        }
    }
}

//! Find internal gaps from the catalog only. No drive scans or file operations.
use super::{Desk, Entry, Library, Route};
use gpui::{AppContext, ClipboardItem, Context, Window};
use regex::Regex;
use std::{collections::{BTreeMap, HashMap}, path::Path, sync::{Arc, LazyLock}};
use unicode_normalization::UnicodeNormalization;

static CLEAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)\[[^\]]*\]|\([^)]*\)|\b(?:1080p|720p|480p|1440p|4k|2k|x264|x265)\b"
).unwrap());
static SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(?:제\s*|\b(?:vol|ch|ep|v)\.?\s*)?([0-9]+)(?:\.[0-9]+)?\s*(?:[권화장편부]?\s*[~-]\s*([0-9]+)(?:\.[0-9]+)?\s*)?([권화장편부])"
).unwrap());
static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"(?i)(제|권|화|#|\bvol|\bv|\bchapter|\bch|\bep)\s*\.?\s*([0-9]+)(?:\.[0-9]+)?(?:\s*[~-]\s*([0-9]+)(?:\.[0-9]+)?)?"
).unwrap());
static TAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"([0-9]+)(?:\.[0-9]+)?(?:\s*[~-]\s*([0-9]+)(?:\.[0-9]+)?)?\s*$"
).unwrap());

struct Input {
    id: usize,
    folder: usize,
    stem: String,
    series: Option<Arc<str>>,
}

pub struct Gap {
    pub title: String,
    pub missing: Vec<u32>,
    unit: char,
}

impl Gap {
    pub fn label(&self) -> String {
        let list = self.missing.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        format!("{list}{} 누락", self.unit)
    }
}

fn parse(name: &str) -> Option<(String, char, u32, u32)> {
    let cleaned = CLEAN.replace_all(name, "");
    let (tokens, index, unit) = if let Some(c) = SUFFIX.captures(&cleaned) {
        let unit = c[3].chars().next()?;
        (c, 1, unit)
    } else if let Some(c) = PREFIX.captures(&cleaned) {
        let unit = if matches!(c[1].to_lowercase().as_str(), "화" | "chapter" | "ch" | "ep") { '화' } else { '권' };
        (c, 2, unit)
    } else {
        let c = TAIL.captures(&cleaned)?;
        if c[1].len() == 4 && (1900..=2099).contains(&c[1].parse::<u32>().ok()?) { return None; }
        (c, 1, '권')
    };
    let title = cleaned[..tokens.get(0)?.start()].trim_matches(|c: char| c.is_whitespace() || c == '-' || c == '_').to_owned();
    let start: u32 = tokens[index].parse().ok()?;
    let end = tokens.get(index + 1).map(|n| n.as_str().parse().ok()).unwrap_or(Some(start))?;
    (start <= end && end - start < 150).then_some((title, unit, start, end))
}

fn inputs(lib: &Library) -> Vec<Input> {
    lib.registered().iter().enumerate().filter_map(|(id, b)| {
        let stem = b.file.as_deref().and_then(Path::file_stem)?.to_str()?;
        if !stem.bytes().any(|b| b.is_ascii_digit()) { return None; }
        Some(Input {
            id, folder: b.folder, stem: stem.to_owned(),
            series: lib.snapshot.as_ref().and_then(|s| s.metadata.get(id, crate::metadata::Field::Series)).cloned(),
        })
    }).collect()
}

fn find(files: Vec<Input>, folders: Vec<String>) -> BTreeMap<usize, Gap> {
    let mut sets = HashMap::<(String, char), (String, BTreeMap<u32, usize>)>::new();
    for file in files {
        let stem = file.stem.nfc().collect::<String>();
        let Some((mut title, unit, start, end)) = parse(&stem) else { continue };
        if let Some(series) = file.series { title = series.nfc().collect(); }
        if title.is_empty() { title.clone_from(&folders[file.folder]); }
        if title.trim().is_empty() { continue; }
        let key = (title.split_whitespace().collect::<String>().to_lowercase(), unit);
        let (_, numbers) = sets.entry(key).or_insert_with(|| (title, BTreeMap::new()));
        for index in start..=end { numbers.entry(index).or_insert(file.id); }
    }
    let mut result = BTreeMap::new();
    for ((_, unit), (title, numbers)) in sets {
        let (&first, &id) = numbers.first_key_value().unwrap();
        let (&last, _) = numbers.last_key_value().unwrap();
        if last - first >= 150 || last - first < 2 { continue; }
        let missing: Vec<_> = (first..last).filter(|n| !numbers.contains_key(n)).collect();
        if !missing.is_empty() { result.insert(id, Gap { title, unit, missing }); }
    }
    result
}

pub fn check(lib: &Library) -> serde_json::Value {
    let started = std::time::Instant::now();
    let gaps = find(inputs(lib), lib.folders.iter().map(|f| f.name.clone()).collect());
    serde_json::json!({
        "series": gaps.len(),
        "gaps": gaps.values().map(|g| g.missing.len()).sum::<usize>(),
        "elapsed_ms": started.elapsed().as_millis()
    })
}

impl Desk {
    pub fn gap(&self, item: Entry) -> Option<&Gap> {
        if self.browser.route != Route::Missing { return None; }
        let Entry::Book(id) = item else { return None };
        self.lib.gaps.as_ref()?.get(&id)
    }

    pub fn copy_gaps(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.browser.entries.iter().filter_map(|item| self.gap(*item))
            .map(|gap| format!("{}\t{}", gap.title, gap.label())).collect::<Vec<_>>().join("\n");
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.message("현재 표시된 누락 목록을 복사했습니다.", cx);
        }
    }

    pub fn find_volumes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.lib.gaps.is_some() || self.lib.detecting_gaps { return; }
        self.lib.detecting_gaps = true;
        let files = inputs(&self.lib);
        let folders = self.lib.folders.iter().map(|f| f.name.clone()).collect();
        let generation = self.generation;
        let task = cx.background_spawn(async move { find(files, folders) });
        cx.spawn_in(window, async move |desk, cx| {
            let result = task.await;
            let _ = desk.update_in(cx, |s, w, cx| {
                if s.generation != generation { return; }
                s.lib.gaps = Some(result);
                s.lib.detecting_gaps = false;
                if s.browser.route == Route::Missing { s.refresh(w, cx); }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_volume_ranges_and_separates_episodes() {
        assert_eq!(parse("소설 1"), Some(("소설".into(), '권', 1, 1)));
        assert_eq!(parse("이야기 01화~03화"), Some(("이야기".into(), '화', 1, 3)));
        assert_eq!(parse("여행 [개정판] 제 5-7권 (완결)"), Some(("여행".into(), '권', 5, 7)));
        assert_eq!(parse("Title Vol. 014"), Some(("Title".into(), '권', 14, 14)));
        assert_eq!(parse("시리즈 2권 [1080p]"), Some(("시리즈".into(), '권', 2, 2)));
        assert!(parse("책 2025").is_none());
        assert!(parse("모음 1-201권").is_none());
        assert!(parse("모음 42949672960권").is_none());
    }

    #[test]
    fn missing_results_are_searchable_without_switching_to_global_books() {
        use crate::browser::Browser;
        let dir = tempfile::tempdir().unwrap();
        for name in ["1권.txt", "3권.txt", "다른 책.txt"] {
            std::fs::write(dir.path().join(name), "test").unwrap();
        }
        let mut lib = Library::local(vec![dir.path().to_owned()]).unwrap();
        lib.gaps = Some(find(inputs(&lib), vec!["작품집".into()]));
        let mut browser = Browser::default();
        assert!(browser.global_search);
        browser.visit(Route::Missing, &lib, false);
        assert_eq!(browser.entries.len(), 1);
        for (query, matches) in [("2권", 1), ("작품집", 1), ("다른 책", 0)] {
            browser.query = query.into();
            browser.rebuild(&lib);
            assert_eq!(browser.entries.len(), matches);
        }
    }

    #[test]
    fn gaps_use_actual_filenames_and_only_internal_numbers() {
        let files = ["소설 01", "소설 3", "소설 03권", "기록 2~3권", "기록 6권",
            "기록 15화", "기록 16화", "여행 001", "여행 151", "001", "003"];
        let data = files.iter().enumerate().map(|(id, s)| Input {
            id, folder: 0, stem: s.nfd().collect(), series: None,
        }).collect();
        let gaps = find(data, vec!["다른 책".into()]);
        assert_eq!(gaps.len(), 3);
        assert_eq!(gaps[&0].label(), "2권 누락");
        assert_eq!(gaps[&3].missing, [4, 5]);
        assert_eq!(gaps[&9].title, "다른 책");
    }
}

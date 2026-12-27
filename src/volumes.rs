//! Detect missing volumes from the registered index or a user-requested disk pass.
mod scope;
mod dialog;
mod filename;
mod folder;
pub use scope::Detection;
use super::{Desk, Entry, Library, Route};
use gpui::{AppContext, ClipboardItem, Context, Window};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, sync::Arc};
use unicode_normalization::UnicodeNormalization;

struct Input {
    id: usize,
    folder: usize,
    name: String,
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

fn input(lib: &Library, id: usize, folder: usize) -> Option<Input> {
    let path = lib.books.get(id)?.file.as_deref()?;
    let name = path.file_name()?.to_str()?;
    if !name.bytes().any(|b| b.is_ascii_digit()) || !crate::shared::scan::supported(path) { return None; }
    Some(Input {
        id, folder, name: name.to_owned(),
        series: lib.snapshot.as_ref().and_then(|s| s.metadata.get(id, crate::metadata::Field::Series)).cloned(),
    })
}

fn inputs(lib: &Library) -> Vec<Input> {
    lib.registered().iter().enumerate().filter_map(|(id, b)| input(lib, id, b.folder)).collect()
}

fn find(files: Vec<Input>, folders: Vec<String>) -> BTreeMap<usize, Gap> {
    find_interruptible(files,folders,||false)
}

fn find_interruptible(files:Vec<Input>,folders:Vec<String>,cancelled:impl Fn()->bool)->BTreeMap<usize,Gap> {
    let mut sets = HashMap::<String, (usize, char, BTreeSet<u32>)>::new();
    for file in files {
        if cancelled() {return BTreeMap::new();}
        let Some((title, unit, start, end)) =
            filename::parse(&file.name, file.series.as_deref(), &folders[file.folder]) else { continue };
        // The library groups by exact series title. The volume unit describes
        // the result, but does not split one series into two different sets.
        let (_, _, numbers) = sets.entry(title).or_insert_with(|| (file.id, unit, BTreeSet::new()));
        numbers.extend(start..=end);
    }
    let mut result = BTreeMap::new();
    for (title, (id, unit, numbers)) in sets {
        if cancelled() {return BTreeMap::new();}
        let (&first, &last) = (numbers.first().unwrap(), numbers.last().unwrap());
        if last - first >= 150 || last - first < 2 { continue; }
        let missing: Vec<_> = (first..last).filter(|n| !numbers.contains(n)).collect();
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
            id, folder: 0, name: format!("{s}.txt").nfd().collect(), series: None,
        }).collect();
        let gaps = find(data, vec!["다른 책".into()]);
        assert_eq!(gaps.len(), 3);
        assert_eq!(gaps[&0].label(), "2권 누락");
        assert_eq!(gaps[&3].missing, [4, 5, 7, 8, 9, 10, 11, 12, 13, 14]);
        assert_eq!(gaps[&9].title, "다른 책");
    }
}

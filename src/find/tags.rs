//! Tag categories are independent. A keyword in a PDF is not a generic book tag.
use crate::{Library,metadata::Field};
use crate::interface::collation::KOREAN;
use std::{collections::HashMap, sync::Arc};
use unicode_normalization::UnicodeNormalization;

const PAGE_SIZE: usize = 120;

pub const LABELS: [&str;16] = [
    "장르", "태그·키워드·카테고리", "PDF 키워드", "출판사", "작가", "그림 작가", "잉크 작업", "채색 작가", "글자 작업",
    "표지 작가", "편집자", "연령 등급", "포맷", "등장인물", "연도", "확장자",
];

pub(super) fn category_label(category: usize) -> &'static str {
    // The table header abbreviates Extension. The tag browser searches the full label.
    match (category, crate::interface::current()) {
        (13, 2) => "登場人物",
        (15, 1) => "Extension",
        _ => crate::interface::tr(LABELS[category]),
    }
}

fn key(text: &str) -> String {
    if text.is_ascii() {
        return text.trim().to_ascii_lowercase();
    }
    if unicode_normalization::is_nfkc_quick(text.chars()) == unicode_normalization::IsNormalized::Yes {
        return text.trim().to_lowercase();
    }
    text.nfkc().collect::<String>().trim().to_lowercase()
}

fn raw(lib: &Library, i: usize, category: usize) -> &str {
    let book = &lib.books[i];
    match category {
        0 => &book.genre,
        1 | 2 => {
            let pdf = book.format.eq_ignore_ascii_case("pdf") || lib.field(i,Field::BookType).eq_ignore_ascii_case("pdf");
            if (category == 2) == pdf { lib.field(i,Field::Tags) } else { "" }
        }
        3 => &book.publisher,
        4 => &book.author,
        5 => lib.field(i,Field::Penciller),
        6 => lib.field(i,Field::Inker),
        7 => lib.field(i,Field::Colorist),
        8 => lib.field(i,Field::Letterer),
        9 => lib.field(i,Field::CoverArtist),
        10 => lib.field(i,Field::Editor),
        11 => lib.field(i,Field::AgeRating),
        12 => lib.field(i,Field::Format),
        13 => lib.field(i,Field::Characters),
        14 => lib.field(i,Field::Published),
        15 if book.format.is_empty() => book.file.as_deref().and_then(|p| p.extension())
            .and_then(|ext| ext.to_str()).unwrap_or(""),
        15 => book.format.trim().trim_start_matches('.'),
        _ => "",
    }
}

pub(crate) fn values(category: usize, text: &str) -> impl Iterator<Item=&str> {
    text.split(move |c:char| {
        if category == 14 { !c.is_ascii_alphanumeric() && c != '_' }
        else { matches!(c,','|';'|'|'|'\r'|'\n') }
    }).map(str::trim).filter(move |v| !v.is_empty() && (category != 14 ||
        v.len()==4 && v.starts_with(['1','2']) && v.bytes().all(|c| c.is_ascii_digit())))
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Value {
    pub category: usize,
    pub name: String,
    pub normalized: String,
}

#[derive(Default,Clone,Debug,PartialEq,Eq)]
pub struct Filter {
    pub any: bool,
    pub selected: Vec<Value>,
}

impl Filter {
    pub fn active(&self) -> bool { !self.selected.is_empty() }

    pub fn toggle(&mut self, item: Value) {
        if let Some(i) = self.selected.iter().position(|v| v.category==item.category && v.normalized==item.normalized) {
            self.selected.remove(i);
        } else { self.selected.push(item); }
    }

    pub fn matches(&self, lib: &Library, i: usize) -> bool {
        if self.selected.is_empty() { return true; }
        for v in &self.selected {
            let field = raw(lib,i,v.category);
            let yes = values(v.category,field).any(|s| {
                if v.category == 15 && s.is_ascii() { s.eq_ignore_ascii_case(&v.normalized) }
                else { s == v.name || key(s) == v.normalized }
            });
            if yes == self.any { return yes; }
        }
        !self.any
    }
}

// Only copy one batch of tag fields while the UI owns the library. Splitting,
// normalization, counting and comparison all run on the background executor.
pub(super) struct BookTags {
    series_or_title: String,
    path: String,
    fields: [String; LABELS.len()],
}

impl BookTags {
    pub(super) fn read(lib: &Library, id: usize) -> Self {
        Self {
            series_or_title: lib.series_title(id).to_owned(),
            path: lib.path(id).map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
            fields: std::array::from_fn(|category| raw(lib, id, category).to_owned()),
        }
    }
}

// listTagMetadata orders by series/title and then full path, both with SQLite
// NOCASE (ASCII only). Keep just the earliest source for each distinct tag.
type Source = Arc<(String, String, usize)>;

struct Occurrences {
    name: String,
    count: usize,
    last: usize,
    first: Source,
    position: usize,
}

#[derive(Default)]
pub struct Counts {
    values: [HashMap<String, Occurrences>; LABELS.len()],
    total: usize,
    source: Source,
}

impl Counts {
    fn record(&mut self, id: usize, category: usize, text: &str) {
        for (position, name) in values(category, text).enumerate() {
            let normalized = key(name);
            if normalized.is_empty() { continue; }
            let display = || if category == 15 { name.to_lowercase() } else { name.to_owned() };
            let row = self.values[category].entry(normalized).or_insert_with(|| Occurrences {
                name: display(), count: 0, last: usize::MAX, first: self.source.clone(), position,
            });
            if row.last == id { continue; }
            row.count += 1;
            row.last = id;
            if self.source < row.first {
                row.name = display();
                row.first.clone_from(&self.source);
                row.position = position;
            }
        }
    }

    pub(super) fn add(&mut self, mut book: BookTags) {
        let id = self.total;
        self.total += 1;
        book.path.make_ascii_lowercase();
        if book.series_or_title.is_empty() {
            book.series_or_title.clone_from(&book.path);
        } else {
            book.series_or_title.make_ascii_lowercase();
        }
        self.source = Arc::new((book.series_or_title, book.path, id));
        for (category, text) in book.fields.iter().enumerate() {
            if !text.is_empty() { self.record(id, category, text); }
        }
    }

    pub fn finish(self) -> Catalog {
        let mut out = Catalog { total: self.total,..Default::default() };
        for (category, map) in self.values.into_iter().enumerate() {
            // Build the original, stable name order on the worker. Equal numeric
            // names keep their first occurrence instead of the hash table order.
            let mut rows = map.into_iter().collect::<Vec<_>>();
            rows.sort_unstable_by(|(_, a), (_, b)| KOREAN.base.compare(&a.name, &b.name)
                .then_with(|| a.first.cmp(&b.first)).then(a.position.cmp(&b.position)));
            out.values[category] = rows.into_iter().map(|(normalized, row)|
                (Value { category, name: row.name, normalized }, row.count)).collect();
        }
        out
    }
}

#[derive(Default)]
pub struct Catalog {
    pub values: [Vec<(Value,usize)>; LABELS.len()],
    pub total: usize,
}

pub struct Panel {
    pub ticket: u64,
    pub scroll: [gpui::ScrollHandle; 3],
    pub waiting: bool,
    pub(super) revision: Option<i64>,
    pub catalog: Catalog,
    pub draft: Filter,
    pub category: usize,
    pub matches: [Vec<usize>;LABELS.len()],
    pub shown: usize,
    pub(super) removed_pick: Option<usize>,
    pub(super) highlights: super::tag_panel::Highlights,
    pub order: usize,
    pub desc: [bool;2],
    pub query: String,
}

impl Default for Panel {
    fn default() -> Self {
        Self { ticket:0, scroll:Default::default(), waiting:false, revision:None, catalog:Catalog::default(), draft:Filter::default(),
            category:0, matches:Default::default(),shown:PAGE_SIZE,removed_pick:None,highlights:Default::default(),
            order:0,desc:[true,false],query:String::new() }
    }
}

impl Panel {
    // Installing a different library replaces Search. Within the same one, a
    // metadata edit increments catalog_revision without replacing the books.
    pub(super) fn open(&mut self, draft: Filter, revision: i64, books: usize) {
        let reuse = self.revision == Some(revision) && self.catalog.total == books;
        let catalog = if reuse { std::mem::take(&mut self.catalog) } else { Catalog::default() };
        *self = Self {
            ticket: self.ticket.wrapping_add(1), draft, catalog,
            revision: reuse.then_some(revision), waiting: !reuse, ..Default::default()
        };
        if reuse { self.filter(""); }
    }

    pub fn update_query(&mut self, input: &str) {
        if input != self.query { self.filter(input); }
    }

    pub fn filter(&mut self, input:&str) {
        self.query = input.to_owned();
        let query = key(input);
        for i in 0..LABELS.len() {
            let category = query.is_empty() || key(category_label(i)).contains(&query);
            self.matches[i] = self.catalog.values[i].iter().enumerate().filter_map(|(idx,(v,_))|
                (category || v.normalized.contains(&query)).then_some(idx)).collect();
        }
        if self.matches[self.category].is_empty()
            && let Some(next) = self.matches.iter().position(|v| !v.is_empty()) {
            self.category = next;
        }
        self.sort();
    }

    pub(super) fn choose_category(&mut self, category: usize) {
        if category == self.category { return; }
        self.category = category;
        self.sort();
    }

    pub fn choose_order(&mut self, idx: usize) {
        if self.order == idx { self.desc[idx] = !self.desc[idx]; }
        self.order = idx;
        self.sort();
    }

    pub(super) fn show_more(&mut self) -> bool {
        self.removed_pick = None;
        self.shown += PAGE_SIZE;
        self.shown >= self.matches[self.category].len()
    }

    pub(crate) fn revealed_edge(&self, back: bool) -> Option<usize> {
        let first = self.shown.checked_sub(PAGE_SIZE)?;
        let total = self.matches[self.category].len();
        (first > 0 && first < total && total <= self.shown).then(|| first - usize::from(back))
    }

    pub fn sort(&mut self) {
        self.scroll[1].set_offset(Default::default());
        self.reset_value_highlights();
        self.removed_pick = None;
        self.shown = PAGE_SIZE;
        if self.order == 1 && !self.desc[1] {
            self.matches[self.category].sort_unstable();
            return;
        }
        let values = &self.catalog.values[self.category];
        self.matches[self.category].sort_unstable_by(|&l,&r| {
            let ((left,a),(right,b)) = (&values[l],&values[r]);
            let order = if self.order == 0 { a.cmp(b) } else { KOREAN.base.compare(&left.name, &right.name) };
            (if self.desc[self.order] { order.reverse() } else { order }).then(l.cmp(&r))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_starts_at_the_removed_more_button_only_on_the_final_page() {
        let mut panel = Panel::default();
        panel.matches[0] = (0..267).collect();
        assert_eq!(panel.revealed_edge(true), None);
        assert!(!panel.show_more());
        assert_eq!(panel.revealed_edge(false), None);
        assert!(panel.show_more());
        assert_eq!(panel.revealed_edge(false), Some(240));
        assert_eq!(panel.revealed_edge(true), Some(239));
    }

    #[test]
    fn category_search_uses_the_visible_name_in_each_language() {
        let mut counts = Counts::default();
        counts.record(0, 13, "Anne");
        counts.record(0, 15, "EPUB");
        let mut panel = Panel { catalog: counts.finish(), ..Default::default() };
        for (lang, category, name) in [("ko", 15, "확장자"), ("en", 15, "Extension"), ("ja", 13, "登場人物")] {
            crate::interface::with_language(crate::interface::language(lang), || {
                assert_eq!(category_label(category), name);
                panel.filter(name);
                assert_eq!(panel.category, category);
                assert_eq!(panel.matches[category].len(), 1);
                panel.filter("Anne");
                assert_eq!(panel.category, 13);
            });
        }
    }

    #[test]
    fn clearing_a_query_keeps_the_last_visible_category_even_after_no_matches() {
        let mut counts = Counts::default();
        counts.record(0, 0, "Travel");
        counts.record(0, 4, "Anne");
        counts.record(0, 15, "epub");
        let mut panel = Panel { catalog: counts.finish(), ..Default::default() };
        panel.filter("");
        panel.choose_category(4);
        panel.filter("epub");
        assert_eq!(panel.category, 15);
        panel.filter("");
        assert_eq!(panel.category, 15);
        panel.filter("epub");
        panel.filter("missing");
        panel.filter("");
        assert_eq!(panel.category, 15);
    }

    #[test]
    fn reopens_reuse_only_a_complete_catalog_for_the_same_revision_and_reset_the_draft() {
        let mut counts = Counts { total: 1, ..Default::default() };
        counts.record(0, 0, "Travel");
        counts.record(0, 15, "epub");
        let mut panel = Panel { revision: Some(7), catalog: counts.finish(), ..Default::default() };
        panel.filter("epub");
        panel.choose_order(1);
        panel.shown = 240;
        panel.draft.any = true;
        let before = panel.ticket;
        panel.open(Filter::default(), 7, 1);
        assert!(!panel.waiting && !panel.draft.any && panel.query.is_empty());
        assert_eq!((panel.category, panel.order, panel.shown), (0, 0, 120));
        assert_ne!(before, panel.ticket);
        assert_eq!(panel.matches[0], [0]);
        panel.open(Filter::default(), 8, 1);
        assert!(panel.waiting && panel.catalog.values[0].is_empty());
        panel.open(Filter::default(), 8, 0);
        assert!(panel.waiting);
    }

    #[test]
    fn normalized_keys_and_files_without_an_extension_column_match_the_catalog() {
        for input in [" Plain TEXT ", "소설", "Ｃｏｍｉｃ", "ÅÄÖ", "딸", "月刊誌　12", "ΣΟΣ", "①"] {
            assert_eq!(key(input), input.nfkc().collect::<String>().trim().to_lowercase());
        }
        let mut lib = Library::default();
        lib.folders.push(Default::default());
        lib.books.push(crate::library::Book { file: Some("File.CbZ".into()), ..Default::default() });
        let mut counts = Counts::default();
        counts.add(BookTags::read(&lib, 0));
        let catalog = counts.finish();
        let (ext, count) = &catalog.values[15][0];
        assert_eq!(ext.name, "cbz");
        assert_eq!(*count, 1);
        assert!(Filter { selected: vec![ext.clone()], any: false }.matches(&lib, 0));
    }

    #[test]
    fn first_spelling_and_numeric_ties_follow_database_order_across_batches() {
        let source = |series: &str, path: &str, genre: &str| {
            let mut fields = <[String; LABELS.len()]>::default();
            fields[0] = genre.to_owned();
            BookTags { series_or_title: series.into(), path: path.into(), fields }
        };
        let mut counts = Counts::default();
        counts.add(source("B", "a", "ａｂｃ, Study 01, Drama, DRAMA"));
        counts.add(source("a", "Z", "Abc"));
        counts.add(source("A", "b", "ABC, Study 1, DRAMA, Drama"));
        let catalog = counts.finish();
        let values = catalog.values[0].iter().map(|(v, n)| (v.name.as_str(), *n)).collect::<Vec<_>>();
        assert_eq!(values, [("ABC", 3), ("DRAMA", 2), ("Study 1", 1), ("Study 01", 1)]);
    }

    #[test]
    fn numeric_name_ties_keep_the_first_spelling_in_both_sort_directions() {
        let mut counts = Counts::default();
        counts.record(0, 0, "Vol 01, Vol 1, Vol 2, VOL 01");
        let mut panel = Panel { catalog: counts.finish(), ..Default::default() };
        let names = |p: &Panel| p.matches[0].iter().map(|&i|p.catalog.values[0][i].0.name.clone()).collect::<Vec<_>>();
        panel.filter("");
        assert_eq!(names(&panel), ["Vol 01", "Vol 1", "Vol 2"]);
        panel.choose_order(1);
        panel.choose_order(1);
        assert_eq!(names(&panel), ["Vol 2", "Vol 01", "Vol 1"]);
        panel.filter("vol");
        panel.shown = 240;
        panel.update_query("Ｖｏｌ");
        assert_eq!(panel.shown, 120);
        assert_eq!(names(&panel), ["Vol 2", "Vol 01", "Vol 1"]);
    }

    #[test]
    fn categories_normalize_values_count_each_book_once_and_sort_before_limiting() {
        let mut counts = Counts::default();
        counts.record(0,0,"여행, 여행 |여행;  여행\n인문");
        counts.record(1,0,"인문");
        counts.record(0,14,"2014-05-01 111 > 1990;2014");
        counts.record(0,2,"서울;한강");
        for i in 0..187 { counts.record(i,4,&format!("저자 {i}")); }
        counts.record(205,4,"저자 180");
        let mut p = Panel { catalog:counts.finish(),..Default::default() };
        p.filter("");
        assert_eq!(p.catalog.values[14].len(),2);
        assert_eq!(p.catalog.values[0].len(),2);
        assert_eq!(p.catalog.values[0][p.matches[0][0]].0.name,"인문");
        assert_eq!(p.catalog.values[0][p.matches[0][1]].1,1);
        p.filter("저자");
        assert_eq!(p.category,4);
        assert_eq!(p.catalog.values[4][p.matches[4][0]].0.name,"저자 180");
        p.choose_order(1);
        assert_eq!(p.catalog.values[4][p.matches[4][2]].0.name,"저자 2");
        p.choose_order(1);
        p.choose_order(0);
        p.choose_order(1);
        assert!(p.desc[1]);
        assert_eq!(p.catalog.values[4][p.matches[4][0]].0.name,"저자 186");
        p.filter("PDF");
        assert_eq!(p.matches[2].len(),2);
        p.filter("한강");
        assert_eq!(p.matches[2].len(),1);
    }
}

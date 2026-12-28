//! Tag categories are independent. A keyword in a PDF is not a generic book tag.
use crate::{Library,metadata::Field};
use crate::interface::collation::KOREAN;
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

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

fn key(text:&str) -> String {
    text.trim().nfkc().collect::<String>().to_lowercase()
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
        15 => book.format.trim_start_matches('.'),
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
                if v.category == 15 { s.eq_ignore_ascii_case(&v.normalized) }
                else { s == v.name || key(s) == v.normalized }
            });
            if yes == self.any { return yes; }
        }
        !self.any
    }
}

#[derive(Default)]
pub struct Counts {
    values: [HashMap<String,(String,usize,usize)>;LABELS.len()],
    total: usize,
}

impl Counts {
    fn record(&mut self, id: usize, category:usize, text:&str) {
        for name in values(category,text) {
            let normalized = key(name);
            let row = self.values[category].entry(normalized).or_insert_with(|| {
                let name = if category == 15 { name.to_lowercase() } else { name.to_owned() };
                (name,0,usize::MAX)
            });
            if row.2 != id { row.1 += 1; row.2 = id; }
        }
    }

    pub fn add(&mut self, lib: &Library, id: usize) {
        self.total += 1;
        for category in 0..LABELS.len() {
            let text = raw(lib,id,category);
            if !text.is_empty() { self.record(id,category,text); }
        }
    }

    pub fn finish(self) -> Catalog {
        let mut out = Catalog { total: self.total,..Default::default() };
        for (category, map) in self.values.into_iter().enumerate() {
            out.values[category] = map.into_iter().map(|(normalized,(name,count,_))|
                (Value { category, name, normalized },count)).collect();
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
    pub catalog: Catalog,
    pub draft: Filter,
    pub category: usize,
    pub(super) preferred_category: usize,
    pub matches: [Vec<usize>;LABELS.len()],
    pub shown: usize,
    pub order: usize,
    pub desc: [bool;2],
    pub query: String,
}

impl Default for Panel {
    fn default() -> Self {
        Self { ticket:0, scroll:Default::default(), waiting:false, catalog:Catalog::default(), draft:Filter::default(),
            category:0, preferred_category:0, matches:Default::default(),shown:120,order:0,desc:[true,false],query:String::new() }
    }
}

impl Panel {
    pub fn update_query(&mut self, input: &str) {
        if key(input) != self.query { self.filter(input); }
    }

    pub fn filter(&mut self, input:&str) {
        self.query = key(input);
        for i in 0..LABELS.len() {
            let category = self.query.is_empty() || key(category_label(i)).contains(&self.query);
            self.matches[i] = self.catalog.values[i].iter().enumerate().filter_map(|(idx,(v,_))|
                (category || v.normalized.contains(&self.query)).then_some(idx)).collect();
        }
        // A search can temporarily hide the user's category. Only choosing
        // another category changes which one is restored on clearing the query.
        self.category = if self.matches[self.preferred_category].is_empty() {
            self.matches.iter().position(|v| !v.is_empty()).unwrap_or(self.preferred_category)
        } else { self.preferred_category };
        self.sort();
    }

    pub(super) fn choose_category(&mut self, category: usize) {
        if category == self.preferred_category { return; }
        self.preferred_category = category;
        self.category = category;
        self.sort();
    }

    pub fn choose_order(&mut self, idx: usize) {
        if self.order == idx { self.desc[idx] = !self.desc[idx]; }
        self.order = idx;
        self.sort();
    }

    pub fn sort(&mut self) {
        self.scroll[1].set_offset(Default::default());
        self.shown = 120;
        let values = &self.catalog.values[self.category];
        self.matches[self.category].sort_unstable_by(|&l,&r| {
            let ((left,a),(right,b)) = (&values[l],&values[r]);
            let name = || KOREAN.base.compare(&left.normalized,&right.normalized);
            let order = if self.order == 0 { a.cmp(b) } else { name() };
            (if self.desc[self.order] { order.reverse() } else { order }).then_with(name)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn clearing_a_query_restores_the_chosen_category_unless_the_user_selected_another() {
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
        assert_eq!(panel.category, 4);
        panel.filter("epub");
        panel.choose_category(15);
        panel.filter("missing");
        panel.filter("");
        assert_eq!(panel.category, 15);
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

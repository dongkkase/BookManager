use crate::{Desk,Library,Menu,Route,TextInput};
use chrono::{Datelike,Local,Months};
use gpui::{AppContext,Context,Entity,ScrollHandle};
use std::collections::{HashMap,HashSet};
use std::path::PathBuf;
use unicode_normalization::UnicodeNormalization;

pub(super) const PAGE: usize = 100;
pub(super) const INITIAL_BOOKS: usize = 8;

#[derive(Default,PartialEq,Eq,Clone)]
pub(super) struct Filter {
    pub query: String,
    pub book: Option<usize>,
    pub color: Option<usize>,
    pub style: Option<usize>,
    pub month: Option<String>,
    pub oldest: bool,
    pub by_book: bool,
}

pub(crate) struct Passage {
    book: Option<PathBuf>,
    created: String,
    text: String,
    index: usize,
}

#[derive(Default)]
pub(super) struct Catalog {
    pub indices: Vec<usize>,
    pub groups: Vec<std::ops::Range<usize>>,
    pub months: Vec<(String,usize)>,
    pub books: Vec<(usize,usize)>,
    pub styles: [usize;3],
    pub colors: [usize;12],
    pub before_month: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Feedback {
    Copied(usize),
    CopyFailed,
    DeleteFailed,
}

pub struct Notebook {
    pub feed: bool,
    pub search: Entity<TextInput>,
    pub(crate) passage: Option<Passage>,
    pub(super) book_query: Entity<TextInput>,
    pub(super) compact: bool,
    pub(super) filter: Filter,
    pub(super) expanded: HashSet<usize>,
    pub(super) quotes: std::cell::RefCell<HashMap<usize, super::feed::QuoteLayout>>,
    pub(crate) scroll: ScrollHandle,
    pub(super) feedback: Option<(Feedback, std::time::Instant)>,
    pub(super) feedback_top: std::rc::Rc<std::cell::Cell<gpui::Pixels>>,
    pub(super) limit: usize,
    pub(super) more_books: usize,
    pub(super) catalog: Catalog,
    pub(super) quote_open: bool,
    pub(crate) quote_scroll: ScrollHandle,
    pub(super) failed: Option<String>,
    pub(super) deleting: Option<crate::reader::storage::Origin>,
    revision: u64,
    dirty: bool,
}

pub(super) fn norm(text: &str) -> String {
    text.nfkc().collect::<String>().to_lowercase()
}

impl Catalog {
    fn project(lib: &Library, filter: &Filter) -> Self {
        let mut result = Catalog::default();
        let today = Local::now().date_naive().with_day(1).unwrap();
        result.months = (0..12).rev().map(|i| {
            let d = today.checked_sub_months(Months::new(i)).unwrap_or(today);
            (d.format("%Y-%m").to_string(),0)
        }).collect();
        let mut books = HashMap::new();
        let normalized = norm(&filter.query);
        let tokens = normalized.split_whitespace().collect::<Vec<_>>();
        for (index,(book,note)) in lib.notes.iter().enumerate() {
            if note.bookmark { continue; }
            result.styles[note.style()] += 1;
            result.colors[note.marker()] += 1;
            *books.entry(*book).or_insert(0) += 1;
            if filter.book.is_some_and(|b| b!=*book) || filter.style.is_some_and(|v| v!=note.style())
                || filter.color.is_some_and(|v| v!=note.marker()) { continue; }
            if !tokens.is_empty() {
                let b = &lib.books[*book];
                let text = norm(&format!("{} {} {} {}", note.text, note.excerpt.as_deref().unwrap_or_default(), b.title, b.author));
                if !tokens.iter().all(|q|text.contains(q)) { continue; }
            }
            result.before_month+=1;
            let date = super::day(note.time());
            let month = date.get(..7).unwrap_or_default();
            if let Some((_,count)) = result.months.iter_mut().find(|p|p.0==month) { *count+=1; }
            if filter.month.as_deref().is_some_and(|v|v!=month) { continue; }
            result.indices.push(index);
        }
        result.books = books.into_iter().collect();
        let names = crate::interface::collation::current();
        result.books.sort_by(|a,b| b.1.cmp(&a.1)
            .then_with(|| names.numeric.compare(&lib.books[a.0].title, &lib.books[b.0].title)).then(a.0.cmp(&b.0)));
        result.indices.sort_by_cached_key(|&ix| {
            let (id, note) = &lib.notes[ix];
            let time = note.time();
            let book = &lib.books[*id];
            (time.is_none(), time.map(|v| if filter.oldest { v } else { -v }),
                &lib.folders[book.folder].path, &book.file)
        });
        if filter.by_book {
            result.indices.sort_by(|&a,&b| {
                let (i,j) = (lib.notes[a].0,lib.notes[b].0);
                names.base.compare(&lib.books[i].title, &lib.books[j].title).then(i.cmp(&j))
            });
        }
        let mut previous = None;
        for (i, &ix) in result.indices.iter().enumerate() {
            let (book, note) = &lib.notes[ix];
            let key = if filter.by_book { (*book, None) } else { (0, Some(super::day(note.time()))) };
            if previous.as_ref() != Some(&key) {
                result.groups.push(i..i + 1);
                previous = Some(key);
            } else if let Some(group) = result.groups.last_mut() {
                group.end = i + 1;
            }
        }
        result
    }
}

impl Notebook {
    #[cfg(feature = "visual-checks")]
    pub(crate) fn book_field(&self) -> &Entity<TextInput> { &self.book_query }

    pub fn new(cx: &mut Context<Desk>) -> Self {
        let search = cx.new(|cx|TextInput::search("문장 또는 도서",cx));
        let book_query = cx.new(|cx|TextInput::clipped_search("주석 도서 검색",cx).with_list_arrows());
        cx.observe(&search,|s,field,cx| {
            if field.read(cx).marked_range.is_some() {return;}
            let value = field.read(cx).content.clone();
            if s.notebook.filter.query != value.as_ref() {
                if s.browser.route==Route::Notes && s.notebook.feed && s.menu==Menu::Search {
                    s.menu=Menu::None;
                }
                s.notebook.filter.query = value.to_string();
                s.notebook.change();
                cx.notify();
            }
        }).detach();
        let mut previous = gpui::SharedString::default();
        cx.observe(&book_query, move |s, field, cx| {
            let value = &field.read(cx).content;
            if *value != previous {
                previous = value.clone();
                s.notebook.more_books = INITIAL_BOOKS;
            }
            cx.notify();
        }).detach();
        Self { feed:true,search,book_query,filter:Filter::default(),scroll:ScrollHandle::new(),
            quotes:Default::default(),expanded:HashSet::new(),compact:false,limit:PAGE,more_books:INITIAL_BOOKS,feedback:None,feedback_top:Default::default(),quote_open:false,quote_scroll:ScrollHandle::new(),
            catalog:Catalog::default(),passage:None,failed:None,deleting:None,revision:0,dirty:true }
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn applied_query(&self)->&str {&self.filter.query}

    #[cfg(feature = "visual-checks")]
    pub(crate) fn expanded_passage(&self) -> Option<&ScrollHandle> {
        self.quote_open.then_some(&self.quote_scroll)
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn probe(&self, w: &gpui::Window, cx: &gpui::App) -> serde_json::Value {
        use gpui::Focusable;
        serde_json::json!({
            "bookInput": self.book_query.focus_handle(cx).is_focused(w),
            "bookLimit": self.more_books,
            "error": match self.feedback() {
                Some(Feedback::CopyFailed) => Some("copy"),
                Some(Feedback::DeleteFailed) => Some("delete"),
                _ => None,
            },
            "byBook": self.filter.by_book, "oldest": self.filter.oldest, "compact": self.compact,
            "month": self.filter.month, "color": self.filter.color, "style": self.filter.style,
            "book": self.filter.book, "expanded": self.expanded.len(), "count": self.catalog.indices.len(),
            "scroll": f32::from(-self.scroll.offset().y)
        })
    }

    pub(super) fn feedback(&self) -> Option<Feedback> {
        self.feedback.map(|(value, _)| value)
    }

    pub fn clear_deletion(&mut self) { self.deleting=None; }

    pub fn invalidate(&mut self) {
        self.expanded.clear();
        self.quotes.get_mut().clear();
        self.feedback = None;
        self.failed = None;
        self.dirty = true;
    }

    pub fn reload(&mut self, old: &Library, new: &Library) {
        self.filter.book = self.filter.book.and_then(|id|new.lookup(&old.path(id)?));
        self.invalidate();
    }

    pub(super) fn change(&mut self) {
        self.scroll.set_offset(gpui::Point::default());
        self.limit = PAGE;
        self.invalidate();
    }

    pub(super) fn refresh(&mut self, lib: &Library) {
        if self.revision != lib.note_revision { self.invalidate(); }
        if !self.dirty { return; }
        self.revision = lib.note_revision;
        self.dirty = false;
        let mut result = Catalog::project(lib,&self.filter);
        let old = self.filter.clone();
        self.filter.book = self.filter.book.filter(|&b| result.books.iter().any(|entry|entry.0==b));
        self.filter.color = self.filter.color.filter(|&i| result.colors[i]>0);
        self.filter.style = self.filter.style.filter(|&i| result.styles[i]>0);
        if self.filter.month.as_ref().is_some_and(|key| !result.months.iter().any(|(m,_)| m == key)) {
            self.filter.month = None;
        }
        if self.filter!=old { result = Catalog::project(lib,&self.filter); }
        self.catalog = result;
    }

    pub(super) fn matching_books(&self, lib: &Library, query: &str) -> Vec<(usize,usize)> {
        let query = norm(query.trim());
        let mut books = self.catalog.books.iter().copied().filter(|&(id,_)| {
            let b = &lib.books[id];
            let hay = norm(&format!("{} {}",b.title,b.author));
            query.split_whitespace().all(|s|hay.contains(s))
        }).collect::<Vec<_>>();
        if query.is_empty() && let Some(book) = self.filter.book
            && let Some(i) = books.iter().position(|&(id,_)| id==book) && i>=INITIAL_BOOKS {
            let entry = books.remove(i);
            books.insert(0,entry);
        }
        books
    }

    pub(super) fn choose_quote(&mut self, lib: &Library, next: bool) -> Option<usize> {
        let same = |ix:usize,p:&Passage| lib.notes.get(ix).is_some_and(|(b,n)| {
            !n.bookmark && n.created_at==p.created && n.text==p.text && lib.path(*b)==p.book
        });
        if !next && let Some(p) = &self.passage && same(p.index,p) { return Some(p.index); }
        let candidates = lib.notes.iter().enumerate().filter_map(|(i,(_,n))|
            (!n.bookmark && !n.text.trim().is_empty()).then_some(i)).collect::<Vec<_>>();
        if candidates.is_empty() { self.passage=None; return None; }
        let current = self.passage.as_ref().and_then(|p| candidates.iter().position(|&i|same(i,p)));
        let at = if let Some(last) = current { (last+usize::from(next))%candidates.len() }
            else if !lib.local { 2 % candidates.len() }
            else { uuid::Uuid::new_v4().as_u128() as usize % candidates.len() };
        let index = candidates[at];
        let (id,note) = &lib.notes[index];
        if next || current.is_none() {
            self.quote_open = false;
            self.quote_scroll.set_offset(gpui::Point::default());
            self.feedback = None;
        }
        self.passage = Some(Passage { index,book:lib.path(*id),created:note.created_at.clone(),text:note.text.clone() });
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::{Catalog,Filter};
    use crate::{Library,library::Note};

    #[test]
    fn date_book_marker_and_decoration_filters_use_the_entire_original_passage() {
        let mut lib=Library::demo();
        assert_eq!(lib.notes[1].1.kind(),"밑줄");
        assert_eq!(lib.notes[1].1.marker(),2);
        assert_eq!(lib.notes[2].1.kind(),"취소선");
        let title=lib.books[0].title.clone();
        let note=|date:&str| serde_json::from_value::<Note>(serde_json::json!({
            "text":format!("{} 바닷가","가나다라 ".repeat(45)),"color":10,"marker_color":2,
            "page":7,"date":date,
        })).unwrap();
        lib.notes=vec![(0,note("2025.05.06")),(1,note("2026.05.06")),(0,note("2026.05.06")),(0,note(""))];
        let mut filter=Filter { query:format!("바닷가 {title}"),style:Some(1),book:Some(0),color:Some(2),
            month:Some("2026-05".into()),..Default::default() };
        let result=Catalog::project(&lib,&filter);
        assert_eq!(result.indices,[2]);
        assert_eq!(result.before_month,3);
        assert_eq!(result.colors[2],4);
        filter.month=None;
        assert_eq!(Catalog::project(&lib,&filter).indices,[2,0,3]);
        filter.oldest=true;
        assert_eq!(Catalog::project(&lib,&filter).indices,[0,2,3]);
        lib.notes[2].1.excerpt = Some("문장 주변의 문맥".into());
        filter.query = "문맥 바닷가".into();
        assert_eq!(Catalog::project(&lib, &filter).indices, [2]);
        assert!(!lib.notes[2].1.text.contains("문맥"));
    }
}

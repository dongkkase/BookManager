//! Keep changes per field. New author or publisher data from a subsequent
//! import must remain visible if the user only changed a book's rating.
use crate::{Browser, Desk, Entry, Library, Menu, Route, library::Book, profile};
use anyhow::{Result, ensure};
use gpui::{AppContext, Context, Focusable, ScrollStrategy, Window};
use rusqlite::{Transaction, params};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, PartialEq)]
pub struct Details {
    title: String,
    author: String,
    genre: String,
    publisher: String,
    pub(super) rating: u8,
    incomplete: bool,
}

impl From<&Book> for Details {
    fn from(book: &Book) -> Self {
        Self {
            title: book.title.clone(),
            author: book.author.clone(),
            genre: book.genre.to_string(),
            publisher: book.publisher.to_string(),
            rating: book.rating,
            incomplete: book.incomplete,
        }
    }
}

fn rating(input: &str) -> Result<u8> {
    let value = input.trim();
    if value.is_empty() || value == "-" { return Ok(0); }
    let (whole, tenth) = value.split_once('.').unwrap_or((value, "0"));
    let number = whole.parse::<u8>().ok().filter(|_| whole.bytes().all(|b| b.is_ascii_digit()));
    let decimal = tenth.parse::<u8>().ok().filter(|_| tenth.len() == 1);
    match (number, decimal) {
        (Some(n @ 0..=9), Some(d)) => Ok(n * 10 + d),
        (Some(10), Some(0)) => Ok(100),
        _ => anyhow::bail!("평점은 0~10 사이의 숫자로 소수 첫째 자리까지 입력하세요."),
    }
}

impl Details {
    pub(super) fn original(lib: &Library, id: usize) -> Self {
        lib.original_details.get(&id).cloned().unwrap_or_else(|| Self::from(&lib.books[id]))
    }

    fn values(&self) -> [String; 5] {
        [self.title.clone(), self.author.clone(), self.genre.clone(), self.publisher.clone(),
            if self.rating == 0 { String::new() } else { (f32::from(self.rating) / 10.).to_string() }]
    }

    fn edited(&self, fields: [&str; 5]) -> Result<Self> {
        let [title, author, genre, publisher, score] = fields.map(|s| s.trim().nfc().collect::<String>());
        ensure!(!title.is_empty(), "제목을 입력해 주세요.");
        for text in [&title, &author, &genre, &publisher] {
            ensure!(text.chars().count() <= 1024 && !text.chars().any(char::is_control),
                "각 항목은 한 줄로 1,024자까지 입력할 수 있습니다.");
        }
        let incomplete = self.incomplete && title == self.title && author == self.author
            && genre == self.genre && publisher == self.publisher;
        Ok(Self { title, author, genre, publisher, rating: rating(&score)?, incomplete })
    }

    fn save(&self, root: &Path, revision: i64, path: &Path, base: &Self) -> Result<()> {
        self.save_with(root, revision, path, base, || Ok(()))
    }

    pub(super) fn save_with(&self, root: &Path, revision: i64, path: &Path, base: &Self,
        install: impl FnOnce() -> Result<()>) -> Result<()> {
        let key = super::path_key(path)?;
        super::write(root, revision, |tx| {
            if self == base {
                tx.execute("DELETE FROM book_edits WHERE path=?1", [key])?;
            } else {
                tx.execute("INSERT INTO book_edits(path,title,author,genre,publisher,rating) VALUES(?1,?2,?3,?4,?5,?6)
                    ON CONFLICT(path) DO UPDATE SET title=excluded.title, author=excluded.author,
                    genre=excluded.genre, publisher=excluded.publisher, rating=excluded.rating", params![
                    key, (self.title != base.title).then_some(&self.title), (self.author != base.author).then_some(&self.author),
                    (self.genre != base.genre).then_some(&self.genre), (self.publisher != base.publisher).then_some(&self.publisher),
                    (self.rating != base.rating).then_some(self.rating),
                ])?;
            }
            install()
        })
    }

    pub(crate) fn save_shared(&self, link: &crate::shared::Shared, path: &Path, expected: &Self) -> Result<()> {
        link.write(|tx| {
            let key = crate::shared::file_key(tx, path)?.ok_or_else(|| anyhow::anyhow!("등록된 도서를 찾을 수 없습니다."))?;
            let current = tx.query_row("SELECT coalesce(title,''),coalesce(writer,''),coalesce(genre,''),
                coalesce(publisher,''),cast(coalesce(nullif(rating_override,''),rating,0) AS REAL), has_metadata
                FROM files WHERE path=?1", [&key], |row| {
                let text = |i: usize| row.get::<_, String>(i).map(|s| s.nfc().collect::<String>());
                let mut title = text(0)?;
                if title.trim().is_empty() {
                    title = path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect();
                }
                Ok(Self { title, author: text(1)?, genre: text(2)?, publisher: text(3)?,
                    rating: (row.get::<_, f64>(4)? * 10.).round().clamp(0., 100.) as u8,
                    incomplete: row.get::<_, i32>(5).unwrap_or_default() == 0 })
            })?;
            ensure!(&current == expected, "기존 앱에서 도서 정보를 변경했습니다. F5로 다시 확인하세요.");
            let values = self.values();
            let original = current.values();
            for (index, column) in ["title", "writer", "genre", "publisher"].into_iter().enumerate() {
                if values[index] == original[index] { continue; }
                tx.execute(&format!("UPDATE files SET {column}=?1,has_metadata=1,metadata_override=1 WHERE path=?2"),
                    params![values[index], key])?;
            }
            if current.rating != self.rating {
                tx.execute("UPDATE files SET rating=?1,rating_override=?1 WHERE path=?2", params![values[4], key])?;
            }
            crate::shared::mark_metadata(tx, &key)
        })
    }

    pub(super) fn install(self, lib: &mut Library, id: usize) {
        let original = Self::original(lib, id);
        if self == original { lib.original_details.remove(&id); } else { lib.original_details.insert(id, original); }
        let book = &mut lib.books[id];
        if book.title != self.title { book.original_tone = None; }
        book.title = self.title;
        book.author = self.author;
        if *book.genre != self.genre { book.genre = self.genre.into(); }
        if *book.publisher != self.publisher { book.publisher = self.publisher.into(); }
        book.rating = self.rating;
        book.incomplete = self.incomplete;
    }
}

pub(super) fn load(tx: &Transaction, lib: &mut Library, resolver: &mut super::Resolver) -> Result<()> {
    if !tx.table_exists(None, "book_edits")? { return Ok(()); }
    let mut query = tx.prepare("SELECT path,title,author,genre,publisher,rating FROM book_edits")?;
    let mut rows = query.query([])?;
    let mut updates = vec![];
    let mut authors_changed = false;
    while let Some(row) = rows.next()? {
        let path = Path::new(row.get_ref(0)?.as_str()?);
        let Some(id) = resolver.book(lib, path) else {
            if let Some(rating) = row.get::<_, Option<u8>>(5)? {
                ensure!(rating <= 100, "저장된 평점이 올바르지 않습니다.");
                lib.outside_ratings.insert(crate::snapshot::key(path), rating);
            }
            continue;
        };
        let mut details = Details::original(lib, id);
        for (index, field) in [&mut details.title, &mut details.author, &mut details.genre, &mut details.publisher]
            .into_iter().enumerate() {
            if let Some(value) = row.get::<_, Option<String>>(index + 1)? {
                *field = value;
                details.incomplete = false;
            }
        }
        if let Some(value) = row.get::<_, Option<u8>>(5)? {
            ensure!(value <= 100, "저장된 평점이 올바르지 않습니다.");
            details.rating = value;
        }
        authors_changed |= details.author != lib.books[id].author;
        updates.push((id, details));
    }
    for (id, details) in updates { details.install(lib, id); }
    if authors_changed { lib.index_authors(); }
    Ok(())
}

fn update_authors(lib: &mut Library, browser: &mut Browser) {
    let previous = std::mem::take(&mut lib.authors);
    lib.index_authors();
    for route in browser.back.iter_mut().chain(&mut browser.forward).chain(std::iter::once(&mut browser.route)) {
        if let Route::Author(i) = *route {
            *route = lib.author_id(&previous[i].0).map_or(Route::Authors, Route::Author);
        }
    }
}

impl Desk {
    pub(super) fn catalog_updated(&mut self, id: usize, edited: Details, w: &mut Window, cx: &mut Context<Self>) {
        let author_changed = edited.author != self.lib.books[id].author;
        self.lib.catalog_revision += 1;
        edited.install(&mut self.lib, id);
        self.find.invalidate(&mut self.browser);
        if self.lib.shared.is_some() && id < self.lib.registered().len() {
            self.lib.updated.retain(|&i| i != id);
            self.lib.updated.insert(0, id);
            self.lib.activity.dates[2].insert(id,chrono::Utc::now().timestamp_millis());
            self.lib.updated.truncate(1000);
        }
        if author_changed { update_authors(&mut self.lib, &mut self.browser); }
        if self.browser.route != Route::Dashboard {
            self.refresh(w, cx);
            if let Some(i) = self.browser.entries.iter().position(|e| *e == Entry::Book(id)) {
                self.choose(i, false, false, w, cx);
                self.grid = self.measure_grid();
                self.reveal(i, ScrollStrategy::Center);
            }
        }
    }

    pub(crate) fn edit_book(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || self.lib.path(id).is_none() { return; }
        self.pop(Menu::EditBook(id), w, cx);
        self.fill_details(id, false, w, cx);
    }

    pub(crate) fn fill_details(&mut self, id: usize, reset: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.form_error = None;
        let initial = if reset { Details::original(&self.lib, id) } else { Details::from(&self.lib.books[id]) };
        for (input, value) in self.fields.iter().zip(initial.values()) {
            input.update(cx, |field, cx| field.set(&value, w, cx));
        }
        self.fields[0].focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(crate) fn save_details(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || self.menu != Menu::EditBook(id) { return; }
        let Some(path) = self.lib.path(id) else { return };
        let base = Details::original(&self.lib, id);
        let values = self.fields.each_ref().map(|f| f.read(cx).content.as_ref());
        let edited = match base.edited(values) {
            Ok(edited) => edited,
            Err(error) => {
                self.form_error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        self.menu = Menu::None;
        self.focus.focus(w, cx);
        cx.notify();
        if edited == Details::from(&self.lib.books[id]) { return; }
        let revision = self.lib.catalog_revision;
        let current = Details::from(&self.lib.books[id]);
        let shared = self.lib.shared.clone();
        self.saving_catalog = true;
        let task = cx.background_spawn(async move {
            if let Some(link) = shared {
                edited.save_shared(&link, &path, &current)?;
            } else {
                edited.save(&profile::root(), revision, &path, &base)?;
            }
            Ok::<_, anyhow::Error>(edited)
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.saving_catalog = false;
                match result {
                    Err(e) => s.message(crate::interface::translated!("도서 정보 저장 실패 · {}", crate::interface::tr(&e.to_string())), cx),
                    Ok(edited) => {
                        s.catalog_updated(id,edited,w,cx);
                        s.message("이 서재에 도서 정보를 저장했습니다.", cx);
                    }
                }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn validation_handles_hangul_decimals_ranges_and_missing_values() {
        assert_eq!(rating(" 8.5 ").unwrap(), 85);
        assert_eq!(rating("10.0").unwrap(), 100);
        for blank in ["", "0.0", "-"] { assert_eq!(rating(blank).unwrap(), 0); }
        for bad in ["1e1", "NaN", "10.1", "-2", "8.12", "11", "1.", ".5"] { assert!(rating(bad).is_err()); }
        let base = Details {
            title: "한글".into(), author: "".into(), genre: "".into(), publisher: "".into(),
            rating: 0, incomplete: true,
        };
        assert!(base.edited(["   ", "", "", "", ""]).is_err());
        assert!(base.edited(["악\n보", "", "", "", ""]).is_err());
        let title = "한글".nfd().collect::<String>();
        let value = base.edited([&title, "", "", "", "9.9"]).unwrap();
        assert!(value.incomplete);
        assert_eq!(value.title, "한글");
        assert_eq!(value.rating, 99);
    }

    #[test]
    fn details_apply_only_fields_edited_locally_and_allow_reset() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let books = base.join("books");
        let root = base.join("profile");
        fs::create_dir(&books).unwrap();
        fs::write(books.join("여행.epub"), "original").unwrap();
        let read = || Library::local(vec![books.clone()]).unwrap();
        let mut lib = read();
        let path = lib.path(0).unwrap();
        lib.books[0].publisher = "초판".into();
        let initial = Details::from(&lib.books[0]);
        initial.edited(["해안 이야기", "이우진", "수필", "초판", "8.5"]).unwrap()
            .save(&root, 0, &path, &initial).unwrap();
        let mut next = read();
        next.books[0].publisher = "개정판".into();
        next.books[0].author = "원래 이름".into();
        super::super::apply(&mut next, &root).unwrap();
        assert_eq!(next.books[0].author, "이우진");
        assert_eq!(next.books[0].rating_label(), "8.5");
        assert!(next.books[0].matches("해안 이우진 수필 개정판"));
        assert_eq!(next.authors, [("이우진".into(), 1)]);
        let base = Details::original(&next, 0);
        assert_eq!(base.author, "원래 이름");
        assert_eq!(base.publisher, "개정판");
        base.save(&root, 1, &path, &base).unwrap();
        let mut fresh = read();
        super::super::apply(&mut fresh, &root).unwrap();
        assert!(fresh.original_details.is_empty());
        assert_eq!(fresh.books[0].rating, 0);
        assert_eq!(fs::read(path).unwrap(), b"original");
    }

    #[test]
    fn reindex_preserves_other_author_routes_when_names_move() {
        let mut lib = Library::local(vec![std::env::current_dir().unwrap().join("examples/books")]).unwrap();
        lib.books[0].author = "가".into();
        lib.books[1].author = "나".into();
        lib.index_authors();
        let mut browser = Browser {
            route: Route::Author(0), back: vec![Route::Author(1)], forward: vec![Route::All, Route::Author(0)],
            ..Default::default()
        };
        lib.books[0].author = "다".into();
        update_authors(&mut lib, &mut browser);
        assert_eq!(browser.route, Route::Authors);
        assert_eq!(browser.back, [Route::Author(0)]);
        assert_eq!(browser.forward, [Route::All, Route::Authors]);
        assert_eq!(lib.authors[0].0, "나");
    }
}

use crate::{Entry, Group, Library, Sort, metadata::Field};
use std::{borrow::Cow, cmp::Ordering};
use crate::interface::collation::KOREAN;

// folderViewState uses Intl.Collator("ko", { numeric: true }) in every UI language.
// Keep page and archive order independent from the library's list order.
pub(crate) fn compare_names(a: &str, b: &str) -> Ordering {
    if a == b { Ordering::Equal } else { KOREAN.numeric.compare(a, b) }
}

pub fn file_name(lib: &Library, i: usize) -> &str {
    let b = &lib.books[i];
    b.file.as_deref().and_then(|p| p.file_name()).and_then(|p| p.to_str()).unwrap_or(&b.title)
}

pub fn author(lib: &Library, i: usize) -> &str {
    let name = lib.books[i].author.trim();
    if name.is_empty() { lib.field(i, Field::Creators) } else { name }
}

pub fn field(lib: &Library, i: usize, column: usize) -> &str {
    let b = &lib.books[i];
    match column {
        4 => lib.field(i, Field::Resolution),
        7 => lib.field(i, Field::Series),
        8 => file_name(lib, i),
        9 => &b.title,
        10 => lib.field(i, Field::Volume),
        11 => lib.field(i, Field::Number),
        12 => author(lib, i),
        14 => lib.field(i, Field::SeriesGroup),
        15 => lib.field(i, Field::Creators),
        16 => &b.publisher,
        17 => lib.folders[b.folder].path.to_str().unwrap_or(""),
        18 => &b.format,
        19 => lib.field(i, Field::Imprint),
        20 => &b.genre,
        21 => lib.field(i, Field::VolumeCount),
        23 => lib.field(i, Field::Format),
        _ => "",
    }
}

impl Entry {
    pub fn created_ms(self, lib: &Library) -> i64 {
        match self {
            Self::Folder(i) => lib.folders[i].created_ms,
            Self::Book(i) => lib.books[i].created_ms,
            Self::Collection(i) => chrono::DateTime::parse_from_rfc3339(&lib.collections[i].created_at)
                .map_or(0, |t| t.timestamp_millis()),
            _ => 0,
        }
    }
}

impl Sort {
    pub fn key(self) -> &'static str {
        match self {
            Self::Date => "modified", Self::Title => "title", Self::Author => "author",
            Self::Activity => "activity",
            Self::Size => "size", Self::Format => "ext", Self::Rating => "rating",
            Self::Progress => "progress",
            Self::Column(i) => super::FIELDS.get(i).map_or("name", |v| v.0),
        }
    }
    pub fn from_key(key: &str) -> Self {
        match key {
            "modified" | "mtime" | "date" | "" => Self::Date,
            "title" => Self::Title,
            "author" | "writer" => Self::Author,
            "size" => Self::Size,
            "ext" | "type" => Self::Format,
            "rating" => Self::Rating,
            "progress" | "viewer_reading_status" => Self::Progress,
            _ => super::FIELDS.iter().position(|v| v.0 == key).filter(|&i| i >= 3)
                .map_or(Self::Date, Self::Column),
        }
    }

    pub fn compare(self, left: Entry, right: Entry, lib: &Library, descending: bool) -> Ordering {
        let order = match (left, right) {
            (Entry::Collection(i), Entry::Collection(j)) if self == Self::Column(6) => {
                let (a, b) = (left.created_ms(lib), right.created_ms(lib));
                if (a == 0) != (b == 0) { return (a == 0).cmp(&(b == 0)); }
                a.cmp(&b).then_with(|| compare_names(&lib.collections[i].name, &lib.collections[j].name))
            }
            (Entry::Folder(i), Entry::Folder(j)) => {
                let (a, b) = (&lib.folders[i], &lib.folders[j]);
                let result = match self {
                    Self::Size => {
                        let (u,v) = (left.known_size(lib), right.known_size(lib));
                        if u.is_none() != v.is_none() { return u.is_none().cmp(&v.is_none()); }
                        u.cmp(&v)
                    }
                    Self::Date | Self::Column(6) => {
                        let (u, v) = if self == Self::Date { (left.modified_ms(lib), right.modified_ms(lib)) }
                            else { (a.created_ms, b.created_ms) };
                        if (u == 0) != (v == 0) { return (u == 0).cmp(&(v == 0)); }
                        u.cmp(&v)
                    }
                    Self::Column(17) => compare_names(a.path.parent().and_then(|p| p.to_str()).unwrap_or(""),
                        b.path.parent().and_then(|p| p.to_str()).unwrap_or("")),
                    _ => Ordering::Equal,
                };
                result.then_with(|| compare_names(&a.name, &b.name))
            }
            (Entry::Folder(_), _) => return Ordering::Less,
            (_, Entry::Folder(_)) => return Ordering::Greater,
            (Entry::Book(i), Entry::Book(j)) => {
                let (a,b) = (&lib.books[i], &lib.books[j]);
                // sortFolderFiles uses a filename tie-breaker only for directories.
                // Keep source order for books sharing a date, status or metadata field.
                match self {
                    Self::Title => compare_names(&a.title, &b.title),
                    Self::Date | Self::Activity => a.modified_ms.cmp(&b.modified_ms),
                    Self::Size => lib.displayed_size(i).cmp(&lib.displayed_size(j)),
                    Self::Format => a.format.cmp(&b.format),
                    Self::Author => compare_names(author(lib, i), author(lib, j)),
                    Self::Rating => a.rating.cmp(&b.rating),
                    Self::Progress => a.percent.cmp(&b.percent),
                    Self::Column(3) => lib.duplicate_counts.get(&i).cmp(&lib.duplicate_counts.get(&j)),
                    Self::Column(6) => a.created_ms.cmp(&b.created_ms),
                    Self::Column(22) => a.pages.cmp(&b.pages),
                    Self::Column(n) => compare_names(field(lib, i, n), field(lib, j, n)),
                }
            }
            _ => compare_names(left.title(lib), right.title(lib)),
        };
        if descending { order.reverse() } else { order }
    }
}

impl Group {
    pub const OPTIONS: [(Self, &'static str); 9] = [
        (Self::Off, "none"), (Self::Directory, "folder_path"), (Self::Format, "ext"), (Self::Series, "series"),
        (Self::AuthorSeries, "author_series"), (Self::Title, "title"), (Self::Author, "author"),
        (Self::Publisher, "publisher"), (Self::Genre, "genre"),
    ];
    pub fn from_key(name: &str) -> Self {
        Self::OPTIONS.iter().find(|(_,k)| *k == name).map_or(Self::Off, |(g,_)| *g)
    }
    pub fn key(self) -> &'static str {
        Self::OPTIONS.iter().find(|(g,_)| *g == self).map_or("none", |(_,k)| *k)
    }
    pub fn name(self, lib: &Library, entry: Entry) -> Cow<'_,str> {
        let Some(i) = entry.book(lib) else { return entry.format(lib).into() };
        fn label(s: &str) -> &str { if s.trim().is_empty() { crate::interface::tr("미분류") } else { s.trim() } }
        let b = &lib.books[i];
        let value = match self {
            Self::Author => author(lib,i),
            Self::AuthorSeries => return Cow::Owned(format!("{} / {}", label(author(lib,i)), label(field(lib,i,7)))),
            Self::Series => field(lib,i,7),
            Self::Title => &b.title,
            Self::Genre => &*b.genre,
            Self::Publisher => &*b.publisher,
            Self::Directory => return lib.folders[b.folder].path.to_string_lossy(),
            _ => &*b.format,
        };
        Cow::Borrowed(label(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Browser, Route};
    #[test]
    fn library_names_use_the_numeric_korean_collator() {
        let mut names = ["Saga 10", "あさ", "_sample", "한글10", "Saga 2", "기억", "_만화", "3", "한글2"];
        names.sort_by(|a, b| compare_names(a, b));
        assert_eq!(names, ["_만화", "_sample", "3", "기억", "한글2", "한글10", "Saga 2", "Saga 10", "あさ"]);
        assert_eq!(compare_names("기억 2", "기억 02"), Ordering::Equal);
    }

    #[test]
    fn directories_use_aliases_and_virtual_lists_only_count_visible_members() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("books")).unwrap();
        std::fs::write(dir.path().join("books/story.txt"), "text").unwrap();
        std::fs::write(dir.path().join("intro.txt"), "intro").unwrap();
        let mut lib = Library::local(vec![dir.path().to_path_buf()]).unwrap();
        let root = lib.roots[0];
        let child = lib.folders[root].children[0];
        lib.favorites = vec![root, child];
        lib.favorite_names.insert(root, "Travel".into());
        lib.favorite_names.insert(child, "문학".into());
        let mut b = Browser { sort: Sort::Column(8), descending: false, ..Default::default() };
        b.visit(Route::Favorites, &lib, false);
        assert_eq!(b.entries, [Entry::Folder(child), Entry::Folder(root)]);
        assert_eq!((b.folders, b.files, b.total), (2, 0, 0));
        let rail = crate::interface::collation::folder_rail();
        let mut letters = ['ㅁ', 'T'];
        letters.sort_unstable_by(|&a, &b| rail.initials(a, b));
        assert_eq!(b.letters, letters);
        crate::interface::with_language(1, || b.sort_index());
        assert_eq!(b.initial_choices, [('T', 1), ('ㅁ', 1)]);
        assert_eq!(b.letters, letters);
        b.initial_filter = Some('ㅁ');
        b.rebuild(&lib);
        assert_eq!(b.entries, [Entry::Folder(child)]);
        b.visit(Route::Folder(root), &lib, false);
        b.files_only = true;
        b.rebuild(&lib);
        assert_eq!(b.entries.len(), 1);
        assert_eq!((b.folders, b.files, b.total), (0, 2, 9));
    }

    #[test]
    fn only_missing_group_fields_follow_the_interface_language() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("one.txt"), "a").unwrap();
        std::fs::write(dir.path().join("two.txt"), "b").unwrap();
        let mut lib = Library::local(vec![dir.path().to_owned()]).unwrap();
        lib.books[0].author = "미분류".into();
        let mut browser = Browser { group: Group::AuthorSeries, ..Default::default() };
        browser.visit(Route::Folder(lib.roots[0]), &lib, false);
        assert_eq!(browser.groups, [(0, "미분류 / 미분류".into(), 2)]);
        browser.folded.insert(browser.groups[0].1.clone());
        browser.project_groups(&lib);
        crate::interface::with_language(1, || {
            assert!(browser.translate_groups(&lib, 0));
            browser.rebuild(&lib);
            assert_eq!(browser.groups.len(), 2);
            assert!(browser.folded.contains("미분류 / Uncategorized"));
            assert!(browser.folded.contains("Uncategorized / Uncategorized"));
            assert!(browser.entries.is_empty());
        });
        crate::interface::with_language(2, || {
            assert!(browser.translate_groups(&lib, 1));
            browser.rebuild(&lib);
            assert_eq!(Group::Author.name(&lib, Entry::Book(0)), "미분류");
            assert_eq!(Group::AuthorSeries.name(&lib, Entry::Book(1)), "未分類 / 未分類");
            assert!(browser.entries.is_empty());
        });
    }

    #[test]
    fn natural_file_names_are_independent_of_titles_and_folders_stay_first() {
        let temp = tempfile::tempdir().unwrap();
        for n in ["10","2"] {
            std::fs::create_dir(temp.path().join(format!("서가 {n}"))).unwrap();
            std::fs::write(temp.path().join(format!("제{n}권.txt")), "a").unwrap();
        }
        let mut lib = Library::local(vec![temp.path().to_path_buf()]).unwrap();
        for book in &mut lib.books {
            book.title = if book.name().contains("10") { "a" } else { "b" }.into();
        }
        let mut b = Browser { sort: Sort::from_key("name"), descending: false, ..Default::default() };
        b.visit(Route::Folder(lib.roots[0]),&lib,false);
        let titles = |b: &Browser| b.entries.iter().map(|e| e.title(&lib)).collect::<Vec<_>>();
        assert_eq!(titles(&b), ["서가 2","서가 10","b","a"]);
        b.sort = Sort::Title;
        b.rebuild(&lib);
        assert_eq!(titles(&b), ["서가 2","서가 10","a","b"]);
        b.descending = true;
        b.rebuild(&lib);
        assert_eq!(titles(&b), ["서가 10","서가 2","b","a"]);
        b.group = Group::AuthorSeries;
        b.rebuild(&lib);
        assert_eq!(b.groups, [(2, "미분류 / 미분류".into(),2)]);
        b.folded.insert(b.groups[0].1.clone());
        b.project_groups(&lib);
        assert_eq!(b.entries.len(),2);
        assert_eq!(b.reveal_letter('ㅈ', &lib),Some(2));
        assert_eq!(b.entries.len(),4);
        b.files_only = true;
        b.rebuild(&lib);
        assert_eq!(titles(&b), ["b","a"]);
    }
}

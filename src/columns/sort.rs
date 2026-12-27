use crate::{Entry, Group, Library, Sort, metadata::Field};
use leaf::comic::natural;
use std::{borrow::Cow, cmp::Ordering};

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
    pub fn created(self, lib: &Library) -> i64 {
        match self {
            Self::Folder(i) => lib.folders[i].created,
            Self::Book(i) => lib.books[i].created,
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
            (Entry::Folder(i), Entry::Folder(j)) => {
                let (a, b) = (&lib.folders[i], &lib.folders[j]);
                let result = match self {
                    Self::Size => {
                        let (u,v) = (left.known_size(lib), right.known_size(lib));
                        if u.is_none() != v.is_none() { return u.is_none().cmp(&v.is_none()); }
                        u.cmp(&v)
                    }
                    Self::Date | Self::Column(6) => {
                        let (u, v) = if self == Self::Date { (a.latest, b.latest) } else { (a.created, b.created) };
                        if (u == 0) != (v == 0) { return (u == 0).cmp(&(v == 0)); }
                        u.cmp(&v)
                    }
                    Self::Column(17) => a.path.parent().cmp(&b.path.parent()),
                    _ => Ordering::Equal,
                };
                result.then_with(|| natural(&a.name, &b.name))
            }
            (Entry::Folder(_), _) => return Ordering::Less,
            (_, Entry::Folder(_)) => return Ordering::Greater,
            (Entry::Book(i), Entry::Book(j)) => {
                let (a,b) = (&lib.books[i], &lib.books[j]);
                let missing = |i: usize| match self {
                    Self::Date => lib.books[i].modified == 0,
                    Self::Column(3) => !lib.duplicate_counts.contains_key(&i),
                    Self::Column(6) => lib.books[i].created == 0,
                    Self::Column(22) => lib.books[i].pages == 0,
                    Self::Author => author(lib,i).is_empty(),
                    Self::Column(n) => field(lib,i,n).is_empty(),
                    _ => false,
                };
                let unknown = missing(i).cmp(&missing(j));
                if !unknown.is_eq() { return unknown; }
                match self {
                    Self::Title => natural(&a.title, &b.title),
                    Self::Date | Self::Activity => a.modified.cmp(&b.modified),
                    Self::Size => a.size.cmp(&b.size),
                    Self::Format => a.format.cmp(&b.format),
                    Self::Author => natural(author(lib, i), author(lib, j)),
                    Self::Rating => a.rating.cmp(&b.rating),
                    Self::Progress => a.percent.cmp(&b.percent),
                    Self::Column(3) => lib.duplicate_counts.get(&i).cmp(&lib.duplicate_counts.get(&j)),
                    Self::Column(6) => a.created.cmp(&b.created),
                    Self::Column(22) => a.pages.cmp(&b.pages),
                    Self::Column(n) => natural(field(lib, i, n), field(lib, j, n)),
                }.then_with(|| natural(file_name(lib,i), file_name(lib,j)))
            }
            _ => natural(left.title(lib), right.title(lib)),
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
        fn label(s: &str) -> &str { if s.trim().is_empty() { "미분류" } else { s.trim() } }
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

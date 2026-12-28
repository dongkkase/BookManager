//! Display metadata shared by the table, book panel, recommendations and series check.
use crate::library::Library;
use rusqlite::Connection;
use std::{collections::HashMap, sync::Arc};
use unicode_normalization::{UnicodeNormalization, is_nfc};

#[derive(Clone, Copy)]
pub enum Field {
    Series,
    Volume,
    Number,
    Published,
    Isbn,
    Language,
    Resolution,
    Description,
    Tags,
    Duration,
    Codec,
    Album,
    VolumeCount,
    AgeRating,
    SeriesGroup,
    Creators,
    Imprint,
    Format,
    Penciller,
    Inker,
    Colorist,
    Letterer,
    CoverArtist,
    Editor,
    Characters,
    BookType,
    PageCount,
}

const COLUMNS: [&str; 27] = [
    "series", "volume", "number", "publish_date", "isbn", "language", "resolution",
    "summary", "tags", "duration_seconds", "codec", "album", "volume_count", "age_rating",
    "series_group", "creators", "imprint", "format",
    "penciller", "inker", "colorist", "letterer", "cover_artist", "editor", "characters", "book_type", "page_count",
];

// A record stores only populated columns. Count lower set bits to locate
// the requested label without scanning the other fields.
const _: () = assert!(COLUMNS.len() <= u32::BITS as usize);

struct Row {
    first: usize,
    present: u32,
}

impl Row {
    fn offset(&self, field: Field) -> Option<usize> {
        let bit = 1u32 << field as usize;
        (self.present & bit != 0).then(|| self.first + (self.present & (bit - 1)).count_ones() as usize)
    }
}

#[derive(Default)]
pub struct Metadata {
    // Only rows after the 65,535th distinct label need wide indices. Keep
    // the existing prefix intact when a larger catalog crosses that boundary.
    records: Vec<Row>,
    narrow: Vec<u16>,
    wide: Vec<u32>,
    small_rows: usize,
    labels: Vec<Arc<str>>,
}

impl Metadata {
    // A fresh install or an old import can lack any of the optional fields.
    pub fn columns(db: &Connection) -> rusqlite::Result<String> {
        COLUMNS.iter().map(|name| {
            db.column_exists(None, "files", name).map(|exists| {
                if exists { format!("CAST({name} AS TEXT)") } else { "NULL".into() }
            })
        }).collect::<rusqlite::Result<Vec<_>>>().map(|fields| fields.join(","))
    }

    pub fn reserve(&mut self, count: usize) -> anyhow::Result<()> {
        self.records.try_reserve_exact(count)?;
        Ok(())
    }

    pub fn push<'a>(&mut self, lookup: &mut HashMap<Arc<str>, u32>, text: impl Fn(usize) -> &'a str) {
        let mut record = [0; COLUMNS.len()];
        let mut present = 0;
        let mut len = 0;
        for i in 0..COLUMNS.len() {
            let raw = text(i).trim();
            if raw.is_empty() { continue; }
            present |= 1 << i;
            record[len] = if let Some(&index) = lookup.get(raw) {
                index
            } else {
                let index = self.labels.len() as u32 + 1;
                let label: Arc<str> = raw.into();
                lookup.insert(label.clone(), index);
                self.labels.push(if is_nfc(raw) { label } else { raw.nfc().collect::<String>().into() });
                index
            };
            len += 1;
        }
        if self.labels.len() <= u16::MAX as usize {
            self.records.push(Row { first: self.narrow.len(), present });
            self.narrow.extend(record[..len].iter().map(|&key| key as u16));
            self.small_rows += 1;
        } else {
            self.records.push(Row { first: self.wide.len(), present });
            self.wide.extend_from_slice(&record[..len]);
        }
    }

    pub fn get(&self, id: usize, field: Field) -> Option<&Arc<str>> {
        let at = self.records.get(id)?.offset(field)?;
        let key = if id < self.small_rows {
            u32::from(self.narrow[at])
        } else {
            self.wide[at]
        };
        let index = key.checked_sub(1)?;
        self.labels.get(index as usize)
    }

    pub fn shared_strings(&self) -> usize {
        self.labels.len()
    }
}

impl Library {
    pub fn field(&self, id: usize, field: Field) -> &str {
        self.snapshot.as_ref().and_then(|s| s.metadata.get(id, field))
            .map_or("", AsRef::as_ref)
    }

    // The file column is text. A viewer can report a different numeric page
    // count for its current layout without changing this catalog label.
    pub(crate) fn page_count_label(&self, id: usize) -> Option<String> {
        let label = self.field(id, Field::PageCount);
        if !label.is_empty() { return Some(label.to_owned()); }
        let pages = self.books[id].pages;
        (pages > 0).then(|| pages.to_string())
    }

    pub fn summary(&self, id: usize) -> Option<String> {
        let description = self.field(id, Field::Description);
        if description.is_empty() { self.summaries.get(&id).cloned() } else { Some(description.to_owned()) }
    }

    pub fn series_title(&self, id: usize) -> &str {
        let series = self.field(id, Field::Series);
        if series.is_empty() { &self.books[id].title } else { series }
    }

    pub fn volume(&self, id: usize) -> &str {
        let volume = self.field(id, Field::Volume);
        if volume.is_empty() { self.field(id, Field::Number) } else { volume }
    }

    pub fn duration(&self, id: usize) -> Option<String> {
        self.field(id, Field::Duration).parse::<f64>().ok()
            .filter(|s| s.is_finite() && *s > 0.).map(crate::audio::clock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ratings_keep_one_decimal_place_and_match_the_demo_scale() {
        let mut lib = Library::local(vec![std::env::current_dir().unwrap().join("examples/books")]).unwrap();
        let book = &mut lib.books[0];
        for (rating, label) in [(0, "-"), (85, "8.5"), (90, "9"), (100, "10")] {
            book.rating = rating;
            assert_eq!(book.rating_label(), label);
        }
    }

    #[test]
    fn sparse_rows_keep_field_order_and_never_cross_record_boundaries() {
        let mut table = Metadata::default();
        let mut lookup = HashMap::new();
        for gap in [true, false, true] {
            table.push(&mut lookup, |i| match (gap, i) {
                (true, _) => "  ",
                (false, 0) => "연작",
                (false, 7) => " 줄거리 ",
                (false, 23) => "편집",
                (false, 25) => "소설",
                (false, 26) => "100.0",
                _ => "",
            });
        }
        assert_eq!(table.narrow.len(), 5);
        for id in [0, 2, 3, usize::MAX] {
            assert!(table.get(id, Field::Series).is_none());
            assert!(table.get(id, Field::BookType).is_none());
        }
        assert_eq!(table.get(1, Field::Series).unwrap().as_ref(), "연작");
        assert_eq!(table.get(1, Field::Description).unwrap().as_ref(), "줄거리");
        assert_eq!(table.get(1, Field::Editor).unwrap().as_ref(), "편집");
        assert!(table.get(1, Field::Characters).is_none());
        assert_eq!(table.get(1, Field::BookType).unwrap().as_ref(), "소설");
        assert_eq!(table.get(1, Field::PageCount).unwrap().as_ref(), "100.0");
    }

    #[test]
    fn large_label_tables_preserve_rows_across_the_index_boundary() {
        let mut table = Metadata::default();
        let mut lookup = HashMap::new();
        table.labels.resize(u16::MAX as usize - 1, Arc::from("shared"));
        for value in ["작은 색인", "큰 색인", "작은 색인"] {
            table.push(&mut lookup, |i| if i == 0 { value } else { "" });
        }
        assert_eq!((table.small_rows, table.records.len()), (1, 3));
        for (id, title) in ["작은 색인", "큰 색인", "작은 색인"].into_iter().enumerate() {
            assert_eq!(&**table.get(id, Field::Series).unwrap(), title);
            assert!(table.get(id, Field::Album).is_none());
        }
    }

    #[test]
    fn repeated_values_share_storage_and_blank_columns_are_optional() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE files(series TEXT, volume INTEGER, summary TEXT);
            INSERT INTO files VALUES ('여행', 1, '한 권의 책'), ('여행', 2, '한 권의 책');").unwrap();
        let columns = Metadata::columns(&db).unwrap();
        let mut query = db.prepare(&format!("SELECT {columns} FROM files ORDER BY volume")).unwrap();
        let mut rows = query.query([]).unwrap();
        let mut table = Metadata::default();
        let mut lookup = HashMap::new();
        while let Some(row) = rows.next().unwrap() {
            table.push(&mut lookup, |i| row.get_ref(i).unwrap().as_str().unwrap_or(""));
        }
        assert_eq!(table.shared_strings(), 4);
        assert_eq!(&**table.get(1, Field::Volume).unwrap(), "2");
        assert!(table.get(1, Field::Isbn).is_none());
        assert!(table.get(50, Field::Published).is_none());
        assert!(Arc::ptr_eq(table.get(0, Field::Description).unwrap(), table.get(1, Field::Description).unwrap()));
    }
}

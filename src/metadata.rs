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
}

const COLUMNS: [&str; 26] = [
    "series", "volume", "number", "publish_date", "isbn", "language", "resolution",
    "summary", "tags", "duration_seconds", "codec", "album", "volume_count", "age_rating",
    "series_group", "creators", "imprint", "format",
    "penciller", "inker", "colorist", "letterer", "cover_artist", "editor", "characters", "book_type",
];

#[derive(Default)]
pub struct Metadata {
    // Only rows after the 65,535th distinct label need wide indices. Keep
    // the existing prefix intact when a larger catalog crosses that boundary.
    records: Vec<[u16; COLUMNS.len()]>,
    wide: Vec<[u32; COLUMNS.len()]>,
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
        for (i, key) in record.iter_mut().enumerate() {
            let raw = text(i).trim();
            if raw.is_empty() { continue; }
            if let Some(&index) = lookup.get(raw) {
                *key = index;
                continue;
            }
            let index = self.labels.len() as u32 + 1;
            let label: Arc<str> = raw.into();
            lookup.insert(label.clone(), index);
            self.labels.push(if is_nfc(raw) { label } else { raw.nfc().collect::<String>().into() });
            *key = index;
        }
        if self.labels.len() <= u16::MAX as usize {
            self.records.push(record.map(|key| key as u16));
        } else {
            self.wide.push(record);
        }
    }

    pub fn get(&self, id: usize, field: Field) -> Option<&Arc<str>> {
        let key = if let Some(row) = self.records.get(id) {
            u32::from(row[field as usize])
        } else {
            self.wide.get(id - self.records.len())?[field as usize]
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
    fn large_label_tables_preserve_rows_across_the_index_boundary() {
        let mut table = Metadata::default();
        let mut lookup = HashMap::new();
        table.labels.resize(u16::MAX as usize - 1, Arc::from("shared"));
        for value in ["작은 색인", "큰 색인", "작은 색인"] {
            table.push(&mut lookup, |i| if i == 0 { value } else { "" });
        }
        assert_eq!((table.records.len(), table.wide.len()), (1, 2));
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

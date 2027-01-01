//! Reuse only the book title. Numbers, editions and output extensions belong to the new volume.
use super::{engine::Input, names, plan::{Naming, Plan, Volume}};
use crate::profile;
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

const DATABASE: &str = "Organizer.sqlite";

fn folder_key(path: &Path) -> Option<String> {
    let name = names::folder(path);
    let name = name.trim();
    let key = name.strip_prefix("(미완)").unwrap_or(name).trim();
    if key.is_empty() || matches!(key, "." | "..") { return None; }
    Some(if cfg!(windows) { key.to_lowercase() } else { key.to_owned() })
}

impl Volume {
    fn title_parts(&self) -> (&str, &str) {
        self.extracted.split_at(self.title_end)
    }

    fn saved_title(&self) -> Option<String> {
        if self.naming == Naming::Generated { return None; }
        let name = names::safe(&self.name);
        let (_, suffix) = self.title_parts();
        let base = if suffix.is_empty() && self.naming == Naming::Edited {
            // A user can add a unit to a suggestion that originally had none.
            names::edited_title(&name, suffix).unwrap_or(&name)
        } else if let Some(prefix) = name.strip_suffix(suffix) {
            prefix.trim_end()
        } else {
            // A unit change or a hand-typed number need not match the extracted suffix.
            // Never use a collision suffix from the reserved output path.
            names::edited_title(&name, suffix)?
        };
        (!base.is_empty() && base != "제목없음_수정필요").then(|| base.to_owned())
    }
}

#[derive(Default)]
pub struct Titles {
    // A folder normally identifies one book. If several books share that folder,
    // prefer the matching extracted title, and never guess between different titles.
    folders: HashMap<String, HashMap<String, String>>,
}

impl Titles {
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join(DATABASE);
        let mut titles = Self::default();
        if !path.try_exists()? { return Ok(titles); }
        ensure!(!root.is_symlink() && path.symlink_metadata()?.is_file(), "이전 책 제목을 읽지 못했습니다.");
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        let mut rows = db.prepare("SELECT folder, extracted, title FROM book_titles")?;
        let mut rows = rows.query([])?;
        while let Some(row) = rows.next()? {
            let title: String = row.get(2)?;
            if title.is_empty() || names::safe(&title) != title { continue; }
            titles.folders.entry(row.get(0)?).or_default().insert(row.get(1)?, title);
        }
        Ok(titles)
    }

    pub(super) fn save(root: &Path, inputs: &[Input], outputs: &[PathBuf], unchanged: &HashSet<PathBuf>) -> Result<Self> {
        let saved = outputs.iter().filter(|path| !unchanged.contains(*path)).collect::<HashSet<_>>();
        let mut changes = Self::default();
        for input in inputs {
            let plan = &input.file.org;
            let Some(key) = folder_key(&plan.target) else { continue; };
            for (path, volume) in input.paths.iter().zip(&plan.volumes) {
                if !saved.contains(path) { continue; }
                let Some(title) = volume.saved_title() else { continue; };
                let original = volume.title_parts().0.to_owned();
                let entries = changes.folders.entry(key.clone()).or_default();
                // An explicit correction takes priority over sibling rows left as suggested.
                if volume.naming == Naming::Edited { entries.insert(original, title); }
                else { entries.entry(original).or_insert(title); }
            }
        }
        if changes.folders.is_empty() { return Ok(changes); }
        profile::ensure_private(root)?;
        let path = root.join(DATABASE);
        profile::open_private(&path)?;
        let mut db = Connection::open(path)?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        let transaction = db.transaction()?;
        transaction.execute_batch("CREATE TABLE IF NOT EXISTS book_titles(
            folder TEXT NOT NULL, extracted TEXT NOT NULL, title TEXT NOT NULL,
            PRIMARY KEY(folder, extracted)) WITHOUT ROWID;")?;
        {
            let mut write = transaction.prepare("INSERT INTO book_titles(folder,extracted,title) VALUES(?1,?2,?3)
                ON CONFLICT(folder,extracted) DO UPDATE SET title=excluded.title")?;
            for (folder, entries) in &changes.folders {
                for (original, title) in entries {
                    write.execute([folder, original, title])?;
                }
            }
        }
        transaction.commit()?;
        Ok(changes)
    }

    pub(super) fn merge(&mut self, updates: Self) {
        for (folder, entries) in updates.folders {
            self.folders.entry(folder).or_default().extend(entries);
        }
    }

    pub(super) fn apply(&self, plan: &mut Plan, explicit: bool) -> usize {
        let entries = folder_key(&plan.target).and_then(|key| self.folders.get(&key));
        let single = entries.and_then(|entries| {
            let first = entries.values().next()?;
            entries.values().all(|title| title == first).then_some(first)
        });
        let mut applied = 0;
        for volume in &mut plan.volumes {
            if !explicit && matches!(volume.naming, Naming::Edited | Naming::Generated) { continue; }
            let (original, suffix) = volume.title_parts();
            if let Some(title) = entries.and_then(|entries| entries.get(original)).or(single) {
                volume.name = format!("{title}{suffix}");
                volume.naming = Naming::Previous;
                applied += 1;
            } else if !explicit && volume.naming == Naming::Previous {
                volume.name.clone_from(&volume.extracted);
                volume.naming = Naming::Extracted;
            }
        }
        applied
    }
}

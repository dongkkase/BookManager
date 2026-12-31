//! Supplement the DB's book totals only for children of the currently open directory.
use crate::{Browser, Desk, Entry, Library, Route, Selection};
use crate::library::reparse_point;
use gpui::{AppContext, Context};
use std::{
    collections::HashSet, fs, io, path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectoryTotals {
    pub bytes: u64,
    pub files: usize,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TotalState {
    #[default]
    Ready,
    Pending,
    Unavailable,
}

#[derive(Default, Clone, Copy)]
pub enum DiskSize {
    #[default]
    NotRequested,
    Pending,
    Ready(DirectoryTotals),
    Failed,
}

impl DiskSize {
    pub fn value(self, catalog: u64) -> Option<u64> {
        match self {
            Self::NotRequested => Some(catalog),
            Self::Ready(n) => Some(n.bytes),
            Self::Pending | Self::Failed => None,
        }
    }
}

impl crate::library::Folder {
    pub(crate) fn file_count(&self, state: &mut TotalState) -> usize {
        match self.disk_size {
            DiskSize::Ready(n) => return n.files,
            DiskSize::NotRequested if !self.transient => return self.count,
            DiskSize::Pending if *state != TotalState::Unavailable => *state = TotalState::Pending,
            _ => *state = TotalState::Unavailable,
        }
        0
    }
}

#[derive(Default)]
pub struct Measurement {
    key: Option<(usize, usize)>,
    folders: Vec<usize>,
    cancel: Arc<AtomicBool>,
}

impl Measurement {
    pub(crate) fn clear(&mut self, lib: &mut Library, generation: usize) {
        self.cancel.store(true, Ordering::Relaxed);
        if self.key.take().is_some_and(|(loaded, _)| loaded == generation) {
            for i in self.folders.drain(..) {
                if matches!(lib.folders[i].disk_size, DiskSize::Pending) {
                    lib.folders[i].disk_size = DiskSize::NotRequested;
                }
            }
        }
    }
}

impl Drop for Measurement {
    fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); }
}

fn disk_totals(root: &Path, cancel: &AtomicBool) -> io::Result<DirectoryTotals> {
    let mut todo = vec![root.to_owned()];
    let mut total = DirectoryTotals::default();
    while let Some(dir) = todo.pop() {
        if cancel.load(Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
        let metadata = dir.symlink_metadata()?;
        if !metadata.is_dir() || reparse_point(&metadata) { return Err(io::ErrorKind::InvalidInput.into()); }
        for item in fs::read_dir(dir)? {
            if cancel.load(Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
            let item = item?;
            let kind = item.file_type()?;
            if kind.is_dir() {
                #[cfg(windows)]
                if reparse_point(&item.metadata()?) { continue; }
                todo.push(item.path());
            } else if kind.is_file() {
                let meta = item.metadata()?;
                if !meta.is_file() { return Err(io::ErrorKind::InvalidData.into()); }
                if reparse_point(&meta) { continue; }
                total.bytes = total.bytes.checked_add(meta.len()).ok_or(io::ErrorKind::InvalidData)?;
                total.files = total.files.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
            }
        }
    }
    Ok(total)
}

fn dates(path: &Path) -> (i64, i64) {
    use crate::library::file_millis;
    path.symlink_metadata().map_or((0, 0), |meta| (file_millis(meta.created()), file_millis(meta.modified())))
}

impl Library {
    pub(crate) fn displayed_size(&self, id: usize) -> u64 {
        self.snapshot.as_ref().and_then(|db| db.measured_sizes.get(&id)).copied().unwrap_or(self.books[id].size)
    }
}

impl Entry {
    pub fn known_size(self, lib: &Library) -> Option<u64> {
        match self {
            Self::Folder(i) if lib.folders[i].transient && matches!(lib.folders[i].disk_size, DiskSize::NotRequested) => None,
            Self::Folder(i) => lib.folders[i].disk_size.value(lib.folders[i].bytes),
            Self::Book(i) => Some(lib.displayed_size(i)),
            Self::Note(i) => Some(lib.displayed_size(lib.notes[i].0)),
            _ => None,
        }
    }

    pub fn size_label(self, lib: &Library) -> String {
        self.known_size(lib).map_or_else(|| "—".to_string(), crate::bytes)
    }
}

impl Browser {
    // Cover workers already stat the source. Adjust existing totals only if
    // the file has changed, without rebuilding the list or moving focus.
    pub(crate) fn measured_file(&mut self, lib: &mut Library, id: usize, size: u64, visible: std::ops::Range<usize>) {
        let old = lib.displayed_size(id);
        if old == size { return; }
        let Some(db) = lib.snapshot.as_mut() else { return; };
        if lib.books[id].size == size { db.measured_sizes.remove(&id); }
        else { db.measured_sizes.insert(id, size); }
        let update = |total: &mut u64| *total = total.saturating_sub(old).saturating_add(size);
        // Folder and all-books listings contain each book once, even after
        // grouping. Verify the current viewport because the worker may finish
        // after a scroll or navigation. Notes can repeat the same book.
        if matches!(self.route, Route::Folder(_) | Route::All) && !self.indexed_search(lib)
            && let Some(rows) = self.entries.get(visible.clone())
            && let Some(offset) = rows.iter().position(|&entry| entry == Entry::Book(id)) {
            update(&mut self.total);
            if self.selection.indices.contains(&(visible.start + offset)) {
                update(&mut self.selection.bytes);
                update(&mut self.selection.file_bytes);
            }
            return;
        }
        let rows = if self.groups.is_empty() { &self.entries } else { &self.unfolded };
        for entry in rows {
            if entry.book(lib) == Some(id) { update(&mut self.total); }
        }
        for &index in &self.selection.indices {
            if self.entries.get(index).and_then(|entry| entry.book(lib)) == Some(id) {
                update(&mut self.selection.bytes);
                update(&mut self.selection.file_bytes);
            }
        }
    }

    pub(crate) fn update_stats(&mut self, lib: &Library) {
        let at = |i| self.entries.get(i).copied();
        let active = self.selection.active.and_then(at);
        let anchor = self.selection.anchor.and_then(at);
        let selected = self.selection.indices.iter().filter_map(|&i| at(i)).collect::<HashSet<_>>();
        self.rebuild(lib);
        if !selected.is_empty() {
            let pos = |item| self.entries.iter().position(|&v| v == item);
            let indices = self.entries.iter().enumerate().filter_map(|(i,v)| selected.contains(v).then_some(i)).collect();
            self.selection = Selection::from_indices(indices, active.and_then(pos), &self.entries, lib);
            self.selection.anchor = anchor.and_then(pos).or(self.selection.active);
        }
    }
}

impl Desk {
    pub fn measure_children(&mut self, cx: &mut Context<Self>) {
        let key = match self.browser.route {
            Route::Folder(dir) if self.lib.local && !self.lib.folders[dir].transient && !self.browser.recursive && self.browser.query.is_empty()
                && (!self.browser.files_only || self.browser.count_hidden_folders()) => Some((self.generation, dir)),
            _ => None,
        };
        if self.measurement.key == key { return; }
        self.measurement.clear(&mut self.lib, self.generation);
        let Some((generation, dir)) = key else { return };
        // A linked folder can gain or lose children during the initial read.
        // Start a single measurement once its visible membership is known.
        if self.checking_directory(dir) { return; }
        let stop = Arc::new(AtomicBool::new(false));
        self.measurement = Measurement { key, folders: Vec::new(), cancel: stop.clone() };
        let mut folders: Vec<(usize, PathBuf)> = Vec::new();
        for i in self.lib.visible_children(dir).to_vec() {
            let child = &mut self.lib.folders[i];
            if matches!(child.disk_size, DiskSize::NotRequested | DiskSize::Failed) {
                child.disk_size = DiskSize::Pending;
                self.measurement.folders.push(i);
                folders.push((i, child.path.clone()));
            }
        }
        let files: Vec<_> = self.lib.visible_files(dir).iter().filter(|&&i| self.lib.books[i].created_ms == 0)
            .filter_map(|&i| self.lib.path(i).map(|p| (i,p))).collect();
        if folders.is_empty() && files.is_empty() { return; }
        self.browser.update_stats(&self.lib);
        let cancel = stop.clone();
        let work = cx.background_spawn(async move {
            let files = files.into_iter().take_while(|_| !cancel.load(Ordering::Relaxed))
                .map(|(i,p)| (i, dates(&p).0)).collect::<Vec<_>>();
            let dirs = folders.into_iter().take_while(|_| !cancel.load(Ordering::Relaxed)).map(|(i,p)| {
                let size = disk_totals(&p, &cancel).map_or(DiskSize::Failed, DiskSize::Ready);
                (i, size, dates(&p))
            }).collect::<Vec<_>>();
            (files, dirs)
        });
        cx.spawn(async move |desk,cx| {
            let (files, folders) = work.await;
            let _ = desk.update(cx, |s,cx| {
                if stop.load(Ordering::Relaxed) || s.measurement.key != key || s.generation != generation { return; }
                s.measurement.folders.clear();
                for (i,t) in files { s.lib.books[i].created_ms = t; }
                for (i, size, (created, modified)) in folders {
                    let f = &mut s.lib.folders[i];
                    f.disk_size = size;
                    f.created_ms = created;
                    f.modified_ms = modified;
                }
                if s.browser.route == Route::Folder(dir) {
                    s.browser.update_stats(&s.lib);
                    cx.notify();
                }
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measuring_a_replaced_book_updates_visible_and_selected_bytes_without_rewriting_the_index() {
        let mut lib = Library::empty();
        lib.books.push(crate::library::Book { size: 90, ..Default::default() });
        lib.books.push(crate::library::Book { size: 50, ..Default::default() });
        lib.snapshot = Some(crate::snapshot::Snapshot::default());
        let mut browser = Browser { route: Route::All, entries: vec![Entry::Book(0), Entry::Book(1)], total: 140, ..Default::default() };
        browser.selection.choose(0, false, false, &browser.entries, &lib);
        for size in [20, 20, 130, 0, 90] {
            browser.measured_file(&mut lib, 0, size, 0..2);
            assert_eq!(browser.entries[0].known_size(&lib), Some(size));
            assert_eq!(browser.total, size + 50);
            assert_eq!((browser.selection.bytes, browser.selection.file_bytes), (size, size));
            assert_eq!(browser.selection.active, Some(0));
            assert_eq!(lib.books[0].size, 90);
        }
        assert!(lib.snapshot.as_ref().unwrap().measured_sizes.is_empty());
    }

    #[test]
    fn cover_measurements_recheck_the_visible_rows_and_count_folded_books_once() {
        let mut lib = Library::empty();
        lib.books = [30, 50, 70].into_iter()
            .map(|size| crate::library::Book { size, ..Default::default() }).collect();
        lib.snapshot = Some(crate::snapshot::Snapshot::default());
        let mut browser = Browser {
            route: Route::Folder(0),
            entries: vec![Entry::Book(2), Entry::Book(0)],
            unfolded: vec![Entry::Book(1), Entry::Book(2), Entry::Book(0)],
            groups: vec![(0, "A".into(), 1), (0, "B".into(), 2)],
            total: 150,
            ..Default::default()
        };
        browser.selection.choose(1, false, false, &browser.entries, &lib);
        browser.measured_file(&mut lib, 0, 40, 1..2);
        browser.measured_file(&mut lib, 2, 75, 0..1);
        assert_eq!((browser.total, browser.selection.bytes), (165, 40));
        // The group folded before the cover returned. The old viewport no
        // longer exists, but the hidden file still counts toward the total.
        browser.measured_file(&mut lib, 1, 55, 0..3);
        browser.measured_file(&mut lib, 0, 45, 0..1);
        assert_eq!((browser.total, browser.selection.bytes, browser.selection.file_bytes), (175, 45, 45));
        assert_eq!(browser.selection.anchor, Some(1));
    }

    #[test]
    fn multiple_notes_for_one_book_each_contribute_the_measured_size() {
        let mut lib = Library::empty();
        lib.books.push(crate::library::Book { size: 40, ..Default::default() });
        lib.snapshot = Some(crate::snapshot::Snapshot::default());
        for page in [1, 2] {
            let note = serde_json::from_value(serde_json::json!({"text":"note","page":page,"date":"2026-01-01"})).unwrap();
            lib.notes.push((0, note));
        }
        let mut browser = Browser {
            route: Route::Notes, entries: vec![Entry::Note(0), Entry::Note(1)], total: 80, ..Default::default()
        };
        browser.selection.choose(0, false, false, &browser.entries, &lib);
        browser.selection.choose(1, true, false, &browser.entries, &lib);
        browser.measured_file(&mut lib, 0, 30, 1..2);
        assert_eq!((browser.total, browser.selection.bytes, browser.selection.file_bytes), (60, 60, 60));
    }

    #[test]
    fn device_rating_refresh_resorts_books_without_losing_the_selection_or_cover() -> anyhow::Result<()> {
        let home = tempfile::tempdir()?;
        let root = home.path().canonicalize()?;
        for file in ["평점.txt", "다른 책.txt"] { fs::write(root.join(file), "책")?; }
        let mut lib = Library::local(vec![root.clone()])?;
        let id = lib.lookup(&root.join("평점.txt")).unwrap();
        let other = lib.lookup(&root.join("다른 책.txt")).unwrap();
        lib.books[id].rating = 20;
        lib.books[id].cover = Some(1);
        lib.books[other].rating = 40;
        let mut browser = Browser { route: Route::All, sort: crate::Sort::Rating, descending: true, ..Default::default() };
        browser.rebuild(&lib);
        assert_eq!(browser.entries, [Entry::Book(other), Entry::Book(id)]);
        browser.selection.choose(1, false, false, &browser.entries, &lib);
        lib.books[id].rating = 90;
        browser.update_stats(&lib);
        assert_eq!(browser.entries, [Entry::Book(id), Entry::Book(other)]);
        assert_eq!(browser.selection.active, Some(0));
        assert_eq!(browser.selection.anchor, Some(0));
        assert_eq!(lib.books[id].cover, Some(1));
        assert_eq!(lib.books[other].rating, 40);
        Ok(())
    }

    #[test]
    fn folder_totals_use_measured_counts_without_altering_catalog_or_hidden_selections() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        fs::write(root.join("book.txt"), b"abc")?;
        let mut lib = Library::local(vec![root.clone()])?;
        let id = lib.roots[0];
        let child = lib.reference_folder(&root.join("New")).unwrap();
        lib.folders[child].parent = Some(id);
        lib.listings.insert(id, crate::library::DirectoryListing {
            children: vec![child], files: lib.folders[id].direct.clone(),
        });
        let mut browser = Browser::default();
        browser.visit(Route::Folder(id), &lib, false);
        let at = browser.entries.iter().position(|&e| e == Entry::Folder(child)).unwrap();
        browser.selection.choose(at, false, false, &browser.entries, &lib);
        lib.folders[child].disk_size = DiskSize::Pending;
        browser.update_stats(&lib);
        assert_eq!(browser.total_state, TotalState::Pending);
        assert_eq!(browser.selection.unknown_sizes, 1);
        lib.folders[child].disk_size = DiskSize::Failed;
        browser.update_stats(&lib);
        assert_eq!(browser.total_state, TotalState::Unavailable);
        lib.folders[child].disk_size = DiskSize::Ready(DirectoryTotals { files: 2, bytes: 9 });
        browser.update_stats(&lib);
        assert_eq!(browser.total_state, TotalState::Ready);
        assert_eq!((browser.folders, browser.files, browser.total), (1, 3, 12));
        assert_eq!((browser.selection.bytes, browser.selection.unknown_sizes), (9, 0));
        assert_eq!(browser.selection.active, Some(at));
        browser.files_only = true;
        browser.rebuild(&lib);
        assert_eq!((browser.entries.len(), browser.folders, browser.files, browser.total), (1, 0, 3, 12));
        assert_eq!(lib.registered().len(), 1);
        assert_eq!((lib.folders[id].count, lib.folders[child].count), (1, 0));
        Ok(())
    }

    #[test]
    fn complete_totals_include_hidden_and_unsupported_files_and_skip_links() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let root = home.path();
        fs::create_dir(root.join("하위"))?;
        let stop = AtomicBool::new(false);
        assert_eq!(disk_totals(root,&stop)?, DirectoryTotals::default());
        fs::write(root.join(".목록"), b"abc")?;
        fs::write(root.join("하위/b.bin"), b"12345")?;
        fs::write(root.join("하위/c.pdf"), b"x")?;
        #[cfg(unix)] {
            std::os::unix::fs::symlink(root, root.join("하위/loop"))?;
            std::os::unix::fs::symlink(root.join(".목록"), root.join("copy"))?;
        }
        assert_eq!(disk_totals(root,&stop)?, DirectoryTotals { bytes: 9, files: 3 });
        assert!(disk_totals(&root.join("missing"),&stop).is_err());
        assert_eq!(DiskSize::Failed.value(120),None);
        stop.store(true,Ordering::Relaxed);
        assert_eq!(disk_totals(root,&stop).unwrap_err().kind(),io::ErrorKind::Interrupted);
        Ok(())
    }
}

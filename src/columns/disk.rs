//! Supplement the DB's book totals only for children of the currently open directory.
use crate::{Browser, Desk, Entry, Library, Route, Selection};
use gpui::{AppContext, Context};
use std::{
    collections::HashSet, fs, io, path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
};

#[derive(Default, Clone, Copy)]
pub enum DiskSize {
    #[default]
    NotRequested,
    Pending,
    Ready(u64),
    Failed,
}

impl DiskSize {
    pub fn value(self, catalog: u64) -> Option<u64> {
        match self {
            Self::NotRequested => Some(catalog),
            Self::Ready(n) => Some(n),
            Self::Pending | Self::Failed => None,
        }
    }
}

#[derive(Default)]
pub struct Measurement {
    key: Option<(usize, usize)>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Measurement {
    fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); }
}

fn disk_size(root: &Path, cancel: &AtomicBool) -> io::Result<u64> {
    let mut todo = vec![root.to_owned()];
    let mut total = 0u64;
    while let Some(dir) = todo.pop() {
        if cancel.load(Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
        if !dir.symlink_metadata()?.is_dir() { return Err(io::ErrorKind::InvalidInput.into()); }
        for item in fs::read_dir(dir)? {
            if cancel.load(Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
            let item = item?;
            let kind = item.file_type()?;
            if kind.is_dir() {
                todo.push(item.path());
            } else if kind.is_file() {
                let meta = item.metadata()?;
                if !meta.is_file() { return Err(io::ErrorKind::InvalidData.into()); }
                total = total.checked_add(meta.len()).ok_or(io::ErrorKind::InvalidData)?;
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
            Self::Folder(i) if lib.folders[i].transient => None,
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
    pub(crate) fn measured_file(&mut self, lib: &mut Library, id: usize, size: u64) {
        let old = lib.displayed_size(id);
        if old == size { return; }
        let Some(db) = lib.snapshot.as_mut() else { return; };
        if lib.books[id].size == size { db.measured_sizes.remove(&id); }
        else { db.measured_sizes.insert(id, size); }
        let update = |total: &mut u64| *total = total.saturating_sub(old).saturating_add(size);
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
                && !self.browser.files_only => Some((self.generation, dir)),
            _ => None,
        };
        if self.measurement.key == key { return; }
        self.measurement.cancel.store(true, Ordering::Relaxed);
        if let Some((generation, dir)) = self.measurement.key && self.generation == generation {
            for i in self.lib.folders[dir].children.clone() {
                if matches!(self.lib.folders[i].disk_size, DiskSize::Pending) {
                    self.lib.folders[i].disk_size = DiskSize::NotRequested;
                }
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.measurement = Measurement { key, cancel: stop.clone() };
        let Some((generation, dir)) = key else { return };
        let mut folders: Vec<(usize, PathBuf)> = Vec::new();
        for i in self.lib.folders[dir].children.clone() {
            let child = &mut self.lib.folders[i];
            if !child.transient && matches!(child.disk_size, DiskSize::NotRequested) {
                child.disk_size = DiskSize::Pending;
                folders.push((i,child.path.clone()));
            }
        }
        let files: Vec<_> = self.lib.folders[dir].direct.iter().filter(|&&i| self.lib.books[i].created_ms == 0)
            .filter_map(|&i| self.lib.path(i).map(|p| (i,p))).collect();
        if folders.is_empty() && files.is_empty() { return; }
        self.browser.update_stats(&self.lib);
        let cancel = stop.clone();
        let work = cx.background_spawn(async move {
            let files = files.into_iter().take_while(|_| !cancel.load(Ordering::Relaxed))
                .map(|(i,p)| (i, dates(&p).0)).collect::<Vec<_>>();
            let dirs = folders.into_iter().take_while(|_| !cancel.load(Ordering::Relaxed)).map(|(i,p)| {
                let size = disk_size(&p, &cancel).map_or(DiskSize::Failed, DiskSize::Ready);
                (i, size, dates(&p))
            }).collect::<Vec<_>>();
            (files, dirs)
        });
        cx.spawn(async move |desk,cx| {
            let (files, folders) = work.await;
            let _ = desk.update(cx, |s,cx| {
                if stop.load(Ordering::Relaxed) || s.measurement.key != key || s.generation != generation { return; }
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
        let mut browser = Browser { entries: vec![Entry::Book(0), Entry::Book(1)], total: 140, ..Default::default() };
        browser.selection.choose(0, false, false, &browser.entries, &lib);
        for size in [20, 20, 130, 0, 90] {
            browser.measured_file(&mut lib, 0, size);
            assert_eq!(browser.entries[0].known_size(&lib), Some(size));
            assert_eq!(browser.total, size + 50);
            assert_eq!((browser.selection.bytes, browser.selection.file_bytes), (size, size));
            assert_eq!(browser.selection.active, Some(0));
            assert_eq!(lib.books[0].size, 90);
        }
        assert!(lib.snapshot.as_ref().unwrap().measured_sizes.is_empty());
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
    fn complete_totals_include_hidden_and_unsupported_files_and_skip_links() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let root = home.path();
        fs::create_dir(root.join("하위"))?;
        let stop = AtomicBool::new(false);
        assert_eq!(disk_size(root,&stop)?, 0);
        fs::write(root.join(".목록"), b"abc")?;
        fs::write(root.join("하위/b.bin"), b"12345")?;
        fs::write(root.join("하위/c.pdf"), b"x")?;
        #[cfg(unix)] {
            std::os::unix::fs::symlink(root, root.join("하위/loop"))?;
            std::os::unix::fs::symlink(root.join(".목록"), root.join("copy"))?;
        }
        assert_eq!(disk_size(root,&stop)?, 9);
        assert!(disk_size(&root.join("missing"),&stop).is_err());
        assert_eq!(DiskSize::Failed.value(120),None);
        stop.store(true,Ordering::Relaxed);
        assert_eq!(disk_size(root,&stop).unwrap_err().kind(),io::ErrorKind::Interrupted);
        Ok(())
    }
}

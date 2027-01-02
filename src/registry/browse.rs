//! Check one directory off the UI thread. A read-only visit never turns an
//! unplugged drive or a failed read into a deletion in either application.
use super::*;
use unicode_normalization::UnicodeNormalization;
use std::{fs,io,path::Path,sync::{Arc,atomic::{AtomicBool,Ordering}}};

pub(super) const LIMIT:usize=8;
type FileSet = HashMap<String, (usize, u64, i64)>;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Check {Current,Changed,Unavailable}

#[derive(Default)]
pub(super) struct History {
    generation:usize,
    pending:HashMap<usize,Arc<AtomicBool>>,
    latest:VecDeque<(usize,Instant,Check)>,
}

impl Drop for History {
    fn drop(&mut self) {
        for job in self.pending.values() {job.store(true,Ordering::Relaxed);}
    }
}

impl History {
    fn finish(&mut self, id: usize, result: Check, active: Route) -> Option<usize> {
        self.pending.remove(&id);
        self.latest.retain(|v| v.0 != id);
        self.latest.push_front((id, Instant::now(), result));
        if self.latest.len() <= LIMIT { return None; }
        let at = self.latest.iter().rposition(|v| active != Route::Folder(v.0))?;
        self.latest.remove(at).map(|v| v.0)
    }

    fn state(&self, id: usize) -> Option<Check> {
        self.latest.iter().find(|v| v.0 == id && v.1.elapsed() < Duration::from_secs(45)).map(|v| v.2)
    }

    fn request(&mut self, id: usize, active: Route) -> Option<Arc<AtomicBool>> {
        if self.pending.contains_key(&id) { return None; }
        if let Some(at) = self.latest.iter().position(|v| v.0 == id && v.1.elapsed() < Duration::from_secs(45)) {
            let cached = self.latest.remove(at)?;
            self.latest.push_front(cached);
            return None;
        }
        if self.pending.len() >= 2 {
            self.pending.retain(|&folder, job| {
                if active == Route::Folder(folder) { return true; }
                job.store(true, Ordering::Relaxed);
                false
            });
        }
        let job = Arc::new(AtomicBool::new(false));
        self.pending.insert(id, job.clone());
        Some(job)
    }
}

#[derive(Default)]
struct Changes {
    folders: Vec<PathBuf>,
    books: Vec<(PathBuf, u64, i64)>,
    missing_folders: HashSet<usize>,
    missing_books: HashSet<usize>,
    modified: bool,
    stamp: Option<std::time::SystemTime>,
}

impl Changes {
    fn membership_changed(&self) -> bool {
        !(self.folders.is_empty() && self.books.is_empty() && self.missing_folders.is_empty() && self.missing_books.is_empty())
    }

    fn state(&self) -> Check {
        if self.modified || self.membership_changed() { Check::Changed } else { Check::Current }
    }

    fn apply(self, lib: &mut Library, id: usize) -> bool {
        if !self.membership_changed() { return lib.listings.remove(&id).is_some(); }
        let dir = &lib.folders[id];
        let mut children: Vec<_> = dir.children.iter().copied().filter(|i| !self.missing_folders.contains(i)).collect();
        let mut files: Vec<_> = dir.direct.iter().copied().filter(|i| !self.missing_books.contains(i)).collect();
        for path in self.folders {
            if let Some(child) = lib.reference_folder(&path) && child != id {
                if lib.folders[child].transient { lib.folders[child].parent = Some(id); }
                children.push(child);
            }
        }
        children.sort_unstable_by(|&a, &b| lib.folders[a].name.cmp(&lib.folders[b].name).then(a.cmp(&b)));
        children.dedup();
        let first_new = files.len();
        let mut modified = false;
        for (path, size, stamp) in self.books {
            if let Some(book) = lib.unregistered_book(&path, Some(id)) {
                let info = &mut lib.books[book];
                modified |= (info.size, info.modified_ms) != (size, stamp);
                info.size = size;
                info.modified_ms = stamp;
                files.push(book);
            }
        }
        // read_dir has no stable order. An unchanged check must not reset
        // the active row, a selection, or the user's scroll position.
        files[first_new..].sort_unstable();
        files.dedup();
        let listing = library::DirectoryListing { children, files };
        if lib.listings.get(&id) == Some(&listing) { return modified; }
        lib.listings.insert(id, listing);
        true
    }
}

fn contents(folder: &Path, mut files: FileSet, mut dirs: HashMap<String, usize>, stop: &AtomicBool) -> io::Result<Changes> {
    let before = folder.symlink_metadata()?;
    if !before.is_dir() || library::reparse_point(&before) { return Err(io::ErrorKind::NotADirectory.into()); }
    let mut changes = Changes::default();
    for item in fs::read_dir(folder)? {
        if stop.load(Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
        let item = item?;
        let kind = item.file_type()?;
        if kind.is_symlink() { continue; }
        #[cfg(windows)]
        let stat = item.metadata()?;
        #[cfg(windows)]
        if library::reparse_point(&stat) { continue; }
        let name = item.file_name().to_string_lossy().nfd().collect::<String>();
        if kind.is_dir() {
            if !name.starts_with('.') && dirs.remove(&name).is_none() { changes.folders.push(item.path()); }
        } else if kind.is_file() {
            let known = files.remove(&name);
            if known.is_none() && !shared::scan::supported(&item.path()) { continue; }
            #[cfg(not(windows))]
            let stat = item.metadata()?;
            let modified = library::file_millis(stat.modified());
            if let Some((_, size, seconds)) = known {
                changes.modified |= stat.len() != size || modified / 1000 != seconds;
            } else {
                changes.books.push((item.path(), stat.len(), modified));
            }
        }
    }
    // A directory that changed halfway through enumeration is not a reliable
    // source for hiding stale entries. Keep the last successful view instead.
    if before.modified().ok() != folder.symlink_metadata()?.modified().ok() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    changes.stamp = before.modified().ok();
    changes.missing_folders.extend(dirs.into_values());
    changes.missing_books.extend(files.into_values().map(|(id, _, _)| id));
    Ok(changes)
}

impl Desk {
    pub fn check_location(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Route::Folder(id) = self.browser.route {
            self.check_directory(id, w, cx);
            if self.lib.local { self.poll_folder_cards(w, cx); }
        }
    }

    pub(super) fn reload_changed_directory(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.lib.folders[id].transient {
            if !self.directories.busy(id) { self.refresh_directory(id, w, cx); }
        } else {
            self.registry.history.latest.retain(|row| row.0 != id);
            self.check_directory(id, w, cx);
        }
    }

    pub(crate) fn check_directory(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || (self.lib.snapshot.is_some() && self.lib.shared.is_none())
            || self.pending || self.work_busy() || self.lib.folders[id].transient { return; }
        if self.automated && self.lib.shared.is_some()
            && !self.safe_registry_fixture(std::iter::once(&self.lib.folders[id].path)) { return; }
        if self.automated && self.lib.shared.is_none() { return; }
        let generation = self.generation;
        if self.registry.history.generation != generation {
            self.registry.history = History::default();
            self.registry.history.generation = generation;
        }
        let Some(cancel) = self.registry.history.request(id, self.browser.route) else { return; };
        let dir = &self.lib.folders[id];
        let path = dir.path.clone();
        let children: Vec<_> = dir.children.iter().filter_map(|&i| {
            Some((self.lib.folders[i].path.file_name()?.to_owned(), i))
        }).collect();
        let known: Vec<_> = dir.direct.iter().filter_map(|&i| {
            let book = &self.lib.books[i];
            Some((book.file.as_ref()?.file_name()?.to_owned(), (i, book.size, book.modified_ms / 1000)))
        }).collect();
        let token = cancel.clone();
        let task = cx.background_spawn(async move {
            let files = known.into_iter().map(|(name, row)| (name.to_string_lossy().nfd().collect(), row)).collect();
            let dirs = children.into_iter().map(|(name, i)| (name.to_string_lossy().nfd().collect(), i)).collect();
            contents(&path, files, dirs, &token)
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.generation != generation || cancel.load(Ordering::Relaxed) { return; }
                let route = s.browser.route;
                let visible = |folder| match route {
                    Route::Folder(current) => !s.browser.full_search() && !(s.browser.global_search && s.browser.tags.active())
                        && (folder == current || (s.browser.recursive || !s.browser.query.is_empty()) && s.lib.under(folder, current)),
                    _ => false,
                };
                if s.work_busy() || s.pending || (s.menu != Menu::None && visible(id)) {
                    s.registry.history.pending.remove(&id);
                    if route == Route::Folder(id) { cx.notify(); }
                    return;
                }
                let state = result.as_ref().map_or(Check::Unavailable, Changes::state);
                if let Ok(delta) = &result && let Some(stamp) = delta.stamp {
                    s.registry.previews.remember(id, stamp);
                }
                let expired = s.registry.history.finish(id, state, route);
                let refresh = visible(id);
                let expired_visible = expired.is_some_and(visible);
                let removed = expired.is_some_and(|old| s.lib.listings.remove(&old).is_some());
                let changed = result.is_ok_and(|delta| delta.apply(&mut s.lib, id));
                if changed && route == Route::Folder(id) { s.measurement.clear(&mut s.lib, generation); }
                if (changed && refresh) || (removed && expired_visible) {
                    s.rebuild_directory();
                    s.schedule_folder_alert(w, cx);
                }
                if route == Route::Folder(id) { s.finish_folder_listing(id, w, cx); }
                if removed || changed || route == Route::Folder(id) { cx.notify(); }
            });
        }).detach();
    }

    pub(crate) fn checking_directory(&self, id: usize) -> bool {
        self.registry.history.generation == self.generation && self.registry.history.pending.contains_key(&id)
    }

    pub(crate) fn awaiting_directory(&self) -> bool {
        self.checking_folder_cards()
            || self.registry.history.generation == self.generation && !self.registry.history.pending.is_empty()
    }

    pub fn changed_folder(&self)->Option<(usize,&'static str)> {
        let Route::Folder(id)=self.browser.route else {return None;};
        if self.registry.history.generation!=self.generation {return None;}
        let label=match self.registry.history.state(id)? {
            Check::Current=>return None,Check::Changed=>"변경 감지",Check::Unavailable=>"연결 확인",
        };
        let root=*self.lib.roots.iter().find(|&&r|self.lib.under(id,r))?;
        Some((root,label))
    }
}

#[cfg(test)]
mod tests {
    use super::{Check, History, Route, contents, FileSet, HashMap};

    #[test]
    fn disk_membership_preserves_the_index_and_existing_ids() -> anyhow::Result<()> {
        use crate::{Browser, Entry, Library};
        use std::fs;

        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        fs::create_dir(root.join("Old"))?;
        fs::write(root.join("First.txt"), b"first")?;
        fs::write(root.join("Second.txt"), b"second")?;
        let mut lib = Library::local(vec![root.clone()])?;
        let parent = lib.roots[0];
        let first = lib.lookup(&root.join("First.txt")).unwrap();
        let second = lib.lookup(&root.join("Second.txt")).unwrap();
        let old = lib.directory(&root.join("Old")).unwrap();
        let known = |lib: &Library| {
            let files = [(first, "First.txt"), (second, "Second.txt")].into_iter().map(|(id, name)| {
                let b = &lib.books[id];
                (name.to_owned(), (id, b.size, b.modified_ms / 1000))
            }).collect();
            contents(&root, files, HashMap::from([("Old".to_owned(), old)]), &Default::default())
        };
        assert_eq!(known(&lib)?.state(), Check::Current);
        fs::rename(root.join("Old"), root.join("Next"))?;
        fs::rename(root.join("Second.txt"), root.join("New.txt"))?;
        let changes = known(&lib)?;
        assert_eq!(changes.state(), Check::Changed);
        assert!(changes.apply(&mut lib, parent));
        let new_dir = lib.directory(&root.join("Next")).unwrap();
        let new_book = lib.recent_file(&root.join("New.txt")).unwrap();
        assert_eq!(lib.folders[new_dir].parent, Some(parent));
        assert!(lib.folders[new_dir].transient);
        assert_eq!(lib.books[new_book].size, 6);
        assert_eq!(lib.visible_children(parent), &[new_dir]);
        assert_eq!(lib.visible_files(parent), &[first, new_book]);
        assert_eq!(lib.registered().len(), 2);
        assert_eq!(lib.lookup(&root.join("Second.txt")), Some(second));
        assert_eq!(lib.folders[parent].children, [old]);
        assert!(!known(&lib)?.apply(&mut lib, parent));
        fs::write(root.join("New.txt"), b"new content")?;
        assert!(known(&lib)?.apply(&mut lib, parent));
        assert_eq!(lib.books[new_book].size, 11);
        assert_eq!(lib.books.len(), 3);
        let mut browser = Browser::default();
        browser.visit(Route::Folder(parent), &lib, false);
        assert!(browser.entries.contains(&Entry::Folder(new_dir)));
        assert!(browser.entries.contains(&Entry::Book(new_book)));
        assert!(!browser.entries.contains(&Entry::Book(second)));
        browser.recursive = true;
        browser.rebuild(&lib);
        assert!(browser.entries.contains(&Entry::Book(new_book)));
        assert!(!browser.entries.contains(&Entry::Book(second)));
        browser.query = "New".into();
        browser.global_search = false;
        browser.recursive = false;
        browser.rebuild(&lib);
        assert_eq!(browser.entries, [Entry::Book(new_book)]);
        browser.visit(Route::All, &lib, false);
        assert!(!browser.entries.contains(&Entry::Book(new_book)));
        assert!(browser.entries.contains(&Entry::Book(second)));
        fs::rename(root.join("Next"), root.join("Old"))?;
        fs::rename(root.join("New.txt"), root.join("Second.txt"))?;
        assert!(known(&lib)?.apply(&mut lib, parent));
        assert!(lib.listings.is_empty());
        assert_eq!(lib.visible_children(parent), &[old]);
        assert!(lib.visible_files(parent).contains(&second));
        Ok(())
    }

    #[test]
    fn cancellation_and_offline_folders_never_produce_an_empty_listing() -> anyhow::Result<()> {
        use std::sync::atomic::AtomicBool;

        let temp = tempfile::tempdir()?;
        let root = temp.path();
        std::fs::write(root.join("book.pdf"), b"")?;
        let interrupted = contents(root, FileSet::new(), HashMap::new(), &AtomicBool::new(true));
        assert_eq!(interrupted.err().unwrap().kind(), std::io::ErrorKind::Interrupted);
        assert!(contents(&root.join("offline"), FileSet::new(), HashMap::new(), &Default::default()).is_err());
        assert!(contents(&root.join("book.pdf"), FileSet::new(), HashMap::new(), &Default::default()).is_err());
        Ok(())
    }

    #[test]
    fn expanding_the_tree_preserves_the_current_visit_and_recently_used_listings() {
        let mut history = History::default();
        let route = Route::Folder(0);
        let active = history.request(0, route).unwrap();
        let stale = history.request(1, route).unwrap();
        history.request(2, route).unwrap();
        assert!(!active.load(std::sync::atomic::Ordering::Relaxed));
        assert!(stale.load(std::sync::atomic::Ordering::Relaxed));
        for i in 0..super::LIMIT { assert!(history.finish(i, Check::Current, route).is_none()); }
        assert!(history.request(1, route).is_none());
        assert_eq!(history.finish(super::LIMIT, Check::Changed, route), Some(2));
        assert!(history.state(0).is_some() && history.state(1).is_some());
        assert!(history.request(2, route).is_some());
    }

    #[test]
    fn separate_folders_delayed_replies_capacity_and_uncached_changes()->anyhow::Result<()> {
        let mut history=History::default();
        let first=history.request(0, Route::All).unwrap();
        assert!(history.request(0, Route::All).is_none());
        history.request(1, Route::All).unwrap();
        history.request(2, Route::All).unwrap();
        assert!(first.load(std::sync::atomic::Ordering::Relaxed));
        for i in 0..10 {history.finish(i,if i==9 {Check::Current} else {Check::Changed}, Route::All);}
        assert!(history.request(0, Route::All).is_some());
        assert!(history.request(1, Route::All).is_some());
        assert_eq!(history.state(9),Some(Check::Current));
        assert_eq!(history.state(8),Some(Check::Changed));
        let tmp=tempfile::tempdir()?;
        let check=||contents(tmp.path(),FileSet::new(),HashMap::new(),&Default::default()).map(|c| c.state());
        std::fs::create_dir(tmp.path().join(".hidden"))?;
        assert_eq!(check()?,Check::Current);
        std::fs::write(tmp.path().join(".hidden.pdf"),b"")?;
        assert_eq!(check()?,Check::Changed);
        std::fs::write(tmp.path().join("소설.txt"),b"x")?;
        assert_eq!(check()?,Check::Changed);
        Ok(())
    }
}

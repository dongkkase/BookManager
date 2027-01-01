//! The folder card is also shown for directories that have never been
//! indexed. Observe just the visible cards, without changing library counts.
use super::*;
use crate::{columns::sort::compare_names, library::COVER_CANDIDATES};
use std::{fs, io, path::Path, time::SystemTime};

const MAX_CARDS: usize = 128;
const MAX_DIRECTORIES: usize = 40;
const INTERVAL: Duration = Duration::from_secs(2);

type Stamps = Vec<(PathBuf, SystemTime)>;

#[derive(Default)]
pub(super) struct Watch {
    generation: usize,
    visible: HashSet<usize>,
    checked: HashMap<usize, (Instant, Stamps)>,
    locations: VecDeque<(usize, SystemTime)>,
    pending: bool,
}

impl Watch {
    // Keep the stamps for recent paths even when navigating away and back
    // inside the listing cache's lifetime.
    pub(super) fn remember(&mut self, id: usize, stamp: SystemTime) -> bool {
        let last = self.locations.iter().position(|(folder, _)| *folder == id)
            .and_then(|i| self.locations.remove(i));
        self.locations.push_front((id, stamp));
        self.locations.truncate(super::browse::LIMIT);
        last.is_some_and(|(_, old)| old != stamp)
    }
}

fn modified(dir: &Path) -> io::Result<SystemTime> {
    let info = dir.symlink_metadata()?;
    if !info.is_dir() || library::reparse_point(&info) { return Err(io::ErrorKind::NotADirectory.into()); }
    info.modified()
}

fn compare(a: &Path, b: &Path) -> std::cmp::Ordering {
    fn name(p: &Path) -> std::borrow::Cow<'_, str> {
        p.file_name().unwrap_or_default().to_string_lossy()
    }
    compare_names(&name(a), &name(b)).then_with(|| a.cmp(b))
}

fn keep_first(paths: &mut Vec<PathBuf>, start: usize, limit: usize) -> bool {
    if paths.len() <= limit { return false; }
    paths[start..].select_nth_unstable_by(limit - start, |a, b| compare(a, b));
    paths.truncate(limit);
    true
}

struct Candidates {
    stamps: Stamps,
    paths: Vec<PathBuf>,
    truncated: bool,
}

fn candidates(root: PathBuf, originals: &HashSet<PathBuf>) -> io::Result<Candidates> {
    let mut queue = VecDeque::from([(root, 0)]);
    let mut out = Candidates { stamps: Vec::new(), paths: Vec::new(), truncated: false };
    while let Some((dir, depth)) = queue.pop_front() {
        let before = modified(&dir)?;
        let mut children = Vec::new();
        let room = MAX_DIRECTORIES - out.stamps.len() - queue.len() - 1;
        let start = out.paths.len();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() { continue; }
            #[cfg(windows)]
            if library::reparse_point(&entry.metadata()?) { continue; }
            if kind.is_dir() {
                if depth < 3 && !entry.file_name().as_encoded_bytes().starts_with(b".") {
                    children.push(entry.path());
                    if children.len() == MAX_DIRECTORIES * 2 {
                        out.truncated |= keep_first(&mut children, 0, room);
                    }
                }
            } else if kind.is_file() {
                let path = entry.path();
                let format = path.extension().unwrap_or_default().to_string_lossy().to_ascii_uppercase();
                if art::native_cover_format(&format) || (!originals.is_empty() && originals.contains(&snapshot::key(&path))) {
                    out.paths.push(path);
                    // A single folder can contain tens of thousands of books.
                    if out.paths.len() == COVER_CANDIDATES * 4 {
                        keep_first(&mut out.paths, start, COVER_CANDIDATES);
                    }
                }
            }
        }
        if modified(&dir)? != before { return Err(io::ErrorKind::Interrupted.into()); }
        out.stamps.push((dir, before));
        keep_first(&mut out.paths, start, COVER_CANDIDATES);
        out.paths[start..].sort_unstable_by(|a, b| compare(a, b));
        if out.paths.len() == COVER_CANDIDATES { break; }
        out.truncated |= keep_first(&mut children, 0, room);
        children.sort_unstable_by(|a, b| compare(a, b));
        queue.extend(children.into_iter().map(|child| (child, depth + 1)));
    }
    Ok(out)
}

impl Candidates {
    fn apply(self, lib: &mut Library, id: usize) -> (Stamps, bool) {
        let mut sample = Vec::new();
        let cached: HashMap<_, _> = lib.folders[id].sample.iter().filter_map(|&book| {
            Some((snapshot::key(&lib.path(book)?), book))
        }).collect();
        for path in &self.paths {
            let known = cached.get(&snapshot::key(path)).copied().or_else(|| lib.recent_file(path));
            let book = known.or_else(|| {
                let parent = lib.reference_folder(path.parent()?)?;
                lib.unregistered_book(path, Some(parent))
            });
            if let Some(book) = book { sample.push(book); }
        }
        if self.truncated {
            for &book in &lib.folders[id].sample {
                if sample.len() == COVER_CANDIDATES { break; }
                if !sample.contains(&book) && lib.path(book).is_some_and(|p|
                    !self.stamps.iter().any(|(dir, _)| p.parent() == Some(dir))) {
                    sample.push(book);
                }
            }
        }
        let changed = lib.folders[id].sample != sample;
        if changed { lib.folders[id].sample = sample; }
        (self.stamps, changed)
    }
}

impl Desk {
    fn live_directory(&self, id: usize) -> bool {
        let lib = &self.lib;
        if !lib.local || lib.snapshot.is_some() && lib.shared.is_none() { return false; }
        if let Some(snapshot) = &lib.snapshot && !snapshot.network_folders.is_empty() {
            let mut parent = Some(id);
            while let Some(i) = parent {
                if let Some(remote) = snapshot.network_folders.get(i) {
                    if *remote { return false; }
                    break;
                }
                parent = lib.folders[i].parent;
            }
        }
        !self.automated || lib.folders[id].path.starts_with(profile::root().parent().unwrap().join("books"))
    }

    pub(crate) fn begin_folder_cards(&mut self) {
        let watch = &mut self.registry.previews;
        if watch.generation != self.generation {
            *watch = Watch { generation: self.generation, ..Watch::default() };
        }
        watch.visible.clear();
    }

    pub(crate) fn show_folder_card(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.live_directory(id) { return; }
        let watch = &mut self.registry.previews;
        if watch.visible.len() >= MAX_CARDS || !watch.visible.insert(id) || watch.pending
            || watch.checked.get(&id).is_some_and(|(at,_)| at.elapsed() < INTERVAL) { return; }
        self.poll_folder_cards(w, cx);
    }

    pub(crate) fn watch_folder_cards(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |desk, cx| {
            loop {
                cx.background_executor().timer(INTERVAL).await;
                if desk.update_in(cx, |s,w,cx| {
                    if (w.is_window_active() || s.automated) && s.drag.is_none() && s.shelf_tab_stop() {
                        s.poll_folder_cards(w, cx);
                    }
                }).is_err() { break; }
            }
        }).detach();
    }

    pub(crate) fn poll_folder_cards(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.registry.previews.generation != self.generation { self.begin_folder_cards(); }
        if self.registry.previews.pending || !self.work.folder() || self.pending || self.work_busy()
            || self.menu != Menu::None || !self.lib.local
            || self.registry.previews.visible.is_empty() && !matches!(self.browser.route, Route::Folder(_)) { return; }
        let generation = self.generation;
        self.registry.previews.pending = true;
        cx.spawn_in(w, async move |view, cx| {
            // Virtual rows finish laying out after the view is built. Collect
            // them once, so scrolling cannot start a task for every card.
            cx.background_executor().timer(Duration::from_millis(75)).await;
            let Ok(Some((folders, current))) = view.update(cx, |s, _| {
                if s.generation != generation { return None; }
                let current = match s.browser.route {
                    Route::Folder(id) if s.live_directory(id) => Some((id, s.lib.folders[id].path.clone())),
                    _ => None,
                };
                let watch = &mut s.registry.previews;
                if watch.checked.len() > MAX_CARDS * 2 {
                    watch.checked.retain(|id, _| watch.visible.contains(id));
                }
                let folders = watch.visible.iter().map(|&id| {
                    let dir = &s.lib.folders[id];
                    let originals = dir.sample.iter().filter(|&&book| !art::native_cover_format(&s.lib.books[book].format))
                        .filter_map(|&book| s.lib.path(book)).map(|p| snapshot::key(&p)).collect::<HashSet<_>>();
                    let last = watch.checked.get(&id).map(|(_, stamps)| stamps.clone()).unwrap_or_default();
                    (id, dir.path.clone(), originals, last)
                }).collect::<Vec<_>>();
                Some((folders, current))
            }) else { return; };
            let (results, current) = cx.background_spawn(async move {
                let current = current.and_then(|(id, path)| modified(&path).ok().map(|stamp| (id, stamp)));
                let updates = folders.into_iter().map(|(id, path, originals, last)| {
                    let dirty = last.is_empty() || last.iter().any(|(p,t)| modified(p).ok() != Some(*t));
                    (id, if dirty { candidates(path, &originals).ok() } else { None })
                }).collect::<Vec<_>>();
                (updates, current)
            }).await;
            let _ = view.update_in(cx, |s,w,cx| {
                if s.generation != generation { return; }
                let watch = &mut s.registry.previews;
                watch.pending = false;
                if s.pending || !s.work.folder() { return; }
                let mut changed = false;
                let mut dirty = false;
                for (id, result) in results {
                    if !watch.visible.contains(&id) { continue; }
                    let (at, stamps) = watch.checked.entry(id).or_insert_with(|| (Instant::now(), Vec::new()));
                    *at = Instant::now();
                    if let Some(candidates) = result {
                        dirty |= !stamps.is_empty();
                        let (next, updated) = candidates.apply(&mut s.lib, id);
                        *stamps = next;
                        changed |= updated;
                    }
                }
                let missed = watch.visible.iter().any(|id| !watch.checked.contains_key(id));
                if let Some((id, stamp)) = current && s.browser.route == Route::Folder(id)
                    && s.menu == Menu::None && !s.work_busy() && !s.checking_directory(id)
                    && !s.directories.busy(id) && s.registry.previews.remember(id, stamp) {
                    s.reload_changed_directory(id, w, cx);
                }
                if dirty { s.check_cover_stamps(None, w, cx); }
                else { s.retry_unfinished_covers(w, cx); }
                if changed { cx.notify(); }
                if missed { s.poll_folder_cards(w, cx); }
            });
        }).detach();
    }

    pub(crate) fn checking_folder_cards(&self) -> bool {
        self.registry.previews.generation == self.generation && self.registry.previews.pending
    }
}

#[cfg(test)]
mod tests {
    use super::{COVER_CANDIDATES, Duration, HashSet, SystemTime, Watch, candidates, fs};

    #[test]
    fn limited_candidates_keep_direct_books_before_naturally_sorted_subfolders() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for name in ["98.cbz", "05.cbz", "info.txt"] {
            fs::write(root.join(name), []).unwrap();
        }
        for n in (1..=95).rev() {
            let dir = root.join(format!("part-{n}"));
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("book.epub"), []).unwrap();
        }
        let first = candidates(root.into(), &HashSet::new()).unwrap();
        assert!(first.truncated);
        assert_eq!(first.paths.len(), COVER_CANDIDATES);
        assert_eq!(first.paths[..2], [root.join("05.cbz"), root.join("98.cbz")]);
        assert_eq!(first.paths[2], root.join("part-1/book.epub"));
        assert_eq!(first.paths[11], root.join("part-10/book.epub"));
        for n in (101..=250).rev() {
            fs::write(root.join(format!("{n}.pdf")), []).unwrap();
        }
        let next = candidates(root.into(), &HashSet::new()).unwrap();
        assert_eq!(next.stamps.len(), 1);
        assert_eq!(next.paths.len(), COVER_CANDIDATES);
        assert_eq!(next.paths[11], root.join("110.pdf"));
    }

    #[test]
    fn nested_unindexed_covers_reuse_the_same_parent_without_registering_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let child = root.join("part");
        fs::create_dir(&child).unwrap();
        for name in ["1.epub", "2.epub", "3.epub"] {
            fs::write(child.join(name), []).unwrap();
        }
        let mut lib = super::Library::empty();
        let dir = lib.reference_folder(root).unwrap();
        let inspect = || candidates(root.into(), &HashSet::new()).unwrap();
        assert!(inspect().apply(&mut lib, dir).1);
        assert!(!inspect().apply(&mut lib, dir).1);
        assert_eq!(lib.folders.len(), 2);
        let parent = lib.reference_folder(&child).unwrap();
        assert!(lib.books.iter().all(|book| book.folder == parent));
        assert_eq!(lib.folders[dir].sample.len(), 3);
        assert!(lib.registered().is_empty());
        assert!(lib.visible_children(dir).is_empty());
        assert!(lib.visible_files(parent).is_empty());
    }

    #[test]
    fn returning_to_a_cached_folder_detects_changes_since_last_visit() {
        let mut watch = Watch::default();
        let now = SystemTime::now();
        assert!(!watch.remember(1, now));
        assert!(!watch.remember(2, now));
        assert!(watch.remember(1, now + Duration::from_secs(1)));
        assert!(!watch.remember(1, now + Duration::from_secs(1)));
    }
}

use crate::{library::{EXTENSIONS, Library}, snapshot};
use leaf::book_file::Directory;
use rayon::prelude::*;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    sync::{OnceLock, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}},
};

#[derive(Default)]
pub struct Progress {
    pub cancelled: AtomicBool,
    pub checked: AtomicUsize,
}

#[derive(Default, Serialize)]
pub struct Counts {
    pub total: usize,
    pub matched: usize,
    pub changed: usize,
    pub missing: usize,
    pub unavailable: usize,
    pub unrecorded: usize,
    // Subsets, not additional books.
    pub missing_folder: usize,
    pub candidate: usize,
    pub normalized: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State { Matched, Changed, Missing, MissingFolder, Unavailable, Unrecorded }

#[derive(Clone, Copy)]
pub struct Finding {
    pub id: usize,
    pub state: State,
    pub size: u64,
    pub normalized: bool,
    pub candidate: Option<usize>,
}

impl Finding {
    fn missing(self) -> bool { matches!(self.state, State::Missing | State::MissingFolder) }
}

impl Counts {
    fn add(&mut self, item: Finding) {
        self.total += 1;
        self.normalized += usize::from(item.normalized);
        self.candidate += usize::from(item.candidate.is_some());
        self.missing_folder += usize::from(item.state == State::MissingFolder);
        match item.state {
            State::Matched => self.matched += 1,
            State::Changed => self.changed += 1,
            State::Unrecorded => self.unrecorded += 1,
            State::Missing | State::MissingFolder => self.missing += 1,
            State::Unavailable => self.unavailable += 1,
        }
    }
}

#[derive(Default, Serialize)]
pub struct Report {
    pub counts: Counts,
    formats: BTreeMap<&'static str, Counts>,
    #[serde(skip)]
    pub findings: Vec<Finding>,
}

pub struct Targets {
    roots: Vec<PathBuf>,
    files: Vec<(PathBuf, u64)>,
}

impl Targets {
    pub fn new(lib: &Library) -> Self {
        let files = lib.registered().iter().enumerate().map(|(id, b)| (lib.path(id).unwrap_or_default(), b.size)).collect();
        let mut roots = lib.roots.iter().map(|&id| snapshot::key(&lib.folders[id].path)).collect::<Vec<_>>();
        roots.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        Self { roots, files }
    }

    // Each parent is checked once, without following symlinks or traversing
    // above a library root. No directory listings or paths survive the scan.
    fn directories(&self) -> HashMap<&Path, OnceLock<Result<Directory, State>>> {
        let mut dirs = HashMap::new();
        for (path, _) in &self.files {
            let Some(parent) = path.parent() else { continue };
            if dirs.contains_key(parent) || !parent.is_absolute()
                || parent.components().any(|c| c == Component::ParentDir) { continue; }
            let normalized = snapshot::key(parent);
            let Some(root) = self.roots.iter().find(|r| normalized.starts_with(r)) else { continue };
            let depth = normalized.components().count() - root.components().count();
            for p in parent.ancestors().take(depth + 1) {
                if dirs.contains_key(p) { break; }
                dirs.insert(p, OnceLock::new());
            }
        }
        dirs
    }

    fn inspect(&self, progress: &Progress) -> Option<Vec<Finding>> {
        let dirs = self.directories();
        let check = |(id, (path, expected)): (usize, &(PathBuf, u64))| {
            if progress.cancelled.load(Relaxed) { return None; }
            let mut item = Finding { id, state: State::Unavailable, size: 0, normalized: false, candidate: None };
            if let (Some(dir), Some(name)) = (path.parent(), path.file_name())
                && dirs.contains_key(dir) {
                match directory(dir, &dirs).and_then(|d| d.file(name).map_err(|e| match e.kind() {
                    ErrorKind::NotFound => State::Missing,
                    _ => State::Unavailable,
                })) {
                    Ok((found, meta)) => {
                        item.normalized = &found != path;
                        item.size = meta.len();
                        item.state = if *expected == 0 { State::Unrecorded }
                            else if *expected == item.size { State::Matched }
                            else { State::Changed };
                    }
                    Err(state) => item.state = state,
                }
            }
            progress.checked.fetch_add(1, Relaxed);
            Some(item)
        };
        // Bound network requests independently of the machine's CPU count.
        match rayon::ThreadPoolBuilder::new().num_threads(6).build() {
            Ok(pool) => pool.install(|| self.files.par_iter().enumerate().map(check).collect()),
            Err(_) => self.files.iter().enumerate().map(check).collect(),
        }
    }

    fn relative(&self, id: usize) -> Option<(usize, PathBuf)> {
        self.files[id].0.to_str()?;
        let file = snapshot::key(&self.files[id].0);
        self.roots.iter().enumerate().find_map(|(root, base)| {
            Some((root, file.strip_prefix(base).ok()?.to_path_buf()))
        })
    }

    pub fn run(&self, progress: &Progress) -> Option<Report> {
        if progress.cancelled.load(Relaxed) { return None; }
        let mut items = self.inspect(progress)?;
        // A candidate must be present, unique, in a different registered root
        // and have the same relative path and byte count. Never remap records.
        let mut candidates = HashMap::new();
        if items.iter().any(|v| v.missing()) {
            for item in &items {
                if progress.cancelled.load(Relaxed) { return None; }
                if item.size > 0 && let Some((root, relative)) = self.relative(item.id) {
                    candidates.entry((relative, item.size)).and_modify(|v| *v = None)
                        .or_insert(Some((root, item.id)));
                }
            }
        }
        let mut report = Report::default();
        for item in &mut items {
            if progress.cancelled.load(Relaxed) { return None; }
            let (path, size) = &self.files[item.id];
            if item.missing() && *size > 0 && let Some((root, relative)) = self.relative(item.id)
                && let Some(Some((other, id))) = candidates.get(&(relative, *size)) && *other != root {
                item.candidate = Some(*id);
            }
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
            let format = EXTENSIONS.iter().copied().find(|s| ext.eq_ignore_ascii_case(s)).unwrap_or("other");
            report.counts.add(*item);
            report.formats.entry(format).or_default().add(*item);
        }
        items.retain(|i| i.state != State::Matched || i.normalized);
        report.findings = items;
        Some(report)
    }
}

type Folders<'a> = HashMap<&'a Path, OnceLock<Result<Directory, State>>>;

fn directory<'a>(path: &Path, dirs: &'a Folders<'_>) -> Result<&'a Directory, State> {
    let slot = dirs.get(path).ok_or(State::Unavailable)?;
    if let Some(result) = slot.get() { return result.as_ref().map_err(|s| *s); }
    let mut pending = vec![];
    let mut parent = None;
    for p in path.ancestors() {
        let Some(entry) = dirs.get(p) else { break };
        if let Some(found) = entry.get() {
            parent = Some(found.as_ref().map_err(|s| *s));
            break;
        }
        pending.push((p, entry));
    }
    for (p, entry) in pending.into_iter().rev() {
        let result = entry.get_or_init(|| {
            let Some(ancestor) = parent else { return Directory::root(p).map_err(|_| State::Unavailable) };
            ancestor?.folder(p.file_name().ok_or(State::Unavailable)?).map_err(|e| match e.kind() {
                ErrorKind::NotFound => State::MissingFolder,
                _ => State::Unavailable,
            })
        });
        parent = Some(result.as_ref().map_err(|s| *s));
    }
    parent.unwrap_or(Err(State::Unavailable))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn roots(base: &Path) -> Vec<PathBuf> {
        ["one", "two", "three"].into_iter().map(|label| {
            let root = base.join(label);
            fs::create_dir(&root).unwrap();
            snapshot::key(&root)
        }).collect()
    }

    #[test]
    fn only_unique_live_relative_paths_with_the_right_size_are_suggested() {
        let temp = tempfile::tempdir().unwrap();
        let roots = roots(temp.path());
        let a = roots[0].join("series/01.txt");
        let b = roots[1].join("series/01.txt");
        let c = roots[2].join("series/01.txt");
        let other = roots[0].join("01.txt");
        fs::create_dir(roots[1].join("series")).unwrap();
        fs::create_dir(roots[2].join("series")).unwrap();
        fs::write(&b, "ABC").unwrap();
        fs::write(&c, "ABCD").unwrap();
        fs::write(&other, "ABC").unwrap();
        let targets = Targets { roots, files: vec![(a, 3), (b, 3), (c.clone(), 3), (other, 3)] };
        let progress = Progress::default();
        let report = targets.run(&progress).unwrap();
        assert_eq!(progress.checked.load(Relaxed), 4);
        assert_eq!(report.counts.missing_folder, 1);
        assert_eq!(report.counts.changed, 1);
        assert_eq!(report.counts.candidate, 1);
        assert_eq!(report.findings[0].candidate, Some(1));
        fs::write(c, "ABC").unwrap();
        let report = targets.run(&Progress::default()).unwrap();
        assert_eq!(report.counts.candidate, 0);
        assert_eq!(report.findings[0].candidate, None);
    }

    #[test]
    fn protects_scope_distinguishes_unrecorded_sizes_and_honors_cancellation() {
        let temp = tempfile::tempdir().unwrap();
        let roots = roots(temp.path());
        let file = roots[1].join("private-12.txt");
        fs::write(&file, "ABC").unwrap();
        let mut targets = Targets { files: vec![
            (roots[0].join("../two/private-12.txt"), 3),
            (temp.path().join("other.txt"), 3),
            (roots[0].join("a.txt"), 1),
            (file, 0),
            (roots[2].join("gone.txt"), 1),
        ], roots };
        fs::remove_dir(&targets.roots[2]).unwrap();
        let report = targets.run(&Progress::default()).unwrap();
        assert_eq!(report.counts.unavailable, 3);
        assert_eq!(report.counts.unrecorded, 1);
        assert_eq!(report.counts.missing, 1);
        assert_eq!(report.counts.missing_folder, 0);
        let progress = Progress::default();
        progress.cancelled.store(true, Relaxed);
        assert!(targets.run(&progress).is_none());
        assert_eq!(progress.checked.load(Relaxed), 0);
        targets.files.clear();
        assert_eq!(targets.run(&Progress::default()).unwrap().counts.total, 0);
    }

    #[cfg(unix)]
    #[test]
    fn skips_symbolic_links_to_directories_and_files() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let roots = roots(temp.path());
        let other = temp.path().join("outside");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("x.txt"), "abc").unwrap();
        symlink(&other, roots[0].join("folder")).unwrap();
        symlink(other.join("x.txt"), roots[0].join("file.txt")).unwrap();
        let targets = Targets { files: vec![
            (roots[0].join("folder/x.txt"), 3),
            (roots[0].join("file.txt"), 3),
        ], roots };
        let report = targets.run(&Progress::default()).unwrap();
        assert_eq!(report.counts.unavailable, 2);
        assert_eq!(report.counts.matched, 0);
    }
}

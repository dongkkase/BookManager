use super::compare::{Title, numbers, stem, title};
use crate::shared::scan::supported;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};

#[derive(Default)]
pub(super) struct Progress {
    pub cancelled: AtomicBool,
    pub checked: AtomicUsize,
}

impl Progress {
    fn check(&self) -> Option<()> {
        (!self.cancelled.load(Relaxed)).then_some(())
    }
}

pub(super) struct File {
    pub path: PathBuf,
    pub size: u64,
    pub source: Option<usize>,
}

pub(super) struct Subject {
    pub id: usize,
    pub size: u64,
    pub group: usize,
}

#[derive(Default)]
pub(super) struct Report {
    pub subjects: Vec<Subject>,
    pub verified: Vec<(usize,PathBuf)>,
    pub unavailable: usize,
    pub checked: usize,
    pub skipped: usize,
    pub files: Vec<File>,
    pub hits: Vec<Vec<(usize, u16)>>,
}

impl Report {
    pub fn matches(&self, item: &Subject) -> impl Iterator<Item = (&File, u16)> {
        self.hits[item.group].iter().filter_map(move |&(index, value)| {
            let file = &self.files[index];
            (file.source != Some(item.id)).then_some((file, value))
        })
    }
}

pub(super) fn key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    { PathBuf::from(path.to_string_lossy().to_lowercase()) }
    #[cfg(target_os = "macos")]
    { crate::snapshot::key(path) }
    #[cfg(not(any(windows, target_os = "macos")))]
    { path.to_owned() }
}

// Group equal queries and share their results. Keep the bigram index on
// the requested files only, even when the reference library is very large.
#[derive(Default)]
struct Queries {
    buckets: HashMap<String, Vec<([u16; 2], u32)>>,
    names: Vec<Title>,
    single: Vec<Option<usize>>,
    sources: HashMap<PathBuf, usize>,
    ids: Vec<(usize, usize, PathBuf)>,
    seen: Vec<usize>,
    row: Vec<usize>,
    hits: Vec<(usize, u16)>,
}

impl Queries {
    fn build(targets: Vec<(usize, PathBuf)>, progress: &Progress) -> Option<Self> {
        let mut index = Self::default();
        let mut groups = HashMap::new();
        for (id, path) in targets {
            progress.check()?;
            let Some(name) = stem(&path) else { continue };
            if !supported(&path) || !path.symlink_metadata().is_ok_and(|m|m.is_file()) { continue; }
            let units = title(name);
            if units.len() < 2 { continue; }
            let std::collections::hash_map::Entry::Vacant(source) = index.sources.entry(key(&path)) else { continue };
            source.insert(id);
            let next = groups.len();
            let group = *groups.entry((numbers(name), units)).or_insert(next);
            if group == next { index.single.push(Some(id)); } else { index.single[group] = None; }
            index.ids.push((id, group, path));
        }
        index.names.resize_with(groups.len(), || Title::new(vec![]));
        index.seen.resize(groups.len(), 0);
        for ((numbers, units), group) in groups {
            progress.check()?;
            let bucket = index.buckets.entry(numbers).or_default();
            bucket.extend(units.windows(2).map(|v| ([v[0], v[1]], group as u32)));
            index.names[group] = Title::new(units);
        }
        for bucket in index.buckets.values_mut() {
            progress.check()?;
            bucket.sort_unstable();
            bucket.dedup();
        }
        Some(index)
    }

    fn compare(&mut self, name: &str, round: usize, progress: &Progress) -> Option<()> {
        self.hits.clear();
        let Some(index) = self.buckets.get(&numbers(name)) else { return Some(()) };
        let other = Title::new(title(name));
        for gram in other.units.windows(2) {
            let gram = [gram[0], gram[1]];
            let start = index.partition_point(|&(pair, _)| pair < gram);
            for &(pair, group) in &index[start..] {
                if pair != gram { break; }
                let group = group as usize;
                if self.seen[group] == round { continue; }
                self.seen[group] = round;
                progress.check()?;
                if let Some(ratio) = self.names[group].similarity(&other, &mut self.row) {
                    self.hits.push((group, ratio));
                }
            }
        }
        Some(())
    }
}

pub(super) fn check(
    targets: Vec<(usize, PathBuf)>, mut roots: Vec<PathBuf>, progress: &Progress,
) -> Option<Report> {
    let mut report = Report::default();
    let requested = targets.len();
    let mut index = Queries::build(targets, progress)?;
    report.skipped = requested - index.ids.len();
    if index.ids.is_empty() {
        for root in roots {
            progress.check()?;
            if !root.symlink_metadata().is_ok_and(|m|m.is_dir()) || fs::read_dir(&root).is_err() {
                report.unavailable+=1;
            }
        }
        return Some(report);
    }
    report.hits.resize_with(index.names.len(), Vec::new);
    let mut visited = HashSet::new();
    while let Some(dir) = roots.pop() {
        progress.check()?;
        if !visited.insert(key(&dir)) { continue; }
        if !dir.symlink_metadata().is_ok_and(|m|m.is_dir()) {report.unavailable+=1;continue;}
        let Ok(entries) = fs::read_dir(&dir) else {
            report.unavailable += 1;
            continue;
        };
        for entry in entries {
            progress.check()?;
            let Ok(entry) = entry else {
                report.unavailable += 1;
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                report.unavailable += 1;
                continue;
            };
            if kind.is_dir() {
                // The folder scanner skips hidden directories, but accepts dot-prefixed book names.
                if entry.file_name().as_encoded_bytes().starts_with(b".") { continue; }
                roots.push(entry.path());
                continue;
            }
            if !kind.is_file() { continue; }
            let path = entry.path();
            if !supported(&path) { continue; }
            let Some(name) = stem(&path) else { continue };
            report.checked += 1;
            progress.checked.store(report.checked, Relaxed);
            index.compare(name, report.checked, progress)?;
            if index.hits.is_empty() { continue; }
            let source = index.sources.get(&key(&path)).copied();
            if source.is_some() {
                index.hits.retain(|&(group, _)| index.single[group] != source);
                if index.hits.is_empty() { continue; }
            }
            let Ok(meta) = entry.metadata() else {
                report.unavailable += 1;
                continue;
            };
            if !meta.is_file() { continue; }
            let pos = report.files.len();
            report.files.push(File { path, size: meta.len(), source });
            for &(group, score) in &index.hits { report.hits[group].push((pos, score)); }
        }
    }
    for hits in &mut report.hits {
        progress.check()?;
        hits.sort_unstable_by(|&(a, left), &(b, right)| right.cmp(&left)
            .then_with(|| report.files[a].path.cmp(&report.files[b].path)));
    }
    for (id, group, path) in index.ids {
        progress.check()?;
        let mut subject = Subject { id, group, size: 0 };
        if report.matches(&subject).next().is_none() {report.verified.push((id,path));continue;}
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => {
                report.verified.push((id,path));
                subject.size = meta.len();
                report.subjects.push(subject);
            }
            _ => report.skipped += 1,
        }
    }
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_targets_and_candidates_follow_the_catalog_scan_formats() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let source = root.join("01 Coast.pdf");
        let hidden = root.join(".01 Coast.EpUb");
        let mut targets = vec![(0, source.clone())];
        fs::write(&source, []).unwrap();
        fs::write(&hidden, []).unwrap();
        for ext in ["md", "log", "text", "ape", "mka"] {
            let path = root.join(format!("01 Coast.{ext}"));
            fs::write(&path, []).unwrap();
            targets.push((targets.len(), path));
        }
        let report = check(targets, vec![root.to_owned()], &Progress::default()).unwrap();
        assert_eq!(report.checked, 2);
        assert_eq!(report.skipped, 5);
        assert_eq!(report.subjects.len(), 1);
        let candidates = report.matches(&report.subjects[0]).collect::<Vec<_>>();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].0.path, hidden);
    }

    #[test]
    fn directory_listing_is_fresh_filtered_and_does_not_read_books() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_owned();
        let dir = root.join("하위");
        fs::create_dir_all(dir.join(".hidden")).unwrap();
        let source = root.join("바다의 노래 17권.cbz");
        let second = dir.join("바다의 노래 17권 (완결).EPUB");
        fs::write(&source, [0, 1]).unwrap();
        for skip in ["바다의 노래 17권.bin", ".hidden/바다의 노래 17권.cbz", "바다의 노래 18권.cbz"] {
            fs::write(dir.join(skip), "ignored").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&root, dir.join("loop")).unwrap();
        let scan = || check(vec![(5, source.clone())], vec![root.clone(), dir.clone()], &Progress::default()).unwrap();
        let first = scan();
        assert!(first.subjects.is_empty() && first.files.is_empty());
        fs::write(&second, "not an epub").unwrap();
        let result = scan();
        assert_eq!(result.checked, 3);
        assert_eq!(result.subjects.len(), 1);
        let item = &result.subjects[0];
        let hits = result.matches(item).collect::<Vec<_>>();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.path, second);
        assert_eq!(hits[0].0.size, 11);
        assert_eq!(hits[0].1, 1000);
        assert_eq!(item.size, 2);
        fs::remove_file(second).unwrap();
        assert!(scan().subjects.is_empty());
        assert_eq!(fs::read(source).unwrap(), [0, 1]);
    }

    #[test]
    fn equal_titles_share_candidates_but_never_match_themselves() {
        let tmp = tempfile::tempdir().unwrap();
        let items = ["魔法 05.txt", "魔法05.pdf", "魔法 05.epub", "魔法05.zip"];
        let mut targets = vec![];
        for (id, name) in items.iter().enumerate() {
            let path = tmp.path().join(name);
            if id < 3 { fs::write(&path, "").unwrap(); }
            targets.push((id, path));
        }
        targets.push((4, targets[0].1.clone()));
        let results = check(targets, vec![tmp.path().to_owned()], &Progress::default()).unwrap();
        assert_eq!(results.skipped, 2);
        assert_eq!(results.hits.len(), 1);
        assert_eq!(results.subjects.len(), 3);
        for item in &results.subjects {
            assert_eq!(results.matches(item).count(), 2);
            assert!(results.matches(item).all(|(file, _)| file.source != Some(item.id)));
        }
    }

    #[test]
    fn inaccessible_roots_and_cancellation_cannot_publish_a_partial_match() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = vec![tmp.path().join("missing")];
        let targets = vec![(1, tmp.path().join("title.txt"))];
        let flag = Progress::default();
        let report = check(targets.clone(), roots.clone(), &flag).unwrap();
        assert_eq!(report.unavailable, 1);
        assert_eq!(report.skipped,1);
        assert!(report.verified.is_empty() && report.subjects.is_empty());
        flag.cancelled.store(true, Relaxed);
        assert!(check(targets, roots, &flag).is_none());
    }
}

use super::{Options, Source, engine::output_path};
use crate::work::container;
use std::{collections::{HashMap, HashSet}, path::PathBuf};

/// The preview and the writer compare the same complete destination names.
/// A keystroke only changes membership of the old and new destinations.
#[derive(Default)]
pub(super) struct Conflicts {
    version: Option<(u64, PathBuf, Options)>,
    by_path: HashMap<String, HashSet<usize>>,
    pub rows: HashSet<usize>,
}

fn key(original: &str, name: &str, flatten: bool) -> Option<String> {
    container::check_name(&output_path(original, name, flatten)).ok()
}

impl Conflicts {
    fn insert(&mut self, index: usize, destination: String) {
        let group = self.by_path.entry(destination).or_default();
        if group.len() == 1 { self.rows.extend(group.iter().copied()); }
        if !group.is_empty() { self.rows.insert(index); }
        group.insert(index);
    }

    pub fn update(&mut self, file: &Source, revision: u64, opts: &Options) {
        if let Some((id, path, options)) = &self.version
            && *id == revision && *path == file.path && options == opts { return; }
        self.by_path.clear();
        self.rows.clear();
        self.version = Some((revision, file.path.clone(), opts.clone()));
        let pages = &file.pages;
        // A generated sequence is unique by construction. Index it only
        // after a manual edit or when preserving names across directories.
        if !opts.keep && pages.rows.iter().all(|r| r.manual.is_none()) { return; }
        let mut offset = 0;
        for (i, row) in pages.rows.iter().enumerate() {
            if row.deleted { continue; }
            let original = &file.members[row.member].name;
            let label = pages.proposed(i, offset, &file.path, &file.members, opts);
            if let Some(destination) = key(original, &label, opts.flatten) {
                self.insert(i, destination);
            }
            offset += 1;
        }
    }

    pub fn change(&mut self, i: usize, original: &str, old: &str, new: &str, flatten: bool) {
        if self.by_path.is_empty() {
            self.version = None;
            return;
        }
        if let Some(was) = key(original, old, flatten)
            && let Some(group) = self.by_path.get_mut(&was) {
            group.remove(&i);
            self.rows.remove(&i);
            if group.len() == 1 { self.rows.remove(group.iter().next().unwrap()); }
            if group.is_empty() { self.by_path.remove(&was); }
        }
        if let Some(destination) = key(original, new, flatten) { self.insert(i, destination); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_in_the_same_output_folder_collide_and_both_rows_are_cleared() {
        let mut conflicts = Conflicts::default();
        for (i, dir) in ["a", "a", "b"].iter().enumerate() {
            conflicts.insert(i, key(&format!("{dir}/before.png"), &format!("{i}.png"), false).unwrap());
        }
        conflicts.change(0, "a/before.png", "0.png", "1.PNG", false);
        assert_eq!(conflicts.rows, HashSet::from([0, 1]));
        conflicts.change(2, "b/before.png", "2.png", "1.PNG", false);
        assert_eq!(conflicts.rows, HashSet::from([0, 1]));
        conflicts.change(1, "a/before.png", "1.png", "corrected.png", false);
        assert!(conflicts.rows.is_empty());
        assert_eq!(key("a/a.png", "é.png", true), key("b/b.png", "e\u{301}.PNG", true));
    }
}

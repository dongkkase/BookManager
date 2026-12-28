//! Keep the mounted shelf independent of directory size. Do the natural-name
//! comparisons once while indexing, without disturbing the order used by lookup.
use super::{COVER_CANDIDATES, Collection, Library};
use crate::{Entry, columns::sort::{compare_names, file_name}};
use std::collections::VecDeque;

impl Library {
    fn previewable(&self, id: usize) -> bool {
        let snapshot = self.snapshot.as_ref();
        let book = &self.books[id];
        book.cover.is_some() || snapshot.is_some_and(|s| s.has_cover(id))
            || (crate::art::native_cover_format(&book.format)
                && !snapshot.and_then(|s| s.network_folders.get(book.folder)).copied().unwrap_or(false))
    }

    pub(crate) fn direct_previews(&self, folder: usize) -> Vec<usize> {
        let mut files: Vec<_> = self.folders[folder].direct.iter().copied()
            .filter(|&id| self.previewable(id)).collect();
        let by_name = |&a: &usize, &b: &usize| {
            compare_names(file_name(self, a), file_name(self, b)).then(a.cmp(&b))
        };
        if files.len() > COVER_CANDIDATES {
            files.select_nth_unstable_by(COVER_CANDIDATES, by_name);
            files.truncate(COVER_CANDIDATES);
            files.shrink_to_fit();
        }
        files.sort_unstable_by(by_name);
        files
    }

    pub(crate) fn index_previews(&mut self) {
        let mut children = Vec::with_capacity(self.folders.len());
        for id in 0..self.folders.len() {
            self.folders[id].sample = self.direct_previews(id);
            let mut order = self.folders[id].children.clone();
            order.sort_unstable_by(|&a, &b| {
                compare_names(&self.folders[a].name, &self.folders[b].name).then(a.cmp(&b))
            });
            children.push(order);
        }

        // Parents precede their children in the catalog. Visit in that order
        // so descendant samples still contain just their own direct files.
        let mut queue = VecDeque::new();
        for root in 0..self.folders.len() {
            if children[root].is_empty() || self.folders[root].sample.len() == COVER_CANDIDATES { continue; }
            let mut sample = std::mem::take(&mut self.folders[root].sample);
            queue.clear();
            queue.push_back((root, 0));
            while let Some((parent, depth)) = queue.pop_front() {
                for &id in &children[parent] {
                    sample.extend(self.folders[id].sample.iter().take(COVER_CANDIDATES - sample.len()));
                    if sample.len() == COVER_CANDIDATES { break; }
                    if depth < 2 && !children[id].is_empty() { queue.push_back((id, depth + 1)); }
                }
                if sample.len() == COVER_CANDIDATES { break; }
            }
            self.folders[root].sample = sample;
        }
    }

    fn preview_members(&self, members: impl Iterator<Item = Entry>) -> Vec<usize> {
        let mut ids = Vec::new();
        for member in members {
            let candidates = match &member {
                Entry::Book(id) if self.previewable(*id) => std::slice::from_ref(id),
                Entry::Folder(id) => &self.folders[*id].sample[..],
                _ => continue,
            };
            for &id in candidates {
                if !ids.contains(&id) {
                    ids.push(id);
                    if ids.len() == COVER_CANDIDATES { return ids; }
                }
            }
        }
        ids
    }
}

impl Collection {
    pub(crate) fn cover_candidates(&self, lib: &Library) -> &[usize] {
        self.preview.get_or_init(|| {
            let files = self.files.iter().copied().map(Entry::Book);
            let folders = self.folders.iter().copied().map(Entry::Folder);
            lib.preview_members(files.chain(folders))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn folder_preview_walks_three_levels_breadth_first_in_numeric_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["10.cbz", "2.cbz", "folder 10/A.cbz", "folder 2/B.epub",
            "folder 2/child/C.pdf", "folder 2/child/grandchild/D.cbz",
            "folder 2/child/grandchild/too deep/E.cbz"] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        for i in 0..24 {
            fs::write(root.join(format!("00 {i}.txt")), []).unwrap();
        }
        let lib = Library::local(vec![root.clone()]).unwrap();
        let top = lib.roots[0];
        let names = |id: usize| lib.folders[id].sample.iter().map(|&book| file_name(&lib, book)).collect::<Vec<_>>();
        assert_eq!(names(top), ["2.cbz", "10.cbz", "B.epub", "A.cbz", "C.pdf", "D.cbz"]);
        assert_eq!(names(lib.directory(&root.join("folder 2")).unwrap()), ["B.epub", "C.pdf", "D.cbz", "E.cbz"]);
        assert_eq!(lib.folders[top].count, 31);
        assert_eq!(lib.folders[top].direct.len(), 26);
        assert!(lib.lookup(&root.join("10.cbz")).is_some());
    }

    #[test]
    fn collection_previews_prefer_direct_files_without_repeating_a_member_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for i in 1..=20 {
            fs::write(root.join(format!("{i}.cbz")), []).unwrap();
        }
        let mut lib = Library::local(vec![root.clone()]).unwrap();
        let file = |n| lib.lookup(&root.join(format!("{n}.cbz"))).unwrap();
        let (a, b, z) = (file(1), file(2), file(20));
        lib.collections.push(Collection {
            files: vec![z, b], folders: lib.roots.clone(), ..Default::default()
        });
        let samples = Entry::Collection(0).cover_candidates(&lib);
        assert_eq!(samples.len(), COVER_CANDIDATES);
        assert_eq!(samples[..3], [z, b, a]);
        assert_eq!(samples.iter().filter(|&&v| v == b).count(), 1);
        assert_eq!(file_name(&lib, *lib.folders[lib.roots[0]].sample.last().unwrap()), "12.cbz");
    }
}

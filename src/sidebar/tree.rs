//! Folder rows and their status messages share one scroll position. Only
//! folder rows can receive keyboard focus or open a directory.
use super::{directories::Tree, Library, Route};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind { Folder, Loading, Empty, Failed }

#[derive(Clone, Copy, Debug)]
pub(crate) struct Branch {
    pub id: usize,
    pub depth: usize,
    pub kind: Kind,
    pub last: bool,
    parent: Option<usize>,
}

impl Branch {
    fn folder(id: usize, depth: usize, last: bool, parent: Option<usize>) -> Self {
        Self { id, depth, kind: Kind::Folder, last, parent }
    }

    pub fn indent(&self) -> f32 {
        if self.depth == 0 { 0. } else { 8. + self.depth as f32 * 24. }
    }

    // Walk the visible path only when drawing a row. Every depth shares
    // one parent link, even when a long name is outside the viewport.
    pub fn guides(self, rows: &[Branch]) -> impl Iterator<Item = f32> + '_ {
        std::iter::successors(self.parent, |&index| rows[index].parent)
            .map(|index| &rows[index])
            .filter(|row| row.depth != 0 && !row.last)
            .map(Branch::indent)
    }

    pub fn status(self) -> &'static str {
        match self.kind {
            Kind::Loading => "폴더를 읽고 있습니다.",
            Kind::Empty => "하위 폴더 없음",
            Kind::Failed => "폴더 읽기 실패",
            Kind::Folder => "",
        }
    }

    pub fn route(&self) -> Option<Route> {
        (self.kind == Kind::Folder).then_some(Route::Folder(self.id))
    }
}

#[derive(Default)]
pub(crate) struct Viewport {
    selected: Option<(usize, usize)>,
    pub height: f32,
}

impl Viewport {
    // Selection and keyboard focus are independent. Reading more children or
    // sorting a batch must not drag a manually scrolled tree back to the parent.
    pub fn selection(&mut self, rows: &[Branch], route: Route) -> Option<usize> {
        let previous = self.selected.take();
        let Route::Folder(id) = route else { return None; };
        let index = previous.map(|(_, index)| index)
            .filter(|&i| rows.get(i).and_then(Branch::route) == Some(route))
            .or_else(|| rows.iter().position(|row| row.route() == Some(route)))?;
        self.selected = Some((id, index));
        (previous.map(|(id, _)| id) != Some(id)).then_some(index)
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected.map(|(_, index)| index)
    }
}

impl Tree {
    pub fn can_expand(&self, lib: &Library, id: usize) -> bool {
        let dir = &lib.folders[id];
        if !dir.transient {
            // Roots are preloaded. A child from a directory listing has no
            // child count until first expanded, unlike a library_folders row.
            return !lib.visible_children(id).is_empty()
                || (dir.parent.is_some() && !dir.in_folder_index && self.unknown(id));
        }
        self.unknown(id) || self.busy(id) || self.failed(id)
            || dir.children.iter().any(|&child| lib.folders[child].transient)
    }

    pub fn rows(&self, lib: &Library, expanded: &HashSet<usize>) -> Vec<Branch> {
        let mut result = Vec::new();
        let mut pending = lib.roots.iter().chain(&self.roots).rev()
            .map(|&id| Branch::folder(id, 0, false, None)).collect::<Vec<_>>();
        let mut ancestors = Vec::new();
        while let Some(row) = pending.pop() {
            let id = row.id;
            ancestors.truncate(row.depth);
            if ancestors.contains(&id) { continue; }
            result.push(row);
            if !expanded.contains(&id) { continue; }
            ancestors.push(id);
            let dir = &lib.folders[id];
            let parent = Some(result.len() - 1);
            let depth = row.depth + 1;
            let mut last = true;
            for &child in lib.visible_children(id).iter().rev() {
                if dir.transient && !lib.folders[child].transient { continue; }
                if ancestors.contains(&child) { continue; }
                pending.push(Branch::folder(child, depth, last, parent));
                last = false;
            }
            if last {
                let kind = if self.failed(id) { Kind::Failed }
                    else if dir.transient && (self.unknown(id) || self.busy(id)) { Kind::Loading }
                    else { Kind::Empty };
                result.push(Branch { id, depth, kind, last: true, parent });
            }
        }
        result
    }
}

pub(crate) fn cursor(rows: &[Branch], focus: Option<Route>, selected: Route) -> Option<usize> {
    let locate = |route| rows.iter().position(|row| row.route() == Some(route));
    focus.and_then(locate).or_else(|| locate(selected)).or_else(|| (!rows.is_empty()).then_some(0))
}

// The tree has one Tab stop. On re-entry prefer the cursor, then a folder
// in the current viewport, so keyboard navigation follows a manual scroll.
pub(crate) fn tab_stop(rows: &[Branch], focus: Option<Route>, selected: Route, visible: std::ops::Range<usize>) -> Option<usize> {
    let current = cursor(rows, focus, selected)?;
    if visible.contains(&current) { return Some(current); }
    visible.take_while(|&i| i < rows.len()).find(|&i| rows[i].kind == Kind::Folder).or(Some(current))
}

pub(crate) fn neighbor(rows: &[Branch], index: usize, key: &str) -> Option<Route> {
    let here = rows.get(index)?;
    match key {
        "home" => rows.first()?.route(),
        "end" => rows.iter().rev().find_map(Branch::route),
        "up" => rows[..index].iter().rev().find_map(Branch::route),
        "down" => rows[index+1..].iter().find_map(Branch::route),
        "left" => rows[..index].iter().rev().find(|row| row.depth < here.depth)?.route(),
        "right" => rows.get(index+1).filter(|row| row.depth > here.depth)?.route(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Folder;

    #[test]
    fn selection_follows_a_new_or_reopened_branch_but_not_a_scan_or_sort() {
        let mut view = Viewport::default();
        let root = Branch::folder(1, 0, false, None);
        let child = Branch::folder(2, 1, true, Some(0));
        let other = Branch::folder(3, 1, false, Some(0));
        let selected = Route::Folder(2);
        assert_eq!(view.selection(&[root], selected), None);
        assert_eq!(view.selection(&[root, child], selected), Some(1));
        assert_eq!(view.selection(&[root, child, other], selected), None);
        assert_eq!(view.selection(&[root, other, child], selected), None);
        assert_eq!(view.selected_index(), Some(2));
        assert_eq!(view.selection(&[root], selected), None);
        assert_eq!(view.selection(&[root, child], selected), Some(1));
        assert_eq!(view.selection(&[root, child], Route::Folder(1)), Some(0));
        assert_eq!(view.selection(&[root, child], Route::Dashboard), None);
        assert_eq!(view.selection(&[root, child], Route::Folder(1)), Some(0));
    }

    #[test]
    fn empty_root_has_no_expander_but_opening_it_from_the_library_shows_the_empty_row() {
        let mut lib = Library::default();
        lib.folders.push(Folder::default());
        lib.roots.push(0);
        let tree = Tree::default();
        assert!(!tree.can_expand(&lib, 0));
        let rows = tree.rows(&lib, &HashSet::from([0]));
        assert_eq!(rows[1].kind, Kind::Empty);
        assert_eq!(neighbor(&rows, 0, "down"), None);
        assert_eq!(tree.rows(&lib, &HashSet::new()).len(), 1);
    }

    #[test]
    fn status_rows_are_visible_but_never_keyboard_destinations() {
        let mut lib = Library::default();
        let mut tree = Tree::default();
        assert_eq!(cursor(&tree.rows(&lib, &HashSet::new()), None, Route::All), None);
        lib.folders = vec![
            Folder { children: vec![1, 2], ..Default::default() },
            Folder { parent: Some(0), ..Default::default() },
            Folder { parent: Some(0), in_folder_index: true, ..Default::default() },
            Folder { transient: true, children: vec![0], ..Default::default() },
        ];
        lib.roots.push(0);
        tree.roots.push(3);
        let rows = tree.rows(&lib, &HashSet::from([0, 1, 3]));
        assert_eq!(rows.iter().filter_map(Branch::route).collect::<Vec<_>>(),
            [Route::Folder(0), Route::Folder(1), Route::Folder(2), Route::Folder(3)]);
        assert_eq!(rows[2].kind, Kind::Empty);
        assert_eq!(tab_stop(&rows, None, Route::Folder(1), 0..4), Some(1));
        assert_eq!(tab_stop(&rows, Some(Route::Folder(0)), Route::All, 2..5), Some(3));
        assert_eq!(tab_stop(&rows, Some(Route::Folder(2)), Route::All, 3..7), Some(3));
        assert_eq!(tab_stop(&rows, None, Route::All, 2..3), Some(0));
        assert_eq!(tab_stop(&[], None, Route::All, 0..1), None);
        assert_eq!(rows[2].guides(&rows).collect::<Vec<_>>(), [32.]);
        assert_eq!(rows[2].indent(), 56.);
        assert_eq!(rows[5].guides(&rows).count(), 0);
        assert_eq!(rows[5].kind, Kind::Loading);
        assert_eq!(neighbor(&rows, 1, "down"), Some(Route::Folder(2)));
        assert_eq!(neighbor(&rows, 3, "up"), Some(Route::Folder(1)));
        assert_eq!(neighbor(&rows, 3, "left"), Some(Route::Folder(0)));
        assert_eq!(neighbor(&rows, 0, "right"), Some(Route::Folder(1)));
        assert_eq!(neighbor(&rows, 1, "right"), None);
        assert_eq!(neighbor(&rows, 0, "end"), Some(Route::Folder(3)));
        assert_eq!(neighbor(&rows, 4, "down"), None);
        assert!(tree.can_expand(&lib, 1));
        assert!(!tree.can_expand(&lib, 2));
        assert!(tree.can_expand(&lib, 3));
        let closed = tree.rows(&lib, &HashSet::new());
        assert_eq!(cursor(&closed, Some(Route::Folder(2)), Route::Folder(3)), Some(1));
        assert_eq!(cursor(&closed, None, Route::Libraries), Some(0));
    }

    #[test]
    fn deep_branches_keep_their_indent_and_their_outer_guides() {
        let lib = Library {
            folders: (0..=80).map(|i| Folder {
                children: if i == 0 { vec![1, 80] } else if i < 79 { vec![i+1] } else { vec![] },
                ..Default::default()
            }).collect(),
            roots: vec![0],
            ..Default::default()
        };
        let rows = Tree::default().rows(&lib, &(0..79).collect());
        assert_eq!(rows.len(), 81);
        assert_eq!(rows[79].indent() - rows[78].indent(), 24.);
        assert_eq!(rows[79].guides(&rows).collect::<Vec<_>>(), [32.]);
        assert_eq!(rows[80].indent(), 32.);
        assert_eq!(rows[80].guides(&rows).count(), 0);
    }

    #[test]
    fn a_repeated_ancestor_cannot_hide_the_next_root() {
        let lib = Library {
            folders: vec![
                Folder { children: vec![1], ..Default::default() },
                Folder { children: vec![0], ..Default::default() },
                Folder::default(),
            ],
            roots: vec![0, 2],
            ..Default::default()
        };
        let rows = Tree::default().rows(&lib, &HashSet::from([0, 1]));
        let ids = rows.iter().filter_map(|r| r.route()).collect::<Vec<_>>();
        assert_eq!(ids, [Route::Folder(0), Route::Folder(1), Route::Folder(2)]);
        assert_eq!(rows[2].kind, Kind::Empty);
        assert_eq!(tab_stop(&rows, None, Route::Folder(1), 0..4), Some(1));
        assert_eq!(tab_stop(&rows, Some(Route::Folder(0)), Route::All, 2..5), Some(3));
        assert_eq!(tab_stop(&rows, Some(Route::Folder(2)), Route::All, 3..7), Some(3));
        assert_eq!(tab_stop(&rows, None, Route::All, 2..3), Some(0));
        assert_eq!(tab_stop(&[], None, Route::All, 0..1), None);
    }
}

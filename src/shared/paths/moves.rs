//! Keep permission for paths outside the library local to the confirmed selection.
//! Undo may only use the exact reverse changes in the matching history record.
use super::*;
use crate::files::engine::{Version, check_parent, folded};
use std::collections::HashSet;

pub(super) fn verify_undo(db: &Connection, source: &str, id: &str, plan: &Plan) -> Result<()> {
    let last = db.query_row("SELECT id,changes FROM history.operations WHERE source=?1 ORDER BY seq DESC LIMIT 1",
        [source], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))).optional()?;
    let reversed = plan.rows.iter().map(Change::reverse).collect::<Vec<_>>();
    ensure!(last.is_some_and(|(key, data)| key == id && serde_json::to_vec(&reversed).ok() == Some(data)),
        "최근 변경 이력이 달라졌습니다. 다시 확인하세요.");
    Ok(())
}

pub(super) struct Scope {
    pub allowed: Vec<PathBuf>,
    pub destinations: Vec<PathBuf>,
    pub external: Vec<PathBuf>,
    pub selected: HashSet<usize>,
    books: Vec<PathBuf>,
    unindexed: HashSet<PathBuf>,
}

impl Scope {
    pub fn resolve(db: &Connection, source: &str, plan: &Plan, undo: Option<&str>,
        registered: &[PathBuf], protected: &[&Path]) -> Result<Self> {
        let mut scope = Self {
            allowed: registered.to_vec(),
            destinations: registered.to_vec(),
            external: Vec::new(),
            selected: HashSet::new(),
            books: Vec::new(),
            unindexed: HashSet::new(),
        };
        if let Some(id) = undo {
            verify_undo(db, source, id, plan)?;
            let saved = db.query_row("SELECT paths FROM history.folder_imports WHERE operation_id=?1",
                [id], |r| r.get::<_, Vec<u8>>(0)).optional()?;
            if let Some(bytes) = saved {
                scope.external = serde_json::from_slice(&bytes)?;
                let approved = scope.external.iter().collect::<HashSet<_>>();
                let mut direct = HashSet::new();
                for (i, row) in plan.rows.iter().enumerate() {
                    if !approved.contains(&row.to) { continue; }
                    ensure!(!registered.iter().any(|root| folded(root).starts_with(folded(&row.to))
                        || folded(root).starts_with(folded(&row.from))), "등록된 서재와 상위 폴더를 이동할 수 없습니다.");
                    // verify_undo matched both endpoints and the saved file identity.
                    // A file renamed outside the library needs no grant for its siblings.
                    scope.selected.insert(i);
                    direct.insert(&row.to);
                }
                for folder in &scope.external {
                    check_parent(folder)?;
                    if direct.contains(folder) { continue; }
                    scope.allowed.push(folder.clone());
                    // A merged source folder can be empty and gone after the
                    // move. Its parent must still exist to recreate it.
                    scope.destinations.push(folder.parent().context("상위 폴더를 확인하세요.")?.to_owned());
                }
            }
            return Ok(scope);
        }
        if !plan.selected_paths.is_empty() {
            scope.resolve_selection(db, plan, registered)?;
            return Ok(scope);
        }
        let Some(target) = plan.target.as_ref() else { return Ok(scope); };
        let target = snapshot::key(target);
        ensure!(registered.iter().any(|p| snapshot::key(p) == target), "이동할 서재를 다시 확인하세요.");
        if plan.selected_folders.is_empty() { return Ok(scope); }
        let roots = registered.iter().map(|p| folded(p)).collect::<Vec<_>>();
        let mut selected = HashSet::new();
        let mut known = if has(db, "library_folders", "folder_path")? {
            Some(db.prepare("SELECT 1 FROM library_folders WHERE folder_path IN (?1, ?2)")?)
        } else { None };
        for folder in &plan.selected_folders {
            let path = folded(folder);
            ensure!(folder.file_name().is_some() && !roots.iter().any(|p| p.starts_with(&path)),
                "등록된 서재와 상위 폴더를 이동할 수 없습니다.");
            ensure!(protected.iter().all(|p| !path.starts_with(folded(p)) && !folded(p).starts_with(&path)),
                "서재 데이터 폴더 또는 그 상위 폴더를 변경할 수 없습니다.");
            check_parent(folder)?;
            ensure!(Version::read(folder)?.folder, "이동할 폴더를 확인하세요.");
            let outside = !roots.iter().any(|p| path.starts_with(p));
            if outside { selected.insert(snapshot::key(folder)); }
            if let Some(query) = &mut known {
                let name = key(folder)?;
                if outside || !query.exists(params![name, name.nfc().collect::<String>()])? {
                    scope.unindexed.insert(snapshot::key(folder));
                }
            }
        }
        // Merges and cross-volume transfers are expanded to individual files.
        // Only keep sources that still have rows after conflict resolution.
        let mut used = HashSet::new();
        for change in &plan.rows {
            let to = snapshot::key(&change.to);
            ensure!(to != target && to.starts_with(&target), "이동할 서재를 다시 확인하세요.");
            if let Some(folder) = snapshot::key(&change.from).ancestors().find(|p| selected.contains(*p)) {
                used.insert(folder.to_owned());
            }
        }
        for folder in &plan.selected_folders {
            if used.remove(&snapshot::key(folder)) {
                scope.external.push(folder.clone());
                scope.allowed.push(folder.clone());
            }
        }
        Ok(scope)
    }

    fn resolve_selection(&mut self, db: &Connection, plan: &Plan, registered: &[PathBuf]) -> Result<()> {
        ensure!(plan.selected_folders.is_empty(), "이동할 폴더를 확인하세요.");
        let roots = registered.iter().map(|p| snapshot::key(p)).collect::<Vec<_>>();
        let target = plan.target.as_deref().map(snapshot::key);
        if let Some(root) = &target {
            ensure!(roots.contains(root), "이동할 서재를 다시 확인하세요.");
        }
        let mut known = if target.is_some() && has(db, "dup_target_index", "full_path")? {
            Some(db.prepare("SELECT 1 FROM dup_target_index WHERE full_path IN (?1, ?2)")?)
        } else { None };
        let mut parents = HashSet::new();
        let replaced = if plan.preserved.is_empty() { HashSet::new() } else {
            plan.rows.iter().filter(|r| plan.selected_paths.contains(&r.from))
                .map(|r| folded(&r.to)).collect::<HashSet<_>>()
        };
        let boundaries = registered.iter().map(|path| folded(path)).collect::<Vec<_>>();
        for (i, row) in plan.rows.iter().enumerate() {
            let from = snapshot::key(&row.from);
            let to = snapshot::key(&row.to);
            let same_parent = from.parent() == to.parent();
            let preserved = plan.preserved.binary_search(&i).is_ok() && same_parent
                && !row.version.folder && replaced.contains(&folded(&row.from));
            ensure!(plan.selected_paths.contains(&row.from) || preserved, "변경할 항목을 다시 선택하세요.");
            let indexed_scope = roots.iter().any(|root| from.starts_with(root));
            if let Some(root) = &target {
                ensure!(!row.version.folder && to != *root && to.starts_with(root), "이동할 서재를 다시 확인하세요.");
                if !preserved && let Some(query) = &mut known {
                    let name = key(&row.from)?;
                    if !indexed_scope || !query.exists(params![name, name.nfc().collect::<String>()])? {
                        self.books.push(row.to.clone());
                    }
                }
            } else if !same_parent {
                let parent = row.from.parent().context("상위 폴더를 확인하세요.")?;
                let series = crate::files::movement::series(&row.from);
                ensure!(!row.version.folder && crate::files::engine::valid(&series)
                    && to.parent() == Some(snapshot::key(&parent.join(series)).as_path()), "대상 폴더를 확인하세요.");
                if !indexed_scope { parents.insert(parent.to_owned()); }
            }
            // A selected child may now contain a newly registered library.
            // Direct root renames still go through the existing settings remap.
            if !indexed_scope || (row.version.folder && !roots.contains(&from)) {
                let (a, b) = (folded(&from), folded(&to));
                ensure!(!boundaries.iter().any(|root| root.starts_with(&a) || root.starts_with(&b)),
                    "등록된 서재와 상위 폴더를 이동할 수 없습니다.");
            }
            if indexed_scope { continue; }
            self.selected.insert(i);
            self.external.push(row.from.clone());
        }
        self.destinations.extend(parents);
        Ok(())
    }

    pub fn save(&self, db: &Connection, id: &str) -> Result<()> {
        if !self.external.is_empty() {
            db.execute("INSERT INTO history.folder_imports VALUES(?1,?2)", params![id, serde_json::to_vec(&self.external)?])?;
        }
        Ok(())
    }

    pub fn refresh(&self, link: &Shared, plan: &Plan) -> bool {
        let Some(root) = &plan.target else { return true; };
        if !self.books.is_empty() {
            return link.scan(scan::Scope::Books(self.books.clone()), &Progress::default()).is_ok();
        }
        if self.unindexed.is_empty() { return true; }
        let mut seen = HashSet::new();
        let mut success = true;
        for change in &plan.rows {
            if !snapshot::key(&change.from).ancestors().any(|p| self.unindexed.contains(p)) { continue; }
            let Some(name) = change.to.strip_prefix(root).ok().and_then(|p| p.iter().next()) else { continue; };
            let dir = root.join(name);
            if !seen.insert(snapshot::key(&dir)) { continue; }
            let subset = scan::Scope::Folder { root: root.clone(), dir, recursive: true };
            // The move is committed. A failed refresh must not suggest that
            // retrying the move is safe, or mark the files as unmoved.
            success &= link.scan(subset, &Progress::default()).is_ok();
        }
        success
    }
}

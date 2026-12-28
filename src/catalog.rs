//! Changes in the Rust profile are transactional. Re-importing a snapshot
//! reapplies only the paths edited here so upstream additions remain visible.
use crate::{Entry, Library, library::Collection, profile, snapshot};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};
use unicode_normalization::UnicodeNormalization;

mod lists;
mod details;
pub(crate) mod rating;
pub use details::Details;
pub use lists::Picker;

fn connect(root: &Path) -> Result<Connection> {
    profile::ensure_private(root)?;
    let path = root.join("Catalog.sqlite");
    profile::open_private(&path)?;
    let db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF;
         PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS catalog_state (
             id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL
         );
         INSERT OR IGNORE INTO catalog_state VALUES(1,0);
         CREATE TABLE IF NOT EXISTS collections (
             id TEXT PRIMARY KEY, name TEXT, created_at TEXT
         );
         CREATE TABLE IF NOT EXISTS book_edits (
             path TEXT PRIMARY KEY, title TEXT, author TEXT, genre TEXT,
             publisher TEXT, rating INTEGER CHECK(rating BETWEEN 0 AND 100)
         );
         CREATE TABLE IF NOT EXISTS members (
             list_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
             path TEXT NOT NULL, folder INTEGER NOT NULL, included INTEGER NOT NULL,
             PRIMARY KEY(list_id,path,folder)
         );")?;
    Ok(db)
}

fn write(root: &Path, revision: i64, save: impl FnOnce(&Transaction) -> Result<()>) -> Result<()> {
    ensure!(revision >= 0, "서재 변경 기록을 읽지 못했습니다. Catalog.sqlite를 확인하세요.");
    let mut db = connect(root)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure!(tx.execute("UPDATE catalog_state SET revision=revision+1 WHERE revision=?1", [revision])? == 1,
        "다른 창에서 서재를 변경했습니다. 새로 고침 후 다시 시도하세요.");
    save(&tx)?;
    tx.commit()?;
    Ok(())
}

fn path_key(path: &Path) -> Result<String> {
    Ok(path.to_str().context("파일 이름을 읽을 수 없습니다.")?.nfd().collect())
}

// Build temporary file-name maps only for large directories that actually
// have saved edits. Reopening a large list in a flat folder stays linear.
#[derive(Default)]
struct Resolver(HashMap<usize, HashMap<PathBuf, usize>>);

impl Resolver {
    fn book(&mut self, lib: &Library, path: &Path) -> Option<usize> {
        let folder = lib.directory(path.parent()?)?;
        let files = &lib.folders[folder].direct;
        if files.len() < 256 { return lib.lookup(path); }
        let names = self.0.entry(folder).or_insert_with(|| files.iter().filter_map(|&id| {
            let name = lib.books[id].file.as_ref()?.file_name()?;
            Some((snapshot::key(Path::new(name)), id))
        }).collect());
        names.get(Path::new(path.file_name()?)).copied()
    }
}

pub const READ_ERROR: &str = "Catalog.sqlite를 읽을 수 없어 변경 전 서재를 엽니다. 저장은 일시 중지됩니다.";

pub fn load(lib: &mut Library, root: &Path, strict: bool) -> Result<()> {
    if lib.local {
        lib.profiles.scope=lib.shared.as_ref().map(|link|link.profile_scope());
        if lib.profiles.overlay(root).is_err() {lib.profiles.error=true;}
    }
    if lib.shared.is_some() { return Ok(()); }
    if let Err(error) = apply(lib, root) {
        if strict { return Err(error.context(READ_ERROR)); }
        lib.catalog_revision = -1;
    }
    Ok(())
}

fn apply(lib: &mut Library, root: &Path) -> Result<()> {
    let path = root.join("Catalog.sqlite");
    if !lib.local || !path.try_exists()? { return Ok(()); }
    ensure!(!path.is_symlink() && !root.is_symlink(), "서재 변경 경로를 확인하세요.");
    let mut db = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
    let tx = db.transaction()?;
    let revision: i64 = tx.query_row("SELECT revision FROM catalog_state WHERE id=1", [], |r| r.get(0))?;
    ensure!((0..i64::MAX).contains(&revision), "잘못된 서재 변경 번호입니다.");
    let mut resolver = Resolver::default();
    let mut lists: Vec<_> = lib.collections.iter().filter(|list| list.imported())
        .map(|list| list.original.as_deref().unwrap_or(list).clone()).collect();
    let mut wishes = [Vec::new(), Vec::new()];
    let mut headers = tx.prepare(if tx.column_exists(None, "collections", "created_at")? {
        "SELECT id,name,created_at FROM collections ORDER BY rowid"
    } else {
        "SELECT id,name,NULL FROM collections ORDER BY rowid"
    })?;
    let mut members = tx.prepare("SELECT path,folder,included FROM members WHERE list_id=?1 ORDER BY rowid")?;
    let mut rows = headers.query([])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let name: Option<String> = row.get(1)?;
        let mut edits = [Vec::new(), Vec::new()];
        let mut items = members.query([&key])?;
        while let Some(item) = items.next()? {
            let path = Path::new(item.get_ref(0)?.as_str()?);
            let entry = if item.get::<_, bool>(1)? {
                lib.directory(path).map(Entry::Folder)
            } else {
                resolver.book(lib, path).or_else(||lib.outside.get(&snapshot::key(path)).copied()).map(Entry::Book)
            };
            if let Some(entry) = entry { edits[usize::from(item.get::<_, bool>(2)?)].push(entry); }
        }
        if key == "wishlist" {
            wishes = edits;
            continue;
        }
        let list = if key.starts_with("local:") {
            let created_at = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            lists.push(Collection { key: key.clone(), created_at, ..Default::default() });
            lists.last_mut().unwrap()
        } else if let Some(list) = lists.iter_mut().find(|l| l.key == key) {
            list.preserve();
            list
        } else {
            continue;
        };
        if let Some(name) = name { list.name = name; }
        list.update_members(&edits[0], false);
        list.update_members(&edits[1], true);
    }
    details::load(&tx, lib, &mut resolver)?;
    lib.catalog_revision = revision;
    lib.collections = lists;
    lib.update_wishes(&wishes[0], false);
    lib.update_wishes(&wishes[1], true);
    Ok(())
}

impl Library {
    fn update_wishes(&mut self, entries: &[Entry], include: bool) {
        if entries.is_empty() { return; }
        let mut list = Collection {
            files: std::mem::take(&mut self.wanted),
            folders: std::mem::take(&mut self.folder_wishes),
            ..Default::default()
        };
        list.update_members(entries, include);
        if include {
            // Local edits are replayed in insertion order. Place the newest file
            // first, ahead of the members imported in descending added_at order.
            let added = entries.iter().filter(|item| matches!(item, Entry::Book(_))).count();
            list.files.rotate_right(added);
            list.files[..added].reverse();
        }
        self.wanted = list.files;
        self.folder_wishes = list.folders;
        for &entry in entries {
            if let Entry::Book(i) = entry {
                self.books[i].want = include;
                self.wish_edits.insert(i);
            }
        }
    }
}

impl Collection {
    pub(crate) fn imported(&self) -> bool { self.key.starts_with("legacy:") }

    fn preserve(&mut self) {
        if self.imported() && self.original.is_none() {
            self.original = Some(Box::new(self.clone()));
        }
    }

    fn update_members(&mut self, entries: &[Entry], include: bool) {
        if entries.is_empty() { return; }
        self.preview.take();
        let edited = entries.iter().copied().collect::<HashSet<_>>();
        self.files.retain(|&i| !edited.contains(&Entry::Book(i)));
        self.folders.retain(|&i| !edited.contains(&Entry::Folder(i)));
        if include {
            for &entry in entries {
                match entry {
                    Entry::Book(i) => self.files.push(i),
                    Entry::Folder(i) => self.folders.push(i),
                    _ => unreachable!(),
                }
            }
        }
    }
}

struct ListChange {
    key: String,
    when: String,
    name: Option<String>,
    entries: Vec<Entry>,
    include: bool,
    clear: bool,
}

impl ListChange {
    fn new(key: String) -> Self {
        let when = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        Self { key, when, name: None, entries: vec![], include: true, clear: false }
    }

    fn paths(&self, lib: &Library) -> Result<Vec<(PathBuf, bool)>> {
        self.entries.iter().map(|entry| match *entry {
            Entry::Book(i) => Ok((lib.path(i).context("도서 경로가 없습니다.")?, false)),
            Entry::Folder(i) => Ok((lib.folders[i].path.clone(), true)),
            _ => anyhow::bail!("도서나 폴더를 선택하세요."),
        }).collect()
    }

    fn store(&self, root: &Path, revision: i64, paths: &[(PathBuf, bool)]) -> Result<()> {
        write(root, revision, |tx| {
            if self.clear {
                ensure!(tx.execute("DELETE FROM collections WHERE id=?1", [&self.key])? == 1,
                    "컬렉션이 변경됐습니다. 새로 고침 후 다시 시도하세요.");
                return Ok(());
            }
            // Older local catalogs have no creation dates. Leave those unknown
            // and record the original time only for new collections.
            if !tx.column_exists(None, "collections", "created_at")? {
                tx.execute_batch("ALTER TABLE collections ADD COLUMN created_at TEXT")?;
            }
            tx.execute("INSERT INTO collections(id,name,created_at) VALUES(?1,?2,?3) ON CONFLICT(id)
                DO UPDATE SET name=coalesce(excluded.name, collections.name)", params![self.key, self.name, self.when])?;
            let mut remove = tx.prepare("DELETE FROM members WHERE list_id=?1 AND path=?2 AND folder=?3")?;
            let mut insert = tx.prepare("INSERT INTO members(list_id,path,folder,included) VALUES(?1,?2,?3,?4)
                ON CONFLICT(list_id,path,folder) DO UPDATE SET included=excluded.included")?;
            for (path, folder) in paths {
                let path = path_key(path)?;
                let forget = !self.include && self.key.starts_with("local:");
                if forget || self.include && self.key == "wishlist" {
                    // A re-added wish gets a new rowid, so reopening keeps its position.
                    remove.execute(params![self.key, path, folder])?;
                }
                if !forget {
                    insert.execute(params![self.key, path, folder, self.include])?;
                }
            }
            Ok(())
        })
    }

    // Return the index of a deleted local collection for history maintenance.
    fn install(self, lib: &mut Library) -> Option<usize> {
        lib.catalog_revision += 1;
        if self.key == "wishlist" {
            lib.update_wishes(&self.entries, self.include);
            return None;
        }
        let lists = &mut lib.collections;
        let index = lists.iter().position(|list| list.key == self.key);
        if self.clear {
            let i = index.expect("committed list");
            if let Some(original) = lists[i].original.take() {
                lists[i] = *original;
                return None;
            }
            lists.remove(i);
            return Some(i);
        }
        let list = match index {
            Some(i) => &mut lists[i],
            None => {
                lists.push(Collection { key: self.key, created_at: self.when, ..Default::default() });
                lists.last_mut().unwrap()
            }
        };
        if lib.shared.is_none() { list.preserve(); }
        if let Some(name) = self.name { list.name = name; }
        list.update_members(&self.entries, self.include);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::{Browser, Route};
    use std::fs;

    fn data() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let books = base.join("books");
        for folder in ["왼쪽", "오른쪽"] {
            let path = books.join(folder).join("같은 이름");
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("한글 제목.epub"), "book").unwrap();
        }
        (temp, books, base.join("profile"))
    }

    fn save(change: ListChange, lib: &mut Library, root: &Path) {
        let paths = change.paths(lib).unwrap();
        change.store(root, lib.catalog_revision, &paths).unwrap();
        change.install(lib);
    }

    #[test]
    fn wishes_keep_their_addition_order_across_folder_sort_and_reopen() {
        let (_dir, books, root) = data();
        let mut lib = Library::local(vec![books.clone()]).unwrap();
        let first = lib.path(0).unwrap();
        let second = lib.path(1).unwrap();
        for (file, include) in [(0, true), (1, true), (0, false), (0, true)] {
            let mut change = ListChange::new("wishlist".into());
            change.include = include;
            change.entries = vec![Entry::Book(file)];
            save(change, &mut lib, &root);
        }
        assert_eq!(lib.wanted, [0, 1]);
        let mut reopened = Library::local(vec![books]).unwrap();
        apply(&mut reopened, &root).unwrap();
        let mut browser = Browser::default();
        for descending in [false, true] {
            browser.descending = descending;
            browser.visit(Route::Want, &reopened, false);
            let paths = browser.entries.iter().map(|e| reopened.path(e.book(&reopened).unwrap()).unwrap()).collect::<Vec<_>>();
            assert_eq!(paths, [first.as_path(), second.as_path()]);
        }
    }

    #[test]
    fn broken_record_does_not_hide_the_library_or_overwrite_the_record() {
        let (_dir, books, root) = data();
        profile::ensure_private(&root).unwrap();
        let path = root.join("Catalog.sqlite");
        fs::write(&path, "invalid").unwrap();
        let mut lib = Library::local(vec![books]).unwrap();
        load(&mut lib, &root, false).unwrap();
        assert_eq!(lib.books.len(), 2);
        assert!(write(&root, lib.catalog_revision, |_| Ok(())).is_err());
        assert!(load(&mut lib, &root, true).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "invalid");
    }

    #[test]
    fn folders_and_their_books_are_independent_wishes_and_override_old_settings() {
        let (_dir, books, root) = data();
        let mut lib = Library::local(vec![books.clone()]).unwrap();
        let parent = lib.books[0].folder;
        let file = lib.path(0).unwrap();
        let mut workspace = crate::settings::Workspace::default();
        workspace.wishes.insert(file.clone(), false);
        let mut change = ListChange::new("wishlist".to_owned());
        change.entries = vec![Entry::Book(0), Entry::Folder(parent)];
        save(change, &mut lib, &root);
        assert_eq!(lib.wishes(), 2);
        let mut change = ListChange::new("wishlist".to_owned());
        change.entries = vec![Entry::Folder(parent)];
        change.include = false;
        save(change, &mut lib, &root);
        let mut lib = Library::local(vec![books]).unwrap();
        apply(&mut lib, &root).unwrap();
        workspace.apply(&mut lib);
        assert_eq!(lib.wishes(), 1);
        assert_eq!(lib.wanted, [lib.lookup(&file).unwrap()]);
        assert!(lib.books[lib.wanted[0]].want);
        assert!(lib.folder_wishes.is_empty());
        assert!(lib.collections.is_empty());
        assert!(file.is_file());
    }

    #[test]
    fn legacy_profile_collections_keep_unknown_dates_after_the_first_write() -> Result<()> {
        let (_dir, books, root) = data();
        profile::ensure_private(&root)?;
        let db = Connection::open(root.join("Catalog.sqlite"))?;
        db.execute_batch("CREATE TABLE collections(id TEXT PRIMARY KEY, name TEXT);
            INSERT INTO collections VALUES('local:old','원래 이름')")?;
        drop(db);
        drop(connect(&root)?);
        let mut lib = Library::local(vec![books])?;
        apply(&mut lib, &root)?;
        assert!(lib.collections[0].created_at.is_empty());
        assert!(!connect(&root)?.column_exists(None, "collections", "created_at")?);
        let mut rename = ListChange::new("local:old".into());
        rename.name = Some("새 이름".into());
        save(rename, &mut lib, &root);
        let mut create = ListChange::new("local:new".into());
        create.name = Some("오늘 만든 컬렉션".into());
        let when = create.when.clone();
        save(create, &mut lib, &root);
        apply(&mut lib, &root)?;
        assert_eq!(lib.collections[0].name, "새 이름");
        assert!(lib.collections[0].created_at.is_empty());
        assert_eq!(lib.collections[1].created_at, when);
        Ok(())
    }

    #[test]
    fn lists_use_exact_paths_survive_offline_catalogs_and_delete_only_the_list() {
        let (_dir, books, root) = data();
        let left = books.join("왼쪽/같은 이름");
        let right = books.join("오른쪽/같은 이름/한글 제목.epub");
        let mut lib = Library::local(vec![books.clone()]).unwrap();
        let folder = lib.directory(&left).unwrap();
        let book = lib.lookup(&right).unwrap();
        let key = "local:1".to_owned();
        let mut change = ListChange::new(key.clone());
        change.name = Some("볼 책".into());
        let created_at = change.when.clone();
        change.entries = vec![Entry::Book(book), Entry::Folder(folder)];
        save(change, &mut lib, &root);
        let mut offline = Library::empty();
        apply(&mut offline, &root).unwrap();
        assert!(offline.collections[0].files.is_empty());
        let mut rename = ListChange::new(key.clone());
        rename.name = Some("새 제목".into());
        save(rename, &mut offline, &root);
        assert!(write(&root, lib.catalog_revision, |_| Ok(())).is_err());
        fs::write(books.join("00.txt"), "extra").unwrap();
        let mut lib = Library::local(vec![books]).unwrap();
        apply(&mut lib, &root).unwrap();
        apply(&mut lib, &root).unwrap();
        assert_eq!(lib.collections.len(), 1);
        assert_eq!(lib.collections[0].name, "새 제목");
        assert_eq!(lib.collections[0].created_at, created_at);
        let mut b = Browser::default();
        b.visit(Route::Collection(0), &lib, true);
        assert_eq!(b.entries.len(), 2);
        assert!(b.entries.contains(&Entry::Folder(lib.directory(&left).unwrap())));
        assert!(b.entries.contains(&Entry::Book(lib.lookup(&right).unwrap())));
        let mut remove = ListChange::new(key.clone());
        remove.include = false;
        remove.entries = vec![Entry::Folder(lib.directory(&left).unwrap())];
        save(remove, &mut lib, &root);
        apply(&mut lib, &root).unwrap();
        assert!(lib.collections[0].folders.is_empty());
        let mut clear = ListChange::new(key);
        clear.clear = true;
        save(clear, &mut lib, &root);
        apply(&mut lib, &root).unwrap();
        assert!(lib.collections.is_empty());
        let db = connect(&root).unwrap();
        assert_eq!(db.query_row("SELECT count(*) FROM members", [], |r| r.get::<_, i32>(0)).unwrap(), 0);
        assert_eq!(fs::read_to_string(right).unwrap(), "book");
        assert!(left.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(root.join("Catalog.sqlite").metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }

    #[test]
    fn imported_list_replays_sparse_changes_against_a_new_snapshot_and_resets() {
        let (_dir, books, root) = data();
        let key = String::from("legacy:list-id");
        let mut lib = Library::local(vec![books]).unwrap();
        let source = Collection { key: key.clone(), name: "old".into(), files: vec![0], ..Default::default() };
        lib.collections.push(source.clone());
        let mut change = ListChange::new(key.clone());
        change.name = Some("rust".into());
        change.entries = vec![Entry::Book(0)];
        change.include = false;
        save(change, &mut lib, &root);
        assert!(lib.collections[0].files.is_empty());
        lib.collections = vec![Collection { name: "recent".into(), files: vec![0, 1], ..source }];
        apply(&mut lib, &root).unwrap();
        assert_eq!(lib.collections[0].name, "rust");
        assert_eq!(lib.collections[0].files, [1]);
        let mut clear = ListChange::new(key);
        clear.clear = true;
        save(clear, &mut lib, &root);
        assert_eq!(lib.collections[0].name, "recent");
        assert_eq!(lib.collections[0].files, [0, 1]);
        assert!(lib.collections[0].original.is_none());
    }

    #[test]
    fn large_flat_folders_resolve_edited_files_after_renumbering_and_failed_save_rolls_back() {
        let (_dir, books, root) = data();
        for index in 0..300 { fs::write(books.join(format!("책 {index}.pdf")), []).unwrap(); }
        let mut lib = Library::local(vec![books.clone()]).unwrap();
        let mut change = ListChange::new("local:1".into());
        change.name = Some("전체".into());
        change.entries = (0..lib.books.len()).map(Entry::Book).collect();
        save(change, &mut lib, &root);
        fs::write(books.join("00.txt"), "new").unwrap();
        let mut lib = Library::local(vec![books.clone()]).unwrap();
        apply(&mut lib, &root).unwrap();
        assert_eq!(lib.collections[0].files.len(), 302);
        assert!(!lib.collections[0].files.contains(&lib.lookup(&books.join("00.txt")).unwrap()));
        assert!(write(&root, 1, |tx| {
            tx.execute("DELETE FROM collections", [])?;
            anyhow::bail!("interrupted")
        }).is_err());
        apply(&mut lib, &root).unwrap();
        assert_eq!(lib.catalog_revision, 1);
        assert_eq!(lib.collections[0].files.len(), 302);
    }
}

//! Move previews must not hold up a cross-volume copy or take a catalog lock.
//! Capture only references on the UI thread. Prefer the same books as the shelf.
use super::{Desk, Plan, art, engine::Version, shared, work::Progress};
use std::{collections::VecDeque, path::{Path, PathBuf}};

const LIMIT: usize = 8;

struct Book {
    path: PathBuf,
    image: Option<art::Picture>,
    cached: Option<PathBuf>,
    local: bool,
}

pub(super) struct Source {
    from: PathBuf,
    to: PathBuf,
    version: Version,
    books: Vec<Book>,
    local: bool,
}

impl Desk {
    pub(super) fn move_previews(&self, plan: &Plan) -> Vec<Source> {
        let lib = &self.lib;
        let local = |id| !lib.snapshot.as_ref().and_then(|s| s.network_folders.get(id)).copied().unwrap_or(false);
        let sample = |id| Some(Book {
            path: lib.path(id)?,
            image: self.picture_for(id),
            cached: lib.snapshot.as_ref().and_then(|s| s.cover(id)),
            local: local(lib.books[id].folder),
        });
        let mut sources = Vec::new();
        for (index, row) in plan.rows.iter().enumerate() {
            if plan.preserved.binary_search(&index).is_ok() { continue; }
            let path = &row.from;
            let (books, local) = if row.version.folder {
                if let Some(id) = lib.directory(path) {
                    let books = lib.folders[id].sample.iter().copied().filter_map(sample).take(LIMIT).collect();
                    (books, local(id))
                } else { (Vec::new(), true) }
            } else if shared::scan::supported(path) {
                let book = lib.recent_file(path).and_then(sample).unwrap_or_else(|| Book {
                    path: path.clone(), image: None, cached: None, local: true,
                });
                (vec![book], true)
            } else { continue; };
            sources.push(Source { from: path.clone(), to: row.to.clone(), version: row.version.clone(), books, local });
            if sources.len() == LIMIT { break; }
        }
        sources
    }
}

// A directory opened from disk can be moved before its first shelf preview.
// Keep the walk bounded and never follow links or reparse points.
fn discover(root: &Path, active: &impl Fn() -> bool) -> Vec<Book> {
    let mut books = Vec::new();
    let mut queue = VecDeque::from([(root.to_owned(), 0)]);
    let mut left = 512;
    for _ in 0..32 {
        let Some((base, depth)) = queue.pop_front() else { break; };
        if !active() || left == 0 { break; }
        let Ok(entries) = std::fs::read_dir(base) else { continue; };
        let mut paths: Vec<_> = entries.take(left).flatten().map(|e| e.path()).collect();
        left -= paths.len();
        paths.sort();
        for path in paths {
            if !active() || books.len() == LIMIT { return books; }
            if path.file_name().is_none_or(|name| name.to_string_lossy().starts_with('.')) { continue; }
            let Ok(info) = Version::read(&path) else { continue; };
            if info.folder {
                if depth < 3 { queue.push_back((path, depth + 1)); }
            } else if shared::scan::supported(&path) {
                books.push(Book { path, image: None, cached: None, local: true });
            }
        }
    }
    books
}

impl Source {
    fn local_image(&self, book: &Path, active: &impl Fn() -> bool) -> Option<art::Picture> {
        let relative = if self.version.folder {
            Some(book.strip_prefix(&self.from).or_else(|_| book.strip_prefix(&self.to)).ok()?)
        } else { None };
        let load = |root: &Path| match relative {
            Some(path) => art::local_cover(&root.join(path)),
            None => art::local_cover(root),
        };
        let path = self.current_path()?;
        load(path).or_else(|| {
            // The rename may have landed between the identity check and open.
            if !active() || path != self.from { return None; }
            let next = self.current_path()?;
            (next != path).then(|| load(next)).flatten()
        })
    }

    fn current_path(&self) -> Option<&Path> {
        // The worker may have renamed the folder while this task was queued.
        // Don't open a pre-existing destination or a same-named replacement.
        [&self.from, &self.to].into_iter().find(|p| self.version.check(p).is_ok()).map(PathBuf::as_path)
    }
}

pub(super) fn publish(sources: Vec<Source>, progress: &Progress, alive: impl Fn() -> bool) {
    let active = || progress.previews_enabled() && alive();
    let mut count = 0;
    for mut source in sources {
        if !active() || count == LIMIT { return; }
        if source.books.is_empty() && source.local && source.version.folder
            && let Some(path) = source.current_path() {
            let mut books = discover(path, &active);
            if books.is_empty() && active() && path == source.from
                && let Some(next) = source.current_path() && next != path {
                books = discover(next, &active);
            }
            source.books = books;
        }
        for book in std::mem::take(&mut source.books) {
            if !active() || count == LIMIT { return; }
            let image = book.image.or_else(|| book.cached.as_deref().and_then(art::thumbnail)).or_else(|| {
                if !book.local || !active() { return None; }
                source.local_image(&book.path, &active)
            });
            if !active() { return; }
            progress.move_preview(&book.path, image);
            count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Source, Version, discover, LIMIT};
    use std::{fs, io::Write};

    #[test]
    fn unindexed_directory_and_single_file_keep_the_cover_across_a_rename() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let from = root.join("받은 폴더");
        let to = root.join("서재");
        let nested = from.join("시리즈");
        fs::create_dir_all(&nested)?;
        let book = nested.join("01.cbz");
        let mut zip = zip::ZipWriter::new(fs::File::create(&book)?);
        zip.start_file("01.png", zip::write::SimpleFileOptions::default())?;
        zip.write_all(include_bytes!("../../assets/app.png"))?;
        zip.finish()?;
        let folder = Source {
            version: Version::read(&from)?, books: Vec::new(), local: true, from: from.clone(), to: to.clone(),
        };
        let file = Source {
            version: Version::read(&book)?, books: Vec::new(), local: true, from: book.clone(), to: to.join("시리즈/01.cbz"),
        };
        assert!(discover(&from, &|| false).is_empty());
        let books = discover(&from, &|| true);
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].path, book);
        fs::rename(&from, &to)?;
        fs::create_dir_all(&nested)?;
        fs::write(&book, b"other book")?;
        for source in [folder, file] {
            assert_eq!(source.current_path(), Some(source.to.as_path()));
            let image = source.local_image(&book, &|| true).expect("moved first page");
            assert_eq!(image.size(0).width.0, 500);
        }
        Ok(())
    }

    #[test]
    fn directory_previews_skip_hidden_linked_and_deep_files_and_stop_at_the_limit() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        fs::create_dir_all(root.join("a/b/c/d"))?;
        fs::write(root.join("a/b/c/d/deep.cbz"), [])?;
        fs::write(root.join(".hidden.cbz"), [])?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join(".hidden.cbz"), root.join("link.cbz"))?;
        assert!(discover(&root, &|| true).is_empty());
        for i in 0..20 { fs::write(root.join(format!("{i:02}.cbz")), [])?; }
        let books = discover(&root, &|| true);
        assert_eq!(books.len(), LIMIT);
        assert!(books[0].path.ends_with("00.cbz"));
        Ok(())
    }
}

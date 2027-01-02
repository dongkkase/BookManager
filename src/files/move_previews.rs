//! Move previews must not hold up a cross-volume copy or take a catalog lock.
//! Capture only references on the UI thread. Prefer the same books as the shelf.
use super::{Desk, Plan, art, engine::Version, shared, work::Progress};
use std::{collections::{HashSet, VecDeque}, path::{Path, PathBuf}};

// A missing cover or another copy of the same jacket does not fill a slot.
// Bound both the candidate reads and the smaller number of retained textures.
const CANDIDATES: usize = Progress::MOVE_COVERS * 2;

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
    books: VecDeque<Book>,
    discover_more: bool,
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
            let (books, discover_more) = if row.version.folder {
                if let Some(id) = lib.directory(path) {
                    let folder = &lib.folders[id];
                    let mut seen = HashSet::new();
                    let books = folder.sample.iter().chain(lib.visible_files(id).iter().take(CANDIDATES))
                        .copied().filter(|book| seen.insert(*book)).filter_map(sample).take(CANDIDATES).collect::<VecDeque<_>>();
                    let partial = folder.transient || books.is_empty() || books.len() < folder.count;
                    (books, partial && local(id))
                } else { (VecDeque::new(), true) }
            } else if shared::scan::supported(path) {
                let book = lib.recent_file(path).and_then(sample).unwrap_or_else(|| Book {
                    path: path.clone(), image: None, cached: None, local: true,
                });
                (VecDeque::from([book]), false)
            } else { continue; };
            sources.push(Source { from: path.clone(), to: row.to.clone(), version: row.version.clone(), books, discover_more });
            if sources.len() == CANDIDATES { break; }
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
            if !active() || books.len() == CANDIDATES { return books; }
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

pub(super) fn publish(sources: Vec<Source>, progress: &Progress, alive: impl Fn() -> bool) -> usize {
    let active = || progress.previews_enabled() && alive();
    let mut count = 0;
    let mut sources = VecDeque::from(sources);
    let mut sampled = HashSet::new();
    // Mix the selected folders so one long series cannot occupy every slot.
    for _ in 0..CANDIDATES {
        if !active() || count == Progress::MOVE_COVERS { break; }
        let Some(mut source) = sources.pop_front() else { break; };
        if source.books.is_empty() && source.discover_more {
            // Shelf samples can be only a few copies of the same cover, even
            // when more volumes exist in subfolders. Top up at most once.
            source.discover_more = false;
            let Some(path) = source.current_path() else { continue; };
            let mut books = discover(path, &active);
            if books.is_empty() && active() && path == source.from
                && let Some(next) = source.current_path() && next != path {
                books = discover(next, &active);
            }
            source.books = books.into_iter().filter(|book| {
                let original = book.path.strip_prefix(&source.to).ok().map(|p| source.from.join(p));
                !sampled.contains(original.as_ref().unwrap_or(&book.path))
            }).collect();
        }
        let Some(book) = source.books.pop_front() else { continue; };
        if !active() { break; }
        let image = book.image.or_else(|| book.cached.as_deref().and_then(art::thumbnail)).or_else(|| {
            if !book.local || !active() { return None; }
            source.local_image(&book.path, &active)
        });
        if !active() { break; }
        if progress.move_preview(&book.path, image) { count += 1; }
        if source.discover_more { sampled.insert(book.path); }
        if source.discover_more || !source.books.is_empty() { sources.push_back(source); }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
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
            version: Version::read(&from)?, books: VecDeque::new(), discover_more: true, from: from.clone(), to: to.clone(),
        };
        let file = Source {
            version: Version::read(&book)?, books: VecDeque::new(), discover_more: false, from: book.clone(), to: to.join("시리즈/01.cbz"),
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
    fn a_partial_shelf_sample_gets_other_jackets_from_the_moved_folder() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let from = root.join("incoming");
        let to = root.join("shelf");
        fs::create_dir_all(from.join("series"))?;
        let cached = art::texture(image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 255])));
        let mut books = VecDeque::new();
        for name in ["01.cbz", "02.cbz", "series/03.cbz"] {
            let path = from.join(name);
            if name.starts_with("series") {
                let mut zip = zip::ZipWriter::new(fs::File::create(&path)?);
                zip.start_file("01.png", zip::write::SimpleFileOptions::default())?;
                zip.write_all(include_bytes!("../../assets/app.png"))?;
                zip.finish()?;
            } else {
                fs::write(&path, b"cached only")?;
                books.push_back(Book { path, image: Some(cached.clone()), cached: None, local: true });
            }
        }
        let version = Version::read(&from)?;
        fs::rename(&from, &to)?;
        let source = Source { from, to, version, books, discover_more: true };
        let progress = Progress::for_window(false);
        progress.library_move("shelf".into(), 1);
        assert_eq!(publish(vec![source], &progress, || true), 2);
        Ok(())
    }

    #[test]
    fn repeated_and_missing_jackets_leave_room_for_later_volumes() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let sample = |n: usize| Book {
            path: dir.path().join(format!("{n:03}.cbz")),
            image: (n >= 10).then(|| {
                let shade = n.saturating_sub(20) as u8;
                art::texture(image::RgbaImage::from_pixel(4, 4, image::Rgba([shade, 0, 0, 255])))
            }),
            cached: None,
            local: false,
        };
        let source = || -> anyhow::Result<Source> {
            Ok(Source {
                from: dir.path().to_owned(), to: dir.path().join("moved"),
                version: Version::read(dir.path())?, discover_more: false,
                books: (0..CANDIDATES + 10).map(sample).collect(),
            })
        };
        let progress = Progress::for_window(false);
        progress.library_move("시리즈".into(), 1);
        assert_eq!(publish(vec![source()?], &progress, || false), 0);
        let mut short = source()?;
        short.books.truncate(22);
        assert_eq!(publish(vec![short], &progress, || true), 2);
        let fresh = Progress::for_window(false);
        fresh.library_move("시리즈".into(), 1);
        assert_eq!(publish(vec![source()?], &fresh, || true), Progress::MOVE_COVERS);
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
        for i in 0..CANDIDATES + 5 { fs::write(root.join(format!("{i:02}.cbz")), [])?; }
        let books = discover(&root, &|| true);
        assert_eq!(books.len(), CANDIDATES);
        assert!(books[0].path.ends_with("00.cbz"));
        Ok(())
    }
}

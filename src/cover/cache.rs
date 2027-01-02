//! Bound the bitmap cache and discard work that no longer belongs to the visible list.
use super::*;
use crate::import::{Identity,identity};
use std::path::Path;
use crate::publication::info::ShelfCaption;

pub(super) const CAPACITY: usize = 160;
// Keep the previous decoded cache budget even with taller, sharper artwork.
const PIXEL_BUDGET: usize = 128 * 1024 * 1024 / 4;
// A visible folder can skip several unreadable files before finding its
// covers. Their stamps must not evict the bitmaps or each other every frame.
const MISS_CAPACITY: usize = CAPACITY * crate::library::COVER_CANDIDATES;
#[derive(Clone,PartialEq,Eq,Default)]
struct Stamp {
    saved:Option<Identity>,
    book:Option<Identity>,
    prefer_book:bool,
    epub_page: bool,
    caption: Option<std::sync::Arc<ShelfCaption>>,
}

#[derive(Default)]
pub struct Cache {
    requested:HashSet<usize>,
    misses:HashSet<usize>,
    stamps:HashMap<usize,Stamp>,
    order:VecDeque<usize>,
    missing_order: VecDeque<usize>,
    checking:bool,
    follow:Option<usize>,
    previous:HashMap<PathBuf,Stamp>,
}

impl Cache {
    pub(crate) fn shelf_caption(&self, id: usize) -> Option<&ShelfCaption> {
        self.stamps.get(&id)?.caption.as_deref()
    }

    pub(crate) fn rendered_page(&self, id: usize) -> bool {
        self.stamps.get(&id).is_some_and(|stamp| stamp.epub_page)
    }

    pub fn begin(&mut self) {self.requested.clear();self.misses.clear();}

    pub(crate) fn reset(&mut self,old:&Library,same:bool) {
        let mut next=Self::default();
        if same {
            for (id,stamp) in self.stamps.drain() {
                if let Some(path)=old.path(id) {next.previous.insert(path,stamp);}
            }
        }
        *self=next;
    }

    fn trim(&mut self, pixels: impl Fn(usize) -> usize) -> Vec<usize> {
        let mut total: usize = self.order.iter().map(|&id| pixels(id)).sum();
        let mut stale = Vec::new();
        if total <= PIXEL_BUDGET { return stale; }
        self.order.retain(|&id| {
            if total <= PIXEL_BUDGET || self.requested.contains(&id) { return true; }
            total = total.saturating_sub(pixels(id));
            self.stamps.remove(&id);
            stale.push(id);
            false
        });
        stale
    }

    fn keep(&mut self, id: usize, stamp: Stamp, has_picture: bool) -> Option<usize> {
        if self.stamps.insert(id, stamp).is_some() {
            self.order.retain(|&i| i != id);
            self.missing_order.retain(|&i| i != id);
        }
        let (order, limit) = if has_picture {
            (&mut self.order, CAPACITY)
        } else {
            (&mut self.missing_order, MISS_CAPACITY)
        };
        order.push_back(id);
        if order.len() <= limit { return None; }
        let slot = order.iter().position(|i| !self.requested.contains(i) && !self.misses.contains(i)).unwrap_or(0);
        let stale = order.remove(slot)?;
        self.stamps.remove(&stale);
        Some(stale)
    }
}

#[derive(PartialEq,Eq)]
struct Source {
    saved:Option<PathBuf>,
    file:Option<PathBuf>,
    overridden:bool,
    size:u64,
    mtime:i64,
}

pub(super) fn native_candidate(lib:&Library,id:usize)->bool {
    let book=&lib.books[id];
    art::native_cover_format(&book.format)
        && !lib.snapshot.as_ref().and_then(|s|s.network_folders.get(book.folder)).copied().unwrap_or(false)
}

// Reading a thumbnail must never replace a saved title or a manual edit.
// macOS can return a decomposed filename for a composed catalog title.
fn filename_title(file: &Path, title: &str) -> bool {
    use unicode_normalization::UnicodeNormalization;
    file.file_stem().and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.nfc().eq(title.chars()))
}

impl Source {
    fn new(lib:&Library,id:usize)->Self {
        let b=&lib.books[id];
        let saved=lib.snapshot.as_ref().and_then(|s|s.cover(id));
        let file=if native_candidate(lib,id) {lib.path(id)} else {None};
        Self {saved,file,overridden:lib.overridden_covers.contains(&id),size:b.size,mtime:b.modified_ms / 1000}
    }

    fn stamp(&self)->Stamp {
        Stamp {
            saved:self.saved.as_ref().and_then(|p|identity(p).ok().flatten()),
            book:self.file.as_ref().and_then(|p|identity(p).ok().flatten()),
            prefer_book:false,
            epub_page: false,
            caption: None,
        }
    }

    fn large(&self, stamp: &Stamp) -> bool {
        stamp.book.as_ref().is_some_and(|book| book.size > leaf::preview_bytes::SMALL)
            && self.file.as_ref().and_then(|f| f.extension()).and_then(|v| v.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf") || ext.eq_ignore_ascii_case("epub"))
    }

    #[cfg(test)]
    fn load(&self, previous: Option<Stamp>) -> Option<(Stamp, Option<Picture>)> {
        self.load_with(previous, art::CoverUse::Shelf)
    }

    fn load_with(&self, previous: Option<Stamp>, usage: art::CoverUse) -> Option<(Stamp, Option<Picture>)> {
        self.load_checked(self.stamp(), previous, usage)
    }

    fn load_checked(&self, mut before: Stamp, mut previous: Option<Stamp>, usage: art::CoverUse) -> Option<(Stamp, Option<Picture>)> {
        for _ in 0..2 {
            // A replaced source can have the same path, length and modification
            // time. Keep using the book until its saved thumbnail also changes.
            before.prefer_book=!self.overridden && before.book.as_ref().is_some_and(|entry|
                (self.size>0 && entry.size!=self.size) || (self.mtime>0 && entry.modified_seconds()!=self.mtime)
                || previous.as_ref().is_some_and(|old|old.saved==before.saved && (old.prefer_book || (old.book.is_some() && old.book!=before.book))));
            let cached=||self.saved.as_deref().and_then(art::thumbnail);
            let native = || {
                let preview = art::cover_preview(self.file.as_deref()?, usage);
                before.epub_page = preview.epub_page;
                before.caption = preview.caption;
                preview.picture
            };
            let image = if before.prefer_book { None } else { cached() }.or_else(native);
            let after = self.stamp();
            if after.saved == before.saved && after.book == before.book { return Some((before, image)); }
            previous = Some(before);
            before = after;
        }
        None
    }

    fn unchanged(&self,stamp:&Stamp)->bool {
        let now=self.stamp();
        now.saved==stamp.saved && now.book==stamp.book
    }
}

impl Desk {
    pub fn loaded_covers(&self,entry:Entry) -> Vec<usize> {
        entry.cover_candidates(&self.lib).into_iter().filter(|&id|self.has_picture(id)).take(3).collect()
    }

    pub fn request_entry_covers(&mut self,entry:Entry,w:&mut Window,cx:&mut Context<Self>) {
        if let Entry::Author(id)=entry {self.request_author(id,w,cx);return;}
        if !self.lib.local {return;}
        if let Some(id) = entry.book(&self.lib) {
            self.request_cover(id,w,cx);
            return;
        }
        if let Entry::Folder(id) = entry { self.show_folder_card(id, w, cx); }
        let mut remaining = 3;
        for id in entry.cover_candidates(&self.lib) {
            if self.pictures.get(&id).is_some_and(Option::is_none) {
                self.cover_cache.misses.insert(id);
                continue;
            }
            if !self.cover_candidate(id) {continue;}
            self.request_cover(id,w,cx);
            remaining -= 1;
            if remaining == 0 {break;}
        }
    }

    fn previous_cover(&self, id: usize, source: &Source) -> Option<Stamp> {
        self.cover_cache.stamps.get(&id).cloned().or_else(|| {
            source.file.as_ref().and_then(|path| self.cover_cache.previous.get(path).cloned())
        })
    }

    // Use the same cache validation and override priority as the shelf.
    // Either side of a move can be outside the index.
    pub(crate) fn comparison_cover(&self, path: &Path) -> impl FnOnce() -> art::CoverPreview + Send + 'static {
        let indexed = self.lib.lookup(path).map(|id| {
            let source = Source::new(&self.lib, id);
            let previous = self.previous_cover(id, &source);
            (source, previous)
        });
        let path = path.to_owned();
        move || match indexed {
            Some((source, previous)) => source.load_with(previous, art::CoverUse::Catalog)
                .map(|(stamp, picture)| art::CoverPreview {
                    picture, caption: stamp.caption, epub_page: stamp.epub_page,
                }).unwrap_or_default(),
            None => art::cover_preview(&path, art::CoverUse::Catalog),
        }
    }

    pub fn request_cover(&mut self,id:usize,window:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local {return;}
        let concurrency=if self.lib.snapshot.is_some() {10} else {3};
        if self.cover_cache.requested.len() >= CAPACITY
            || self.cover_cache.requested.len() + self.cover_cache.misses.len() >= MISS_CAPACITY
            || !self.cover_cache.requested.insert(id)
            || self.loads.len()>=concurrency || self.loads.contains(&id) || self.pictures.contains_key(&id) {
            return;
        }
        let source=Source::new(&self.lib,id);
        if source.saved.is_none() && source.file.is_none() {return;}
        let previous = self.previous_cover(id, &source);
        self.loads.insert(id);
        let generation=self.generation;
        // A browsed file can be visible before it belongs to the catalog.
        // Use the same opening-page fallback as the directly opened folder.
        let catalog_document = self.lib.snapshot.is_some() && id < self.lib.registered().len()
            && matches!(self.lib.books[id].format.as_ref(), "EPUB" | "PDF");
        let task=cx.background_spawn(async move {
            // The index has no size for new files and can be out of date
            // after a copy. Reuse the worker's stat before making a private copy.
            static LARGE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
            let before = source.stamp();
            let _slot = if source.large(&before) { LARGE.acquire().await.ok() } else { None };
            let usage = if catalog_document { art::CoverUse::Catalog } else { art::CoverUse::Shelf };
            let result = source.load_checked(before, previous, usage);
            (source,result)
        });
        cx.spawn_in(window,async move |view,cx|{
            let (source,result)=task.await;
            let _=view.update_in(cx,|s,w,cx|{
                if s.generation!=generation {return;}
                s.loads.remove(&id);
                if let Some((mut stamp,image))=result && s.cover_cache.requested.contains(&id)
                    && source==Source::new(&s.lib,id) {
                    if let Some(book) = &stamp.book {
                        s.browser.measured_file(&mut s.lib, id, book.size, s.visible.clone());
                    }
                    if stamp.caption.is_some() && (s.lib.snapshot.as_ref().is_some_and(|db| db.document_overrides.contains(&id))
                        || !source.file.as_deref().is_some_and(|file| filename_title(file, &s.lib.books[id].title))) {
                        stamp.caption = None;
                    }
                    if let Some(path)=source.file {s.cover_cache.previous.remove(&path);}
                    let has_picture = image.is_some();
                    if has_picture { s.shelf_effects.cover_loaded(id); }
                    s.pictures.insert(id,image);
                    if let Some(old)=s.cover_cache.keep(id,stamp,has_picture)
                        && let Some(Some(image))=s.pictures.remove(&old) {cx.drop_image(image,Some(w));}
                    if has_picture {
                        let stale = s.cover_cache.trim(|id| s.pictures.get(&id).and_then(Option::as_ref)
                            .map_or(0, |im| {
                                let (w, h) = raster::dimensions(im);
                                (w * h) as usize
                            }));
                        for id in stale {
                            if let Some(Some(image)) = s.pictures.remove(&id) { cx.drop_image(image, Some(w)); }
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn checking_cover_stamps(&self) -> bool { self.cover_cache.checking }

    pub(crate) fn refresh_book_covers(&mut self, books: &[usize], w: &mut Window, cx: &mut Context<Self>) {
        for id in books {
            // Keep the stamp so replacement at the same path can invalidate a stale thumbnail.
            if let Some(Some(image)) = self.pictures.remove(id) { cx.drop_image(image, Some(w)); }
        }
        cx.notify();
    }

    pub fn recheck_covers(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || !w.is_window_active() || self.menu!=Menu::None {return;}
        self.check_cover_stamps(None,w,cx);
    }

    pub(crate) fn check_cover_stamps(&mut self,folder:Option<usize>,w:&mut Window,cx:&mut Context<Self>) {
        self.inspect_cover_stamps(folder, false, w, cx);
    }

    pub(crate) fn retry_unfinished_covers(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // Filling a file that was opened while still copying does not change
        // its parent's timestamp. Retry a missing preview only if its source changed.
        self.inspect_cover_stamps(None, true, w, cx);
    }

    fn inspect_cover_stamps(&mut self, folder: Option<usize>, missing_only: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.cover_cache.checking {
            if folder.is_some() {self.cover_cache.follow=folder;}
            return;
        }
        let batch=self.cover_cache.stamps.iter().filter_map(|(&i,stamp)|{
            let picture = self.pictures.get(&i)?;
            if missing_only && picture.is_some() { return None; }
            let visible=folder.map_or_else(||self.cover_cache.requested.contains(&i) || self.cover_cache.misses.contains(&i),|dir|self.lib.books[i].folder==dir);
            if !visible { return None; }
            let source = Source::new(&self.lib, i);
            if missing_only && source.file.is_none() { return None; }
            Some((i, source, stamp.clone()))
        }).collect::<Vec<_>>();
        if batch.is_empty() {return;}
        let generation=self.generation;
        self.cover_cache.checking=true;
        let task=cx.background_spawn(async move {
            batch.into_iter().filter_map(|(i,source,old)|(!source.unchanged(&old)).then_some((i,old))).collect::<Vec<_>>()
        });
        cx.spawn_in(w,async move |desk,cx|{
            let changed=task.await;
            let _=desk.update_in(cx,|s,w,cx|{
                if s.generation!=generation {return;}
                s.cover_cache.checking=false;
                if s.menu==Menu::Cover {return;}
                for (i,stamp) in changed {
                    if s.cover_cache.stamps.get(&i)!=Some(&stamp) {continue;}
                    // Keep the old stamp until the replacement has been checked.
                    if let Some(Some(im))=s.pictures.remove(&i) {cx.drop_image(im,Some(w));}
                    cx.notify();
                }
                if let Some(id)=s.cover_cache.follow.take() {s.check_cover_stamps(Some(id),w,cx);}
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache,Stamp,Source,CAPACITY,MISS_CAPACITY,PIXEL_BUDGET};

    #[test]
    fn large_covers_evict_only_offscreen_pixels_in_oldest_first_order() {
        let mut cache = Cache::default();
        for id in 0..6 { cache.keep(id, Stamp::default(), true); }
        cache.requested.extend([0, 2]);
        let removed = cache.trim(|_| PIXEL_BUDGET / 4);
        assert_eq!(removed, [1, 3]);
        assert!(cache.order.iter().copied().eq([0, 2, 4, 5]));
        assert_eq!(cache.stamps.len(), 4);
        cache.requested.extend([4, 5]);
        assert!(cache.trim(|_| PIXEL_BUDGET / 2).is_empty());
    }
    use std::fs;

    #[test]
    fn evicts_an_inactive_entry_and_detects_replacement_even_at_the_same_path() {
        let mut cache=Cache::default();
        for i in 0..CAPACITY {cache.keep(i,Stamp::default(),true);}
        cache.requested.insert(0);
        assert_eq!(cache.keep(CAPACITY,Stamp::default(),true),Some(1));
        assert!(cache.stamps.contains_key(&0));
        for _ in 0..10 {assert_eq!(cache.keep(0,Stamp::default(),true),None);}
        assert_eq!(cache.order.len(),CAPACITY);
        let dir=tempfile::tempdir().unwrap();
        let file=dir.path().join("a.cbz");
        fs::write(&file,b"example").unwrap();
        let source=Source{saved:None,file:Some(file.clone()),overridden:false,size:7,mtime:0};
        let first=source.stamp();
        fs::write(&file,b"new example").unwrap();
        assert!(source.stamp()!=first);
        assert!(source.load(None).unwrap().1.is_none());
    }

    #[test]
    fn private_copy_limit_uses_the_measured_size_even_before_indexing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        let file = fs::File::create(&path).unwrap();
        let mut source = Source {
            saved: None, file: Some(path), overridden: false, size: 0, mtime: 0,
        };
        assert!(!source.large(&source.stamp()));
        file.set_len(leaf::preview_bytes::SMALL + 1).unwrap();
        let stamp = source.stamp();
        assert!(source.large(&stamp));
        source.file = Some("page.PDF".into());
        assert!(source.large(&stamp));
        source.file = Some("book.cbz".into());
        assert!(!source.large(&stamp));
    }

    #[test]
    fn missed_candidates_stay_bounded_without_displacing_visible_folder_covers() {
        let mut cache = Cache::default();
        for id in 0..CAPACITY {
            assert_eq!(cache.keep(id, Stamp::default(), true), None);
        }
        for id in CAPACITY..CAPACITY + MISS_CAPACITY {
            assert_eq!(cache.keep(id, Stamp::default(), false), None);
        }
        cache.misses.insert(CAPACITY);
        assert_eq!(cache.keep(CAPACITY + MISS_CAPACITY, Stamp::default(), false), Some(CAPACITY + 1));
        assert_eq!(cache.order.len(), CAPACITY);
        assert_eq!(cache.missing_order.len(), MISS_CAPACITY);
        cache.begin();
        cache.requested.insert(0);
        assert_eq!(cache.keep(CAPACITY, Stamp::default(), true), Some(1));
        assert!(!cache.missing_order.contains(&CAPACITY));
        assert_eq!(cache.keep(CAPACITY, Stamp::default(), false), None);
        assert!(!cache.order.contains(&CAPACITY));
        assert_eq!(cache.stamps.len(), CAPACITY + MISS_CAPACITY - 1);
    }

    #[test]
    fn network_previews_never_probe_the_book_even_if_the_cached_cover_is_missing() {
        use crate::library::{Book, Folder, Library};
        let dir=tempfile::tempdir().unwrap();
        let file=dir.path().join("audio.mp3");
        fs::write(&file,b"test").unwrap();
        let mut lib=Library::empty();
        lib.folders.push(Folder{path:dir.path().into(),..Default::default()});
        lib.books.push(Book{file:Some("audio.mp3".into()),format:"MP3".into(),..Default::default()});
        let mut snapshot=crate::snapshot::Snapshot::default();
        snapshot.network_folders=vec![true];
        lib.snapshot=Some(snapshot);
        let mut source=Source::new(&lib,0);
        assert!(source.file.is_none() && source.saved.is_none());
        assert_eq!(lib.path(0),Some(file.clone()));
        let cached=dir.path().join("thumb.png");
        source.saved=Some(cached.clone());
        let (first,image)=source.load(None).unwrap();
        assert!(image.is_none() && first.book.is_none());
        image::RgbaImage::new(20,30).save(&cached).unwrap();
        assert!(!source.unchanged(&first));
        let (updated,image)=source.load(Some(first)).unwrap();
        assert!(image.is_some() && updated.book.is_none());
        lib.snapshot.as_mut().unwrap().network_folders[0]=false;
        assert_eq!(Source::new(&lib,0).file.as_ref(),Some(&file));
        lib.snapshot=None;
        assert_eq!(Source::new(&lib,0).file,Some(file));
    }

    #[test]
    fn pdf_without_an_embedded_image_keeps_the_catalog_placeholder_and_a_readable_opening_page() {
        use crate::art::CoverUse;
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/books/01 Coast.pdf");
        let source = Source { saved: None, file: Some(file), overridden: false, size: 0, mtime: 0 };
        let (stamp, picture) = source.load_with(None, CoverUse::Catalog).unwrap();
        let caption = stamp.caption.unwrap();
        assert_eq!(caption.title, "01 Coast");
        assert_eq!(caption.pages, Some(7));
        assert!(source.load_with(None, CoverUse::Poster).unwrap().1.is_none());
        assert!(picture.is_none());
        assert!(source.load(None).unwrap().1.is_some());
    }

    #[test]
    fn linked_epub_reads_the_caption_even_when_there_is_no_cover_item() {
        use crate::art::CoverUse;
        use unicode_normalization::UnicodeNormalization;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("02 바다를 걷는 시간.epub".nfd().collect::<String>());
        let bytes = include_bytes!("../../examples/books/02 바다를 걷는 시간.epub");
        fs::write(&file, bytes).unwrap();
        assert!(super::filename_title(&file, "02 바다를 걷는 시간"));
        assert!(!super::filename_title(&file, "사용자가 편집한 제목"));
        let source = Source { saved: None, file: Some(file), overridden: false, size: bytes.len() as u64, mtime: 0 };
        let (stamp, picture) = source.load_with(None, CoverUse::Catalog).unwrap();
        assert!(picture.is_none() && !stamp.epub_page);
        assert!(source.load_with(None, CoverUse::Poster).unwrap().1.is_none());
        let info = stamp.caption.unwrap();
        assert_eq!(info.title, "바다를 걷는 시간");
        assert_eq!(info.writer, "북매니저");
        assert_eq!(info.series_or("02 바다를 걷는 시간"), "02 바다를 걷는 시간");
    }

    #[test]
    fn conflict_previews_prefer_valid_covers_and_leave_an_unillustrated_epub_empty() {
        let dir = tempfile::tempdir().unwrap();
        let saved = dir.path().join("cover.png");
        let file = dir.path().join("story.epub");
        let bytes = include_bytes!("../../examples/books/02 바다를 걷는 시간.epub");
        fs::write(&file, bytes).unwrap();
        let mut source = Source {
            saved: Some(saved.clone()), file: Some(file), overridden: false, size: bytes.len() as u64, mtime: 0,
        };
        let has_cover = |source: &Source| source.load_with(None, crate::art::CoverUse::Catalog).unwrap().1.is_some();
        assert!(!has_cover(&source));
        let (stamp, image) = source.load(None).unwrap();
        assert!(stamp.epub_page && image.is_some());
        image::RgbaImage::new(24, 32).save(&saved).unwrap();
        assert!(has_cover(&source));
        assert!(!source.load(None).unwrap().0.epub_page);
        source.size += 1;
        assert!(!has_cover(&source));
        source.overridden = true;
        assert!(has_cover(&source));
    }

    #[test]
    fn same_size_replacement_does_not_revive_the_old_thumbnail_or_override_a_manual_choice() {
        let dir=tempfile::tempdir().unwrap();
        let saved=dir.path().join("cover.png");
        image::RgbaImage::new(16,16).save(&saved).unwrap();
        let file=dir.path().join("a.pdf");
        fs::write(&file,b"first").unwrap();
        let mut source=Source{saved:Some(saved.clone()),file:Some(file.clone()),overridden:false,size:5,mtime:0};
        let (first,preview)=source.load(None).unwrap();
        assert!(preview.is_some());
        let temp=dir.path().join("other.pdf");
        fs::write(&temp,b"other").unwrap();
        let modified=fs::metadata(&file).unwrap().modified().unwrap();
        fs::OpenOptions::new().write(true).open(&temp).unwrap().set_modified(modified).unwrap();
        fs::rename(temp,&file).unwrap();
        assert!(!source.unchanged(&first));
        let (updated,preview)=source.load(Some(first.clone())).unwrap();
        assert!(updated.prefer_book && preview.is_none());
        assert!(source.load(Some(updated.clone())).unwrap().1.is_none());
        source.overridden=true;
        assert!(source.load(Some(first)).unwrap().1.is_some());
        source.overridden=false;
        image::RgbaImage::new(19,25).save(&saved).unwrap();
        assert!(source.load(Some(updated)).unwrap().1.is_some());
    }
}

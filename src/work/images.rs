//! Bounded extraction of internal images. Recheck the book before opening
//! and after decoding a page of thumbnails. One bad image affects one cell.
use super::*;
use crate::{import::Identity,publication::{artwork::{self,Candidate},metadata::Media,replace::check}};
use anyhow::{Result,Context as _,ensure};
use image::GenericImageView;

mod artwork_frame;
pub(crate) mod menu;
pub(super) use self::artwork_frame::Artwork;
pub(super) mod web;
pub(super) const PAGE: usize = 40;

// Both editors use the same supported images and EPUB cover precedence.
// Rendering the first page belongs to the reader and library thumbnails.
#[derive(Clone)]
pub(super) struct EpubImage {
    pub index: usize,
    pub name: String,
    pub current: bool,
}

impl EpubImage {
    pub fn caption(&self) -> String {
        let file = self.name.rsplit('/').next().unwrap_or_default();
        if self.current { format!("{file} ({})", interface::tr("현재 표지")) } else { file.to_owned() }
    }
}

#[derive(Clone,PartialEq)]
pub(super) struct Book {
    pub path:PathBuf,
    pub version:Identity,
}

impl Book {
    pub fn new(source:&Source)->Self {Self{path:source.path.clone(),version:source.stamp.clone()}}
    pub fn check(&self)->Result<()> {check(&self.path,&self.version)}

    pub fn embedded(&self)->Result<Option<Candidate>> {
        self.check()?;
        let path=&self.path;
        let mut data=None;
        match Media::of(path) {
            Media::Audio=>{data=artwork::embedded_audio(path).ok();}
            Media::Book => {
                let images = self.epub_images(&Progress::default())?;
                return images.iter().find(|image| image.current)
                    .map(|image| self.image(image.index, &image.name)).transpose();
            }
            Media::Comic => {
                let mut archive = container::Archive::open(path, &Progress::default())?;
                if let Some(page) = comic_entries(&archive).into_iter().find(|page| page.current) {
                    let bytes = archive.read(page.index, artwork::LIMIT)?;
                    self.check()?;
                    return candidate(&page.name, &bytes).map(Some);
                }
            }
            _=>()
        }
        self.check()?;
        data.as_deref().map(Candidate::new).transpose()
    }

    pub fn epub_images(&self, job: &Progress) -> Result<Vec<EpubImage>> {
        self.check()?;
        let archive = container::Archive::open(&self.path, job)?;
        let images = self.epub_entries(&archive);
        self.check()?;
        Ok(images)
    }

    fn epub_entries(&self, archive: &container::Archive) -> Vec<EpubImage> {
        let mut images = archive.entries.iter().enumerate()
            .filter(|(_, entry)| !entry.directory && supported(&entry.name))
            .map(|(index, entry)| EpubImage { index, name: entry.name.clone(), current: false })
            .collect::<Vec<_>>();
        images.sort_by(|a,b| leaf::comic::natural(&a.name,&b.name));
        let declared = declared(&self.path);
        let cover = images.iter().position(|item| declared.as_ref() == Some(&item.name))
            .or_else(|| images.iter().position(|item| {
                let name = item.name.rsplit('/').next().unwrap_or_default();
                name.split(['-', '_']).any(|part| part.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("cover")))
            })).unwrap_or(0);
        if let Some(item) = images.get_mut(cover) { item.current = true; }
        images
    }

    pub fn image(&self,index:usize,expected:&str)->Result<Candidate> {
        self.load_image(index, expected, false)
    }

    pub fn epub_image(&self, entry: &EpubImage) -> Result<Candidate> {
        self.load_image(entry.index, &entry.name, true)
    }

    fn load_image(&self, index:usize, expected:&str, internal:bool)->Result<Candidate> {
        self.check()?;
        let mut archive=container::Archive::open(&self.path,&Progress::default())?;
        ensure!(archive.entries.get(index).is_some_and(|e|e.name==expected && !e.directory),"내부 이미지 순서가 바뀌었습니다.");
        let comic = Media::of(&self.path) == Media::Comic;
        ensure!(if comic { leaf::comic::page_name(expected) } else { supported(expected) }, "지원하지 않는 이미지 형식입니다.");
        let bytes = archive.read(index, artwork::LIMIT)?;
        self.check()?;
        if internal { Candidate::from_entry(&bytes, expected) } else { candidate(expected, &bytes) }
    }

    fn gallery_entries(&self, archive: &mut container::Archive, job: &Progress) -> Result<Vec<EpubImage>> {
        let images = if Media::of(&self.path) == Media::Book {
            self.epub_entries(archive)
        } else {
            let mut images = comic_entries(archive);
            // Only offer vector pages the self-contained SVG renderer can
            // open. Keep raster decoding limited to the requested page.
            images.retain(|page| {
                if intake::ext(Path::new(&page.name)) != "svg" { return true; }
                !job.stopped() && archive.read(page.index, 4 << 20).ok()
                    .is_some_and(|bytes| leaf::epub::svg_size(&bytes).is_some())
            });
            ensure!(!job.stopped(), "내부 이미지 불러오기를 중단했습니다.");
            images
        };
        Ok(images)
    }

    // The first gallery item and the book's declared cover can be different.
    // Decode just one full image when the user selects a file in the queue.
    pub fn first_image(&self, job: &Progress) -> Result<Option<(String, Candidate)>> {
        self.check()?;
        let mut archive = container::Archive::open(&self.path, job)?;
        let Some(entry) = self.gallery_entries(&mut archive, job)?.into_iter().next() else { return Ok(None); };
        if job.stopped() { return Ok(None); }
        let bytes = archive.read(entry.index, 16 << 20)?;
        let asset = candidate(&entry.name, &bytes)?;
        self.check()?;
        Ok(Some((entry.name, asset)))
    }

    pub fn slice(&self,at:usize,job:&Progress)->Result<Gallery> {
        self.check()?;
        let mut archive=container::Archive::open(&self.path,job)?;
        let images = self.gallery_entries(&mut archive, job)?;
        let total = images.len();
        let start = at.min(total.saturating_sub(1) / PAGE) * PAGE;
        let mut items = Vec::new();
        for EpubImage { index, name, current } in images.into_iter().skip(start).take(PAGE) {
            ensure!(!job.stopped(),"내부 이미지 불러오기를 중단했습니다.");
            let preview=archive.read(index,16 << 20).and_then(|data| decode_page(&name, &data)).ok().map(|img|{
                let (x,y)=img.dimensions();
                let cover = leaf::thumbnail::fit_cover(img, (204, 280));
                (Artwork::new(art::texture(cover.into_rgba8())), x, y)
            });
            items.push(Entry { index, current, name, preview });
        }
        self.check()?;
        Ok(Gallery{items,page:start/PAGE,total})
    }
}

fn comic_entries(archive: &container::Archive) -> Vec<EpubImage> {
    let mut pages = archive.entries.iter().enumerate()
        .filter(|(_, entry)| !entry.directory && leaf::comic::page_name(&entry.name))
        .map(|(index, entry)| (leaf::comic::order_key(&entry.name), index))
        .collect::<Vec<_>>();
    pages.sort_by(|a, b| leaf::comic::order(&a.0, &b.0));
    let selected = leaf::comic::cover_index(pages.iter().map(|v| v.0.as_str()));
    pages.into_iter().enumerate().map(|(page, (_, index))| EpubImage {
        index, name: archive.entries[index].name.clone(), current: page == selected,
    }).collect()
}

fn decode_page(name: &str, data: &[u8]) -> Result<image::DynamicImage> {
    if intake::ext(Path::new(name)) != "svg" { return bitmap::decode(data); }
    let size = leaf::epub::svg_size(data).context("SVG 이미지를 확인하세요.")?;
    let scale = (4096. / size.w.max(size.h)).min(1.);
    let (w, h) = ((size.w * scale).round().max(1.) as u32, (size.h * scale).round().max(1.) as u32);
    let rgba = leaf::epub::svg_pixels(data, w, h, false).context("SVG 이미지를 그릴 수 없습니다.")?;
    Ok(image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(w, h, rgba).context("SVG 이미지 크기를 확인하세요.")?))
}

fn candidate(name: &str, bytes: &[u8]) -> Result<Candidate> {
    if intake::ext(Path::new(name)) != "svg" { return Candidate::new(bytes); }
    Candidate::new(&artwork::encode(decode_page(name, bytes)?, image::ImageFormat::Png, 100)?)
}

pub(super) fn supported(s:&str)->bool {
    let ext = intake::ext(Path::new(s));
    !s.split(['\\','/']).any(|part| part.starts_with('.') || part.eq_ignore_ascii_case("__MACOSX"))
        && ext != "svg" && leaf::comic::image_extension(&ext)
}

fn declared(path:&Path)->Option<String> {
    leaf::epub::declared_cover(&mut zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?)
}

#[derive(Default)]
pub(super) struct Gallery {
    pub items:Vec<Entry>,
    pub page:usize,
    pub total:usize,
}

pub(super) struct Entry {
    pub index:usize,
    pub current:bool,
    pub name:String,
    pub preview:Option<(Artwork,u32,u32)>,
}

impl Gallery {
    pub fn release(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        for entry in self.items.drain(..) {
            if let Some((image, _, _)) = entry.preview { image.release(w, cx); }
        }
        self.total=0;
        self.page=0;
    }

    pub fn pages(&self)->usize {self.total.div_ceil(PAGE).max(1)}
}

pub(crate) enum Input {Bytes(Vec<u8>),Path(PathBuf),Address(String)}

impl Input {
    pub fn load(self)->Result<Candidate> {
        match self {
            Self::Bytes(data)=>Candidate::new(&data),
            Self::Path(p)=>Candidate::local(&p),
            Self::Address(url)=>Candidate::new(&web::bytes(&url)?),
        }
    }
}

pub(super) fn paste(cx:&App)->Result<Input> {
    let item=cx.read_from_clipboard().context("클립보드에 이미지가 없습니다.")?;
    for entry in item.entries() {
        match entry {
            ClipboardEntry::Image(img)=>{
                ensure!(img.bytes.len() as u64<=artwork::LIMIT,"이미지 크기는 32 MiB 이하만 지원합니다.");
                return Ok(Input::Bytes(img.bytes.clone()));
            }
            ClipboardEntry::ExternalPaths(paths) if paths.paths().len()==1=>{
                let path=&paths.paths()[0];
                ensure!(supported(&path.to_string_lossy()),"이미지 파일 한 개를 복사하세요.");
                return Ok(Input::Path(path.clone()));
            }
            _=>()
        }
    }
    anyhow::bail!("클립보드에서 이미지를 찾을 수 없습니다.")
}

fn cover_export_path(source: &Path, ext: &str) -> PathBuf {
    let stem = source.file_stem().and_then(|name| name.to_str()).unwrap_or_default().trim();
    let stem = if stem.is_empty() { "audiobook" } else { stem };
    source.with_file_name(format!("{stem}-cover.{ext}"))
}

impl Desk {
    pub(super) fn export_artwork(&self, source: &Path, asset: Candidate, audio: bool, w: &mut Window, cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<()>, &mut Context<Self>) + 'static) {
        if self.automated { return; }
        let ext = artwork::extension(asset.format());
        let suggested = cover_export_path(source, ext);
        let prompt = crate::popup::cover_file(audio, Some(suggested), w, cx);
        cx.spawn_in(w, async move |view, cx| {
            let result = match prompt.await {
                Ok(Some(chosen)) => cx.background_executor().spawn(async move {
                    crate::columns::export::write_report(&chosen, ext, &asset.bytes()?)
                }).await,
                Ok(None) => return,
                Err(error) => Err(error),
            };
            let _ = view.update(cx, |s, cx| done(s, result, cx));
        }).detach();
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn book(root: &Path, stem: &str, entries: &[&str]) -> Result<Book> {
        let path = root.join(stem);
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path)?);
        let mut add = |name: &str, data: &[u8]| -> Result<()> {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(data)?;
            Ok(())
        };
        add("META-INF/container.xml", br#"<container><rootfile full-path="book.opf"/></container>"#)?;
        add("book.opf", br#"<package><manifest><item href="chosen.png" properties="cover-image" id="front" media-type="image/png"/></manifest></package>"#)?;
        add("art/sea.svg", b"<svg/>")?;
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(3, 7).write_to(&mut png, image::ImageFormat::Png)?;
        for name in entries { add(name, png.get_ref())?; }
        zip.finish()?;
        let version = crate::import::identity(&path)?.unwrap();
        Ok(Book { path, version })
    }

    #[::core::prelude::v1::test]
    fn cover_export_keeps_the_source_folder_and_uses_the_image_extension() {
        assert_eq!(cover_export_path(Path::new("서재/봄. 01권.mp3"), "jpg"), Path::new("서재/봄. 01권-cover.jpg"));
        assert_eq!(cover_export_path(Path::new("선택/작품 2.epub"), "png"), Path::new("선택/작품 2-cover.png"));
        assert_eq!(cover_export_path(Path::new("  sample  .cbz"), "webp"), Path::new("sample-cover.webp"));
    }

    #[::core::prelude::v1::test]
    fn gallery_and_current_epub_preview_agree_on_usable_cover_and_order() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let job = Progress::default();
        let svg = book(temp.path(), "vector.epub", &[])?;
        assert!(svg.embedded()?.is_none());
        assert!(svg.slice(0, &job)?.items.is_empty());
        for (name, expected, entries) in [
            ("declared.epub", "chosen.png", &["01.png", "cover.png", "chosen.png"][..]),
            ("inferred.epub", "cover.png", &["art/10.png", "cover.png", "art/2.png"][..]),
            ("first.epub", "2.png", &["__MACOSX/cover.png", "10.png", "2.png"][..]),
        ] {
            let source = book(temp.path(), name, entries)?;
            let images = source.epub_images(&job)?;
            let page = source.slice(0, &job)?;
            assert_eq!(images.len(), page.total);
            assert_eq!(page.items.iter().filter(|item| item.current).count(), 1);
            assert_eq!(page.items.iter().find(|item| item.current).unwrap().name, expected);
            for (item, image) in page.items.iter().zip(images) {
                assert_eq!((&item.name, item.current, item.index), (&image.name, image.current, image.index));
                assert!(item.preview.is_some());
            }
            assert_eq!(source.embedded()?.unwrap().dimensions(), (3, 7));
        }
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn comic_gallery_limits_decoding_and_refuses_a_stale_pick() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let job = Progress::default();
        let names: Vec<_> = (1..=PAGE + 1).rev().map(|i| format!("{i}.png")).collect();
        let book = book(temp.path(), "comic.cbz", &names.iter().map(String::as_str).collect::<Vec<_>>())?;
        let first = book.slice(0, &job)?;
        assert_eq!(first.items.len(), PAGE);
        assert_eq!(first.items[0].name, "1.png");
        let last = book.slice(usize::MAX, &job)?;
        assert_eq!(last.items.len(), 1);
        assert_eq!(last.items[0].name, format!("{}.png", PAGE + 1));
        assert!(book.image(last.items[0].index, "1.png").is_err());
        std::fs::write(&book.path, "replaced")?;
        assert!(book.image(first.items[0].index, "1.png").is_err());
        Ok(())
    }
}

use std::{
    borrow::Cow,
    collections::HashMap,
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};
use gpui::{AssetSource, RenderImage, SharedString};
use image::{Frame, ImageReader, RgbaImage};
use crate::library::Seed;
use leaf::thumbnail::fit_cover;

pub struct Icons(HashMap<String, String>);
impl Icons {
    pub fn load() -> Self {
        let mut icons: HashMap<String, String> = serde_json::from_str(include_str!("../assets/icons.json")).unwrap();
        icons.extend(serde_json::from_str::<HashMap<String,String>>(include_str!("../assets/viewer-icons.json")).unwrap());
        icons.extend(serde_json::from_str::<HashMap<String,String>>(include_str!("../assets/support-icons.json")).unwrap());
        for key in ["Folder", "Bookmark", "Star", "PathFavorite", "BookOpen"] {
            let icon = icons[key].replace("fill=\"none\"", "fill=\"black\"");
            icons.insert(format!("{key}Fill"), icon);
        }
        // FolderTree tints the interior while keeping the outline opaque.
        for key in ["Folder", "FolderOpen", "Monitor"] {
            let icon = icons[key].replace(r#"fill="none""#, r#"fill="black" fill-opacity="0.17""#);
            icons.insert(format!("Tree{key}"), icon);
        }
        Self(icons)
    }
}
impl AssetSource for Icons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(self.0.get(path).map(|svg| Cow::Owned(svg.as_bytes().to_vec())))
    }
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(self.0.keys().cloned().map(Into::into).collect())
    }
}

pub(crate) fn caption_fonts(japanese: bool) -> Arc<fontdb::Database> {
    use std::sync::OnceLock;
    static FONTS: [OnceLock<Arc<fontdb::Database>>; 2] = [const { OnceLock::new() }; 2];
    FONTS[usize::from(japanese)].get_or_init(|| {
        let mut db = fontdb::Database::new();
        for bytes in [
            include_bytes!("../backup/legacy2/src/fonts/NotoSansKR-Regular.ttf").as_slice(),
            include_bytes!("../assets/Reader500.ttf").as_slice(),
            include_bytes!("../assets/Reader700.ttf").as_slice(),
            include_bytes!("../assets/reader-fonts/Jua-Regular.ttf").as_slice(),
            include_bytes!("../assets/reader-fonts/NanumGothic-Regular.ttf").as_slice(),
            include_bytes!("../assets/reader-fonts/NanumGothicCoding-Regular.ttf").as_slice(),
        ] {
            db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
        }
        // Noto Sans KR omits several Japanese forms, including 内, 変 and 対.
        // Resolve just the installed fallback instead of scanning all system fonts.
        if japanese {
            #[cfg(target_os = "macos")]
            let _ = db.load_font_file("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc");
            #[cfg(windows)]
            if let Some(root) = std::env::var_os("SystemRoot") {
                let directory = std::path::PathBuf::from(root).join("Fonts");
                for file in ["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc", "msyh.ttc"] {
                    if db.load_font_file(directory.join(file)).is_ok() { break; }
                }
            }
        }
        Arc::new(db)
    }).clone()
}

pub type Picture = Arc<RenderImage>;

pub struct Art {
    mark: Picture,
    pub sea: Picture,
    pub drop_illustration: Picture,
    pub covers: Vec<Picture>,
}

pub(crate) fn render_mark(size: u32) -> Option<Picture> {
    let pixels = leaf::epub::svg_pixels(include_bytes!("../docs/home/mark.svg"), size, size, false)?;
    RgbaImage::from_raw(size, size, pixels).map(texture)
}

#[cfg(target_os = "macos")]
pub(crate) fn set_unbundled_dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{NSBundle, NSData};

    // Cargo launches the executable directly, without the bundle's ICNS.
    if NSBundle::mainBundle().bundleIdentifier().is_some() { return; }
    let Some(main) = MainThreadMarker::new() else { return; };
    let data = NSData::with_bytes(include_bytes!("../assets/app.png"));
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: AppKit receives a non-null image on its main thread.
        unsafe { NSApplication::sharedApplication(main).setApplicationIconImage(Some(&image)); }
    }
}

pub(crate) fn texture(mut raster: RgbaImage) -> Picture {
    // GPUI's native texture layout is BGRA.
    for pixel in raster.as_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(raster)]))
}
impl Art {
    pub fn load() -> Self {
        let seed: Seed = serde_json::from_str(crate::library::SEED).unwrap();
        let decode = |bytes: &[u8]| image::load_from_memory(bytes).unwrap().into_rgba8();
        let mut covers = Vec::with_capacity(24);
        for (name, data) in [
            ("books.png", include_bytes!("../assets/books.png").as_slice()),
            ("books2.png", include_bytes!("../assets/books2.png").as_slice()),
        ] {
            let atlas = decode(data);
            for tile in seed.cover_tiles.iter().filter(|t| t.image == name) {
                assert_eq!(tile.index, covers.len());
                covers.push(texture(image::imageops::crop_imm(&atlas, tile.x, tile.y, tile.w, tile.h).to_image()));
            }
        }
        let drop_illustration = texture(image::imageops::thumbnail(
            &decode(include_bytes!("../assets/draganddrop.png")), 240, 240,
        ));
        let mark = render_mark(84).expect("BookManager homepage mark");
        Self { mark, sea: texture(decode(include_bytes!("../assets/sea.png"))), drop_illustration, covers }
    }

    pub(crate) fn logo(&self, size: f32, dark: bool) -> gpui::Img {
        use gpui::{Styled, img, px, rgb, prelude::FluentBuilder};
        img(self.mark.clone()).size(px(size)).flex_none()
            .when(dark, |image| image.bg(rgb(0xfcf9f2)).rounded(px(size * 0.2)))
    }
}

// A local cover is an optional preview. Never extract to disk or follow archive paths.
pub fn native_cover_format(format:&str) -> bool {
    matches!(format,"ZIP"|"CBZ"|"CBR"|"RAR"|"EPUB"|"PDF"|"CB7"|"7Z"|"AAC"|"AIF"|"AIFF"|"FLAC"|"M4A"|"M4B"
        |"MP3"|"OGA"|"OGG"|"OPUS"|"WAV"|"WAVE"|"APE")
}

fn sound_cover(path:&Path,large:bool) -> Option<Picture> {
    let bytes = crate::publication::artwork::audio_thumbnail(path).ok()?;
    decode_source(bytes, large)
}

fn cover_candidates(mut names:Vec<(u8,String,usize)>, comic: bool)->Vec<(String,usize)> {
    names.sort_by(|a,b|a.0.cmp(&b.0).then_with(||leaf::comic::order(&a.1,&b.1)));
    if comic && !names.is_empty() {
        let selected = leaf::comic::cover_index(names.iter().map(|v| v.1.as_str()));
        names[..=selected].rotate_right(1);
    }
    // A damaged first page should not obscure a named cover farther into the book.
    if names.len()>1 && let Some(i)=names[1..].iter().position(|v|v.1.rsplit('/').next().is_some_and(|s|s.starts_with("cover."))) {
        names[1..=i+1].rotate_right(1);
    }
    names.into_iter().take(3).map(|(_,name,index)|(name,index)).collect()
}

fn cover_entry(name:&str)->bool {
    leaf::comic::page_name(name)
}

fn decode_entry(name:&str,data:Vec<u8>,large:bool)->Option<Picture> {
    if !name.ends_with(".svg") {return decode_source(data, large);}
    let size=leaf::epub::svg_size(&data)?;
    let factor=(if large {1620.} else {750.})/size.w.max(size.h);
    let (w,h)=((size.w*factor).round() as u32,(size.h*factor).round() as u32);
    let rgba=leaf::epub::svg_pixels(&data,w,h,false)?;
    Some(texture(RgbaImage::from_raw(w,h,rgba)?))
}

fn seven_cover(file:File,large:bool) -> Option<Picture> {
    use sevenz_rust2::{ArchiveReader,Password};
    let mut reader = ArchiveReader::new_with_memory_limit(file,Password::empty(),32*1024).ok()?;
    reader.set_thread_count(1);
    let archive = reader.archive();
    if archive.files.len()>15000 {return None;}
    let entries=archive.files.iter().enumerate().filter_map(|(i,f)|{
        let name=leaf::comic::order_key(&f.name);
        (!f.is_directory && !f.is_anti_item && f.size<=12<<20 && !archive.is_file_encrypted(i)
            && cover_entry(&name)).then_some((0,name,i))
    }).collect();
    let mut budget=48u64<<20;
    for (key,index) in cover_candidates(entries, true) {
        let archive=reader.archive();
        let block=archive.stream_map.file_block_index.get(index)?;
        let total=archive.files.iter().take(index+1).enumerate()
            .filter(|(i,_)|archive.stream_map.file_block_index.get(*i)==Some(block))
            .fold(0u64,|n,(_,f)|n.saturating_add(f.size));
        if total>budget {continue;}
        budget-=total;
        let name=archive.files[index].name.clone();
        if let Ok(data)=reader.read_file(&name) && let Some(pic)=decode_entry(&key,data,large) {return Some(pic);}
    }
    None
}

pub fn local_cover(path: &Path) -> Option<Picture> {
    cover_preview(path, CoverUse::Shelf).picture
}

pub fn full_cover(path: &Path) -> Option<Picture> {
    cover_preview(path, CoverUse::Large).picture
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverUse { Shelf, Catalog, Large, Poster }

#[derive(Default)]
pub(crate) struct CoverPreview {
    pub picture: Option<Picture>,
    pub epub_page: bool,
    pub caption: Option<Arc<crate::publication::info::ShelfCaption>>,
}

// Keep the provenance of rendered opening pages so dialogs can show only
// artwork without reopening the EPUB or invalidating the shelf thumbnail.
pub(crate) fn cover_preview(path: &Path, usage: CoverUse) -> CoverPreview {
    std::panic::catch_unwind(|| {
        let mut result = CoverPreview::default();
        result.picture = preview(path, usage, &mut result);
        result
    }).unwrap_or_default()
}

fn native_page(file: File, pdf_path: Option<&Path>, usage: CoverUse, result: &mut CoverPreview) -> Option<Picture> {
    let large = matches!(usage, CoverUse::Large | CoverUse::Poster);
    use leaf::Size;
    let bytes=leaf::preview_bytes::read(file).ok()?;
    let bounds = if large {Size {w:1080.,h:1620.}} else {Size { w: 500., h: 750. }};
    let page = if let Some(path) = pdf_path {
        let pdf = leaf::pdf::Pdf::new(Arc::new(bytes)).ok()?;
        if usage == CoverUse::Poster {
            return leaf::pdf::original_cover(&pdf, (1400, 2000)).map(texture);
        }
        if usage == CoverUse::Catalog {
            let cover = leaf::pdf::catalog_cover(&pdf, SHELF_SIZE);
            let resolution = cover.as_ref().map(|image| image.original);
            result.caption = crate::publication::info::ShelfCaption::pdf(&pdf, path, resolution).map(Arc::new);
            return cover.map(|image| texture(image.pixels));
        }
        leaf::pdf::Document::first_page(&pdf,bounds).ok()?
    } else {
        leaf::epub::Document::first_page(bytes, bounds).ok()?
    };
    // Native reader rasters already use the BGRA order required by GPUI.
    let raster = RgbaImage::from_raw(page.width, page.height, page.pixels)?;
    Some(Arc::new(RenderImage::new([Frame::new(raster)])))
}

fn preview(path: &Path, usage: CoverUse, result: &mut CoverPreview) -> Option<Picture> {
    use unicode_normalization::UnicodeNormalization;
    const MAX: u64 = 12 * 1024 * 1024;
    let large = matches!(usage, CoverUse::Large | CoverUse::Poster);
    let (actual, info) = leaf::book_file::locate(path).ok()?;
    if !info.is_file() { return None; }
    let ext = path.extension()?.to_str()?;
    let format = ext.to_ascii_uppercase();
    if !matches!(format.as_str(),"CBZ"|"ZIP"|"CBR"|"RAR"|"EPUB"|"PDF"|"7Z"|"CB7") {
        return if native_cover_format(&format) && info.len() <= 256<<20 {sound_cover(&actual,large)} else {None};
    }
    let mut file = File::open(&actual).ok()?;
    if leaf::rar::signature(&mut file).ok()? {
        let reader=leaf::rar::Reader::open(&actual).ok()?;
        let entries=reader.members.iter().filter(|m|!m.directory && m.size<=MAX).filter_map(|m|{
            let name=leaf::comic::order_key(&m.name);
            cover_entry(&name).then_some((0,name,m.index))
        }).collect();
        for (key,index) in cover_candidates(entries, true) {
            if let Ok(data)=reader.read(index,MAX) && let Some(pic)=decode_entry(&key,data,large) {return Some(pic);}
        }
        return None;
    }
    if matches!(format.as_str(),"7Z"|"CB7") {return seven_cover(file,large);}
    if ext.eq_ignore_ascii_case("pdf") { return native_page(file, Some(path), usage, result); }
    let epub = ext.eq_ignore_ascii_case("epub");
    let mut archive = zip::ZipArchive::new(file).ok()?;
    if archive.len() > 15_000 {
        return None;
    }
    let preferred = if epub {
        leaf::epub::inspect_cover(&mut archive, |package| {
            if usage == CoverUse::Catalog {
                result.caption = crate::publication::info::ShelfCaption::epub(package).map(Arc::new);
            }
        })
    } else { None };
    let entries=archive.file_names().enumerate().filter_map(|(i,name)|{
        let lower=leaf::comic::order_key(name);
        if !cover_entry(&lower) {return None;}
        let base=lower.rsplit('/').next()?;
        let rank=if !epub || preferred.as_ref().is_some_and(|p|p.chars().eq(name.nfc())) {0}
            else if base.starts_with("cover.") {1}
            else if base.contains("cover") {2}
            else {return None;};
        Some((rank,lower,i))
    }).collect();
    for (name,index) in cover_candidates(entries, !epub) {
        let Ok(entry)=archive.by_index(index) else {continue;};
        if entry.size()>MAX || !entry.is_file() || entry.encrypted() {continue;}
        let mut data=Vec::new();
        if entry.take(MAX+1).read_to_end(&mut data).is_ok() && data.len() as u64<=MAX
            && let Some(pic)=decode_entry(&name,data,large) {return Some(pic);}
    }
    if epub && matches!(usage, CoverUse::Shelf | CoverUse::Large) {
        let image = native_page(archive.into_inner(), None, usage, result)?;
        result.epub_page = true;
        return Some(image);
    }
    None
}

pub fn full_bitmap(path:&Path)->Option<Picture> {
    let info=path.symlink_metadata().ok()?;
    if !info.is_file() || info.len()>12*1024*1024 {return None;}
    decode_cover(std::fs::read(path).ok()?,true)
}

// Shelf pictures are already BGRA. Only downsize unusually large overrides,
// without converting the channels or round-tripping through a lossy codec.
pub(crate) fn slide_picture(image: Picture) -> Option<Picture> {
    let size = image.size(0);
    let (w, h) = (size.width.0 as u32, size.height.0 as u32);
    // A 500 × 750 shelf cover fits the same memory budget as 540 × 720.
    // Keep its existing atlas entry when a move starts.
    if w <= 540 && h <= SHELF_SIZE.1 && w * h <= 540 * 720 { return Some(image); }
    let scale = (540. / w as f32).min(720. / h as f32);
    let dimension = |n| ((n as f32 * scale).round() as u32).max(1);
    let resized = leaf::thumbnail::shrink_bgra(image.as_bytes(0)?, (w, h), dimension(w), dimension(h))?;
    Some(Arc::new(RenderImage::new([Frame::new(resized)])))
}

pub(crate) fn thumbnail_jpeg(image: &Picture, quality: u8) -> Option<Vec<u8>> {
    let size = image.size(0);
    let pixels = image.as_bytes(0)?;
    let mut rgb = Vec::with_capacity(pixels.len() / 4 * 3);
    for px in pixels.as_chunks::<4>().0 { rgb.extend([px[2], px[1], px[0]]); }
    let mut data = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, quality)
        .encode(&rgb, size.width.0 as u32, size.height.0 as u32, image::ExtendedColorType::Rgb8).ok()?;
    Some(data)
}

pub fn thumbnail(path: &Path) -> Option<Picture> {
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > 8 * 1024 * 1024 {
        return None;
    }
    decode_source(std::fs::read(path).ok()?, false)
}

// Keep the existing 500 px library thumbnail intact until we know its
// display size. A separate budget applies to transient search and job images.
const SHELF_SIZE: (u32, u32) = (500, 2000);
const POSTER_SIZE: (u32, u32) = (1400, 2000);

pub(crate) fn shelf_thumbnail(image: image::DynamicImage) -> image::DynamicImage {
    fit_cover(image, SHELF_SIZE)
}

fn decode_source(data: Vec<u8>, large: bool) -> Option<Picture> {
    decode_bounded(data, if large { POSTER_SIZE } else { SHELF_SIZE })
}

pub(crate) fn decode_cover(data: Vec<u8>, large: bool) -> Option<Picture> {
    decode_bounded(data, if large { POSTER_SIZE } else { (360, 540) })
}

fn decode_bounded(data: Vec<u8>, bounds: (u32, u32)) -> Option<Picture> {
    let raster = if leaf::comic::extended::recognized(&data) {
        leaf::comic::extended::decode(&data, 8192, 16384, 32 << 20).ok()?
    } else {
        let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(16384);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        reader.decode().ok()?
    };
    Some(texture(fit_cover(raster, bounds).into_rgba8()))
}

#[cfg(test)]
mod cover_tests {
    use super::{shelf_thumbnail, thumbnail};
    use image::{DynamicImage, GenericImageView, ImageFormat};

    #[test]
    fn gallery_uses_the_full_saved_thumbnail_and_bounds_tall_images() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let original = DynamicImage::new_rgb8(500, 751);
        original.save_with_format(file.path(), ImageFormat::Png).unwrap();
        let saved = thumbnail(file.path()).unwrap();
        assert_eq!((saved.size(0).width.0, saved.size(0).height.0), (500, 751));
        assert_eq!(shelf_thumbnail(DynamicImage::new_rgb8(1000, 1500)).dimensions(), (500, 750));
        assert_eq!(shelf_thumbnail(DynamicImage::new_rgb8(200, 300)).dimensions(), (200, 300));
        assert_eq!(shelf_thumbnail(DynamicImage::new_rgb8(400, 4000)).dimensions(), (200, 2000));
    }
}

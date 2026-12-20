use std::{
    borrow::Cow,
    collections::HashMap,
    fs::File,
    io::{Cursor, Read, Seek},
    path::Path,
    sync::Arc,
};
use gpui::{AssetSource, RenderImage, SharedString};
use image::{Frame, ImageReader, RgbaImage};
use crate::library::Seed;

pub struct Icons(HashMap<String, String>);
impl Icons {
    pub fn load() -> Self {
        let mut icons: HashMap<String, String> = serde_json::from_str(include_str!("../assets/icons.json")).unwrap();
        icons.extend(serde_json::from_str::<HashMap<String,String>>(include_str!("../assets/viewer-icons.json")).unwrap());
        for key in ["Folder", "Bookmark", "Star", "BookOpen"] {
            let icon = icons[key].replace("fill=\"none\"", "fill=\"black\"");
            icons.insert(format!("{key}Fill"), icon);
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

pub type Picture = Arc<RenderImage>;

pub struct Art {
    pub sea: Picture,
    pub covers: Vec<Picture>,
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
        Self { sea: texture(decode(include_bytes!("../assets/sea.png"))), covers }
    }
}

// A local cover is an optional preview. Never extract to disk or follow archive paths.
pub fn native_cover_format(format:&str) -> bool {
    matches!(format,"ZIP"|"CBZ"|"CBR"|"RAR"|"EPUB"|"PDF"|"CB7"|"7Z"|"AAC"|"AIF"|"AIFF"|"FLAC"|"M4A"|"M4B"
        |"MP3"|"OGA"|"OGG"|"OPUS"|"WAV"|"WAVE"|"APE")
}

fn sound_cover(path:&Path,large:bool) -> Option<Picture> {
    use lofty::{prelude::TaggedFileExt, picture::PictureType, probe::Probe, config::ParseOptions};
    let file = Probe::open(path).ok()?.guess_file_type().ok()?
        .options(ParseOptions::new().read_properties(false)).read().ok()?;
    let image = file.tags().iter().flat_map(|tag|tag.pictures()).filter(|p|p.data().len()<=12<<20)
        .min_by_key(|p|p.pic_type()!=PictureType::CoverFront)?;
    decode_cover(image.data().to_vec(),large)
}

fn seven_cover(file:File,large:bool) -> Option<Picture> {
    use sevenz_rust2::{ArchiveReader,Password};
    let mut reader = ArchiveReader::new_with_memory_limit(file,Password::empty(),32*1024).ok()?;
    reader.set_thread_count(1);
    let archive = reader.archive();
    if archive.files.len()>15000 {return None;}
    let mut candidates = archive.files.iter().enumerate().filter_map(|(i,f)|{
        let name = f.name.replace('\\',"/").to_lowercase();
        let base = name.rsplit('/').next()?;
        (!base.starts_with('.') && !f.is_directory && !f.is_anti_item && f.size<=12<<20 && !archive.is_file_encrypted(i)
            && !name.contains("__macosx") && [".png",".jpg",".jpeg",".webp"].iter().any(|ext|base.ends_with(ext)))
            .then(|| (i,!base.starts_with("cover."),name.clone()))
    }).collect::<Vec<_>>();
    candidates.sort_by(|a,b|a.1.cmp(&b.1).then_with(||leaf::comic::natural(&a.2,&b.2)));
    let index=candidates.first()?.0;
    let block=archive.stream_map.file_block_index.get(index)?;
    let total = archive.files.iter().take(index+1).enumerate()
        .filter(|(i,_)|archive.stream_map.file_block_index.get(*i)==Some(block))
        .fold(0u64,|n,(_,f)|n.saturating_add(f.size));
    if total > 48<<20 {return None;}
    let name=archive.files[index].name.clone();
    decode_cover(reader.read_file(&name).ok()?,large)
}

pub fn local_cover(path: &Path) -> Option<Picture> {
    std::panic::catch_unwind(|| preview(path,false)).ok().flatten()
}

pub fn full_cover(path: &Path) -> Option<Picture> {
    std::panic::catch_unwind(|| preview(path,true)).ok().flatten()
}

fn native_page(mut file: File, pdf: bool, large:bool) -> Option<Picture> {
    use leaf::{Size, Source};
    let limit = if pdf { 16 * 1024 * 1024 } else { 4 * 1024 * 1024 };
    if file.metadata().ok()?.len() > limit { return None; }
    file.rewind().ok()?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > limit { return None; }
    let bounds = if large {Size {w:1080.,h:1620.}} else {Size { w: 300., h: 450. }};
    let page = if pdf {
        let pdf = leaf::pdf::Pdf::new(bytes).ok()?;
        let mut source = leaf::pdf::Document::new(&pdf).ok()?;
        source.render(0, source.meta().sizes.first()?.fit(bounds)).ok()?
    } else {
        leaf::epub::Document::first_page(bytes, bounds).ok()?
    };
    // Native reader rasters already use the BGRA order required by GPUI.
    let raster = RgbaImage::from_raw(page.width, page.height, page.pixels)?;
    Some(Arc::new(RenderImage::new([Frame::new(raster)])))
}

fn preview(path: &Path, large:bool) -> Option<Picture> {
    use unicode_normalization::UnicodeNormalization;
    const MAX: u64 = 12 * 1024 * 1024;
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
        let choice=reader.members.iter().filter(|m|!m.directory && m.size<=MAX)
            .filter_map(|m|{
                let lower=m.name.replace('\\',"/").to_lowercase();
                let base=lower.rsplit('/').next()?;
                if base.starts_with('.') || lower.contains("__macosx")
                    || ![".jpg",".jpeg",".webp",".png"].iter().any(|e|base.ends_with(e)) {return None;}
                Some((!base.starts_with("cover."),!base.contains("cover"),lower,m.index))
            }).min()?;
        return decode_cover(reader.read(choice.3,MAX).ok()?,large);
    }
    if matches!(format.as_str(),"7Z"|"CB7") {return seven_cover(file,large);}
    if ext.eq_ignore_ascii_case("pdf") { return native_page(file, true,large); }
    let epub = ext.eq_ignore_ascii_case("epub");
    let mut archive = zip::ZipArchive::new(file).ok()?;
    if archive.len() > 15_000 {
        return None;
    }
    let preferred = if epub { leaf::epub::declared_cover(&mut archive) } else { None };
    let choice = archive
        .file_names()
        .enumerate()
        .filter_map(|(i, name)| {
            let lower = name.to_lowercase();
            let basename = lower.rsplit('/').next()?;
            if lower.contains("__macosx")
                || basename.starts_with('.')
                || ![".png", ".jpg", ".jpeg", ".webp"].iter().any(|ext| basename.ends_with(ext))
            {
                return None;
            }
            let rank = if preferred.as_ref().is_some_and(|p| p.chars().eq(name.nfc())) {
                0
            } else if basename.starts_with("cover.") {
                1
            } else if basename.contains("cover") {
                2
            } else {
                3
            };
            Some((rank, lower, i))
        })
        .min();
    if epub && choice.as_ref().is_none_or(|(rank, _, _)| *rank == 3) {
        return native_page(archive.into_inner(), false,large);
    }
    let ix = choice?.2;
    let entry = archive.by_index(ix).ok()?;
    if entry.size() > MAX || !entry.is_file() {
        return None;
    }
    let mut data = Vec::new();
    entry.take(MAX + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > MAX {
        return None;
    }
    decode_cover(data,large)
}

pub fn full_bitmap(path:&Path)->Option<Picture> {
    let info=path.symlink_metadata().ok()?;
    if !info.is_file() || info.len()>12*1024*1024 {return None;}
    decode_cover(std::fs::read(path).ok()?,true)
}

pub fn thumbnail(path: &Path) -> Option<Picture> {
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > 8 * 1024 * 1024 {
        return None;
    }
    decode_cover(std::fs::read(path).ok()?,false)
}

pub(crate) fn decode_cover(data: Vec<u8>,large:bool) -> Option<Picture> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let raster = reader.decode().ok()?;
    let (width,height)=if large {(1400,2000)} else {(360,540)};
    let scaled = if raster.width() > width || raster.height() > height { raster.thumbnail(width,height) } else { raster };
    Some(texture(scaled.into_rgba8()))
}

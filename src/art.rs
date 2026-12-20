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

fn texture(mut raster: RgbaImage) -> Picture {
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
    let file = File::open(actual).ok()?;
    let ext = path.extension()?.to_str()?;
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

fn decode_cover(data: Vec<u8>,large:bool) -> Option<Picture> {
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

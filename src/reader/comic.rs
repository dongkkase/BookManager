//! Comic pages are archive entries. No extraction directory and no full-archive read.
use crate::{Chapter, Meta, Raster, Size, Source, Text};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage, metadata::Orientation};
use std::{
    cmp::Ordering,
    collections::{HashSet, VecDeque},
    fs::File,
    io::{BufReader, Cursor, Read},
    path::Path,
    sync::Arc,
    time::SystemTime,
};
use unicode_normalization::UnicodeNormalization;

#[path="comic/webtoon.rs"]
mod webtoon;
#[path="comic/pool.rs"]
mod pool;
#[path="comic/seven.rs"]
mod seven;
pub use pool::Priority;
#[cfg(feature="visual-checks")]
pub use pool::check_usage;
pub use webtoon::detect_webtoon;
#[path="comic/bands.rs"]
mod bands;
pub use bands::BAND;
#[path = "comic/extended.rs"]
pub mod extended;

const MAX_FILES: usize = 65_536;
const MAX_ENTRY: u64 = 192 * 1024 * 1024;
const BYTE_BUDGET: usize = 64 * 1024 * 1024;
const PIXEL_LIMIT: u64 = 128_000_000;
const INITIAL: Size = Size { w: 720., h: 1024. };

type Input = BufReader<File>;
enum Archive {
    Rar(Box<crate::rar::Reader>),
    Zip(zip::ZipArchive<Input>),
    Seven(Box<seven::Reader>),
}

struct Page {
    id: usize,
    name: String,
    order: String,
    measured: bool,
    tiled:bool,
}

fn is_text(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(ext.to_ascii_lowercase().as_str(), "txt" | "md" | "text")
    })
}

pub fn visible(name: &[u8]) -> bool {
    name.len() <= 4096 && !name.contains(&b':') && !name.contains(&0)
        && name.split(|&b| b == b'/' || b == b'\\')
            .all(|s| !s.is_empty() && !s.starts_with(b".") && !s.eq_ignore_ascii_case(b"__MACOSX"))
}

pub fn image_extension(ext: &str) -> bool {
    matches!(ext, "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "webp" | "gif" | "bmp" | "svg"
        | "avif" | "heic" | "heif" | "tiff" | "tif" | "jxl")
}

pub fn page_name(name: &str) -> bool {
    visible(name.as_bytes()) && name.rsplit_once('.').is_some_and(|(_, ext)| image_extension(&ext.to_ascii_lowercase()))
}

// Page numbering includes every supported image. A legacy mixed archive
// may start with a scan that was never a replaceable cover. Preserve that
// scan, while allowing extended formats in books that contain only those.
pub fn cover_index<'a>(mut ordered: impl Iterator<Item = &'a str>) -> usize {
    ordered.position(|path| {
        let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let Some((stem, ext)) = name.rsplit_once('.') else { return false; };
        stem.starts_with('!') || stem.eq_ignore_ascii_case("cover") || stem == "표지"
            || matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" | "svg")
    }).unwrap_or(0)
}

fn eligible(name: &str) -> bool {
    if is_text(name) { visible(name.as_bytes()) } else { page_name(name) }
}

pub fn order_key(name:&str)->String {
    name.replace('\\',"/").nfc().collect::<String>().to_lowercase()
}

pub fn order(left:&str,right:&str)->Ordering {
    let cover=|s:&str|s.rsplit('/').next().is_some_and(|n|n.starts_with('!'));
    cover(right).cmp(&cover(left)).then_with(||natural(left,right))
}

// Compare digit runs by length first. Even unusually long chapter numbers cannot overflow.
pub fn natural(left: &str, right: &str) -> Ordering {
    let (mut a, mut b) = (left.as_bytes(), right.as_bytes());
    while let (Some(&x), Some(&y)) = (a.first(), b.first()) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let len = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
            let (n, m) = (len(a), len(b));
            let first = a[..n].iter().position(|c| *c != b'0').unwrap_or(n);
            let second = b[..m].iter().position(|c| *c != b'0').unwrap_or(m);
            let order = (n - first).cmp(&(m - second)).then_with(|| a[first..n].cmp(&b[second..m]));
            if order != Ordering::Equal { return order; }
            a = &a[n..];
            b = &b[m..];
        } else {
            if x != y { return x.cmp(&y); }
            a = &a[1..];
            b = &b[1..];
        }
    }
    a.len().cmp(&b.len()).then_with(|| left.cmp(right))
}

pub struct Document {
    file: File,
    lease:Arc<pool::Lease>,
    archive: Archive,
    pages: Vec<Page>,
    scan:Option<bands::Scan>,
    meta: Meta,
    pinned:Option<(usize,Arc<Vec<u8>>)>,
}

pub enum Content {
    Images(Box<Document>),
    Text(Vec<u8>),
}

fn decoder(data: &[u8]) -> Result<impl ImageDecoder + '_> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    ensure!(matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
        | ImageFormat::Gif | ImageFormat::Bmp | ImageFormat::Tiff)), "지원하지 않는 만화 이미지입니다.");
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(65_536);
    limits.max_image_height = Some(200_000);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.into_decoder()?;
    let (w, h) = image.dimensions();
    ensure!(w > 0 && h > 0 && u64::from(w) * u64::from(h) <= PIXEL_LIMIT, "이미지 크기가 한도를 넘었습니다.");
    Ok(image)
}

fn dimensions(data: &[u8]) -> Result<Size> {
    if extended::recognized(data) {
        let (w, h) = extended::dimensions(data)?;
        return Ok(Size { w: w as f32, h: h as f32 });
    }
    let mut image = decoder(data)?;
    let (mut w, mut h) = image.dimensions();
    if image.orientation().is_ok_and(|o| o.to_exif() >= 5) {
        std::mem::swap(&mut w, &mut h);
    }
    Ok(Size { w: w as f32, h: h as f32 })
}

impl Document {
    pub fn page_names(&self)->Vec<String> {
        self.pages.iter().map(|page|page.name.clone()).collect()
    }

    pub fn open(path: &Path) -> Result<Self> {
        match Self::open_book(path)? {
            Content::Images(doc) => Ok(*doc),
            Content::Text(_) => anyhow::bail!("그림이 없는 텍스트 압축 파일입니다."),
        }
    }

    pub fn open_book(path: &Path) -> Result<Content> {
        Self::open_book_while(path,&||false)
    }

    pub fn open_book_while(path:&Path,stop:&dyn Fn()->bool)->Result<Content> {
        Self::open_while(path,Priority::Visible,stop)
    }

    fn open_while(path:&Path,priority:Priority,stop:&dyn Fn()->bool)->Result<Content> {
        ensure!(!stop(),"압축 목록 읽기가 중단됐습니다.");
        let file = crate::book_file::open(path).context("만화 파일을 열 수 없습니다. 저장소 연결을 확인하세요.")?;
        let info = file.metadata()?;
        ensure!(info.is_file() && info.len() > 0, "빈 압축 파일입니다.");
        let lease=pool::Lease::new(path,&info,&file)?;
        let directory=lease.directory(priority,stop)?;
        let mut input = BufReader::with_capacity(64 * 1024, file.try_clone()?);
        let mut pages = vec![];
        let mut add = |id, name: &str| {
            if eligible(name) {
                pages.push(Page {
                    id, name: name.to_owned(), measured: false, tiled:false,
                    order: order_key(name),
                });
            }
        };
        let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let archive = if crate::rar::signature(&mut input)? {
            let rar=crate::rar::Reader::open_while(file.try_clone()?,stop)?;
            for m in &rar.members {
                ensure!(!stop(),"압축 목록 읽기가 중단됐습니다.");
                if !m.directory && m.size > 0 { add(m.index, &m.name); }
            }
            Archive::Rar(Box::new(rar))
        } else if matches!(ext.as_str(), "7z" | "cb7") {
            let archive=seven::Reader::open(input,stop)?;
            let list = &archive.archive().files;
            ensure!(list.len() <= MAX_FILES, "압축 항목이 너무 많습니다.");
            let mut names = HashSet::new();
            let mut total = 0u64;
            for (id, entry) in list.iter().enumerate() {
                ensure!(!stop(),"압축 목록 읽기가 중단됐습니다.");
                total = total.saturating_add(entry.size());
                ensure!(total <= 12 * 1024 * 1024 * 1024, "7z 해제 크기가 한도를 넘었습니다.");
                if !entry.is_directory() && !entry.is_anti_item() && entry.has_stream() && eligible(entry.name()) {
                    ensure!(names.insert(entry.name()), "압축 파일에 이름이 같은 항목이 있습니다.");
                    add(id, entry.name());
                }
            }
            Archive::Seven(Box::new(archive))
        } else {
            let zip = zip::ZipArchive::new(input).context("ZIP 목록을 읽지 못했습니다.")?;
            ensure!(zip.len() <= MAX_FILES, "압축 항목이 너무 많습니다.");
            for (i, name) in zip.file_names().enumerate() {
                ensure!(!stop(),"압축 목록 읽기가 중단됐습니다.");
                add(i, name);
            }
            Archive::Zip(zip)
        };
        ensure!(!pages.is_empty(), "압축 파일에 읽을 수 있는 그림이나 텍스트가 없습니다.");
        let text_only = pages.iter().all(|p| is_text(&p.name));
        if !text_only {
            pages.retain(|p| !is_text(&p.name));
        }
        pages.sort_unstable_by(|a, b| order(&a.order, &b.order).then(a.id.cmp(&b.id)));
        let mut toc = vec![];
        let mut last = None;
        for (index, page) in pages.iter().enumerate() {
            ensure!(!stop(),"압축 목록 읽기가 중단됐습니다.");
            let parent = page.name.rsplit_once(['/', '\\']).map_or("", |p| p.0);
            if last != Some(parent) && !parent.is_empty() && toc.len() < 4096 {
                toc.push(Chapter { page: index, title: parent.nfc().take(120).collect(), depth: 0 });
            }
            last = Some(parent);
        }
        let meta = Meta {
            sizes: vec![INITIAL; pages.len()].into(), toc: toc.into(),
            locators: Arc::from([]), added_cover: false,
        };
        let mut doc = Self {
            file,lease,archive,pages,meta,scan:None,pinned:None,
        };
        doc.lease.check(&doc.file)?;
        drop(directory);
        if !text_only { return Ok(Content::Images(Box::new(doc))); }
        ensure!(doc.pages.len() <= 1000, "압축 문서의 텍스트 파일이 너무 많습니다.");
        let mut text = String::new();
        for index in 0..doc.pages.len() {
            let bytes=doc.request(index,priority,stop)?.context("압축 문서 열기가 중단됐습니다.")?;
            let part = crate::epub::decode_text(Arc::unwrap_or_clone(bytes))?;
            if doc.pages.len() > 1 {
                if index > 0 { text.push_str("\n\n"); }
                text.push_str("# ");
                let name = doc.pages[index].name.rsplit(['/', '\\']).next().unwrap_or("");
                text.extend(name.nfc().filter(|c| !c.is_control()).take(54));
                text.push_str("\n\n");
            }
            ensure!(text.len() + part.len() <= 96 * 1024 * 1024, "압축된 텍스트의 합계가 너무 큽니다.");
            text.push_str(&part);
        }
        Ok(Content::Text(text.into_bytes()))
    }

    fn page_bytes(&mut self,index:usize)->Result<Arc<Vec<u8>>> {
        if let Some((i,data))=&self.pinned && *i==index {return Ok(data.clone());}
        self.request(index,Priority::Visible,&||false)?.context("중단된 만화 페이지입니다.")
    }

    fn request(&mut self,index:usize,priority:Priority,stop:&dyn Fn()->bool)->Result<Option<Arc<Vec<u8>>>> {
        self.lease.check(&self.file)?;
        let lease=self.lease.clone();
        let result=lease.read(index,priority,stop,|cancelled|{
            let data=self.pull(index,cancelled)?;
            lease.check(&self.file)?;
            Ok(data)
        })?;
        lease.check(&self.file)?;
        Ok(result)
    }

    fn pull(&mut self,index:usize,cancelled:&dyn Fn()->bool)->Result<Vec<u8>> {
        let page=self.pages.get(index).context("범위를 벗어난 만화 페이지입니다.")?;
        ensure!(!cancelled(),"읽기가 중단됐습니다.");
        let data = match &mut self.archive {
            Archive::Rar(reader) => reader.read_while(page.id,MAX_ENTRY,cancelled)?,
            Archive::Zip(zip) => {
                let entry = zip.by_index(page.id)?;
                let size = entry.size();
                ensure!(entry.is_file() && !entry.is_symlink() && !entry.encrypted() &&
                    entry.name() == page.name && (1..=MAX_ENTRY).contains(&size), "열 수 없는 압축 항목입니다.");
                let mut bytes = Vec::with_capacity(size.min(1024 * 1024) as usize);
                let mut bounded=entry.take(size+1);
                let mut buffer=[0u8;64*1024];
                loop {
                    ensure!(!cancelled(),"읽기가 중단됐습니다.");
                    let n=bounded.read(&mut buffer)?;
                    if n==0 {break;}
                    bytes.extend_from_slice(&buffer[..n]);
                }
                ensure!(bytes.len() as u64 == size, "그림 데이터가 손상됐습니다.");
                bytes
            }
            Archive::Seven(reader) => reader.read(page.id,MAX_ENTRY,cancelled)?,
        };
        Ok(data)
    }
}

impl Source for Document {
    fn prepare_image(&mut self,index:usize,priority:Priority,stop:&dyn Fn()->bool)->Result<bool> {
        self.pinned=None;
        let Some(bytes)=self.request(index,priority,stop)? else {return Ok(false);};
        self.pinned=Some((index,bytes));
        Ok(true)
    }

    fn release_image(&mut self) {self.pinned=None;}

    fn meta(&self) -> Meta { self.meta.clone() }

    fn measure(&mut self, index: usize) -> Result<Option<Size>> {
        if self.pages.get(index).context("잘못된 쪽입니다.")?.measured {
            return Ok(None);
        }
        let data=self.page_bytes(index)?;
        let actual=if self.pages[index].order.ends_with(".svg") {
            crate::epub::svg_size(&data).context("SVG 이미지를 확인하세요.")?
        } else {dimensions(&data)?};
        self.pages[index].measured = true;
        self.pages[index].tiled=bands::eligible(&data,actual);
        Arc::make_mut(&mut self.meta.sizes)[index] = actual;
        Ok(Some(actual))
    }

    fn tiled(&self,index:usize)->bool {self.pages.get(index).is_some_and(|p|p.tiled)}

    fn band(&mut self,index:usize,start:u32,bounds:Size,stop:&dyn Fn()->bool)->Result<Option<Raster>> {
        self.read_band(index,start,bounds,stop)
    }

    fn text(&mut self, index: usize) -> Result<Arc<Text>> {
        let page = self.pages.get(index).context("잘못된 쪽입니다.")?;
        let value = page.name.rsplit(['/', '\\']).next().unwrap_or("").nfc().collect();
        Ok(Arc::new(Text { images: 1, value, ..Text::default() }))
    }

    fn render(&mut self, index: usize, bounds: Size) -> Result<Raster> {
        let bytes = self.page_bytes(index)?;
        let (w, h) = bounds.raster();
        ensure!(w > 0 && h > 0, "잘못된 출력 크기입니다.");
        if self.pages[index].order.ends_with(".svg") {
            let pix=crate::epub::svg_pixels(&bytes,w,h,true).context("SVG 이미지를 그릴 수 없습니다.")?;
            return Ok(Raster::from_rgba(w,h,pix));
        }
        let image = if extended::recognized(&bytes) {
            extended::decode(&bytes, 65_536, 200_000, PIXEL_LIMIT)?
        } else {
            let mut decode = decoder(&bytes)?;
            let orientation = decode.orientation().unwrap_or(Orientation::NoTransforms);
            let (sw, sh) = decode.dimensions();
            if orientation == Orientation::NoTransforms && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                && (sh > 16_384 || u64::from(sw) * u64::from(sh) > 32_000_000)
                && let Some(page) = reduced_png(&bytes, w, h)? {
                return Ok(page);
            }
            let mut image = DynamicImage::from_decoder(decode)?;
            image.apply_orientation(orientation);
            image
        };
        let scaled = if image.width() == w && image.height() == h {
            image
        } else if w <= 180 || h <= 180 {
            image.thumbnail_exact(w, h)
        } else {
            image.resize_exact(w, h, image::imageops::FilterType::Triangle)
        };
        let mut rgba = scaled.into_rgba8();
        for pixel in rgba.pixels_mut() {
            let alpha = u32::from(pixel[3]);
            if alpha < 255 {
                for c in &mut pixel.0[..3] { *c = (255 - alpha + u32::from(*c) * alpha / 255) as u8; }
                pixel[3] = 255;
            }
        }
        Ok(Raster::from_rgba(w, h, rgba.into_raw()))
    }
}

// Long, non-interlaced webtoon PNGs are reduced a scanline at a time. Only the
// destination and one row of accumulators are kept, even for 100,000 source rows.
fn reduced_png(data: &[u8], w: u32, h: u32) -> Result<Option<Raster>> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let (sw, sh) = reader.info().size();
    if reader.info().interlaced || w > sw || h > sh { return Ok(None); }
    let (format, depth) = reader.output_color_type();
    ensure!(depth == png::BitDepth::Eight && format != png::ColorType::Indexed, "PNG 색 형식 오류");
    let channels = format.samples();
    let mut target = RgbaImage::new(w, h);
    let mut bins = vec![[0u64; 4]; w as usize];
    let cols: Vec<_> = (0..sw).map(|x| (u64::from(x) * u64::from(w) / u64::from(sw)) as usize).collect();
    for y in 0..sh {
        let row = reader.next_row()?.context("PNG 행을 읽을 수 없습니다.")?;
        for (&x, p) in cols.iter().zip(row.data().chunks_exact(channels)) {
            let (rgb, a) = match channels {
                1 => ([p[0]; 3], 255),
                2 => ([p[0]; 3], p[1]),
                3 => ([p[0],p[1],p[2]], 255),
                _ => ([p[0],p[1],p[2]], p[3]),
            };
            let alpha = u64::from(a);
            for (sum, c) in bins[x][..3].iter_mut().zip(rgb) {
                *sum += u64::from(c) * alpha + 255 * (255 - alpha);
            }
            bins[x][3] += 255;
        }
        let dest = u64::from(y) * u64::from(h) / u64::from(sh);
        if u64::from(y + 1) * u64::from(h) / u64::from(sh) != dest {
            for (x, sum) in bins.iter_mut().enumerate() {
                let avg = |n: usize| (sum[n] / sum[3].max(1)) as u8;
                target.put_pixel(x as u32, dest as u32, image::Rgba([avg(0), avg(1), avg(2), 255]));
                *sum = [0; 4];
            }
        }
    }
    Ok(Some(Raster::from_rgba(w, h, target.into_raw())))
}

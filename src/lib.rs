//! Native page sources used by the GPUI reader and the offline rendering checks.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

pub mod book_file;
pub mod preview_bytes;
pub mod thumbnail;
#[path = "audio/decoder.rs"]
pub mod audiobook;
#[path = "narration/neural/mod.rs"]
pub mod neural;

#[path = "reader/pdf.rs"]
pub mod pdf;
#[path = "reader/comic.rs"]
pub mod comic;
#[path = "reader/rar.rs"]
pub mod rar;
#[path = "reader/epub/mod.rs"]
pub mod epub;
#[path = "reader/curl.rs"]
pub mod curl;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

impl Size {
    pub fn fit(self, area: Self) -> Self {
        let ratio = (area.w / self.w).min(area.h / self.h);
        Size { w: (self.w * ratio).round().max(1.), h: (self.h * ratio).round().max(1.) }
    }

    pub fn raster(self) -> (u32, u32) {
        let scale = (4032. / self.w.max(self.h)).min((8_000_000. / (self.w * self.h)).sqrt()).min(1.);
        ((self.w * scale).round().max(1.) as u32, (self.h * scale).round().max(1.) as u32)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    pub page: usize,
    pub title: String,
    pub depth: u8,
}

#[derive(Clone, Debug)]
pub struct Meta {
    pub sizes: Arc<[Size]>,
    pub toc: Arc<[Chapter]>,
    pub locators: Arc<[(usize,usize)]>,
    /// A metadata-only cover was added before the first actual spine section.
    pub added_cover: bool,
}

impl Meta {
    pub fn resolve(&self, loc: (usize,usize)) -> usize {
        self.locators.partition_point(|&v| v <= loc).saturating_sub(1).min(self.sizes.len().saturating_sub(1))
    }
}

// Coordinates and text offsets use the logical page, independent of raster resolution.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x+self.w && y < self.y+self.h
    }
}

#[derive(Clone, Debug)]
pub struct Letter {
    pub rect: Rect,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum TextOrientation { Horizontal,Vertical,Clockwise,Flipped,CounterClockwise }

impl TextOrientation {
    pub fn vertical(self)->bool {
        matches!(self,Self::Vertical|Self::Clockwise|Self::CounterClockwise)
    }

    // In this coordinate system the next letter advances along +x. The
    // origin is immaterial for line breaks and gaps between neighbours.
    fn along_line(self,r:Rect)->Rect {
        match self {
            Self::Horizontal=>r,
            Self::Vertical=>Rect{x:r.y,y:r.x,w:r.h,h:r.w},
            Self::Clockwise=>Rect{x:r.y,y:-r.x-r.w,w:r.h,h:r.w},
            Self::Flipped=>Rect{x:-r.x-r.w,y:-r.y-r.h,..r},
            Self::CounterClockwise=>Rect{x:-r.y-r.h,y:r.x,w:r.h,h:r.w},
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Text {
    pub vertical: bool,
    pub orientations: Vec<(usize,TextOrientation)>,
    pub value: String,
    pub letters: Vec<Letter>,
    pub links: Vec<(Rect, usize)>,
    pub images: usize,
    /// Visible preview targets. IDs identify placements on this page, including their captions.
    pub illustrations: Vec<(Rect,usize)>,
    pub sites: Vec<(Rect,Arc<str>)>,
    pub cues: Vec<epub::Cue>,
    pub toggles: Vec<(Rect,epub::Toggle)>,
    pub voice: Vec<epub::Passage>,
}

impl Text {
    pub fn orientation(&self,offset:usize)->TextOrientation {
        let i=self.orientations.partition_point(|(start,_)|*start<=offset);
        if i>0 {self.orientations[i-1].1}
        else if self.vertical {TextOrientation::Vertical}
        else {TextOrientation::Horizontal}
    }

    pub fn push(&mut self, t: &str, rect: Rect) {
        let start = self.value.len();
        self.value.push_str(t);
        self.letters.push(Letter { start, end: self.value.len(), rect });
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.letters.iter().position(|l| l.rect.contains(x,y)).or_else(|| {
            self.letters.iter().enumerate().filter(|(_,c)| {
                let r = c.rect;
                if self.orientation(c.start).vertical() {(r.y-y).abs()<=r.h+2. && (r.x+r.w*0.5-x).abs()<=r.w*0.62}
                else {(r.x-x).abs()<=r.w+2. && (r.y+r.h*0.5-y).abs()<=r.h*0.62}
            }).min_by_key(|(_,c)| (if self.orientation(c.start).vertical() {(c.rect.y-y).abs()}else{(c.rect.x-x).abs()}*100.) as usize).map(|(i,_)|i)
        })
    }

    pub fn boxes(&self, start: usize, end: usize) -> Vec<Rect> {
        self.oriented_boxes(start,end).into_iter().map(|(r,_)|r).collect()
    }

    pub fn oriented_boxes(&self,start:usize,end:usize)->Vec<(Rect,TextOrientation)> {
        let mut result:Vec<(Rect,TextOrientation)>=vec![];
        for c in self.letters.iter().filter(|c| c.start < end && c.end > start) {
            let r = c.rect;
            let direction=self.orientation(c.start);
            if let Some((last,previous))=result.last_mut() && *previous==direction {
                let a=direction.along_line(*last);
                let b=direction.along_line(r);
                if (b.y-a.y).abs()<b.h*0.32 && b.x>=a.x && b.x-a.x-a.w<b.h*0.45 {
                    let x=last.x.min(r.x);
                    let y=last.y.min(r.y);
                    *last=Rect{x,y,w:(last.x+last.w).max(r.x+r.w)-x,h:(last.y+last.h).max(r.y+r.h)-y};
                    continue;
                }
            }
            result.push((r,direction));
        }
        result
    }

    pub fn matches(&self, query: &str) -> Vec<(usize,usize)> {
        if query.trim().is_empty() { return vec![] }
        let q = query.to_lowercase();
        let mut normal = String::new();
        let mut offsets = Vec::new();
        for (i,ch) in self.value.char_indices() {
            if ch.is_whitespace() && normal.ends_with(' ') { continue; }
            if ch.is_whitespace() { normal.push(' '); } else { normal.extend(ch.to_lowercase()); }
            offsets.resize(normal.len(), i);
        }
        offsets.push(self.value.len());
        normal.match_indices(&q).map(|(i,_)| (offsets[i], offsets[i+q.len()])).take(100).collect()
    }
}

pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Raster {
    pub fn from_rgba(width: u32, height: u32, mut pixels: Vec<u8>) -> Self {
        for p in pixels.as_chunks_mut::<4>().0 { p.swap(0,2); }
        Self { width, height, pixels }
    }
}

#[derive(Default)]
pub struct Positions {
    pub paths:Vec<String>,
    /// Chapter-relative page starts. Plain text uses a single range.
    pub utf16:Vec<u32>,
    /// Optional distance to an interior EPUB character for shared reading positions.
    pub interior:Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextPaint {
    Search,
    /// RRGGBBAA, including the opacity of the marker.
    Highlight(u32),
    /// Optional RRGGBB override. By default decorations inherit the glyph's ink.
    Underline(Option<u32>),
    Strike(Option<u32>),
}

#[derive(Clone, Debug)]
pub struct TextMark {
    pub bytes: std::ops::Range<usize>,
    pub paint: TextPaint,
}

pub trait Source {
    /// First book illustration for the navigation panel, without page text.
    fn navigation_art(&self) -> Option<Raster> { None }
    fn positions(&self)->Positions {Positions::default()}
    fn families(&self)->Vec<String> {vec![]}
    fn meta(&self) -> Meta;
    /// Viewer navigation can use page labels without replacing the document's structural headings.
    fn navigation_meta(&self) -> Meta { self.meta() }
    /// Keyboard entry points on other sheets of a paginated original chapter.
    fn chapter_links(&self) -> Vec<epub::ChapterLink> { Vec::new() }
    /// Title of the spine item shown in the thumbnail strip, independent of navigation anchors.
    fn chapter_title(&self, _page: usize) -> Option<&str> { None }
    fn prepare_image(&mut self,_index:usize,_priority:comic::Priority,_stop:&dyn Fn()->bool)->Result<bool> {Ok(true)}
    fn release_image(&mut self) {}
    fn measure(&mut self, _index: usize) -> Result<Option<Size>> { Ok(None) }
    fn tiled(&self,_index:usize)->bool {false}
    fn band(&mut self,_index:usize,_start:u32,_bounds:Size,_stop:&dyn Fn()->bool)->Result<Option<Raster>> {
        anyhow::bail!("분할 표시를 지원하지 않는 페이지입니다.")
    }
    fn text(&mut self, index: usize) -> Result<Arc<Text>>;
    fn search_text(&mut self, index: usize) -> Result<Arc<Text>> { self.text(index) }
    fn toggle(&mut self,_page:usize,_id:u64) {}
    fn has_audio(&self)->bool {false}
    fn audio(&mut self,_page:usize,_track:u64,_source:usize)->Result<Vec<u8>> {
        anyhow::bail!("오디오가 없는 문서입니다.")
    }
    /// Intrinsic display size before raster limits or vector supersampling.
    fn illustration_size(&self, _page: usize, _asset: usize) -> Option<Size> { None }
    fn illustration(&self, _page:usize, _asset:usize)->Result<(Raster,String)> {
        anyhow::bail!("이 형식에서 그림을 따로 열 수 없습니다.")
    }
    fn render(&mut self, index: usize, bounds: Size) -> Result<Raster>;
    /// Render only selectable glyphs in the requested colors. The viewer
    /// clips the same layer as the endpoints move, without reflowing the book.
    fn selection_layer(&mut self, _index: usize, _bounds: Size, _paper: u32, _ink: u32) -> Option<Raster> {
        None
    }
    /// Draw annotations and search matches from sorted, disjoint UTF-8 byte ranges.
    fn render_marked(&mut self, index: usize, bounds: Size, _marks: &[TextMark]) -> Result<Raster> {
        self.render(index, bounds)
    }
}

pub fn load(path: &Path) -> Result<Vec<u8>> {
    load_document(path, false, |len| Ok(vec![0; len]))
}

pub fn load_text(path: &Path) -> Result<Vec<u8>> {
    load_document(path, true, |len| Ok(vec![0; len]))
}

/// An owned snapshot of a PDF or EPUB. The parser never maps the source file.
pub enum BookBytes {
    Owned(Vec<u8>),
    Pages(memmap2::MmapMut),
}

impl From<Vec<u8>> for BookBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Owned(bytes)
    }
}

impl AsRef<[u8]> for BookBytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Owned(bytes) => bytes,
            Self::Pages(bytes) => bytes,
        }
    }
}

impl AsMut<[u8]> for BookBytes {
    fn as_mut(&mut self) -> &mut [u8] {
        match self {
            Self::Owned(bytes) => bytes,
            Self::Pages(bytes) => bytes,
        }
    }
}

pub fn load_book(path: &Path) -> Result<BookBytes> {
    load_document(path, false, |len| {
        // macOS retains freed large malloc blocks. Anonymous pages are released
        // when the last reader drops its snapshot, including after a parse error.
        #[cfg(target_os = "macos")]
        if len >= 1024 * 1024 {
            return Ok(BookBytes::Pages(memmap2::MmapMut::map_anon(len)?));
        }
        Ok(BookBytes::Owned(vec![0; len]))
    })
}

fn load_document<T: AsMut<[u8]>>(
    path: &Path,
    text: bool,
    allocate: impl FnOnce(usize) -> Result<T>,
) -> Result<T> {
    use std::io::Read;
    let file = book_file::open(path).context("파일을 찾을 수 없습니다. 저장소 연결을 확인하세요.")?;
    let info = file.metadata()?;
    ensure!(!text || info.len() <= 96 * 1024 * 1024, "텍스트 파일은 96 MiB까지 읽을 수 있습니다.");
    ensure!(info.is_file() && info.len() > 0 && info.len() <= 1024*1024*1024, "1 GiB 이하의 비어 있지 않은 문서를 선택하세요.");
    // Keep the source immutable for the parser, even if a remote drive is
    // unplugged or its file is replaced. Disjoint reads share one open handle.
    let mut storage = allocate(info.len() as usize)?;
    let data = storage.as_mut();
    #[cfg(unix)]
    if data.len()>=24*1024*1024 {
        use std::os::unix::fs::FileExt;
        std::thread::scope(|scope|->Result<()> {
            let chunk=data.len().div_ceil(3);
            let readers:Vec<_>=data.chunks_mut(chunk).enumerate().map(|(i,dst)| {
                let source=&file;
                scope.spawn(move ||source.read_exact_at(dst,(i*chunk) as u64))
            }).collect();
            for reader in readers {
                reader.join().map_err(|_|anyhow::anyhow!("도서를 읽지 못했습니다."))??;
            }
            Ok(())
        })?;
    } else {
        (&file).read_exact(data)?;
    }
    #[cfg(not(unix))]
    (&file).read_exact(data)?;
    let after=file.metadata()?;
    ensure!(after.len()==info.len() && after.modified().ok()==info.modified().ok(), "파일이 변경됐습니다. 다시 열어 주세요.");
    Ok(storage)
}

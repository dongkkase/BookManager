//! PDF rendering and text hit testing. Both consumers use the same page transform.
use crate::{Chapter, Meta, Raster, Rect, Size, Source, Text, TextOrientation};
use anyhow::{Context as _, Result, ensure};
use hayro::hayro_interpret::{self as hi, font::{Glyph, GlyphRun}, hayro_cmap::BfString, util::TransformExt};
use hayro::hayro_syntax::{object::{self, Array, Dict, ObjectIdentifier}, page::Page};
use hayro::kurbo::{BezPath, Rect as KRect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::{collections::{HashMap, HashSet}, sync::Arc};

pub use hayro::hayro_syntax::Pdf;

#[path = "pdf/cover.rs"]
mod cover;
pub use cover::{CatalogImage, catalog_cover, original_cover};

/// Read the optional XMP packet without loading a second copy of the document.
pub fn catalog_xmp(pdf: &Pdf, limit: usize) -> Option<String> {
    use std::io::Read as _;
    let root = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id())?;
    let stream = root.get::<object::Stream<'_>>(b"Metadata")?;
    let raw = stream.raw_data();
    if raw.len() > limit { return None; }
    if !stream.dict().contains_key(b"Filter") {
        return String::from_utf8(raw.into_owned()).ok();
    }
    if stream.dict().get::<object::Name<'_>>(b"Filter")?.as_ref() != b"FlateDecode" { return None; }
    let mut text = String::new();
    flate2::read::ZlibDecoder::new(raw.as_ref()).take(limit.saturating_add(1) as u64).read_to_string(&mut text).ok()?;
    (text.len() <= limit).then_some(text)
}

#[cfg(test)]
#[path="pdf/tests.rs"]
mod tests;

pub struct Document<'a> {
    pdf: &'a Pdf,
    cache: RenderCache<'a>,
    interpreter: hi::InterpreterSettings,
    meta: Meta,
    ids: HashMap<ObjectIdentifier,usize>,
    renders: usize,
}

fn decode(value: object::String<'_>) -> String {
    let s = value.as_bytes();
    if let Some(bytes) = s.strip_prefix(&[0xfe,0xff]) {
        let wide: Vec<u16> = bytes.as_chunks::<2>().0.iter().take(512).copied().map(u16::from_be_bytes).collect();
        return String::from_utf16_lossy(&wide);
    }
    String::from_utf8_lossy(&s[..s.len().min(2048)]).trim().to_string()
}

fn destination(node: &Dict<'_>, ids: &HashMap<ObjectIdentifier,usize>) -> Option<usize> {
    let dest: Array<'_> = node.get(b"Dest").or_else(|| node.get::<Dict<'_>>(b"A")?.get(b"D"))?;
    let id = dest.raw_iter().next()?.as_obj_ref()?;
    ids.get(&id.into()).copied()
}

fn outline(pdf: &Pdf, ids: &HashMap<ObjectIdentifier,usize>) -> Vec<Chapter> {
    let mut result = vec![];
    let mut seen = HashSet::new();
    let root: Option<Dict<'_>> = pdf.xref().get(pdf.xref().root_id());
    let mut stack = vec![];
    if let Some(first) = root.and_then(|r| r.get::<Dict<'_>>(b"Outlines"))
        .and_then(|n| n.get::<Dict<'_>>(b"First"))
    {
        stack.push((first, 0u8));
    }
    for _ in 0..10_000 {
        let Some((node, depth)) = stack.pop() else { break };
        if let Some(id) = node.obj_id() && !seen.insert(id) { continue; }
        if let Some(page) = destination(&node, ids)
            && let Some(title) = node.get::<object::String<'_>>(b"Title").map(decode)
        {
            result.push(Chapter { page, title, depth });
        }
        if let Some(next) = node.get::<Dict<'_>>(b"Next") { stack.push((next,depth)); }
        if depth < 12 && let Some(child) = node.get::<Dict<'_>>(b"First") { stack.push((child,depth+1)); }
    }
    result
}

impl<'a> Document<'a> {
    pub fn new(pdf: &'a Pdf) -> Result<Self> {
        Self::open(pdf,false)
    }

    pub fn first_page(pdf:&'a Pdf, bounds:Size) -> Result<Raster> {
        let mut doc=Self::open(pdf,true)?;
        doc.render(0,doc.meta.sizes[0].fit(bounds))
    }

    fn open(pdf:&'a Pdf,preview:bool) -> Result<Self> {
        ensure!((1..=200_000).contains(&pdf.pages().len()),"PDF 쪽수를 확인할 수 없습니다.");
        let mut ids = HashMap::new();
        let mut sizes = Vec::new();
        let count=if preview {1} else {pdf.pages().len()};
        for (index,page) in pdf.pages().iter().take(count).enumerate() {
            if let Some(id) = page.raw().obj_id() { ids.insert(id,index); }
            let (w,h) = page.render_dimensions();
            ensure!(w.is_finite() && h.is_finite() && w>0. && h>0., "PDF 쪽 크기가 올바르지 않습니다.");
            sizes.push(Size { w,h });
        }
        let mut interpreter = hi::InterpreterSettings::default();
        let default = interpreter.font_resolver.clone();
        interpreter.font_resolver = Arc::new(move |q| {
            use hi::font::FontQuery;
            if let FontQuery::Fallback(f) = &q && let Some(cid) = &f.character_collection
                && matches!(cid.family, hi::hayro_cmap::CidFamily::AdobeKorea1)
            {
                let bytes: &[u8] = if f.is_bold { include_bytes!("../../assets/Reader700.ttf") }
                    else { include_bytes!("../../assets/Reader500.ttf") };
                return Some((Arc::new(bytes),0))
            }
            default(q)
        });
        let toc=if preview {Vec::new()} else {outline(pdf,&ids)};
        let meta = Meta { toc: toc.into(), sizes: sizes.into(), locators: Arc::from([]), added_cover:false };
        Ok(Self { pdf, cache: RenderCache::new(), interpreter, meta, ids, renders: 0 })
    }

    fn page(&self, index: usize) -> Result<&'a Page<'a>> {
        self.pdf.pages().get(index).context("존재하지 않는 PDF 쪽입니다.")
    }
}

impl Source for Document<'_> {
    fn meta(&self) -> Meta { self.meta.clone() }

    fn render(&mut self, index: usize, bounds: Size) -> Result<Raster> {
        let page = self.page(index)?;
        let (width,height) = page.render_dimensions();
        let (w,h) = bounds.raster();
        // Clear the decoded resource cache periodically, including on long image-only volumes.
        if self.renders >= 16 {
            self.cache = RenderCache::new();
            self.renders = 0;
        }
        self.renders += 1;
        let output = hayro::render(page, &self.cache, &self.interpreter,
            &RenderSettings { force_image_interpolation: true, ..Default::default() },
            &PixmapSettings {
                x_scale: (w as f32+0.01)/width, y_scale: (h as f32+0.01)/height, bg_color: WHITE,
            });
        ensure!(output.width() > 0 && output.height() > 0, "PDF 쪽을 그리지 못했습니다.");
        Ok(Raster::from_rgba(output.width() as u32, output.height() as u32, output.data_as_u8_slice().to_vec()))
    }

    fn text(&mut self, index: usize) -> Result<Arc<Text>> {
        let page = self.page(index)?;
        let (width,height) = page.render_dimensions();
        let mut words = Extract(Text::default());
        let initial = page.initial_transform(true).to_kurbo();
        if let Some(links) = page.raw().get::<Array<'_>>(b"Annots") {
            for item in links.filter_iter::<Dict<'_>>().take(1200) {
                if let Some(target) = destination(&item, &self.ids)
                    && let Some(bounds) = item.get::<Array<'_>>(b"Rect")
                {
                    let coords: Vec<_> = bounds.iter::<f32>().take(4).collect();
                    if let [x,y,u,v] = coords[..] {
                        let r = initial.transform_rect_bbox(KRect::new(x.into(),y.into(),u.into(),v.into()).abs());
                        words.0.links.push((Rect { x:r.x0 as f32,y:r.y0 as f32,w:r.width() as f32,h:r.height() as f32 },target));
                    }
                }
            }
        }
        let cache = hi::InterpreterCache::new();
        let mut state = hi::Context::new(initial,KRect::new(0.,0.,width.into(),height.into()),
            &cache,page.xref(),self.interpreter.clone());
        hi::interpret_page(page, &mut state, &mut words);
        Ok(Arc::new(words.0))
    }
}

struct Extract(Text);

impl hi::Device<'_> for Extract {
    fn draw_path(&mut self, _: &BezPath, _: hi::DrawProps<'_>, _: &hi::DrawMode) {}
    fn push_clip_path(&mut self, _: &hi::ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<hi::SoftMask<'_>>, _: hi::BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: hi::Image<'_, '_>, _: hi::ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: hi::DrawProps<'_>, _: &hi::DrawMode) {
        for g in run.glyphs() {
            if self.0.letters.len() >= 120_000 { break; }
            let Some(value) = g.as_unicode() else { continue };
            let advance = match &**g {
                Glyph::Outline(outline) => outline.advance_width(),
                Glyph::Type3(t) => t.advance_width(),
            }.unwrap_or(650.);
            let affine = props.transform*g.transform();
            let r = affine.transform_rect_bbox(KRect::new(0., -190., advance.max(80.) as f64, 810.));
            let rect = Rect {x:r.x0 as f32,y:r.y0 as f32,w:r.width() as f32,h:r.height() as f32};
            let [a,b,c,d,_,_]=affine.as_coeffs();
            let upright=run.writing_mode()==hi::hayro_cmap::WritingMode::Vertical;
            let (dx,dy)=if upright {(-c,-d)}else{(a,b)};
            let orientation=if dx.abs()>=dy.abs() {
                if dx>=0. {TextOrientation::Horizontal}else{TextOrientation::Flipped}
            } else if dy<0. {TextOrientation::CounterClockwise}
            else if upright {TextOrientation::Vertical}
            else {TextOrientation::Clockwise};
            if let Some(prev) = self.0.letters.last() {
                let last=orientation.along_line(prev.rect);
                let current=orientation.along_line(rect);
                if self.0.orientation(prev.start)!=orientation || (last.y-current.y).abs()>last.h*0.62 {
                    self.0.value.push('\n');
                } else if current.x-last.x-last.w>current.h*0.19 && !self.0.value.ends_with(' ') {
                    self.0.value.push(' ');
                }
            }
            if self.0.orientations.last().is_none_or(|&(_,v)|v!=orientation) {
                if self.0.orientations.is_empty() {self.0.vertical=orientation.vertical();}
                self.0.orientations.push((self.0.value.len(),orientation));
            }
            match value {
                BfString::Char(c) => self.0.push(c.encode_utf8(&mut [0;4]),rect),
                BfString::String(s) => self.0.push(&s,rect),
            }
        }
    }
}

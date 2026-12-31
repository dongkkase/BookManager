//! Reflowable and fixed-layout EPUB. HTML/CSS are parsed as data, then shaped and painted by Rust.
mod container;
mod fixed;
mod actions;
mod sound;
mod checks;
pub use checks::Toggle;
pub use sound::{Cue,Track};
pub use actions::{video,embedded_video};
use actions::Target;
mod screen;
mod spoken;
mod shared_text;
pub use spoken::{Passage,Reading};
pub use screen::Screen;
mod css;
mod lists;
mod flow;
mod decor;
mod font;
pub use font::{Typeface,BUNDLED,installed_families};
mod plain;
mod marks;
mod typography;
mod vertical;
pub use typography::Typography;
pub use plain::PlainText;
pub use plain::decode as decode_text;
mod picture;
mod sources;
mod woff;
pub use woff::unpack as unpack_font;
#[cfg(test)]
mod tests;
#[cfg(feature = "layout-audit")]
mod audit;

use crate::{Chapter,Letter,Meta,Raster,Rect,Size,Source,Text};
use anyhow::{Context,Result,ensure};
use container::Package;
pub use container::{declared_cover,inspect_cover,resolve,Package as Publication};
pub use picture::{svg_pixels,svg_size};
pub use container::spine_text;
use flow::Typesetter;
use font::{Fonts,Glyph,Painter,UNDERLINE};
use picture::Pictures;
use scraper::Selector;
use std::{collections::HashMap,sync::Arc};
use tiny_skia::{Pixmap,Paint,Color,Transform};

/// Continuous reading keeps the window height and the width of the HTML
/// article separate from the page frame used to estimate section breaks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollLayout {
    pub width: f32,
    pub screen_height: f32,
    pub height_fit: bool,
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Layout {
    pub width:f32,
    pub height:f32,
    pub scroll: Option<ScrollLayout>,
    pub pad_x:f32,
    pub pad_y:f32,
    pub font_size:f32,
    pub typeface:Typeface,
    pub typography:Option<Typography>,
    pub leading:f32,
    pub sans:bool,
    pub optimized:bool,
    pub tint:bool,
    pub paper:u32,
    pub ink:u32,
}

impl Default for Layout {
    fn default()->Self {
        Self{width:526.,height:779.,scroll:None,pad_x:40.,pad_y:40.,font_size:16.,leading:1.2,
            typeface:Typeface::default(),typography:None,sans:false,optimized:false,tint:false,paper:0xffffff,ink:0}
    }
}

struct PlacedPicture {
    asset: usize,
    rect: Rect,
    preview: Option<Box<str>>,
}

struct Page {
    shared_text:shared_text::SharedText,
    loc:(usize,usize),
    frame:Option<Rect>,
    paper:u32,
    pictures:Vec<PlacedPicture>,
    tall_artwork:bool,
    consumed:f32,
    last_blank_line:Option<f32>,
    decor:Vec<(Rect,decor::Surface)>,
    wall:Option<decor::Surface>,
    glyphs:Vec<Glyph>,
    shadows:Vec<(std::ops::Range<usize>,css::TextShadow)>,
    furniture:Vec<Glyph>,
    value:String,
    links:Vec<(Rect,usize)>,
    sites:Vec<(Rect,Arc<str>)>,
    cues:Vec<Cue>,
    toggles:Vec<(Rect,Toggle)>,
    voice:Vec<Passage>,
}

/// An internal hyperlink reachable from the same source document, even
/// when its line is in another column of the paginated chapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChapterLink {
    pub page: usize,
    pub slot: usize,
    pub target: usize,
}

impl Page {
    fn new(section:usize,offset:usize,paper:u32)->Self {
        Self{shared_text:Default::default(),loc:(section,offset),frame:None,paper,pictures:vec![],tall_artwork:false,consumed:0.,last_blank_line:None,decor:vec![],wall:None,glyphs:vec![],shadows:vec![],furniture:vec![],value:String::new(),links:vec![],sites:vec![],cues:vec![],toggles:vec![],voice:vec![]}
    }

    fn empty(&self)->bool {self.glyphs.is_empty() && self.pictures.is_empty() && self.decor.is_empty() && self.links.is_empty()}

    fn text(&self)->Text {
        let mut letters=Vec::with_capacity(self.glyphs.len());
        for (i,g) in self.glyphs.iter().enumerate() {
            let start=g.offset as usize;
            let end=self.glyphs.get(i+1).map_or(self.value.len(),|g|g.offset as usize);
            if start>=end {continue;}
            let end=start+self.value[start..end].trim_end_matches('\n').len();
            if let Some(rect)=self.visible_rect(g.bounds()) {
                letters.push(Letter{rect,start,end});
            }
        }
        let vertical=self.glyphs.iter().any(|g|g.flags&(vertical::UPRIGHT|vertical::SIDEWAYS)!=0);
        Text{vertical,orientations:vec![],letters,value:self.value.clone(),voice:self.voice.clone(),links:self.links.clone(),images:self.pictures.len(),
            illustrations:self.pictures.iter().enumerate().filter(|(_, p)| p.preview.is_some())
                .filter_map(|(slot, p)| Some((self.visible_rect(p.rect)?, slot))).collect(),
            sites:self.sites.clone(),cues:self.cues.clone(),toggles:self.toggles.clone()}
    }
}

/// A parsed spine can be completely blank. Treat it separately from broken
/// containers so the reader can explain the result without changing progress.
#[derive(Debug)]
pub struct EmptyContent;

impl std::fmt::Display for EmptyContent {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        f.write_str("이 EPUB에는 표시할 본문이나 그림이 없습니다.")
    }
}

impl std::error::Error for EmptyContent {}

pub struct Document {
    package:Package,
    changed:std::collections::HashSet<u64>,
    fonts:Fonts,
    pictures:Pictures,
    painter:Painter,
    pages:Vec<Page>,
    headings:Arc<[Chapter]>,
    meta:Meta,
    layout:Layout,
}

fn color(c:u32)->Color {Color::from_rgba8((c>>16) as u8,(c>>8) as u8,c as u8,255)}

fn rectangle(pix:&mut Pixmap,r:Rect,ink:u32,scale:f32) {
    let Some(rc)=tiny_skia::Rect::from_xywh(r.x*scale,r.y*scale,r.w*scale,r.h*scale) else {return;};
    let mut paint=Paint::default();
    paint.set_color(color(ink));
    pix.fill_rect(rc,&paint,Transform::identity(),None);
}

impl Document {
    pub fn new(bytes: impl Into<crate::BookBytes>, layout: Layout) -> Result<Self> {
        Self::with_package(Package::new(bytes.into())?, layout)
    }

    pub fn first_page(bytes: impl Into<crate::BookBytes>, bounds: Size) -> Result<Raster> {
        let mut doc = Self::with_package(Package::read(bytes.into(), true)?, Layout::default())?;
        let page = doc.meta.sizes.first().context("EPUB 첫 쪽이 없습니다.")?;
        doc.render(0, page.fit(bounds))
    }

    fn with_package(mut package: Package, layout: Layout) -> Result<Self> {
        let fonts=Fonts::new(&mut package);
        let mut doc=Self {package,changed:Default::default(),fonts,pictures:Pictures::default(),painter:Painter::default(),
            pages:vec![],headings:Arc::from([]),meta:Meta{sizes:Arc::from([]),toc:Arc::from([]),locators:Arc::from([]),added_cover:false},layout};
        doc.reflow(layout)?;
        Ok(doc)
    }

    pub fn reflow(&mut self,layout:Layout)->Result<()> {
        let original = Layout {
            width: layout.width, height: layout.height, pad_x: layout.pad_x, pad_y: layout.pad_y,
            scroll: layout.scroll.map(|s| ScrollLayout { width: layout.width, ..s }), ..Layout::default()
        };
        if !self.compose(layout,original)? {self.compose(original,original)?;}
        Ok(())
    }

    // A book of artwork may have no text layout at all. Keep the same package,
    // resources and checkbox state when retrying the original presentation.
    fn compose(&mut self,mut layout:Layout,mut original:Layout)->Result<bool> {
        ensure!((80.0..=8192.).contains(&layout.width) && (100.0..=8192.).contains(&layout.height),
            "책 화면 크기가 올바르지 않습니다.");
        layout.pad_x=layout.pad_x.clamp(0.,(layout.width-40.)/2.);
        layout.pad_y=layout.pad_y.clamp(0.,(layout.height-40.)/2.);
        original.pad_x=layout.pad_x;
        original.pad_y=layout.pad_y;
        self.fonts.activate(&mut layout);
        let physical=layout;
        let layout=physical.logical();
        let mut shaper=self.fonts.shaper();
        let mut flow=Typesetter {
            pages:vec![],targets:HashMap::new(),links:vec![],glyph_count:0,layout,
            fonts:&mut shaper,images:&mut self.pictures,archive:&mut self.package.archive,
        };
        let mut sizes = Vec::new();
        let mut headings=vec![];
        let mut chapter_names = HashMap::new();
        for (path, title, _) in &self.package.toc {
            let file = path.split('#').next().unwrap_or_default();
            if !title.trim().is_empty() {
                chapter_names.entry(file.to_lowercase()).or_insert(title.as_str());
            }
        }
        let mut restored=std::collections::HashSet::new();
        let mut running_content=false;
        let body=Selector::parse("body").unwrap();
        let titles = ["title", "h1", "h2"].map(|tag| Selector::parse(tag).unwrap());
        let styles=Selector::parse("link[href],style").unwrap();
        let mut cache=HashMap::new();
        // Repacked series often have hundreds of byte-identical stylesheets.
        // Share the parsed cascade only when it cannot contain relative URLs.
        let mut distinct=HashMap::new();
        let mut stylesheets=HashMap::new();
        for (path,css) in &self.package.styles {
            let first=distinct.entry(css.as_ptr()).or_insert_with(|| {
                let relative=css.as_bytes().windows(4).any(|s|s.eq_ignore_ascii_case(b"url("));
                (!relative).then_some(path.as_str())
            });
            stylesheets.insert(path.as_str(),(first.unwrap_or(path.as_str()),css.as_ref()));
        }
        for (i,section) in self.package.spine.iter().enumerate() {
            let (mut html,has_inline)=sound::document(&section.html);
            let labels=if section.html.contains("checkbox") || section.html.contains("CHECKBOX") {
                checks::prepare(i,&mut html,&self.changed)
            } else {checks::Labels::default()};
            let Some(root)=html.select(&body).next() else {continue};
            let mut sources=vec![];
            for el in html.select(&styles).take(128) {
                if el.value().name()=="style" {
                    let content=el.text().collect::<String>();
                    if content.len()<1024*1024 {sources.push((String::new(),content));}
                } else if let Some(path)=el.attr("href").and_then(|link|resolve(&section.path,link))
                    && let Some(key)=flow.archive.canonical(&path)
                    && let Some(&(base,_))=stylesheets.get(key)
                {
                    sources.push((base.to_owned(),String::new()));
                }
            }
            if cache.len()>32 {cache.clear();}
            sources.sort_by_key(|(path,_)|path.is_empty());
            let sources=Arc::new(sources);
            let start=flow.pages.len();
            let sounds=sound::Map::build(i,&section.path,root,flow.archive,&self.package.overlays,has_inline);
            let mut restore=false;
            loop {
                let mode=if restore {original}else{layout};
                let viewport=if mode.optimized {None}else{section.layout.viewport(&html)};
                flow.layout=if let Some(v)=viewport {Layout{width:v.w,height:v.h,pad_x:0.,pad_y:0.,..mode}}else{mode};
                let dimensions=viewport.map(|v|(v.w.to_bits(),v.h.to_bits()));
                let key=(sources.clone(),self.fonts.inline_fonts(&section.path).then_some(i),dimensions,restore);
                let sheet=cache.entry(key).or_insert_with_key(|(sources,_,_,_)|{
                    let mut sheet=css::Sheet::new(self.fonts.names(sources,&section.path));
                    sheet.fixed=viewport.is_some();
                    for (path,inline) in sources.iter() {
                        if path.is_empty() {sheet.add(inline,flow.layout,path);}
                        else if let Some((_,style))=stylesheets.get(path.as_str()) {sheet.add(style,flow.layout,path);}
                    }
                    sheet.compile();
                    sheet
                });
                flow.section(i,section,root,sheet,&sounds,&labels)?;
                let empty=flow.pages[start..].iter().all(|p|p.empty() && p.wall.is_none());
                if !restore && empty && (mode.optimized || mode.tint) {
                    // A theme or a text-only layout may suppress the only image
                    // in a chapter. Retry that chapter with its own CSS colors.
                    flow.pages.truncate(start);
                    restore=true;
                    continue;
                }
                if restore && empty && layout.optimized {
                    // Authored blank leaves belong to the original spread.
                    flow.pages.truncate(start);
                    break;
                }
                if let Some(v)=viewport {
                    for page in &mut flow.pages[start..] {page.fit_viewport(v,mode);}
                }
                let pages = &mut flow.pages[start..];
                let count = pages.len();
                for (index, page) in pages.iter_mut().enumerate() {
                    let h = if mode.continuous() && !mode.optimized {
                        page.original_scroll_height(mode, index == 0, index + 1 == count)
                    } else { physical.height };
                    sizes.push(Size { w: physical.width, h });
                }
                if restore {
                    restored.extend(start..flow.pages.len());
                } else if !empty && (i!=0 || !self.package.added_cover) {
                    running_content=true;
                }
                break;
            }
            if flow.pages.len()>start {
                let title = chapter_names.get(&section.path.to_lowercase()).map(|s| s.to_string())
                    .or_else(|| titles.iter().find_map(|query| html.select(query).next().map(|el| el.text().collect::<String>())))
                    .unwrap_or_default();
                let name = if title.trim().is_empty() {
                    section.path.rsplit('/').next().unwrap_or_default()
                } else { title.trim() };
                let name = name.chars().take(128).collect::<String>();
                if !layout.continuous() && layout.heading()>0. && !restore && !name.is_empty() {
                    flow.add_label(start, &name, true);
                }
                headings.push(Chapter{title:if name.is_empty(){format!("{}장",i+1)}else{name},depth:0,page:start});
            }
        }
        if layout.optimized && !running_content && (flow.pages.is_empty() || !restored.is_empty()) {
            return Ok(false);
        }
        ensure!(!flow.pages.is_empty(),EmptyContent);
        let count=flow.pages.len();
        if physical.continuous() && physical.optimized {
            for (index, page) in flow.pages.iter_mut().enumerate() {
                if !restored.contains(&index) {
                    sizes[index] = page.optimized_section(physical, index == 0, index + 1 == count);
                }
            }
        }
        if physical.vertical() {
            for (i,page) in flow.pages.iter_mut().enumerate() {
                if !restored.contains(&i) {page.vertical_positions(physical.width);}
            }
        }
        if !physical.continuous() && physical.folio()>0. {
            flow.layout=physical;
            for page in 0..count {
                if restored.contains(&page) {continue;}
                flow.add_label(page, &(page + 1).to_string(), false);
            }
        }
        let target=|path:&str|flow.targets.get(path)
            .or_else(||flow.targets.get(path.split('#').next()?)).copied().filter(|&i|i<count);
        for page in &mut flow.pages {
            if page.frame.is_some() {
                let mut visible=std::mem::take(&mut page.links);
                visible.retain_mut(|(rect,_)|{
                    let Some(r)=page.visible_rect(*rect) else {return false;};
                    *rect=r;
                    true
                });
                page.links=visible;
            }
            page.links.retain_mut(|(rect,id)|{
                let mut item=flow.links.get(*id);
                if let Some(Target::Sound(signal,next))=item {
                    page.cues.push(Cue{rect:*rect,tracks:signal.tracks.clone(),active:signal.active,button:signal.button});
                    item=next.as_deref();
                }
                match item {
                    Some(Target::Page(path))=>if let Some(index)=target(path) {*id=index;return true;},
                    Some(Target::Toggle(t))=>page.toggles.push((*rect,*t)),
                    Some(Target::Site(url))=>page.sites.push((*rect,url.clone())),
                    _=>{}
                }
                false
            });
        }
        let toc:Vec<_>=self.package.toc.iter().filter_map(|(path,name,depth)|{
            Some(Chapter{page:target(path)?,title:name.clone(),depth:*depth})
        }).collect();
        self.headings = headings.into();
        let toc = if toc.is_empty() { self.headings.clone() } else { toc.into() };
        self.meta=Meta {
            sizes: sizes.into(),toc,
            locators:flow.pages.iter().map(|p|p.loc).collect(),
            added_cover:self.package.added_cover,
        };
        self.pages=flow.pages;
        self.layout=physical;
        Ok(true)
    }

    pub fn author(&self) -> &str { &self.package.author }

    pub fn layout(&self)->Layout {self.layout}
}

impl Source for Document {
    fn navigation_art(&self) -> Option<Raster> {
        let picture = self.pages.iter().find_map(|p| p.pictures.first())?;
        self.pictures.navigation_art(picture.asset)
    }
    fn meta(&self)->Meta {self.meta.clone()}

    fn chapter_links(&self) -> Vec<ChapterLink> {
        if self.layout.optimized || self.layout.continuous() { return Vec::new(); }
        let mut links = Vec::new();
        for (page, sheet) in self.pages.iter().enumerate() {
            if sheet.links.is_empty() { continue; }
            let chapter = |p: &Page| p.loc.0 == sheet.loc.0;
            if !(page > 0 && chapter(&self.pages[page - 1]) || self.pages.get(page + 1).is_some_and(chapter)) {
                continue;
            }
            // The active sheet already exposes all its controls. Only the
            // first and last links can receive Tab across a page boundary.
            let entries = sheet.links.iter().take(512).enumerate();
            let order = |(a, (r, _)): &(usize, &(Rect, usize)), (b, (s, _)): &(usize, &(Rect, usize))| {
                r.y.total_cmp(&s.y).then(r.x.total_cmp(&s.x)).then(a.cmp(b))
            };
            if let Some((slot, &(_, target))) = entries.clone().min_by(order) {
                links.push(ChapterLink { page, slot, target });
                if let Some((last, &(_, target))) = entries.max_by(order) && last != slot {
                    links.push(ChapterLink { page, slot: last, target });
                }
            }
        }
        links
    }

    fn chapter_title(&self, page: usize) -> Option<&str> {
        if page >= self.pages.len() { return None; }
        let end = self.headings.partition_point(|chapter| chapter.page <= page);
        self.headings[..end].last().map(|chapter| chapter.title.as_str())
    }

    fn families(&self)->Vec<String> {self.fonts.choices()}

    fn text(&mut self,index:usize)->Result<Arc<Text>> {
        Ok(Arc::new(self.pages.get(index).context("범위를 벗어난 쪽입니다.")?.text()))
    }

    fn search_text(&mut self, index: usize) -> Result<Arc<Text>> {
        let page = self.pages.get(index).context("범위를 벗어난 쪽입니다.")?;
        Ok(Arc::new(Text { value: page.value.clone(), ..Text::default() }))
    }

    fn positions(&self)->crate::Positions {
        let paths=self.package.spine.iter().map(|s|s.path.clone()).collect();
        let mut section=None;
        let mut units=0u32;
        let mut interior=Vec::with_capacity(self.pages.len());
        let utf16=self.pages.iter().map(|page|{
            if section!=Some(page.loc.0) {section=Some(page.loc.0);units=0;}
            let start=units;
            interior.push(if start==0 {0}else{page.shared_text.interior()});
            units+=page.shared_text.units;
            start
        }).collect();
        crate::Positions{paths,utf16,interior}
    }

    fn toggle(&mut self,page:usize,id:u64) {
        if self.pages.get(page).is_some_and(|p|p.toggles.iter().any(|(_,t)|t.id==id)) && !self.changed.insert(id) {
            self.changed.remove(&id);
        }
    }

    fn has_audio(&self)->bool {self.pages.iter().any(|p|!p.cues.is_empty())
        || self.package.spine.iter().any(|s|s.html.contains("<audio"))}

    fn audio(&mut self,page:usize,track:u64,source:usize)->Result<Vec<u8>> {
        let cue=self.pages.get(page).context("오디오가 없는 쪽입니다.")?.cues.iter()
            .flat_map(|c|c.tracks.iter()).find(|t|t.id==track).context("이 쪽에 없는 오디오입니다.")?;
        self.package.archive.sound(cue.sources.get(source).context("오디오 대상을 찾지 못했습니다.")?)
    }

    fn illustration_size(&self, page: usize, slot: usize) -> Option<Size> {
        let picture = self.pages.get(page)?.pictures.get(slot)?;
        picture.preview.as_ref()?;
        self.pictures.natural_size(picture.asset)
    }

    fn illustration(&self, page: usize, slot: usize) -> Result<(Raster, String)> {
        let (asset, alt) = self.pages.get(page).and_then(|p| p.pictures.get(slot))
            .and_then(|picture| Some((picture.asset, picture.preview.as_deref()?)))
            .context("표시 중인 쪽의 그림을 찾을 수 없습니다.")?;
        let raster = self.pictures.enlarge(asset).context("그림을 확대할 수 없습니다.")?;
        Ok((raster, alt.to_owned()))
    }

    fn render(&mut self,index:usize,bounds:Size)->Result<Raster> {
        self.render_marked(index, bounds, &[])
    }

    fn selection_layer(&mut self, index: usize, bounds: Size, paper: u32, ink: u32) -> Option<Raster> {
        let page = self.pages.get(index)?;
        page.selection_layer(self.meta.sizes[index], bounds, paper, ink, &mut self.painter, &self.fonts)
    }

    fn render_marked(&mut self, index: usize, bounds: Size, marks: &[crate::TextMark]) -> Result<Raster> {
        let page=self.pages.get(index).context("범위를 벗어난 쪽입니다.")?;
        let (w,h)=bounds.raster();
        let size = self.meta.sizes[index];
        let scale = (w as f32 / size.w).min(h as f32 / size.h);
        let mut pix=Pixmap::new(w,h).context("쪽을 그릴 수 없습니다.")?;
        pix.fill(color(page.paper));
        if let Some(wall)=page.wall {
            let rect=page.frame.unwrap_or(Rect{x:self.layout.pad_x,y:self.layout.pad_y,
                w:size.w-2.*self.layout.pad_x,h:size.h-2.*self.layout.pad_y});
            wall.paint(&mut pix,rect,scale,&self.pictures);
        }
        for &(rect,surface) in &page.decor {surface.paint(&mut pix,rect,scale,&self.pictures);}
        for picture in &page.pictures {self.pictures.paint(&mut pix,picture.asset,picture.rect,scale);}
        let mut shadow_budget=2*w as usize*h as usize;
        for (range,shadow) in &page.shadows {
            self.painter.shadow(&self.fonts,&mut pix,&page.glyphs[range.clone()],*shadow,scale,&mut shadow_budget);
        }
        let glyphs = page.marked_glyphs(&mut pix, scale, self.layout.optimized, marks);
        for glyph in glyphs.iter().chain(&page.furniture) {
            self.painter.paint(&self.fonts,&mut pix,glyph,scale);
            if glyph.flags&(vertical::UPRIGHT|vertical::SIDEWAYS)!=0 {
                let rect=glyph.bounds();
                for (flag,at) in [(UNDERLINE,0.94),(font::STRIKE,0.5)] {
                    if glyph.flags&flag!=0 {
                        rectangle(&mut pix,Rect{x:rect.x+rect.w*at,y:rect.y,w:(glyph.size*0.06).max(1.),
                            h:rect.h+0.25},glyph.ink,scale);
                    }
                }
                continue;
            }
            if glyph.flags&font::STRIKE!=0 {
                rectangle(&mut pix,Rect{x:glyph.x,y:glyph.y-glyph.size*0.3,w:glyph.advance+0.25,
                    h:(glyph.size*0.055).max(1.)},glyph.ink,scale);
            }
            if glyph.flags&UNDERLINE!=0 {
                rectangle(&mut pix,Rect{x:glyph.x,y:glyph.y+glyph.size*0.12,w:glyph.advance+0.25,
                    h:(glyph.size*0.06).max(1.)},glyph.ink,scale);
            }
        }
        if let Some(frame)=page.frame {
            fixed::clip(&mut pix,frame,scale,self.layout.paper);
        }
        Ok(Raster::from_rgba(w,h,pix.take()))
    }
}

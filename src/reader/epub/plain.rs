//! Plain text shares the reader's font selection, shaping, painting and paper settings.
//! The page index stores byte offsets. Glyphs are shaped only for requested pages.
use super::{Chapter, Layout, Meta, Page, Pixmap, Raster, Size, Source, Text, color};
use super::css::Style;
use super::font::{Fonts, Painter};
use anyhow::{Context, Result, ensure};
use std::{ops::Range, sync::Arc};
use unicode_linebreak::linebreaks;
use unicode_segmentation::UnicodeSegmentation;

pub struct PlainText {
    text: String,
    fonts: Fonts,
    painter: Painter,
    layout: Layout,
    meta: Meta,
    lines: Vec<u32>,
    page_starts: Vec<u32>,
    cached: Option<(usize, Page)>,
}

pub fn decode(bytes: Vec<u8>) -> Result<String> {
    ensure!(bytes.len() <= 96 * 1024 * 1024, "텍스트 파일이 너무 큽니다.");
    let mut text = if let Some((encoding, offset)) = encoding_rs::Encoding::for_bom(&bytes) {
        let (value, invalid) = encoding.decode_without_bom_handling(&bytes[offset..]);
        ensure!(!invalid, "텍스트 인코딩을 확인하세요.");
        value.into_owned()
    } else {
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => {
                let (value, _, invalid) = encoding_rs::EUC_KR.decode(e.as_bytes());
                ensure!(!invalid, "UTF-8, UTF-16 또는 한글 완성형 문서를 선택해 주세요.");
                value.into_owned()
            }
        }
    };
    ensure!(!text.trim().is_empty() && !text.contains('\0'), "읽을 수 있는 텍스트가 없습니다.");
    if text.contains('\r') { text = text.replace("\r\n", "\n").replace('\r', "\n"); }
    if text.contains('\t') { text = text.replace('\t', "    "); }
    ensure!(text.len() <= 192 * 1024 * 1024, "변환한 본문이 너무 큽니다.");
    Ok(text)
}

fn paragraph_ends(content: &str) -> bool {
    content.split_once('\n').is_some_and(|(_, rest)| rest.contains('\n'))
}

fn text_style(layout: Layout) -> Style {
    let mut style = Style::root(layout);
    style.language = layout.typesetting().and_then(|t| t.language);
    style
}

// The web reader estimates page turns from character counts, but a long
// unbroken line can be wider than that estimate. Keep the measured rows too,
// so a page break never cuts off text at the bottom of the paper.
struct Pagination {
    columns: usize,
    budget: f32,
    available: f32,
    vertical: bool,
    estimated: f32,
    measured: f32,
    starts: Vec<u32>,
}

impl Pagination {
    fn new(layout: Layout, width: f32, height: f32) -> Self {
        let unit = layout.unit();
        let guard = 28. * unit;
        let (across, down) = if layout.vertical() {
            ((width - guard).max(220. * unit), height.max(160. * unit))
        } else {
            (width.max(160. * unit), (height - guard).max(220. * unit))
        };
        let glyph = if layout.typesetting().is_some_and(|t| t.character_wrap) { 1. } else { 0.62 };
        let advance = layout.font_size * glyph + layout.typesetting().map_or(0., |t| t.spacing);
        let line = layout.font_size * layout.leading;
        Self {
            columns: (across / advance.max(6. * unit)).floor().max(12.) as usize,
            budget: ((down / line.max(10. * unit)).floor() * 0.96).floor().max(8.),
            available: (height / line).max(1.),
            vertical: layout.vertical(),
            estimated: 0.,
            measured: 0.,
            starts: vec![0],
        }
    }

    fn next_page(&mut self, row: usize) -> Result<()> {
        ensure!(self.starts.len() < 500_000, "텍스트의 쪽수가 너무 많습니다.");
        self.starts.push(row as u32);
        self.estimated = 0.;
        self.measured = 0.;
        Ok(())
    }

    fn add(&mut self, rows: Range<usize>, cost: f32, mut gap: f32) -> Result<()> {
        // The estimate charges for a blank line in either direction. In
        // vertical text the actual top margin shortens columns instead.
        let mut margin = if self.vertical { 0. } else { gap };
        let count = rows.len() as f32;
        if cost <= self.budget && count <= self.available + 0.001 {
            if self.estimated + gap + cost > self.budget || self.measured + margin + count > self.available + 0.001 {
                self.next_page(rows.start)?;
                gap = 0.;
                margin = 0.;
            }
            self.estimated += gap + cost;
            self.measured += margin + count;
            return Ok(());
        }
        for row in rows {
            if self.estimated + gap + 1. > self.budget || self.measured + margin + 1. > self.available + 0.001 {
                self.next_page(row)?;
                gap = 0.;
                margin = 0.;
            }
            self.estimated += 1. + gap;
            self.measured += 1. + margin;
            gap = 0.;
            margin = 0.;
        }
        Ok(())
    }
}

impl PlainText {
    pub fn new(bytes: Vec<u8>, layout: Layout) -> Result<Self> {
        let mut doc = Self {
            text: decode(bytes)?, fonts: Fonts::system(), painter: Painter::default(),
            lines: Vec::new(), page_starts: Vec::new(), cached: None, layout,
            meta: Meta { sizes: Arc::from([]), locators: Arc::from([]), toc: Arc::from([]), added_cover: false },
        };
        doc.reflow(layout)?;
        Ok(doc)
    }

    pub fn reflow(&mut self, mut layout: Layout) -> Result<()> {
        ensure!((80.0..=8192.).contains(&layout.width) && (100.0..=8192.).contains(&layout.height),
            "책 화면 크기가 올바르지 않습니다.");
        layout.optimized = true;
        self.fonts.activate(&mut layout);
        layout.font_size = layout.font_size.clamp(8., 72.);
        layout.leading = layout.leading.clamp(1., 3.);
        layout.pad_x = layout.pad_x.clamp(0., (layout.width - 40.) * 0.5);
        layout.pad_y = layout.pad_y.clamp(0., (layout.height - 40.) * 0.5);
        let physical=layout;
        let layout=physical.logical();
        let width = layout.text_width() - layout.pad_x * 2.;
        let height = layout.height - layout.pad_y * 2. - if layout.typesetting().is_some() {layout.folio()}else{0.};
        let style = text_style(layout);
        let mut shaper = self.fonts.shaper();
        let mut widths = vec![-1f32; 65_536];
        let mut glyphs = Vec::with_capacity(8);
        let mut advance = |cluster: &str| -> f32 {
            let first = cluster.chars().next().unwrap();
            let cached = cluster.len() == first.len_utf8() && (first as usize) < widths.len();
            if cached && widths[first as usize] >= 0. { return widths[first as usize]; }
            glyphs.clear();
            shaper.shape(cluster, style, 0, &mut glyphs);
            let value = glyphs.iter().map(|g| g.advance).sum::<f32>();
            if cached { widths[first as usize] = value; }
            value
        };
        let mut rows = Vec::new();
        let mut pagination = Pagination::new(layout, layout.width - layout.pad_x * 2., height);
        let spacing = layout.typesetting().map_or(0., |t| t.paragraph);
        let gap = spacing / (layout.font_size * layout.leading);
        let mut inset = 0.;
        let mut toc = vec![];
        let mut base = 0;
        let mut separated = false;
        for paragraph in self.text.split_inclusive('\n') {
            let body = paragraph.trim();
            if body.is_empty() {
                separated = !rows.is_empty();
                base += paragraph.len();
                continue;
            }
            let title = body;
            if title.len() <= 180 && toc.len() < 4096 && (title.starts_with("# ") ||
                title.starts_with("## ") || title.starts_with("Chapter ") ||
                (title.starts_with('제') && title.contains(['장','화']) && title.contains(char::is_numeric))) {
                toc.push(Chapter {
                    title: title.trim_start_matches('#').trim().to_owned(),
                    page: rows.len(),
                    depth: u8::from(title.starts_with("## ")),
                });
            }
            let first = rows.len();
            let cost = body.chars().count().div_ceil(pagination.columns) as f32;
            let paragraph_gap = if separated { gap } else { 0. };
            if pagination.vertical {
                if separated { inset = spacing.min((width - layout.font_size).max(0.)); }
                if pagination.estimated + paragraph_gap + cost > pagination.budget { inset = 0.; }
            }
            let width = width - inset;
            // Keep the original byte range, including blank lines and indentation,
            // for search, annotations and the saved UTF-16 reading position.
            rows.push(if first == 0 { 0 } else { base as u32 });
            let content = base + paragraph.len() - paragraph.trim_start().len();
            let mut start = 0;
            let mut x = 0.;
            let mut boundary = (0, 0.);
            let mut breaks = linebreaks(body).peekable();
            let mut previous=' ';
            for (at, cluster) in body.grapheme_indices(true) {
                while breaks.peek().is_some_and(|(pos, _)| *pos <= at) {
                    let (pos, _) = breaks.next().unwrap();
                    if pos==at && (style.wrap==super::css::Wrap::Normal || !previous.is_alphanumeric()
                        || !cluster.starts_with(char::is_alphanumeric)) {
                        boundary = (pos,x);
                    }
                }
                let current=cluster.chars().next().unwrap();
                if style.wrap==super::css::Wrap::All && !super::flow::prohibited(previous,current) {
                    boundary=(at,x);
                }
                previous=current;
                let dx = advance(cluster);
                if at > start && (x + dx > width || at - start >= 16_384) {
                    if boundary.0 > start && x - boundary.1 + dx <= width {
                        start = boundary.0;
                        x -= boundary.1;
                    } else {
                        start = at;
                        x = 0.;
                    }
                    rows.push((content + start) as u32);
                    boundary = (start, 0.);
                }
                x += dx;
            }
            base += paragraph.len();
            ensure!(rows.len() <= 8_000_000, "텍스트의 쪽수가 너무 많습니다.");
            pagination.add(first..rows.len(), cost, paragraph_gap)?;
            if pagination.starts.last().is_some_and(|&row| row as usize >= first) { inset = 0.; }
            separated = false;
        }
        let mut pages = pagination.starts;
        let count=pages.len();
        for item in &mut toc {
            item.page=pages.partition_point(|&i|i as usize<=item.page).saturating_sub(1);
        }
        pages.push(rows.len() as u32);
        rows.push(self.text.len() as u32);
        let sizes = if physical.continuous() {
            // Use the row index we already measured. Shaping every section
            // here would defeat lazy rendering on long text files.
            pages.windows(2).enumerate().map(|(index, page)| {
                let lines = &rows[page[0] as usize..page[1] as usize];
                let gaps = lines.windows(2).filter(|row| {
                    paragraph_ends(self.text[row[0] as usize..row[1] as usize].trim_start())
                }).count();
                let body = lines.len() as f32 * layout.scroll_leading() + gaps as f32 * spacing;
                layout.chapter_size(body, index == 0, index + 1 == count)
            }).collect()
        } else {
            vec![Size { w: physical.width, h: physical.height }; count].into()
        };
        self.meta = Meta {
            sizes,
            locators: pages[..count].iter().map(|&i| (0,rows[i as usize] as usize)).collect(),
            added_cover: false, toc: toc.into(),
        };
        self.lines = rows;
        self.layout = physical;
        self.page_starts = pages;
        self.cached = None;
        Ok(())
    }

    fn range(&self, index: usize) -> Result<Range<usize>> {
        ensure!(index < self.meta.sizes.len(), "잘못된 텍스트 쪽입니다.");
        Ok(self.page_starts[index] as usize..self.page_starts[index+1] as usize)
    }

    fn prepare(&mut self, index: usize) -> Result<()> {
        if self.cached.as_ref().is_some_and(|(i, _)| *i == index) { return Ok(()); }
        let layout = self.layout.logical();
        let range = self.range(index)?;
        let mut page = Page::new(0, self.lines[range.start] as usize, layout.paper);
        page.value = self.text[self.lines[range.start] as usize..self.lines[range.end] as usize].to_owned();
        let mut shaper = self.fonts.shaper();
        let style = text_style(layout);
        let dy = if layout.continuous() { layout.scroll_leading() } else { layout.font_size * layout.leading };
        let top = if layout.continuous() && index > 0 { 0. } else { layout.pad_y };
        let mut baseline = top + shaper.metrics(style).above;
        let mut separated = false;
        let mut inset = 0.;
        let width = layout.text_width() - 2. * layout.pad_x;
        for i in range {
            if separated {
                let spacing = layout.typesetting().map_or(0., |t| t.paragraph);
                if layout.vertical() { inset = spacing.min((width - layout.font_size).max(0.)); }
                else { baseline += spacing; }
            }
            let offset = self.lines[i] as usize;
            let raw = &self.text[offset..self.lines[i + 1] as usize];
            let content = raw.trim_start();
            separated = paragraph_ends(content);
            let start = offset + raw.len() - content.len();
            let s = content.trim_end();
            let before = page.glyphs.len();
            shaper.shape(s, style, start - page.loc.1, &mut page.glyphs);
            let line=&mut page.glyphs[before..];
            let free=(width-inset-line.iter().map(|g|g.advance).sum::<f32>()).max(0.);
            let wrapped = !content.contains('\n') && (self.lines[i + 1] as usize) < self.text.len();
            let visible=s.trim_end().len();
            let spaces=s[..visible].matches(' ').count();
            let justify=style.align==super::css::Align::Justify && wrapped;
            let cjk=spaces==0 && s.contains(|c:char|matches!(c,'\u{2e80}'..='\u{d7ff}'|'\u{f900}'..='\u{faff}'));
            let stretch=if !justify {0.}else if cjk {free/line.len().saturating_sub(1).max(1) as f32}
                else {free/spaces.max(1) as f32};
            let mut x=layout.pad_x+inset+if style.align==super::css::Align::Right {free}else{0.};
            let last=line.len().saturating_sub(1);
            for (j,g) in line.iter_mut().enumerate() {
                let pos=g.offset as usize+page.loc.1-start;
                if j<last && (cjk || s.as_bytes().get(pos)==Some(&b' ') && pos<visible) {
                    g.advance+=stretch;
                }
                g.x += x;
                g.y += baseline;
                x += g.advance;
            }
            baseline += dy;
        }
        let layout=self.layout;
        if layout.vertical() {page.vertical_positions(layout.width);}
        if layout.typesetting().is_some() && layout.folio()>0. && !layout.continuous() {
            page.furniture = super::typography::label(&mut shaper, layout, &(index + 1).to_string(), false);
        }
        self.cached = Some((index, page));
        Ok(())
    }
}

impl Source for PlainText {
    fn positions(&self)->crate::Positions {
        let (mut before,mut units)=(0,0);
        let utf16=self.meta.locators.iter().map(|&(_,offset)|{
            units+=self.text[before..offset].encode_utf16().count() as u32;
            before=offset;
            units
        }).collect();
        crate::Positions{utf16,..Default::default()}
    }

    fn meta(&self) -> Meta { self.meta.clone() }

    fn navigation_meta(&self) -> Meta {
        let toc = self.page_starts.windows(2).enumerate().filter_map(|(page, rows)| {
            let start = self.lines[rows[0] as usize] as usize;
            let end = self.lines[rows[1] as usize] as usize;
            let title = self.text[start..end].lines().map(str::trim).find(|v| !v.is_empty())?;
            (title.encode_utf16().take(81).count() <= 80).then(|| Chapter {
                page, title: title.to_owned(), depth: 0,
            })
        }).take(80).collect::<Vec<_>>();
        Meta { toc: toc.into(), ..self.meta() }
    }

    fn text(&mut self, index: usize) -> Result<Arc<Text>> {
        self.prepare(index)?;
        Ok(Arc::new(self.cached.as_ref().unwrap().1.text()))
    }

    fn search_text(&mut self, index: usize) -> Result<Arc<Text>> {
        let range = self.range(index)?;
        let value = self.text[self.lines[range.start] as usize..self.lines[range.end] as usize].to_owned();
        Ok(Arc::new(Text { value, ..Text::default() }))
    }

    fn render(&mut self, index: usize, bounds: Size) -> Result<Raster> {
        self.render_marked(index, bounds, &[])
    }

    fn selection_layer(&mut self, index: usize, bounds: Size, paper: u32, ink: u32) -> Option<Raster> {
        self.prepare(index).ok()?;
        let page = &self.cached.as_ref()?.1;
        page.selection_layer(self.meta.sizes[index], bounds, paper, ink, &mut self.painter, &self.fonts)
    }

    fn render_marked(&mut self, index: usize, bounds: Size, marks: &[crate::TextMark]) -> Result<Raster> {
        self.prepare(index)?;
        let (w, h) = bounds.raster();
        let size = self.meta.sizes[index];
        let scale = (w as f32 / size.w).min(h as f32 / size.h);
        let mut pix = Pixmap::new(w, h).context("텍스트를 그릴 수 없습니다.")?;
        pix.fill(color(self.layout.paper));
        if self.layout.continuous() {
            let rule = self.layout.divider(size, index + 1 == self.meta.sizes.len());
            super::rectangle(&mut pix, rule, 0x303030, scale);
        }
        let page=&self.cached.as_ref().unwrap().1;
        let glyphs = page.marked_glyphs(&mut pix, scale, true, marks);
        for g in glyphs.iter().chain(&page.furniture) {
            self.painter.paint(&self.fonts, &mut pix, g, scale);
        }
        Ok(Raster::from_rgba(w, h, pix.take()))
    }
}

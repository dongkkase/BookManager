#[path="boxes.rs"]
mod boxes;
#[path="positioned.rs"]
mod positioned;
use super::container::{Archive,Section};
use super::css::{self,Align,Float,Sheet,Style,Vertical,Wrap};
use super::font::{Glyph,Metrics,Shaper};
use super::decor::Surface;
use super::picture::Pictures;
use super::{Layout,Page,spoken,Passage,Target};
use crate::{Rect,Size};
use anyhow::{Result,ensure};
use scraper::ElementRef;
use std::collections::HashMap;
use unicode_linebreak::linebreaks;
use unicode_normalization::UnicodeNormalization;

pub struct Typesetter<'a,'b> {
    pub fonts: &'a mut Shaper<'b>,
    pub archive:&'a mut Archive,
    pub images:&'a mut Pictures,
    pub layout:Layout,
    pub pages:Vec<Page>,
    pub targets:HashMap<String,usize>,
    pub links:Vec<Target>,
    pub glyph_count:usize,
}

#[derive(Clone, Copy)]
struct Block {
    id:usize,
    left:f32,
    width:f32,
    style:Style,
}

struct Illustration {
    asset:usize,
    preview:Option<Box<str>>,
    size:Size,
    margin:[f32;4],
}

impl Illustration {
    fn width(&self)->f32 {self.size.w+self.margin[1]+self.margin[3]}
    fn height(&self)->f32 {self.size.h+self.margin[0]+self.margin[2]}
    fn rect(&self,x:f32,y:f32)->Rect {
        Rect{x:x+self.margin[3],y:y+self.margin[0],w:self.size.w,h:self.size.h}
    }
}

#[derive(Clone,Copy,Default)]
struct PageItems {
    pictures:usize,
    glyphs:usize,
    links:usize,
    furniture:usize,
    decor:usize,
}

impl Page {
    // A long scrolling chapter is rendered in bounded pieces. Only the first
    // and last piece own the frame padding. Shift hit targets with the ink
    // before splitting internal links, checkboxes and media controls.
    pub(super) fn optimized_section(&mut self, layout: Layout, first: bool, last: bool) -> Size {
        if !first {
            PageItems::default().shift_to(PageItems::at(self), self, -layout.pad_y);
        }
        let size = layout.chapter_size((self.consumed - layout.pad_y).max(1.), first, last);
        self.decor.push((layout.divider(size, last), Surface::Solid(0x303030)));
        size
    }

    pub(super) fn original_scroll_height(&mut self, layout: Layout, first: bool, last: bool) -> f32 {
        if let Some(frame) = self.frame {
            return frame.h + 2. * layout.pad_y;
        }
        let bottom = self.pictures.iter().map(|p| p.rect.y + p.rect.h)
            .chain(self.glyphs.iter().map(|g| g.y + 0.28 * g.size))
            .chain(self.decor.iter().map(|(r, _)| r.y + r.h))
            .fold(self.consumed, f32::max);
        let mut height = (bottom - layout.pad_y).ceil().max(1.);
        if first {
            height += layout.pad_y;
        } else {
            PageItems::default().shift_to(PageItems::at(self), self, -layout.pad_y);
        }
        if last { height += layout.pad_y; }
        if first && last { height.max(layout.height) } else { height }
    }
}

impl PageItems {
    fn at(page:&Page)->Self {
        Self{pictures:page.pictures.len(),glyphs:page.glyphs.len(),links:page.links.len(),
            furniture:page.furniture.len(),decor:page.decor.len()}
    }

    fn shift_to(self,end:Self,page:&mut Page,dy:f32) {
        for p in &mut page.pictures[self.pictures..end.pictures] {p.rect.y+=dy;}
        for glyph in &mut page.glyphs[self.glyphs..end.glyphs] {glyph.y+=dy;}
        for (rect,_) in &mut page.links[self.links..end.links] {rect.y+=dy;}
        for glyph in &mut page.furniture[self.furniture..end.furniture] {glyph.y+=dy;}
        for (rect,_) in &mut page.decor[self.decor..end.decor] {rect.y+=dy;}
    }
}

struct Run {
    end:usize,
    style:Style,
    link:Option<usize>,
    picture:Option<Illustration>,
    enclosing:Option<[f32;2]>,
}

struct Annotation {
    start:usize,
    end:usize,
    style:Style,
    value:String,
}

struct Ruby {
    start:usize,
    end:usize,
    dy:f32,
    glyphs:Vec<Glyph>,
}

struct InlineInset {
    from:usize,
    to:usize,
    edges:[f32;4],
    width:f32,
    alignment:Align,
}

#[derive(Default)]
struct Paragraph {
    voice:Vec<Passage>,
    annotations:Vec<Annotation>,
    insets:Vec<InlineInset>,
    text:String,
    runs:Vec<Run>,
    space:Option<(Style,Option<usize>)>,
}

impl Paragraph {
    fn count_text(&self, mut from: usize, end: usize, target: &mut super::shared_text::SharedText) {
        if from >= end { return; }
        let first = self.runs.partition_point(|r| r.end <= from);
        let mut note = self.annotations.partition_point(|n| n.end <= from);
        let mut start = if first == 0 { 0 } else { self.runs[first - 1].end };
        for run in &self.runs[first..] {
            let to = end.min(run.end);
            if run.picture.is_none() {
                target.extend(&self.text[from..to], from == start);
            }
            // Ruby is a visible text node but stays out of search and speech.
            while let Some(reading) = self.annotations.get(note).filter(|n| n.end <= to) {
                target.extend(&reading.value, true);
                note += 1;
            }
            if to == end { break; }
            start = to;
            from = to;
        }
    }

    fn commit_space(&mut self) {
        if let Some((style,link))=self.space.take() {
            self.text.push(' ');
            self.runs.push(Run{end:self.text.len(),style,link,enclosing:None,picture:None});
        }
    }

    fn push(&mut self,content:&str,style:Style,link:Option<usize>) {
        if style.size<0.1 || content.is_empty() {return;}
        let mut pending=false;
        let mut start=self.text.len();
        for c in content.nfc() {
            if matches!(c,'\n'|'\r'|' '|'\t'|'\u{c}') && !style.pre {
                pending = !self.text.is_empty();
            } else if !matches!(c,'\u{ad}'|'\u{feff}') {
                if self.space.is_some() {
                    self.commit_space();
                    start=self.text.len();
                    pending=false;
                }
                if pending {self.text.push(' ');pending=false;}
                self.text.push(c);
            }
        }
        if start<self.text.len() {
            self.runs.push(Run{end:self.text.len(),style,link,enclosing:None,picture:None});
        }
        if pending && self.space.is_none() {self.space=Some((style,link));}
    }

    fn image(&mut self, picture:Illustration, style:Style,link:Option<usize>) {
        self.commit_space();
        self.text.push('\u{fffc}');
        self.runs.push(Run{end:self.text.len(),style,link,enclosing:None,picture:Some(picture)});
    }
}

#[derive(Clone, Copy)]
struct Span {
    above:f32,
    below:f32,
    inset:[f32;2],
    raise:f32,
    vertical:Vertical,
    link:Option<usize>,
    background:Option<u32>,
    run:usize,
    wrap:Wrap,
    nowrap:bool,
}

#[derive(Clone, Copy)]
struct Line {
    start:usize,
    end:usize,
    left:f32,
    extra:f32,
    last_adjust:f32,
    above:f32,
    height:f32,
}

#[derive(Clone,Copy)]
struct Floating {
    rect:Rect,
    side:Float,
}

struct Flow<'a,'b,'c> {
    engine:&'a mut Typesetter<'b,'c>,
    section:usize,
    offset:usize,
    path:&'a str,
    sheet:&'a Sheet,
    sounds:&'a super::sound::Map,
    labels:&'a super::checks::Labels,
    numbers:&'a super::lists::Numbers,
    revealed:bool,
    page:Page,
    y:f32,
    margin:f32,
    paper:u32,
    pending:Vec<String>,
    para:Paragraph,
    spoken:spoken::Voice,
    declared:bool,
    nodes:usize,
    glyphs:Vec<Glyph>,
    lines:Vec<Line>,
    spacing:Vec<Span>,
    breaks:Vec<bool>,
    rubies:Vec<Ruby>,
    floats:Vec<Floating>,
    continued:Option<usize>,
    deferred:Vec<boxes::PendingFloat>,
    fragment:Option<Style>,
    chapters: Option<super::typography::ChapterBudget>,
    fixed:Option<Rect>,
    measure:f32,
}

fn align(align:Align,extra:f32)->f32 {
    match align {
        Align::Center=>extra*0.5,Align::Right=>extra,_=>0.,
    }
}

fn collapse(a:f32,b:f32)->f32 {a.max(b).max(0.)+a.min(b).min(0.)}

fn auto_margins(style:Style,remaining:f32)->f32 {
    if !style.auto_left {0.} else if style.auto_right {remaining*0.5} else {remaining}
}

fn rise(vertical:Vertical, parent:Metrics,above:f32,below:f32)->f32 {
    match vertical {
        Vertical::Raise(v)=>v,
        Vertical::Middle=>parent.middle-(above-below)*0.5,
        Vertical::TextTop=>parent.ascent-above,
        Vertical::TextBottom=>below-parent.descent,
        _=>0.,
    }
}


impl Typesetter<'_,'_> {
    pub fn add_label(&mut self, index: usize, text: &str, heading: bool) {
        let glyphs = super::typography::label(self.fonts, self.layout, text, heading);
        self.pages[index].furniture.extend(glyphs);
    }

    pub fn section(&mut self, n:usize, section:&Section, body:ElementRef<'_>, sheet:&Sheet,sounds:&super::sound::Map,labels:&super::checks::Labels)->Result<()> {
        let layout=self.layout;
        let path=section.path.as_str();
        let width=(layout.text_width()-2.*layout.pad_x).floor();
        let mut style=Style::root(layout);
        if let Some(root)=body.parent().and_then(ElementRef::wrap) {
            style=sheet.compute(root,style,layout,width);
        }
        // The root paints the page canvas. An explicit body background can
        // still replace it, and reader tint ignores both author colors.
        let paper = style.background.unwrap_or(layout.paper);
        let block=Block{id:0,left:layout.pad_x,width,style};
        let numbers=super::lists::numbers(body);
        let mut flow=Flow {
            fixed:sheet.fixed.then_some(Rect{x:0.,y:0.,w:layout.width,h:layout.height}),
            engine:self,section:n,offset:0,path,sheet,sounds,labels,numbers:&numbers,revealed:false,page:Page::new(n,0,paper),
            chapters: super::typography::ChapterBudget::new(layout),
            y: layout.pad_y + if layout.continuous() { 0. } else { layout.heading() },
            margin: layout.typesetting().filter(|t| !layout.continuous() && t.header).map_or(0., |t| 14. * t.unit),
            paper,pending:vec![path.to_string()],
            spoken:spoken::Voice::default(),declared:section.html.contains("data-bm-tts"),
            para:Paragraph::default(),nodes:0,glyphs:vec![],lines:vec![],spacing:vec![],breaks:vec![],
            floats:vec![],rubies:vec![],continued:None,deferred:vec![],fragment:None,measure:0.,
        };
        // BookManager passes UTF-8 XHTML to the HTML parser as a string. A leading
        // BOM there forms an invisible inline box before the first block.
        if section.leading_bom && !layout.optimized {
            let body_style=sheet.compute(body,style,layout,width);
            flow.y+=flow.engine.fonts.metrics(body_style).height();
        }
        flow.walk(body,block,style,None,0)?;
        flow.flush(block)?;
        flow.anchor();
        if sheet.fixed {
            // Preserve blank leaves as well as fully positioned illustrations.
            flow.engine.pages.push(flow.page);
            ensure!(flow.engine.pages.len()<80_000,"EPUB 쪽수 제한을 넘었습니다.");
            return Ok(());
        }
        if flow.page.empty() && flow.page.wall.is_some() && flow.engine.pages.last().is_none_or(|p|p.loc.0!=n) {
            let rect=Rect{x:layout.pad_x,y:layout.pad_y,w:width,h:layout.height-2.*layout.pad_y};
            flow.page.decor.push((rect,flow.page.wall.take().unwrap()));
        }
        if layout.continuous() && !layout.optimized {
            flow.y += flow.margin.max(0.);
        }
        flow.finish()?;
        if !flow.page.empty() {flow.finish()?;}
        Ok(())
    }
}

impl Flow<'_,'_,'_> {
    fn anchor(&mut self) {
        let i=self.engine.pages.len();
        for key in self.pending.drain(..) {self.engine.targets.entry(key).or_insert(i);}
    }

    fn finish(&mut self)->Result<()> {
        self.finish_column(false)
    }

    fn finish_column(&mut self,explicit:bool)->Result<()> {
        if self.fixed.is_some() {return Ok(());}
        // An authored blank line followed by a forced column break can fill
        // its own leaf. Do not discard it and shift all subsequent spreads.
        let blank=explicit && !self.engine.layout.optimized && self.page.empty()
            && self.y>self.engine.layout.pad_y && self.engine.pages.last().is_some_and(|p|p.loc.0==self.section);
        if blank {
            self.page.value.push('\n');
            self.offset+=1;
        }
        if blank || !self.page.empty() {
            let mut next=Page::new(self.section,self.offset,self.paper);
            next.wall=self.page.wall;
            self.page.consumed = if self.chapters.is_some() { self.y + self.margin.max(0.) }
                else if explicit { self.engine.layout.height } else { self.y };
            self.engine.pages.push(std::mem::replace(&mut self.page,next));
            ensure!(self.engine.pages.len()<80_000,"EPUB 쪽수 제한을 넘었습니다.");
        }
        self.floats.clear();
        self.y=self.engine.layout.pad_y;
        self.margin=0.;
        for pending in std::mem::take(&mut self.deferred) {
            self.place_float(pending,self.y)?;
        }
        Ok(())
    }

    fn bottom(&self) -> f32 {
        let layout=self.engine.layout;
        // Retain the original viewport for CSS media queries and vh units.
        // Only extend the space available for continuous column composition.
        if layout.continuous() && self.fragment.is_none() && self.fixed.is_none() {
            return layout.pad_y + (layout.height - 2. * layout.pad_y).floor().max(1792.);
        }
        layout.pad_y+(layout.height-2.*layout.pad_y).floor()-layout.folio()
    }

    fn advance(&mut self, height:f32) -> Result<f32> {
        let bottom=self.bottom();
        if self.y+self.margin+height>bottom+0.03 && !self.page.empty() {self.finish()?;}
        self.anchor();
        self.y+=self.margin;
        if self.fixed.is_none() {
            self.y=self.y.clamp(self.engine.layout.pad_y,(bottom-height).max(self.engine.layout.pad_y));
        }
        self.margin=0.;
        self.y+=height;
        Ok(self.y-height)
    }

    fn walk(&mut self,el:ElementRef<'_>,parent:Block,inherited:Style,link:Option<usize>,depth:usize)->Result<()> {
        let previous=self.revealed;
        if !self.labels.is_empty() && let Some(toggle)=self.labels.get(&el.id()) {
            self.revealed=toggle.checked;
        }
        let saved=if self.declared {self.spoken.enter(self.section,el)} else {None};
        let result=self.walk_element(el,parent,inherited,link,depth);
        self.revealed=previous;
        if let Some(scope)=saved {self.spoken.exit(scope);}
        result
    }

    fn walk_element(&mut self, el:ElementRef<'_>, parent:Block, inherited:Style, link:Option<usize>,depth:usize)->Result<()> {
        self.nodes+=1;
        ensure!(self.nodes<=250_000 && depth<=128,"EPUB 문서 구조가 너무 깊습니다.");
        let tag=el.value().name();
        if tag=="audio" {
            if let Some(signal)=self.sounds.get(el) {
                let index=self.engine.links.len();
                self.engine.links.push(Target::Sound(signal.clone(),None));
                if signal.button {
                    let width=parent.width.clamp(24.,190.);
                    let size=Size{w:width,h:30.};
                    self.para.image(Illustration{asset:usize::MAX,preview:None,size,margin:[2.,0.,2.,0.]},inherited,Some(index));
                } else {
                    let rect=Rect{x:parent.left,y:self.y+self.margin,w:parent.width,h:inherited.size.max(1.)};
                    self.page.links.push((rect,index));
                }
            }
            return Ok(());
        }
        if matches!(tag,"head"|"script"|"noscript"|"style"|"link"|"template"|"video"|"form"|"button"|"input"|"rt"|"rp")
            || el.attr("hidden").is_some() {return Ok(());}
        let layout=self.engine.layout;
        let (mut s,pos)=if self.nodes==1 && let Some(root)=self.fragment {
            (root,Default::default())
        } else {self.sheet.resolve_style(el,inherited,layout,parent.width,self.fixed)};
        if self.revealed && s.concealed {s.hidden=false;s.backdrop.alpha=1.;}
        if s.hidden {return Ok(());}
        if s.cell {
            // For a cell, vertical-align positions the whole content in
            // the row. Do not also raise or lower each individual glyph.
            s.middle_box=s.vertical==Vertical::Middle;
            s.end_box=s.vertical==Vertical::Bottom;
            s.vertical=Vertical::Baseline;
        }
        if pos.relative || pos.absolute {
            return self.positioned(el,parent,s,pos,link,depth);
        }
        self.contents(el,parent,s,link,depth,inherited)
    }

    fn contents(&mut self,el:ElementRef<'_>,parent:Block,mut s:Style,mut link:Option<usize>,depth:usize,inherited:Style)->Result<()> {
        let layout=self.engine.layout;
        let tag=el.value().name();
        if layout.continuous() {
            s.break_before = false;
            s.break_after = false;
        }
        // The last child and the closing padding of its containers belong
        // to the same fragment. Do not spend that space on earlier siblings.
        if s.block && inherited.block && self.fixed.is_none() && s.float==Float::None {
            let inset=inherited.padding[2]+inherited.border[2].width+inherited.trailing_inset;
            if inset>0. && !el.next_siblings().any(|n|n.value().is_element() ||
                n.value().as_text().is_some_and(|v|!v.trim().is_empty())) {
                s.trailing_inset=inset;
            }
        }
        if s.block && !s.break_after
            && let Some(next)=el.next_siblings().find_map(ElementRef::wrap)
            && (s.avoid_after || self.sheet.check_next ||
                next.attr("style").is_some_and(|t|t.as_bytes().windows(12).any(|s|s.eq_ignore_ascii_case(b"break-before")))) {
            let other=self.sheet.compute(next,parent.style,layout,parent.width);
            if !other.hidden && !other.break_before && (s.avoid_after || other.avoid_before) {
                let first=if next.text().any(|t|!t.trim().is_empty()) {
                    self.engine.fonts.metrics(other).height()
                } else {0.};
                s.keep_next=collapse(s.margin[2],other.margin[0])+other.padding[0]+first;
            }
        }
        let media=match tag {
            "iframe"|"object"|"embed"=>{
                let Some(source)=el.attr("src").filter(|s|!s.trim().is_empty()).or_else(||el.attr("data"))
                    .and_then(super::embedded_video) else {return Ok(());};
                Some((source,el.attr("title").unwrap_or_default().chars().take(2000).collect()))
            }
            "figure" if layout.optimized || el.attr("data-media-url").is_some()=>super::actions::figure(el),
            _=>None,
        };
        if media.is_some() {s.block=true;}
        if tag=="br" && parent.style.legacy_box {return Ok(());}
        let replaced=matches!(tag,"img"|"svg"|"image");
        let in_flow=self.fragment.is_none() && !replaced && tag!="body";
        let standalone=!replaced && inherited.block && self.standalone_label(el,&mut s,parent);
        let group=standalone || matches!(tag,"div"|"section"|"aside"|"p"|"figure") ||
            (s.inline_box && el.descendent_elements().take(32).any(|n|matches!(n.value().name(),"img"|"svg")));
        let simple_table=s.table && s.width==0. && !matches!(tag,"tr"|"table")
            && (s.auto_left || s.auto_right)
            && el.child_elements().next().is_none_or(|n|n.value().name()=="p");
        let atomic=in_flow && (s.float!=Float::None || simple_table ||
            (s.inline_box && self.para.text.is_empty() && group) ||
            (s.avoid_inside && s.block && el.child_elements().next().is_some()));
        if s.clear && (s.block || tag=="br") {
            self.flush(parent)?;
            if !self.deferred.is_empty() {self.finish()?;}
            let gap=collapse(self.margin,s.margin[0]);
            for f in &self.floats {self.y=self.y.max(f.rect.y+f.rect.h-gap);}
            self.floats.clear();
        }
        if atomic {
            self.flush(parent)?;
            if self.box_element(el,parent,&mut s,link,depth)? {return Ok(());}
        }
        if s.inline_box && s.width>0. && !replaced && group {
            s.block=true;
            if parent.style.align==Align::Center {s.auto_left=true;s.auto_right=true;}
        }
        let mut artwork=None;
        if let Some(id)=s.backdrop.index {
            let target=self.sheet.background(id).or_else(||Some(("",css::url(el.attr("style")?)?)));
            if let Some((base,src))=target &&
                let Some(key)=self.engine.archive.picture(if base.is_empty(){self.path}else{base},src) &&
                let Some((asset,size))=self.engine.images.get(self.engine.archive,&key) {
                let image=Surface::Artwork(asset,size,s.backdrop);
                if tag=="body" {self.page.wall=Some(image);}
                else {artwork=Some(image);}
            }
        }
        if tag=="body" && let Some(color)=s.background {
            self.paper=color;
            self.page.paper=color;
        }
        if s.block || s.break_before {self.flush(parent)?;}
        if s.break_before {self.finish()?;}
        if s.block && inherited.figure_container && !s.figure_container && !replaced
            && let Some(budget) = self.chapters.as_mut()
            && budget.add(budget.text(el), false) {
            self.finish()?;
        }
        if let Some(id)=el.attr("id").or_else(||el.attr("name")) && !id.is_empty() && id.len()<1024 {
            self.pending.push(format!("{}#{}",self.path,id).nfc().collect());
        }
        if tag=="label" && let Some(&toggle)=self.labels.get(&el.id()) {
            let id=self.engine.links.len();
            self.engine.links.push(Target::Toggle(toggle));
            let size=Size{w:parent.width.clamp(32.,108.),h:28.};
            self.para.image(Illustration{asset:usize::MAX,preview:None,size,margin:[3.,0.,3.,0.]},inherited,Some(id));
            if s.block {self.flush(parent)?;}
        }
        if tag=="a" && let Some(path)=el.attr("href").and_then(|src|Target::resolve(self.path,src)) {
            let outer=link.and_then(|i|match &self.engine.links[i] {Target::Sound(s,_)=>Some(s.clone()),_=>None});
            link=Some(self.engine.links.len());
            self.engine.links.push(if let Some(s)=outer {Target::Sound(s,Some(Box::new(path)))}else{path});
        }
        if let Some(signal)=self.sounds.get(el) {
            let inner=link.map(|i|&self.engine.links[i]).and_then(|t|match t {
                Target::Sound(_,next)=>next.clone(),target=>Some(Box::new(target.clone())),
            });
            link=Some(self.engine.links.len());
            self.engine.links.push(Target::Sound(signal.clone(),inner));
        }
        if tag=="br" {
            if self.para.text.is_empty() {
                let metrics=self.engine.fonts.metrics(parent.style);
                let next=self.y+self.margin+metrics.height()+parent.style.padding[2]+parent.style.border[2].width;
                if next>self.bottom()+0.001 && !self.page.empty() {
                    self.finish()?;
                    self.y+=parent.style.padding[0]+parent.style.border[0].width;
                }
                let line = self.advance(metrics.height())?;
                self.page.last_blank_line = Some(line);
                self.para.space=None;
            } else {
                let more=el.next_siblings().any(|n|n.value().is_element() ||
                    n.value().as_text().is_some_and(|v|!v.trim().is_empty()));
                self.flush_before_break(parent,more)?;
            }
            self.continued=Some(parent.id);
            return Ok(());
        }
        if matches!(tag,"img"|"svg"|"image") {
            let other=if tag=="svg" {
                el.descendent_elements().find(|e|e.value().name()=="image")
            } else {None};
            let node=other.unwrap_or(el);
            if let Some((index,size,recovered))=self.engine.images.element(self.engine.archive,self.path,node) {
                let size=if tag=="svg" && other.is_some() {
                    let view=el.attr("viewBox").or_else(||el.attr("viewbox")).unwrap_or("");
                    let dims:Vec<_>=view.split([',',' ']).filter_map(|v|v.parse::<f32>().ok()).take(4).collect();
                    if s.width<=0. && s.height<=0. {s.width=parent.width;}
                    if let [_,_,w,h]=dims[..] && w>0. && h>0. && w.is_finite() && h.is_finite() {
                        Size{w,h}
                    } else {size}
                }else{size};
                let alt = el.attr("alt").or_else(|| el.attr("aria-label")).unwrap_or_default();
                let figure = layout.optimized && inherited.figure_container && tag == "img";
                if figure {
                    self.flush(parent)?;
                    s.block = true;
                    if let Some(budget) = self.chapters.as_mut() {
                        if budget.add(budget.picture(s, size), true) { self.finish()?; }
                        self.margin = collapse(self.margin, 12. * layout.unit());
                        s.align = Align::Center;
                        let window = layout.scroll.map_or(layout.height, |v| v.screen_height);
                        s.max_height = (window * 0.7).min(720. * layout.unit());
                    }
                }
                let start = PageItems::at(&self.page);
                self.image(parent, s, (index, size, recovered), link, alt)?;
                if figure && let Some(alt)=el.attr("alt").filter(|a|!a.trim().is_empty()) {
                    self.margin = 8. * layout.unit();
                    let mut caption=Style::root(layout);
                    caption.size = 11. * layout.unit();
                    let channel = |shift: u32| (((layout.paper >> shift) & 255) * 32 + 255 * 68 + 50) / 100;
                    caption.ink = channel(16) << 16 | channel(8) << 8 | channel(0);
                    caption.align=Align::Center;
                    self.para.push(alt,caption,None);
                    let mut width = parent.width;
                    if s.width > 0. { width = width.min(s.width); }
                    if s.max_width > 0. { width = width.min(s.max_width); }
                    let left = parent.left + align(s.align, parent.width - width);
                    self.flush(Block{style:caption,left,width,..parent})?;
                    self.margin = if layout.typesetting().is_some() { 0. } else { 25. };
                }
                if figure && self.chapters.is_some() && let Some(image) = self.page.pictures.get(start.pictures) {
                    // Center the illustration and its caption together in the
                    // 260px minimum box, including the eight-pixel caption gap.
                    let extra = (260. * layout.unit() - (self.y - image.rect.y)).max(0.);
                    start.shift_to(PageItems::at(&self.page), &mut self.page, extra * 0.5);
                    self.y += extra;
                    self.margin = 18. * layout.unit();
                }
            } else if let Some(alt)=el.attr("alt").filter(|a|!a.trim().is_empty()) {
                self.para.push(alt,s,link);
            }
            if s.break_after {self.flush(parent)?; self.finish()?;}
            return Ok(());
        }
        if s.float!=Float::None && !el.text().any(|t|!t.trim().is_empty())
            && let Some(child)=el.child_elements().find(|e|e.value().name()=="img")
            && let Some(image) = self.engine.images.element(self.engine.archive, self.path, child)
        {
            let width=if s.width>0. {s.width}else{parent.width};
            let mut pic=self.sheet.compute(child,s,layout,width);
            pic.float=s.float;
            pic.block=true;
            for i in 0..4 {pic.margin[i]+=s.margin[i]+s.padding[i];}
            if pic.width<=0. && s.width>0. {pic.width=s.width;}
            self.image(parent, pic, image, link, child.attr("alt").unwrap_or_default())?;
            return Ok(());
        }
        let block=if s.block {
            // The first paragraph has no top margin unless it follows a running title.
            if tag == "p" && layout.typesetting().is_some() && self.y == layout.pad_y && self.page.empty() {
                s.margin[0] = 0.;
            }
            self.margin=collapse(self.margin,s.margin[0]);
            let top=s.padding[0]+s.border[0].width;
            if top>0. || (tag=="body" && self.y>layout.pad_y && !layout.optimized) {
                if top>0. && self.y+self.margin+top>self.bottom() && !self.page.empty() {
                    self.finish()?;
                }
                self.y+=self.margin+top;
                self.margin=0.;
            }
            let dx=s.padding[3]+s.border[3].width;
            let inset=dx+s.padding[1]+s.border[1].width;
            let available=(parent.width-inset-s.margin[3]-s.margin[1]).max(1.);
            let sizing=if s.border_box {inset} else {0.};
            let mut width=available;
            if s.width>0. {
                // A fixed-size child can occupy its parent's right margin, but
                // must stay inside the visible column (never spill into its neighbour).
                let visible=layout.text_width()-layout.pad_x-parent.left-s.margin[3]-inset;
                width=(s.width-sizing).min(if self.fragment.is_none() && !s.cell {visible.max(available)}else{available});
            }
            if s.max_width>0. {width=width.min(s.max_width-sizing);}
            width=width.max((s.min_width-sizing).min(available)).clamp(1.,layout.text_width());
            let auto=auto_margins(s,(available-width).max(0.));
            let left=parent.left+s.margin[3]+dx+auto;
            let left=if self.fixed.is_some() {left}else{left.clamp(0.,layout.width-1.)};
            Block{id:self.nodes,left,width,style:s}
        } else {parent};
        let start_y=self.y+self.margin;
        let start_page=self.engine.pages.len();
        let starts=PageItems::at(&self.page);
        let mut ornaments=vec![];
        if let Some((url,title))=media {
            let index=self.engine.links.len();
            let fallback=if url.starts_with("https://vimeo.com/") {"Vimeo에서 보기"}else{"YouTube에서 보기"};
            self.engine.links.push(Target::Site(url.into()));
            let label=if title.trim().is_empty() {fallback}else{title.trim()};
            self.push_text(label,Style{underline:true,..s},Some(index));
        } else if tag=="hr" && layout.optimized {
            let height=s.height.max(1.);
            let y=self.advance(height)?;
            self.page.decor.push((Rect{x:block.left,y,w:block.width,h:height},Surface::Solid(s.background.unwrap_or(s.ink))));
        } else if in_flow && s.flex && self.flex_row(el,block,link,depth)? {
            // The children were measured together and placed on a single row.
        } else if s.table && self.table_row(el,block,link,depth)? {
            // Each cell has already emitted its own lines.
        } else {
            if s.list_item && s.marker!=super::lists::Marker::None {
                // A list marker sits outside the block; it must not change wrapping or selectable text.
                let marker=s.marker.label(self.numbers.get(&el.id()).copied().unwrap_or(1));
                let mut glyphs=vec![];
                self.engine.fonts.shape(&marker,s,0,&mut glyphs);
                let mut x=block.left-glyphs.iter().map(|g|g.advance).sum::<f32>();
                let m=self.engine.fonts.metrics(s);
                if self.y+self.margin+m.height()>self.bottom() && !self.page.empty() {self.finish()?;}
                for g in &mut glyphs {
                    g.x+=x;g.y+=self.y+self.margin+m.above;x+=g.advance;
                }
                self.page.furniture.extend(glyphs);
            }
            let first=self.para.text.len();
            ornaments=self.children(el,0,block,s,link,depth)?;
            if !s.block && first<self.para.text.len() {
                // A baseline-aligned inline ancestor contributes its own
                // line box even when all its text lives in a super/subscript.
                if s.vertical==Vertical::Baseline && el.child_elements().next().is_some() {
                    let m=self.engine.fonts.metrics(s);
                    let start=self.para.runs.partition_point(|r|r.end<=first);
                    for run in &mut self.para.runs[start..] {
                        let extents=run.enclosing.get_or_insert([m.above,m.below]);
                        extents[0]=extents[0].max(m.above);
                        extents[1]=extents[1].max(m.below);
                    }
                }
                let left=s.margin[3]+s.padding[3]+s.border[3].width;
                let right=s.margin[1]+s.padding[1]+s.border[1].width;
                let width=if s.inline_box {s.width.max(s.min_width)}else{0.};
                let vertical=|i:usize|if s.inline_box && s.vertical==Vertical::Baseline {
                    s.margin[i]+s.padding[i]+s.border[i].width
                }else{0.};
                let edges=[vertical(0),right,vertical(2),left];
                if edges!=[0.;4] || width>0. {
                    self.para.insets.push(InlineInset{from:first,to:self.para.text.len(),edges,width,alignment:s.align});
                }
            }
        }
        if s.block {
            self.flush(block)?;
            if start_page==self.engine.pages.len() {
                let min=s.height.max(s.min_height);
                if min>0. {
                    let space=(start_y+min-self.y).max(0.);
                    let shift=if s.end_box {space} else if s.middle_box {space*0.5} else {0.};
                    if shift>0. {
                        starts.shift_to(PageItems::at(&self.page),&mut self.page,shift);
                    }
                    if s.cell {
                        self.y+=space.max(self.margin);
                    }else{
                        self.y+=space;
                    }
                    self.margin=0.;
                }
                if !ornaments.is_empty() {
                    self.paint_ornaments(ornaments,block,start_y,depth)?;
                }
                self.decorate(block,start_y,starts.decor,artwork);
            }
            let bottom=s.padding[2]+s.border[2].width;
            if bottom>0. {self.y+=self.margin+bottom;self.margin=0.;}
            self.margin=collapse(self.margin,s.margin[2]);
            self.continued=None;
        }
        if s.break_after {
            self.flush(block)?;
            let blank=self.page.empty() && el.child_elements().any(|node|node.value().name()=="br");
            self.finish_column(blank)?;
        }
        Ok(())
    }

    fn push_text(&mut self,content:&str,s:Style,link:Option<usize>) {
        let from=self.para.text.len();
        self.para.push(content,s,link);
        if self.declared {self.spoken.record(&mut self.para.voice,&self.para.text[from..],from);}
    }

    fn children<'d>(&mut self, el:ElementRef<'d>,skip:usize,block:Block,s:Style,link:Option<usize>,depth:usize)
        ->Result<Vec<ElementRef<'d>>> {
        let mut ornaments=vec![];
        let mut ruby_start=self.para.text.len();
        for child in el.children().skip(skip) {
            if let Some(element)=ElementRef::wrap(child) {
                if el.value().name()=="ruby" && element.value().name()=="rt" {
                    let style=self.sheet.compute(element,s,self.engine.layout,block.width);
                    let end=self.para.text.len();
                    if ruby_start<end && !style.hidden && style.size>0. && element.attr("hidden").is_none() {
                        let base=&self.para.text[ruby_start..end];
                        let start=end-base.trim_start().len();
                        let text=element.text().flat_map(str::chars).take(1024).collect::<String>();
                        let value:String=text.trim().nfc().collect();
                        if start<end && !value.is_empty() {
                            self.para.annotations.push(Annotation{start,end,style,value});
                        }
                    }
                    ruby_start=end;
                    continue;
                }
                if skip==0 && s.block && s.positioned && self.fixed.is_none() && self.is_ornament(element,block) {
                    ornaments.push(element);
                    continue;
                }
                self.walk(element,block,s,link,depth+1)?;
            } else if let Some(content)=child.value().as_text() {
                if s.pre {
                    for (i,line) in content.split('\n').enumerate() {
                        if i>0 {
                            if self.para.text.is_empty() {
                                self.advance(self.engine.fonts.metrics(s).height())?;
                            } else {self.flush_before_break(block,!line.is_empty())?;}
                            self.continued=Some(block.id);
                        }
                        self.push_text(line,s,link);
                    }
                } else {
                    if self.engine.layout.optimized && content.contains(['\u{3000}', '\u{a0}']) {
                        self.push_text(&content.replace(['\u{3000}', '\u{a0}'], " "), s, link);
                    } else {
                        self.push_text(content,s,link);
                    }
                }
            }
        }
        Ok(ornaments)
    }

    // The inline part of <p style="display:table"><span class="cell">…</span>
    // text <i>…</i></p> belongs to one anonymous cell, including its text nodes.
    fn table_row(&mut self, el:ElementRef<'_>, block:Block, link:Option<usize>,depth:usize)->Result<bool> {
        let mut cells=vec![];
        let mut tail=None;
        for (index,child) in el.children().enumerate() {
            if let Some(node)=ElementRef::wrap(child) {
                let s=self.sheet.compute(node,block.style,self.engine.layout,block.width);
                if s.hidden {continue;}
                if s.cell {
                    if cells.len()==16 {return Ok(false);}
                    let inset=if s.border_box {0.}else{s.padding[1]+s.padding[3]+s.border[1].width+s.border[3].width};
                    let width=if s.width>0. {s.width+inset}else{0.};
                    cells.push((node,width,s.vertical));
                    continue;
                }
            } else if !child.value().as_text().is_some_and(|s|!s.trim().is_empty()) {
                continue;
            }
            tail=Some(index);
            break;
        }
        if cells.is_empty() || (cells.len()==1 && tail.is_none()) {return Ok(false);}
        let total=cells.iter().map(|(_,w,_)|*w).sum::<f32>();
        let auto=cells.iter().filter(|(_,w,_)|*w==0.).count()+usize::from(tail.is_some());
        let each=(block.width-total)/auto.max(1) as f32;
        if total>block.width || (auto>0 && each<1.) {return Ok(false);}
        let height=self.engine.fonts.metrics(block.style).height();
        let room=self.bottom()-self.y-self.margin;
        if !self.page.empty() && (room+0.001<height ||
            (tail.is_some() && self.row_needs_break(el,block,link,depth,room,height)?)) {
            self.finish()?;
        }
        let page=self.engine.pages.len();
        let y=self.y+self.margin;
        let mut bottom=y;
        let mut x=block.left;
        let mut alignments=vec![];
        for (cell,w,alignment) in cells {
            let width=if w==0. {each}else{w};
            if self.engine.pages.len()==page {self.y=y;}
            self.margin=0.;
            let column=Block{left:x,width,..block};
            let start=PageItems::at(&self.page);
            self.walk(cell,column,block.style,link,depth+1)?;
            self.flush(column)?;
            if matches!(alignment,Vertical::Middle|Vertical::Bottom) {
                alignments.push((start,PageItems::at(&self.page),self.y,alignment));
            }
            bottom=bottom.max(self.y);
            x+=width;
        }
        if let Some(index)=tail {
            if self.engine.pages.len()==page {self.y=y;}
            self.margin=0.;
            let column=Block{left:x,width:each,..block};
            self.children(el,index,column,block.style,link,depth)?;
            self.flush(column)?;
            bottom=bottom.max(self.y);
        }
        if self.engine.pages.len()==page {
            for (start,end,edge,alignment) in alignments {
                let shift=if alignment==Vertical::Middle {(bottom-edge)*0.5}else{bottom-edge};
                if shift>0. {start.shift_to(end,&mut self.page,shift);}
            }
            self.y=bottom;
        }
        self.margin=0.;
        Ok(true)
    }


    fn decorate(&mut self, block:Block,start:f32,mut index:usize,artwork:Option<Surface>) {
        let s=block.style;
        if artwork.is_none() && s.background.is_none_or(|bg|bg==self.paper) && s.border.iter().all(|b|b.width==0.) {return;}
        let [t,r,b,l]=s.border.map(|b|b.width);
        let x=block.left-s.padding[3]-l;
        let y=start-s.padding[0]-t;
        let w=block.width+s.padding[1]+s.padding[3]+l+r;
        let h=(self.y+s.padding[2]+b-y).max(0.);
        let rounded=s.radius.iter().any(|v|*v>0.);
        if let Some(bg)=s.background && bg!=self.paper && h>0. {
            let fill=if rounded {Surface::Round(bg,s.radius,0.)}else{Surface::Solid(bg)};
            self.page.decor.insert(index,(Rect{x,y,w,h},fill));
            index+=1;
        }
        if let Some(artwork)=artwork && h>0. {
            self.page.decor.insert(index,(Rect{x:x+l,y:y+t,w:w-r-l,h:h-t-b},artwork));
        }
        let strokes=s.border.map(|edge|if edge.line==css::BorderLine::Double && edge.width>=3. {
            (edge.width/3.).round()
        }else{edge.width});
        if rounded && t>0. && s.border[0].ink<=0xffffff && s.border.iter().all(|b|b==&s.border[0]) {
            let stroke=strokes[0];
            let ink=s.border[0].ink;
            let line=s.border[0].line;
            if matches!(line,css::BorderLine::Dotted|css::BorderLine::Dashed) && stroke<w.min(h) {
                let dots=line==css::BorderLine::Dotted;
                let frame=Surface::Outline{ink,radii:s.radius,width:stroke,dots};
                self.page.decor.push((Rect{x,y,w,h},frame));
                return;
            }
            self.page.decor.push((Rect{x,y,w,h},Surface::Round(ink,s.radius,stroke)));
            let inset=t-stroke;
            if inset>0. && w>2.*inset && h>2.*inset {
                let rect=Rect{x:x+inset,y:y+inset,w:w-2.*inset,h:h-2.*inset};
                let radii=s.radius.map(|v|(v-inset).max(0.));
                self.page.decor.push((rect,Surface::Round(ink,radii,stroke)));
            }
            return;
        }
        let [top,right,bottom,left]=strokes;
        let sides=|x:f32,y:f32,w:f32,h:f32|[
            Rect{x,y,w,h:top},Rect{x:x+w-right,y,w:right,h},Rect{x,y:y+h-bottom,w,h:bottom},Rect{x,y,w:left,h},
        ];
        let outer=sides(x,y,w,h);
        let inner=sides(x+l-left,y+t-top,w-l+left-r+right,h-t+top-b+bottom);
        for (i,border) in s.border.into_iter().enumerate() {
            if border.width<=0. || border.ink>0xffffff {continue;}
            let paint=match border.line {
                css::BorderLine::Dotted=>Surface::Dashed{ink:border.ink,dots:true},
                css::BorderLine::Dashed=>Surface::Dashed{ink:border.ink,dots:false},
                _=>Surface::Solid(border.ink),
            };
            self.page.decor.push((outer[i],paint));
            if strokes[i]<border.width && inner[i].w>0. && inner[i].h>0. {
                self.page.decor.push((inner[i],paint));
            }
        }
    }

    fn place_image(&mut self, image:&Illustration, x:f32, y:f32, link:Option<usize>) {
        let rect=image.rect(x,y);
        if image.asset!=usize::MAX {self.page.pictures.push(super::PlacedPicture{asset:image.asset,rect,preview:image.preview.clone()});}
        if let Some(target)=link {self.page.links.push((rect,target));}
        self.offset+=1;
    }

    fn image(&mut self, block: Block, s: Style, (asset, size, recovered): (usize, Size, bool), link: Option<usize>, alt: &str) -> Result<()> {
        let layout=self.engine.layout;
        let size=if layout.vertical() {Size{w:size.h,h:size.w}}else{size};
        let mut margin=s.margin;
        for (i,m) in margin.iter_mut().enumerate() {*m+=s.padding[i]+s.border[i].width;}
        let max_w=(block.width-if s.width>0. {0.}else{margin[1]+margin[3]}).max(1.);
        let max_h=(self.bottom()-layout.pad_y-margin[0]-margin[2]).max(1.);
        let mut w=if s.width>0. {s.width} else if s.height>0. {size.w*s.height/size.h} else {size.w};
        let mut h=if s.height>0. {s.height} else {size.h*w/size.w};
        if s.contain {
            let scale=(w/size.w).min(h/size.h);
            let extra_x=(w-size.w*scale)*0.5;
            let extra_y=(h-size.h*scale)*0.5;
            if w<=max_w && h<=max_h {
                margin[1]+=extra_x;margin[3]+=extra_x;
                margin[0]+=extra_y;margin[2]+=extra_y;
            }
            w=size.w*scale;h=size.h*scale;
        }
        if s.max_width>0. && w>s.max_width {
            if s.height<=0. {h*=s.max_width/w;}
            w=s.max_width;
        }
        if s.max_height>0. && h>s.max_height {
            if s.width<=0. {w*=s.max_height/h;}
            h=s.max_height;
        }
        // A malformed full-size cover can overflow into an empty leading column
        // in the web reader. Fit it into this column without cutting off the art.
        let inline=!layout.optimized && !s.block && s.float==Float::None;
        let in_column=inline && w<=(layout.width-2.*layout.pad_x).floor()+0.02
            && block.left+margin[3]+block.style.indent.max(0.)+w<=layout.width+0.02;
        let oversized=(!in_column && w>max_w+0.02) || h>max_h+0.02;
        // A wide inline equation occupies its full line box. Keep that box,
        // including the baseline descent, even if only the ink must shrink.
        // A repaired URL previously reserved only a placeholder. Allocate
        // the visible height of that illustration, not the raw file height.
        let keep_line=oversized && inline && !recovered && h<=max_h+0.02;
        if self.fragment.is_some() && h>max_h+0.02 {self.page.tall_artwork=true;}
        if oversized {
            let available=if keep_line {h}else{max_h};
            let scale=(max_w/size.w).min(available/size.h);
            let painted=size.h*scale;
            if keep_line && painted<h {
                let inset=(css::units(h)-css::units(painted))*0.5;
                margin[0]+=inset;
                margin[2]+=inset;
            }
            w=size.w*scale;
            h=painted;
        }
        let preview = (!s.restricted_image).then(|| alt.trim().chars().take(256).collect());
        let image=Illustration{asset,preview,margin,size:Size{w:css::units(w).max(1.),h:css::units(h).max(1.)}};
        if s.float!=Float::None {
            let x=block.left+if s.float==Float::Right {block.width-image.width()}else{0.};
            let y=self.y+self.margin;
            let bottom = y + image.height();
            let pending=boxes::PendingFloat::Image{image,x,side:s.float,link,targets:std::mem::take(&mut self.pending)};
            if self.fixed.is_none() && bottom>self.bottom() && !self.page.empty() {
                self.deferred.push(pending);
            } else {self.place_float(pending,y)?;}
        } else if s.block || (!layout.optimized && oversized && !keep_line && self.para.text.is_empty()) {
            let extra=(block.width-image.width()).max(0.);
            let shift=if block.style.center_box || oversized {extra*0.5}
                else if layout.optimized {align(s.align,extra)}else{auto_margins(s,extra)};
            let x=block.left+shift;
            self.measure=self.measure.max(block.left+image.width());
            let y=self.advance(image.height())?;
            self.place_image(&image,x,y,link);
        } else {
            self.para.image(image,s,link);
        }
        Ok(())
    }

    fn shape(&mut self, para:&Paragraph, parent:Metrics)->Result<()> {
        self.glyphs.clear();
        self.spacing.clear();
        self.lines.clear();
        self.breaks.clear();
        self.rubies.clear();
        let mut prev=0;
        for (id,run) in para.runs.iter().enumerate() {
            let s=run.style;
            let (above,below)=if let Some(pic)=&run.picture {
                self.glyphs.push(Glyph{font:0,id:0,flags:0,offset:prev as u32,x:0.,y:0.,
                    size:0.,advance:pic.width(),ink:0});
                (pic.height(),0.)
            } else {
                self.engine.fonts.shape(&para.text[prev..run.end],s,prev,&mut self.glyphs);
                let m=self.engine.fonts.metrics(s);
                (m.above,m.below)
            };
            let raise=rise(s.vertical,parent,above,below);
            // Tight line-height can put the lower edge above the baseline.
            // Only compare it against an actual ancestor, never a zero box.
            let (above,below)=if let Some([top,bottom])=run.enclosing
                && !matches!(s.vertical,Vertical::Top|Vertical::Bottom) {
                (above.max(top-raise),below.max(bottom+raise))
            }else{(above,below)};
            let span=Span{
                above,below,inset:[0.;2],raise,vertical:s.vertical,link:run.link,background:s.background,
                run:id,wrap:s.wrap,nowrap:s.nowrap,
            };
            if s.leading==css::Leading::Normal && s.vertical==Vertical::Baseline && run.picture.is_none() {
                // Normal leading follows secondary faces only where used.
                let glyphs=&self.glyphs[self.spacing.len()..];
                for group in glyphs.chunk_by(|a,b|a.font==b.font) {
                    let m=self.engine.fonts.metrics_for(group[0].font,s);
                    self.spacing.resize(self.spacing.len()+group.len(),Span{
                        above:above.max(m.ascent),below:below.max(m.descent),..span
                    });
                }
            } else {self.spacing.resize(self.glyphs.len(),span);}
            prev=run.end;
        }
        self.engine.glyph_count+=self.glyphs.len();
        ensure!(self.engine.glyph_count<=224*1024*1024/size_of::<Glyph>(),"본문 크기가 제한을 넘었습니다.");
        let mut boundaries=linebreaks(&para.text).peekable();
        let mut previous=' ';
        let mut prior=' ';
        for (i,(g,span)) in self.glyphs.iter().zip(&self.spacing).enumerate() {
            let pos=g.offset as usize;
            let ch=para.text[pos..].chars().next().unwrap_or(' ');
            while boundaries.peek().is_some_and(|b|b.0<pos) {boundaries.next();}
            let normal=boundaries.peek().is_some_and(|b|b.0==pos);
            let atomic=ch=='\u{fffc}' || previous=='\u{fffc}';
            let cluster=i>0 && g.offset!=self.glyphs[i-1].offset;
            let preserved=matches!(ch,'\u{a0}'|'\u{2060}') || matches!(previous,'\u{a0}'|'\u{2060}');
            let allowed=match span.wrap {
                Wrap::Normal=>(normal && !(matches!(previous,'/'|'|') && ch.is_ascii_alphanumeric()))
                    || (previous=='-' && prior.is_ascii_alphanumeric() && ch.is_ascii_digit())
                    || matches!((previous,ch),('”','“')|('’','‘'))
                    || (previous==' ' && ch=='.' && para.text.as_bytes().get(pos+1).is_some_and(u8::is_ascii_digit)),
                Wrap::Keep=>normal && (!ch.is_alphanumeric() || !previous.is_alphanumeric()),
                Wrap::All=>!prohibited(previous,ch)
                    && (previous==' ' || !matches!(ch,'…'|'"'|'\''))
                    && !(ch=='-' && matches!(previous,'가'..='힣'))
                    && !(matches!(previous,'’'|'”'|'"'|'\'') && ch.is_alphanumeric()),
            };
            let nowrap=span.nowrap && i>0 && self.spacing[i-1].nowrap;
            self.breaks.push(cluster && !nowrap && !preserved && (allowed || atomic));
            prior=previous;
            previous=ch;
        }
        for &InlineInset{from,to,edges:[top,mut right,bottom,mut left],width,alignment} in &para.insets {
            let a=self.glyphs.partition_point(|g|(g.offset as usize)<from);
            let b=self.glyphs.partition_point(|g|(g.offset as usize)<to);
            if a<b {
                if width>0. {
                    let used=self.glyphs[a..b].iter().map(|g|g.advance).sum::<f32>();
                    let extra=(width-used).max(0.);
                    let shift=align(alignment,extra);
                    left+=shift;
                    right+=extra-shift;
                    if extra>0. {
                        self.breaks[a+1..b].fill(false);
                        if b<self.breaks.len() {self.breaks[b]=true;}
                    }
                }
                if top!=0. || bottom!=0. {
                    // Unlike a plain inline, a baseline-aligned inline block
                    // contributes its vertical margin box to the line. Keep
                    // the edges on the first and last glyph for long labels.
                    let first=&self.spacing[a];
                    let last=&self.spacing[b-1];
                    let mut above=first.above+first.raise;
                    let mut below=last.below-last.raise;
                    for span in &self.spacing[a..b] {
                        above=above.max(span.above+span.raise);
                        below=below.max(span.below-span.raise);
                    }
                    self.spacing[a].above=above+top-self.spacing[a].raise;
                    self.spacing[b-1].below=below+bottom+self.spacing[b-1].raise;
                }
                self.spacing[a].inset[0]+=left;
                self.spacing[b-1].inset[1]+=right;
                self.glyphs[a].advance+=left;
                self.glyphs[b-1].advance+=right;
            }
        }
        for note in &para.annotations {
            let a=self.glyphs.partition_point(|g|(g.offset as usize)<note.start);
            let b=self.glyphs.partition_point(|g|(g.offset as usize)<note.end);
            if a>=b || self.rubies.last().is_some_and(|last|a<last.end) {continue;}
            let mut glyphs=vec![];
            self.engine.fonts.shape(&note.value,note.style,0,&mut glyphs);
            self.engine.glyph_count+=glyphs.len();
            ensure!(self.engine.glyph_count<=224*1024*1024/size_of::<Glyph>(),"본문 크기가 제한을 넘었습니다.");
            // Outside punctuation can still wrap. Keep a short base and its
            // reading together. An overlong base remains normally breakable.
            let base=self.glyphs[a..b].iter().map(|g|g.advance).sum::<f32>();
            let width=glyphs.iter().map(|g|g.advance).sum::<f32>();
            let available=self.engine.layout.width-2.*self.engine.layout.pad_x;
            if base<=0. || base>available || glyphs.is_empty() {continue;}
            if width>available.min(base*2.) {
                let scale=available.min(base*2.)/width;
                for g in &mut glyphs {g.size*=scale;g.advance*=scale;g.x*=scale;g.y*=scale;}
            }
            let width=glyphs.iter().map(|g|g.advance).sum::<f32>();
            let extra=(width-base).max(0.);
            self.glyphs[a].x+=extra*0.5;
            self.glyphs[a].advance+=extra*0.5;
            self.glyphs[b-1].advance+=extra*0.5;
            self.breaks[a+1..b].fill(false);
            let n=glyphs.len() as f32;
            let between=(base-width).max(0.)/n;
            let mut x=between*0.5;
            for g in &mut glyphs {
                g.x+=x;
                x+=g.advance+between;
            }
            let metrics=self.engine.fonts.metrics(note.style);
            let dy=if note.style.ruby_under {
                parent.descent+metrics.ascent
            }else{
                // A Korean body face may have no ideographs. Position readings
                // against the face that actually drew the base characters.
                let ascent=self.glyphs[a..b].iter().map(|g|self.engine.fonts.ascent(*g)).fold(0.,f32::max);
                -ascent-metrics.descent+note.style.size*0.375
            };
            self.rubies.push(Ruby{start:a,end:b,dy,glyphs});
        }

        Ok(())
    }

    // Plain-text dividers are often authored as one unbreakable run. Keep
    // its original glyphs and selection offsets while fitting the final mark
    // inside the column. Never condense prose, links, or preformatted text.
    fn fit_divider(&mut self,para:&Paragraph,limit:f32) {
        let n=self.glyphs.len();
        if !(12..=512).contains(&n) || n!=para.text.len() || para.runs.len()!=1
            || self.engine.layout.optimized || self.fixed.is_some() {return;}
        let run=&para.runs[0];
        let bytes=para.text.as_bytes();
        // A row of hyphens still takes normal line breaks in the reader.
        if run.link.is_some() || run.style.pre || run.style.vertical_flow || run.style.wrap!=Wrap::Normal
            || !bytes.iter().all(|c|*c==b'=')
            || self.breaks.iter().any(|allowed|*allowed)
            || self.spacing.iter().any(|s|s.inset!=[0.;2]) {return;}
        let last=self.glyphs[n-1].advance;
        let step=(limit-last)/(n-1) as f32;
        if step>=last || step<(last*0.25).max(1.) {return;}
        for g in &mut self.glyphs[..n-1] {g.advance=step;}
    }

    // A pair adjustment in a shaped Latin word applies only while both
    // letters share a line. Keep ligatures and other clusters intact.
    fn line_end_adjustment(&self,para:&Paragraph,end:usize)->f32 {
        if end==0 || end==self.glyphs.len() || !self.breaks[end] {return 0.;}
        let span=self.spacing[end-1];
        if span.wrap!=Wrap::All || span.run!=self.spacing[end].run {return 0.;}
        let last=self.glyphs[end-1];
        let next=self.glyphs[end];
        let bytes=para.text.as_bytes();
        if last.font!=next.font || last.offset+1!=next.offset
            || !bytes[last.offset as usize].is_ascii_alphabetic()
            || !bytes[next.offset as usize].is_ascii_alphabetic() {return 0.;}
        let style=para.runs[span.run].style;
        if style.vertical_flow || span.inset!=[0.;2] {return 0.;}
        let Some(advance)=self.engine.fonts.unpaired_advance(last) else {return 0.;};
        (advance+style.space).clamp(0.,style.size*5.+64.)-last.advance
    }

    fn build_lines(&mut self, block:Block, para:&Paragraph, parent:Metrics,mut from:usize) {
        let mut indent=if from>0 || self.continued==Some(block.id) {0.} else {
            block.style.indent_percent.map_or(block.style.indent,|r|css::units(r*block.width))
                .clamp(-block.left,block.width-1.)
        };
        let mut y=self.y+self.margin;
        while from<self.glyphs.len() {
            let mut left=block.left;
            let mut right=left+block.width;
            for f in &self.floats {
                if f.rect.y+f.rect.h<=y || f.rect.y>=y+parent.height() {continue;}
                match f.side {
                    Float::Left=>left=left.max(f.rect.x+f.rect.w),
                    Float::Right=>right=right.min(f.rect.x),
                    _=>{}
                }
            }
            let limit=(right-left-indent).max(1.);
            if from==0 {self.fit_divider(para,limit);}
            let mut last=None;
            let mut end=from;
            let mut width=0.;
            while let Some(g)=self.glyphs.get(end) {
                if end>from && self.breaks[end] {last=Some((end,width));}
                let blank=para.text.as_bytes()[g.offset as usize]==b' ';
                if end>from && width+g.advance>limit+1./64. && !blank {
                    if let Some(point)=last {(end,width)=point;break;}
                    if width+g.advance>block.width+0.01 || !self.spacing[end].nowrap {break;}
                }
                width+=g.advance;
                end+=1;
            }
            let mut last_adjust=self.line_end_adjustment(para,end);
            while end>from+1 && last_adjust>0. && width+last_adjust>limit+1./64. {
                let Some(earlier)=(from+1..end).rev().find(|i|self.breaks[*i]) else {break;};
                for g in &self.glyphs[earlier..end] {width-=g.advance;}
                end=earlier;
                last_adjust=self.line_end_adjustment(para,end);
            }
            width+=last_adjust;
            let mut visible=end;
            if !block.style.pre {
                while visible>from && para.text.as_bytes()[self.glyphs[visible-1].offset as usize]==b' ' {
                    width-=self.glyphs[visible-1].advance;
                    visible-=1;
                }
            }
            if visible>from {
                let mut above=parent.above;
                let mut below=parent.below;
                let mut top=0f32;
                let mut bottom=0f32;
                for span in &self.spacing[from..visible] {
                    match span.vertical {
                        Vertical::Top=>top=top.max(span.above+span.below),
                        Vertical::Bottom=>bottom=bottom.max(span.above+span.below),
                        _=>{
                            above=above.max(span.above+span.raise);
                            below=below.max(span.below-span.raise);
                        }
                    }
                }
                // Interlinear readings can use the adjacent half-leading. At
                // the paragraph edge allow additional room to avoid clipping.
                for note in &self.rubies[self.rubies.partition_point(|r|r.start<from)..] {
                    if note.start>=visible {break;}
                    let h=note.glyphs[0].size;
                    if note.dy<0. {
                        let room=if from==0 {0.}else{(parent.below-parent.descent).max(0.)};
                        above=above.max((h*0.8-note.dy-room+1.).round());
                    } else {
                        below=below.max((note.dy+h*0.2).round());
                    }
                }
                below=below.max(top-above);
                above=above.max(bottom-below);
                let height=(above+below).max(0.);
                self.measure=self.measure.max(left+indent+width);
                let extra=(limit-width).max(0.);
                self.lines.push(Line{start:from,end:visible,left:left+indent,extra,last_adjust,above,height});
                y+=height;
            }
            from=end.max(from+1);
            indent=0.;
        }
    }

    fn line_count(&self,start:usize,style:Style,following:f32)->usize {
        if self.fixed.is_some() {return self.lines.len()-start;}
        let available=self.bottom()-self.y-self.margin;
        let mut used=0.;
        let remaining=&self.lines[start..];
        let mut count=0;
        for (idx,line) in remaining.iter().enumerate() {
            let trailing=if idx+1==remaining.len() {
                let tail=style.padding[2]+style.border[2].width+style.keep_next+style.trailing_inset;
                // Before a manual break the next line still counts for
                // orphans. Its space can overlap the closing inset.
                if following>0. && start==0 && remaining.len()<style.orphans {tail.max(following)}else{tail}
            }else{0.};
            if used+line.height+trailing>available+0.001 {break;}
            used+=line.height;
            count+=1;
        }
        if count==remaining.len() {return count;}
        if count==1 && !style.avoid_inside && style.keep_next==0. && remaining.len()==2 && used+remaining[1].height<=available {
            return count;
        }
        if count<style.orphans || (start==0 && style.avoid_inside) {return 0;}
        let left=remaining.len()-count;
        // If a short paragraph cannot satisfy both limits, keep its first
        // lines in the current column, as the reference viewer does.
        if left<style.widows && remaining.len()>=style.orphans+style.widows {
            count=remaining.len()-style.widows;
        }
        count
    }

    fn place_line(&mut self, li:usize, block:Block, para:&Paragraph)->Result<()> {
        let line=self.lines[li];
        let Line{start,end,left,extra,above,height,..}=line;
        let justify=block.style.align==Align::Justify && li+1<self.lines.len();
        let blanks=if justify {
            self.glyphs[start..end].iter().filter(|g|para.text.as_bytes()[g.offset as usize]==b' ').count()
        }else{0};
        // A line containing a single long Latin word or a URL has no
        // justification opportunities between its letters.
        let inter_character=justify && blanks==0 && !self.spacing[start..end].iter()
            .any(|span|para.runs[span.run].picture.is_some()) && self.glyphs[start..end].iter().any(|g|{
            matches!(para.text[g.offset as usize..].chars().next(),
                Some('\u{1100}'..='\u{11ff}'|'\u{2e80}'..='\u{a4cf}'|'\u{ac00}'..='\u{d7ff}'
                    |'\u{f900}'..='\u{faff}'|'\u{ff01}'..='\u{ff60}'|'\u{20000}'..='\u{323af}'))
        });
        let spread=if justify && (blanks>0 || inter_character) {
            extra/(if blanks==0 {(end-start).saturating_sub(1).max(1)}else{blanks}) as f32
        }else{0.};
        let mut x=left+if block.style.center_box {extra*0.5}else{align(block.style.align,extra)};
        let y=self.advance(height)?;
        let mut src=self.glyphs[start].offset as usize;
        let until=self.lines.get(li+1).map_or(para.text.len(),|line|self.glyphs[line.start].offset as usize);
        let mut base=self.page.value.len();
        let mut ruby=self.rubies.partition_point(|r|r.start<start);
        for i in start..end {
            let mut g=self.glyphs[i];
            let span=self.spacing[i];
            let [before,after]=span.inset;
            x+=before;
            g.advance-=before+after;
            let pos=g.offset as usize;
            let space=para.text.as_bytes()[pos]==b' ';
            let baseline=y+match span.vertical {
                Vertical::Top=>span.above,
                Vertical::Bottom=>height-span.below,
                _=>above-span.raise,
            };
            if let Some(note)=self.rubies.get(ruby) && note.start==i {
                for g in &note.glyphs {
                    let mut g=*g;
                    g.x+=x;
                    g.y+=baseline+note.dy;
                    self.page.furniture.push(g);
                }
                ruby+=1;
            }
            let run=&para.runs[span.run];
            if let Some(image)=&run.picture {
                spoken::transfer(&mut self.page.voice,&para.voice,src..pos,self.page.value.len());
                para.count_text(src,pos,&mut self.page.shared_text);
                self.page.value.push_str(&para.text[src..pos]);
                self.offset+=pos-src;
                self.place_image(image,x,baseline-image.height(),span.link);
                src=run.end;
                base=self.page.value.len();
                x+=g.advance+after;
                continue;
            }
            g.offset=(base+pos-src) as u32;
            g.x+=x;
            g.y+=baseline;
            if i+1==end {g.advance+=line.last_adjust;}
            if space || (blanks==0 && i+1<end) {g.advance+=spread;}
            let rect=Rect{x,y,w:g.advance,h:height};
            if let Some(bg)=span.background && bg!=self.paper && Some(bg)!=block.style.background {
                self.page.decor.push((rect,Surface::Solid(bg)));
            }
            if let Some(target)=span.link {
                if let Some((r,t))=self.page.links.last_mut() && *t==target && r.y==y {
                    r.w+=g.advance;
                } else {self.page.links.push((rect,target));}
            }
            x+=g.advance+after;
            if let Some(shadow)=run.style.shadow {
                let pos=self.page.glyphs.len();
                if let Some((range,style))=self.page.shadows.last_mut() && range.end==pos && *style==shadow {
                    range.end+=1;
                } else {
                    self.page.shadows.push((pos..pos+1,shadow));
                }
            }
            self.page.glyphs.push(g);
        }
        spoken::transfer(&mut self.page.voice,&para.voice,src..until,self.page.value.len());
        para.count_text(src,until,&mut self.page.shared_text);
        self.page.value.push_str(&para.text[src..until]);
        self.offset+=until-src;
        Ok(())
    }

    fn flush(&mut self,block:Block)->Result<()> {
        self.flush_before_break(block,false)
    }

    fn flush_before_break(&mut self,mut block:Block,more:bool)->Result<()> {
        if self.para.text.is_empty(){return Ok(());}
        let mut para=std::mem::take(&mut self.para);
        let parent=self.engine.fonts.metrics(block.style);
        self.shape(&para,parent)?;
        self.build_lines(block,&para,parent,0);
        // An explicit break continues this paragraph. Count earlier lines
        // towards orphans, and the line after the break towards widows.
        if self.continued==Some(block.id) {block.style.orphans=1;}
        if more {block.style.widows=block.style.widows.saturating_sub(1).max(1);}
        let following=if more {parent.height()}else{0.};
        let mut start=0;
        while start<self.lines.len() {
            let mut n=self.line_count(start,block.style,following);
            if n==0 && self.page.empty() && self.fixed.is_none() && self.lines.len()==1
                && para.runs.len()==1 && para.runs[0].picture.is_some() && self.floats.is_empty()
                && self.y+self.margin+self.lines[0].height>self.bottom()+0.03 {
                // Collapse the empty leading column generated by a BOM or a
                // margin before a full-page image. Keep the next column's origin.
                self.y=self.engine.layout.pad_y;
                self.margin=0.;
            }
            if n==0 && !self.page.empty() {
                let wrap=!self.floats.is_empty() || !self.deferred.is_empty();
                self.finish()?;
                if start==0 {self.y+=block.style.padding[0]+block.style.border[0].width;}
                if wrap {
                    let from=self.lines[start].start;
                    self.lines.truncate(start);
                    self.build_lines(block,&para,parent,from);
                }
                n=self.line_count(start,block.style,following);
            }
            let end=start+n.max(1);
            for li in start..end { self.place_line(li,block,&para)?; }
            start=end;
            if start<self.lines.len() {
                let wrap=!self.floats.is_empty() || !self.deferred.is_empty();
                self.finish()?;
                if wrap {
                    let from=self.lines[start].start;
                    self.lines.truncate(start);
                    self.build_lines(block,&para,parent,from);
                }
            }
        }
        if para.runs.iter().any(|r|r.picture.is_none()) {
            self.page.value.push('\n');
            self.offset+=1;
        }
        para.text.clear();
        para.runs.clear();
        para.insets.clear();
        para.annotations.clear();
        para.voice.clear();
        para.space=None;
        self.para=para;
        Ok(())
    }
}

pub(super) fn prohibited(left:char, right:char)->bool {
    "([{《〈「『“‘（【〔［｛£$€¥₩".contains(left)
        || " )]}!%,.:;?/》〉」』”’）】〕］｝。、，。！？：；".contains(right)
}

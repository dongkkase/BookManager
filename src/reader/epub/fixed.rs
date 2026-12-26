//! Fixed spine items have their own CSS viewport. Lay them out at that
//! resolution, then put all paint and interaction coordinates on the sheet.
use super::{Layout,Page,css::Scale,decor::Surface};
use crate::{Rect,Size};

#[derive(Clone,Copy,Default)]
pub(super) struct Metadata {
    enabled:bool,
    resolution:Option<Size>,
}

fn size(w:f32,h:f32)->Option<Size> {
    (w>=1. && h>=1. && w<=50_000. && h<=50_000.).then_some(Size{w,h})
}

impl Metadata {
    pub(super) fn read(xml:&roxmltree::Document<'_>)->Self {
        let mut layout=None;
        let mut legacy=false;
        let mut resolution=None;
        for node in xml.descendants().filter(|n|n.has_tag_name("meta")) {
            if node.attribute("property")==Some("rendition:layout") && layout.is_none() {
                layout=Some(node.text().is_some_and(|s|s.trim()=="pre-paginated"));
            }
            let value=node.attribute("content").unwrap_or("").trim();
            match node.attribute("name") {
                Some("fixed-layout")=>legacy|=value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("yes"),
                Some("original-resolution") if resolution.is_none()=>{
                    if let Some((w,h))=value.split_once(['x','X','×'])
                        && let (Ok(w),Ok(h))=(w.trim().parse(),h.trim().parse()) {
                        resolution=size(w,h);
                    }
                }
                _=>{}
            }
        }
        Self{enabled:layout.unwrap_or(legacy),resolution}
    }

    pub(super) fn item(mut self,properties:&str)->Self {
        let has=|token:&str|properties.split_ascii_whitespace().any(|v|v==token);
        if has("rendition:layout-pre-paginated") {self.enabled=true;}
        else if has("rendition:layout-reflowable") {self.enabled=false;}
        self
    }

    pub(super) fn viewport(self,html:&scraper::Html)->Option<Size> {
        if !self.enabled {return None;}
        let meta=scraper::Selector::parse("meta[name]").ok()?;
        html.select(&meta).find(|node|node.attr("name").is_some_and(|s|s.eq_ignore_ascii_case("viewport")))
            .and_then(|node|parse(node.attr("content")?)).or(self.resolution)
    }
}

fn parse(content:&str)->Option<Size> {
    let mut parts=content.split(|c:char|c.is_ascii_whitespace() || matches!(c,','|';'|'='))
        .filter(|s|!s.is_empty());
    let mut w=None;
    let mut h=None;
    while let Some(name)=parts.next() {
        if name.eq_ignore_ascii_case("width") {w=parts.next()?.parse().ok();}
        else if name.eq_ignore_ascii_case("height") {h=parts.next()?.parse().ok();}
        if let (Some(w),Some(h))=(w,h) {return size(w,h);}
    }
    None
}

impl Page {
    pub(super) fn visible_rect(&self,r:Rect)->Option<Rect> {
        let Some(frame)=self.frame else {return Some(r);};
        let x=r.x.max(frame.x);
        let y=r.y.max(frame.y);
        let w=(r.x+r.w).min(frame.x+frame.w)-x;
        let h=(r.y+r.h).min(frame.y+frame.h)-y;
        (w>0. && h>0.).then_some(Rect{x,y,w,h})
    }

    pub(super) fn fit_viewport(&mut self,viewport:Size,sheet:Layout) {
        let scale=((sheet.width-2.*sheet.pad_x)/viewport.w).min((sheet.height-2.*sheet.pad_y)/viewport.h);
        let frame=Rect{x:(sheet.width-viewport.w*scale)/2.,y:sheet.pad_y,w:viewport.w*scale,h:viewport.h*scale};
        self.frame=Some(frame);
        let transform=|r:&mut Rect|{
            r.x=frame.x+r.x*scale;
            r.y=frame.y+r.y*scale;
            r.w*=scale;
            r.h*=scale;
        };
        for glyph in self.glyphs.iter_mut().chain(&mut self.furniture) {
            glyph.x=frame.x+glyph.x*scale;
            glyph.y=frame.y+glyph.y*scale;
            glyph.size*=scale;
            glyph.advance*=scale;
        }
        for (_,shadow) in &mut self.shadows {
            shadow.dx*=scale;
            shadow.dy*=scale;
            shadow.blur*=scale;
        }
        for (_,rect) in &mut self.pictures {transform(rect);}
        for (rect,_) in &mut self.links {transform(rect);}
        for (rect,_) in &mut self.decor {transform(rect);}
        for surface in self.wall.iter_mut().chain(self.decor.iter_mut().map(|(_,s)|s)) {
            match surface {
                Surface::Round(_,radii,width)|Surface::Outline{radii,width,..}=>{
                    *radii=radii.map(|n|n*scale);
                    *width*=scale;
                }
                Surface::Artwork(_,natural,style)=>{
                    natural.w*=scale;
                    natural.h*=scale;
                    if let Scale::Dimensions(w,h)=&mut style.scale {
                        if *w>0. {*w*=scale;}
                        if *h>0. {*h*=scale;}
                    }
                }
                Surface::Solid(_)|Surface::Dashed{..}=>{}
            }
        }
        self.consumed=frame.y+frame.h;
    }
}

pub(super) fn clip(pix:&mut tiny_skia::Pixmap,frame:Rect,scale:f32,paper:u32) {
    // Rasterize at the output resolution even if a document specifies a very
    // large viewport. Anything outside the scaled frame belongs to the sheet.
    let width=pix.width() as f32;
    let height=pix.height() as f32;
    let x=(frame.x*scale).round();
    let y=(frame.y*scale).round();
    let right=((frame.x+frame.w)*scale).round();
    let bottom=((frame.y+frame.h)*scale).round();
    for r in [
        Rect{x:0.,y:0.,w:width,h:y},
        Rect{x:0.,y:bottom,w:width,h:height-bottom},
        Rect{x:0.,y,w:x,h:bottom-y},
        Rect{x:right,y,w:width-right,h:bottom-y},
    ] {
        if r.w>0. && r.h>0. {super::rectangle(pix,r,paper,1.);}
    }
}

#[derive(Clone,Copy,Default)]
pub(super) struct Position {
    pub absolute:bool,
    pub relative:bool,
    pub edges:[Option<f32>;4],
}

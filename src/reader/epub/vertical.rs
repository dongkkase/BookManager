//! Reflow vertical-rl in logical inline/block coordinates, then place glyph
//! origins, illustrations and hit targets in physical page coordinates.
use super::{Layout,Page,Rect,font::Glyph};

pub(super) const UPRIGHT:u8=16;
pub(super) const SIDEWAYS:u8=32;

pub(super) fn upright(ch:char)->bool {
    use unicode_vo::Orientation::{Upright,TransformedOrUpright};
    matches!(unicode_vo::char_orientation(ch),Upright|TransformedOrUpright)
}

impl Layout {
    pub(super) fn vertical(self)->bool {self.typesetting().is_some_and(|t|t.vertical)}

    pub(super) fn logical(self)->Self {
        if !self.vertical() {return self;}
        let mut result=Self{width:self.height-self.folio(),height:self.width,pad_x:self.pad_y,pad_y:self.pad_x,..self};
        if let Some(t)=&mut result.typography {t.footer=false;}
        result
    }
}

impl Glyph {
    pub(super) fn bounds(&self)->Rect {
        let (x,y,size,advance)=(self.x,self.y,self.size,self.advance.max(1.));
        if self.flags&SIDEWAYS!=0 {
            Rect{x:x-size*0.24,y,w:size*1.12,h:advance}
        }else if self.flags&UPRIGHT!=0 {
            Rect{x,y:y-size*0.88,w:size,h:advance}
        }else{
            Rect{x,y:y-size*0.88,w:advance,h:size*1.12}
        }
    }
}

impl Page {
    pub(super) fn vertical_positions(&mut self,width:f32) {
        let place=|rect:&mut Rect|{
            *rect=Rect{x:width-rect.y-rect.h,y:rect.x,w:rect.h,h:rect.w};
        };
        for glyph in self.glyphs.iter_mut().chain(&mut self.furniture) {
            (glyph.x,glyph.y)=(width-glyph.y,glyph.x);
        }
        for (_,rect) in &mut self.pictures {place(rect);}
        for (rect,_) in &mut self.decor {place(rect);}
        for (rect,_) in &mut self.links {place(rect);}
    }
}

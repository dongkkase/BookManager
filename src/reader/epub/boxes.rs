//! Layout for a compact group that must travel together. A scratch page lets
//! an image, its caption, links, and selectable letters move as one object.
use super::{Block,Flow,Float,Floating,Page,Paragraph,Rect,Style,Typesetter,align,spoken};
use anyhow::{Result,ensure};
use scraper::ElementRef;
use std::collections::HashMap;

pub(super) struct Fragment {
    page:Page,
    width:f32,
    height:f32,
    offset:usize,
    glyphs:usize,
    targets:Vec<String>,
    links:Vec<super::Target>,
    margin:[f32;4],
}

impl Fragment {
    fn outer_width(&self)->f32 {self.width+self.margin[1]+self.margin[3]}
    fn outer_height(&self)->f32 {self.height+self.margin[0]+self.margin[2]}
}

pub(super) enum PendingFloat {
    Group{fragment:Box<Fragment>,x:f32,side:Float},
    Image{image:super::Illustration,x:f32,side:Float,link:Option<usize>,targets:Vec<String>},
}

fn horizontal(s:Style)->f32 {
    s.padding[1]+s.padding[3]+s.border[1].width+s.border[3].width
}

impl Flow<'_,'_,'_> {
    fn measure_box(&mut self, el:ElementRef<'_>, parent:Block, mut style:Style, width:f32,
        link:Option<usize>,depth:usize)->Result<Option<(Fragment,f32)>> {
        // One level of scratch layout only. If the content is too large, lay
        // the original nodes out in the normal paged flow without truncation.
        if width<1. || self.fragment.is_some() {return Ok(None);}
        let mut layout=self.engine.layout;
        layout.width-=layout.pad_x*2.;
        layout.height-=layout.pad_y*2.;
        layout.pad_x=0.;
        layout.pad_y=0.;
        let mut links=vec![];
        let link=link.map(|index|{links.push(self.engine.links[index].clone());0});
        let mut engine=Typesetter {
            fonts:self.engine.fonts,archive:self.engine.archive,images:self.engine.images,
            pages:vec![],targets:HashMap::new(),links,glyph_count:0,layout,
        };
        let margin=style.margin;
        style.margin=[0.;4];
        style.float=Float::None;
        style.width=0.;
        style.min_width=0.;
        style.block=true;
        style.inline_box=false;
        style.auto_left=false;
        style.auto_right=false;
        style.break_before=false;
        style.break_after=false;
        let mut sub=Flow{
            engine:&mut engine,section:self.section,offset:0,path:self.path,sheet:self.sheet,sounds:self.sounds,labels:self.labels,numbers:self.numbers,revealed:self.revealed,
            page:Page::new(self.section,0,self.paper),y:0.,margin:0.,paper:self.paper,
            spoken:self.spoken.clone(),declared:self.declared,
            pending:vec![],para:Paragraph::default(),nodes:0,glyphs:vec![],lines:vec![],
            spacing:vec![],breaks:vec![],floats:vec![],rubies:vec![],continued:None,
            fragment:Some(style),fixed:None,measure:0.,deferred:vec![],
        };
        let outer=Block{id:0,width,left:0.,style:parent.style};
        sub.walk(el,outer,parent.style,link,depth)?;
        sub.flush(outer)?;
        sub.anchor();
        if !sub.engine.pages.is_empty() || sub.y>layout.height+0.01 {return Ok(None);}
        self.nodes+=sub.nodes.saturating_sub(1);
        ensure!(self.nodes<=250_000,"EPUB 문서의 요소가 너무 많습니다.");
        let used=sub.measure+style.padding[1]+style.border[1].width;
        let height=sub.y+sub.margin;
        let fragment=Fragment{
            page:sub.page,width,height,offset:sub.offset,glyphs:engine.glyph_count,margin,
            targets:engine.targets.into_keys().collect(),links:engine.links,
        };
        Ok(Some((fragment,used)))
    }

    fn capture(&mut self,el:ElementRef<'_>,parent:Block,s:Style,link:Option<usize>,depth:usize)
        ->Result<Option<Fragment>> {
        let extra=if s.border_box {0.}else{horizontal(s)};
        let available=parent.width-s.margin[1]-s.margin[3];
        let mut width=if s.width>0. {(s.width+extra).min(available)}else{available};
        if s.max_width>0. {width=width.min(s.max_width+extra);}
        if s.width==0. && extra>0. && el.children().next().is_none() {
            width=extra;
        }
        width=width.max(s.min_width+extra).min(available);
        let Some((full,used))=self.measure_box(el,parent,s,width,link,depth)? else {return Ok(None);};
        if s.width==0. && !s.avoid_inside && used>0. && used<width-0.5 {
            let narrow=((used*64.).ceil()/64.).max(s.min_width+extra);
            if let Some((smaller,_))=self.measure_box(el,parent,s,narrow,link,depth)?
                && smaller.height<=full.height+0.1 {
                return Ok(Some(smaller));
            }
        }
        Ok(Some(full))
    }

    fn paste(&mut self,mut f:Fragment,x:f32,y:f32)->Result<()> {
        let x=x+f.margin[3];
        let y=y+f.margin[0];
        let offset=self.page.value.len() as u32;
        self.engine.glyph_count+=f.glyphs;
        ensure!(self.engine.glyph_count<=224*1024*1024/size_of::<super::Glyph>(),"본문 크기가 제한을 넘었습니다.");
        let links=self.engine.links.len();
        self.engine.links.append(&mut f.links);
        self.pending.append(&mut f.targets);
        self.anchor();
        for (r,_) in &mut f.page.decor {r.x+=x;r.y+=y;}
        for (_,r) in &mut f.page.pictures {r.x+=x;r.y+=y;}
        for (r,l) in &mut f.page.links {r.x+=x;r.y+=y;*l+=links;}
        for g in f.page.glyphs.iter_mut().chain(&mut f.page.furniture) {
            g.x+=x;g.y+=y;g.offset+=offset;
        }
        spoken::transfer(&mut self.page.voice,&f.page.voice,0..f.page.value.len(),self.page.value.len());
        self.page.value.push_str(&f.page.value);
        self.page.decor.append(&mut f.page.decor);
        self.page.pictures.append(&mut f.page.pictures);
        let base=self.page.glyphs.len();
        self.page.shadows.extend(f.page.shadows.into_iter().map(|(r,s)|((r.start+base)..(r.end+base),s)));
        self.page.glyphs.append(&mut f.page.glyphs);
        self.page.furniture.append(&mut f.page.furniture);
        self.page.links.append(&mut f.page.links);
        self.offset+=f.offset;
        Ok(())
    }

    pub(super) fn place_float(&mut self,pending:PendingFloat,y:f32)->Result<()> {
        match pending {
            PendingFloat::Group{fragment,x,side}=>{
                let rect=Rect{x,y,w:fragment.outer_width(),h:fragment.outer_height()};
                self.floats.push(Floating{rect,side});
                self.paste(*fragment,x,y)
            }
            PendingFloat::Image{image,x,side,link,mut targets}=>{
                self.pending.append(&mut targets);
                self.anchor();
                self.place_image(image,x,y,link);
                self.floats.push(Floating{side,rect:Rect{x,y,w:image.width(),h:image.height()}});
                Ok(())
            }
        }
    }

    pub(super) fn box_element(&mut self,el:ElementRef<'_>,parent:Block,s:Style,
        link:Option<usize>,depth:usize)->Result<bool> {
        let mut parent=parent;
        if s.table && s.float==Float::None {
            // Table margins may overlap the float, its content box may not.
            let mut left=0_f32;
            let mut right=0_f32;
            for f in &self.floats {
                if f.rect.y+f.rect.h<=self.y+self.margin+s.margin[0] {continue;}
                if f.side==Float::Left {
                    left=left.max(f.rect.x+f.rect.w-parent.left-s.margin[3]);
                } else {
                    right=right.max(parent.left+parent.width-f.rect.x-s.margin[1]);
                }
            }
            parent.left+=left;
            parent.width-=left+right;
        }
        let Some(f)=self.capture(el,parent,s,link,depth)? else {return Ok(false);};
        if s.break_before {self.finish()?;}
        let extra=(parent.width-f.outer_width()).max(0.);
        let h=f.outer_height();
        if s.float!=Float::None {
            let x=if s.float==Float::Right {parent.left+extra}else{parent.left};
            // Decide whether to defer the group before fitting tall art.
            // Shrinking it must not force earlier prose to rewrap around it.
            let tall=f.page.tall_artwork;
            let pending=PendingFloat::Group{fragment:Box::new(f),x,side:s.float};
            let y=self.y+self.margin;
            if (tall || y+h>self.bottom()+0.01) && !self.page.empty() {
                // The rest of this column can still receive text. Reserve
                // space in the next one when pagination reaches its top.
                self.deferred.push(pending);
            } else {self.place_float(pending,y)?;}
        } else {
            let shift=if s.inline_box {align(parent.style.align,extra)}else{super::auto_margins(s,extra)};
            let y=self.advance(h.max(0.))?;
            self.paste(f,parent.left+shift,y)?;
        }
        if s.break_after {self.finish()?;}
        Ok(true)
    }

    // Horizontal, single-line flex rows are common in chapter headings,
    // speech bubbles and author credits. Measure bounded labels and icons
    // first so a flexible text column gets the remaining space.
    pub(super) fn flex_row(&mut self,el:ElementRef<'_>,block:Block,link:Option<usize>,depth:usize)
        ->Result<bool> {
        if el.children().any(|n|n.value().as_text().is_some_and(|s|!s.trim().is_empty())) {return Ok(false);}
        let mut row=vec![];
        let mut available=block.width;
        let mut grow=0;
        for child in el.child_elements() {
            if row.len()>=12 {return Ok(false);}
            let s=self.sheet.compute(child,block.style,self.engine.layout,block.width);
            if s.hidden {continue;}
            let part=if s.width>=block.width-0.01 || (s.width==0. && s.flex) {
                grow+=1;
                None
            } else {
                let Some(f)=self.capture(child,block,s,link,depth+1)? else {return Ok(false);};
                available-=f.outer_width();
                Some(f)
            };
            row.push((child,s,part));
        }
        if row.is_empty() || (grow>0 && available<1.) {return Ok(false);}
        if available< -0.1 {
            // Percent bases exclude each item's margins. Shrink the content
            // widths in proportion to their bases, keeping fixed gutters.
            let total=row.iter().filter_map(|(_,s,f)|{
                let basis=f.as_ref()?.width;
                (basis>s.min_width).then_some(basis)
            }).sum::<f32>();
            if total<= -available {return Ok(false);}
            let ratio=(total+available)/total;
            for (child,s,item) in &mut row {
                let Some(f)=item.as_ref() else {continue;};
                if f.width<=s.min_width {continue;}
                let width=(f.width*ratio).max(s.min_width);
                let column=Block{width:width+s.margin[1]+s.margin[3],..block};
                let Some((f,_))=self.measure_box(*child,column,*s,width,link,depth+1)? else {return Ok(false);};
                *item=Some(f);
            }
        }
        let mut parts=vec![];
        for (child,s,part) in row {
            if let Some(part)=part {parts.push(part);}
            else {
                let column=Block{width:available/grow as f32,..block};
                let Some(f)=self.capture(child,column,s,link,depth+1)? else {return Ok(false);};
                parts.push(f);
            }
        }
        let height=parts.iter().map(Fragment::outer_height).fold(0.,f32::max);
        let spare=(block.width-parts.iter().map(Fragment::outer_width).sum::<f32>()).max(0.);
        let mut x=block.left+if block.style.center_box {spare*0.5}else if block.style.end_box {spare}else{0.};
        let y=self.advance(height)?;
        for f in parts {
            let room=height-f.outer_height();
            let dy=if block.style.middle_box {room*0.5}else if block.style.end_align {room}else{0.};
            let width=f.outer_width();
            self.paste(f,x,y+dy)?;
            x+=width;
        }
        Ok(true)
    }
}

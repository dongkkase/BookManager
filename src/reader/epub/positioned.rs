//! Keep absolutely positioned blocks outside the running text of a fixed page.
use super::*;
use super::super::fixed::Position;

impl Flow<'_,'_,'_> {
    pub(super) fn positioned(&mut self,el:ElementRef<'_>,parent:Block,mut style:Style,pos:Position,
        link:Option<usize>,depth:usize)->Result<()> {
        let Some(frame)=self.fixed else {return self.contents(el,parent,style,link,depth,parent.style);};
        self.flush(parent)?;
        let [top,right,bottom,left]=pos.edges;
        let saved=(self.y,self.margin,self.continued);
        let previous=self.fixed;
        let mut parent=parent;
        let mut floats=vec![];
        let mut deferred=vec![];
        if pos.absolute {
            style.float=Float::None;
            style.block=true;
            style.inline_box=false;
            style.avoid_inside=false;
            let dx=left.unwrap_or(0.);
            let dy=top.unwrap_or(0.);
            let available=(frame.w-dx-right.unwrap_or(0.)).max(1.);
            if style.width<=0. && left.is_some() && right.is_some() {
                style.width=(available-style.margin[1]-style.margin[3]).max(1.);
            }
            if style.height<=0. && top.is_some() && let Some(bottom)=bottom {
                style.height=(frame.h-dy-bottom-style.margin[0]-style.margin[2]).max(1.);
            }
            parent.left=frame.x+dx;
            parent.width=available;
            self.y=frame.y+dy;
            self.margin=0.;
            self.continued=None;
            std::mem::swap(&mut floats,&mut self.floats);
            std::mem::swap(&mut deferred,&mut self.deferred);
        }
        let width=if style.width>0. {style.width}else{(parent.width-style.margin[1]-style.margin[3]).max(1.)};
        let height=if style.height>0. {style.height}else{frame.h};
        let origin=self.y;
        self.fixed=Some(Rect{x:parent.left+style.margin[3],y:self.y+style.margin[0],w:width,h:height});
        let (pictures,decor,links)=(self.page.pictures.len(),self.page.decor.len(),self.page.links.len());
        let (glyphs,furniture)=(self.page.glyphs.len(),self.page.furniture.len());
        self.contents(el,parent,style,link,depth,parent.style)?;
        self.flush(parent)?;
        let (x,y)=if pos.absolute {
            let actual_width=if matches!(el.value().name(),"img"|"svg"|"image") {
                self.page.pictures.get(pictures).map_or(width,|(_,rect)|rect.w)
            }else{width};
            let x=if left.is_none() {right.map_or(0.,|r|frame.w-actual_width-r-style.margin[1]-style.margin[3])}else{0.};
            let y=if top.is_none() {bottom.map_or(0.,|b|frame.h-(self.y+self.margin-origin)-b)}else{0.};
            (self.y,self.margin,self.continued)=saved;
            self.floats=floats;
            self.deferred=deferred;
            (x,y)
        }else{
            (left.unwrap_or(-right.unwrap_or(0.)),top.unwrap_or(-bottom.unwrap_or(0.)))
        };
        self.fixed=previous;
        if x!=0. || y!=0. {
            for (_,r) in &mut self.page.pictures[pictures..] {r.x+=x;r.y+=y;}
            for (r,_) in &mut self.page.decor[decor..] {r.x+=x;r.y+=y;}
            for (r,_) in &mut self.page.links[links..] {r.x+=x;r.y+=y;}
            for g in self.page.glyphs[glyphs..].iter_mut().chain(&mut self.page.furniture[furniture..]) {
                g.x+=x;
                g.y+=y;
            }
        }
        Ok(())
    }
}

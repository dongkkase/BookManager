//! Paint the box decoration layer, below the chapter's inline content.
use super::{color,rectangle,css::{Backdrop,Scale},picture::Pictures};
use crate::{Rect,Size};
use tiny_skia::{FillRule,FilterQuality,Paint,PathBuilder,Pattern,Pixmap,SpreadMode,Transform};

#[derive(Clone,Copy)]
pub(super) enum Surface {
    Solid(u32),
    Round(u32,[f32;4],f32),
    Artwork(usize,Size,Backdrop),
}

fn rounded(path:&mut PathBuilder,r:Rect,radii:[f32;4]) {
    let (x,y,w,h)=(r.x,r.y,r.w,r.h);
    let [tl,tr,br,bl]=radii.map(|n|n.clamp(0.,w.min(h)*0.5));
    path.move_to(x+tl,y);
    path.line_to(x+w-tr,y);
    path.quad_to(x+w,y,x+w,y+tr);
    path.line_to(x+w,y+h-br);
    path.quad_to(x+w,y+h,x+w-br,y+h);
    path.line_to(x+bl,y+h);
    path.quad_to(x,y+h,x,y+h-bl);
    path.line_to(x,y+tl);
    path.quad_to(x,y,x+tl,y);
    path.close();
}

impl Surface {
    pub(super) fn paint(self,pix:&mut Pixmap,r:Rect,scale:f32,pictures:&Pictures) {
        if r.w<=0. || r.h<=0. {return;}
        match self {
            Self::Solid(c)=>rectangle(pix,r,c,scale),
            Self::Round(c,radii,stroke)=>{
                let mut path=PathBuilder::new();
                rounded(&mut path,r,radii);
                if stroke>0. && 2.*stroke<r.w.min(r.h) {
                    rounded(&mut path,Rect{x:r.x+stroke,y:r.y+stroke,w:r.w-2.*stroke,h:r.h-2.*stroke},
                        radii.map(|v|(v-stroke).max(0.)));
                }
                let Some(path)=path.finish() else {return;};
                let mut paint=Paint::default();
                paint.set_color(color(c));
                pix.fill_path(&path,&paint,FillRule::EvenOdd,Transform::from_scale(scale,scale),None);
            }
            Self::Artwork(index,size,style)=>{
                let natural=size.w/size.h;
                let (w,h)=match style.scale {
                    Scale::Natural=>(size.w,size.h),
                    Scale::Contain|Scale::Cover=>{
                        let (a,b)=(r.w/size.w,r.h/size.h);
                        let k=if style.scale==Scale::Cover {a.max(b)}else{a.min(b)};
                        (size.w*k,size.h*k)
                    }
                    Scale::Dimensions(w,h)=>{
                        let w=if w<0. {-w*r.w}else{w};
                        let h=if h<0. {-h*r.h}else{h};
                        match (w>0.,h>0.) {
                            (true,true)=>(w,h),(true,false)=>(w,w/natural),
                            (false,true)=>(h*natural,h),_=>(size.w,size.h),
                        }
                    }
                };
                let (x,y)=(r.x+style.position[0]*(r.w-w),r.y+style.position[1]*(r.h-h));
                if w<=0. || h<=0. || !w.is_finite() || !h.is_finite() || style.alpha<=0. {return;}
                let left=if style.repeat[0] {r.x}else{r.x.max(x)};
                let top=if style.repeat[1] {r.y}else{r.y.max(y)};
                let right=if style.repeat[0] {r.x+r.w}else{(r.x+r.w).min(x+w)};
                let bottom=if style.repeat[1] {r.y+r.h}else{(r.y+r.h).min(y+h)};
                let Some(dest)=tiny_skia::Rect::from_ltrb(left*scale,top*scale,right*scale,bottom*scale)
                    else {return;};
                let tile_scale=scale.min(3072./w.max(h));
                let (tw,th)=((w*tile_scale).round().max(1.),(h*tile_scale).round().max(1.));
                let Some(mut tile)=Pixmap::new(tw as u32,th as u32) else {return;};
                if pictures.paint(&mut tile,index,Rect{x:0.,y:0.,w:tw,h:th},1.).is_none() {return;}
                let transform=Transform::from_row(w*scale/tw,0.,0.,h*scale/th,x*scale,y*scale);
                let paint=Paint{shader:Pattern::new(tile.as_ref(),SpreadMode::Repeat,FilterQuality::Bilinear,
                    style.alpha,transform),..Default::default()};
                pix.fill_rect(dest,&paint,Transform::identity(),None);
            }
        }
    }
}

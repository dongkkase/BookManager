//! Paint the box decoration layer, below the chapter's inline content.
use super::{color,rectangle,css::{Backdrop,Scale},picture::Pictures};
use crate::{Rect,Size};
use tiny_skia::{FillRule,FilterQuality,Paint,PathBuilder,Pattern,Pixmap,SpreadMode,Transform};

#[derive(Clone,Copy)]
pub(super) enum Surface {
    Solid(u32),
    Dashed{ink:u32,dots:bool},
    Round(u32,[f32;4],f32),
    Outline{ink:u32,radii:[f32;4],width:f32,dots:bool},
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

// Keep the layout cost per edge constant. Build at most one bounded path
// for the dashed edge at paint time, even when a book sets an enormous size.
fn dashed(pix:&mut Pixmap,r:Rect,scale:f32,ink:u32,dots:bool) {
    let horizontal=r.w>=r.h;
    let length=r.w.max(r.h);
    let width=r.w.min(r.h);
    let dash=if dots {width}else{width*3.};
    let gap=if dots {width}else{width*2.};
    let count=((length+gap)/(dash+gap)).round().clamp(1.,1024.) as usize;
    if count<=1 || width*scale<0.5 {return rectangle(pix,r,ink,scale);}
    let stride=(length-dash)/(count-1) as f32;
    let mut path=PathBuilder::new();
    for i in 0..count {
        let offset=stride*i as f32;
        let (x,y,w,h)=if horizontal {(r.x+offset,r.y,dash,width)}else{(r.x,r.y+offset,width,dash)};
        if dots {
            path.push_circle(x+w*0.5,y+h*0.5,width*0.5);
        } else if let Some(rect)=tiny_skia::Rect::from_xywh(x,y,w,h) {
            path.push_rect(rect);
        }
    }
    let Some(path)=path.finish() else {return;};
    let mut paint=Paint::default();
    paint.set_color(color(ink));
    pix.fill_path(&path,&paint,FillRule::Winding,Transform::from_scale(scale,scale),None);
}

impl Surface {
    pub(super) fn paint(self,pix:&mut Pixmap,r:Rect,scale:f32,pictures:&Pictures) {
        if r.w<=0. || r.h<=0. {return;}
        match self {
            Self::Solid(c)=>rectangle(pix,r,c,scale),
            Self::Dashed{ink,dots}=>dashed(pix,r,scale,ink,dots),
            Self::Outline{ink,radii,width,dots}=>{
                use tiny_skia::{LineCap,Stroke,StrokeDash};
                let inset=width*0.5;
                let inside=Rect{x:r.x+inset,y:r.y+inset,w:r.w-width,h:r.h-width};
                if inside.w<=0. || inside.h<=0. {return;}
                let mut path=PathBuilder::new();
                rounded(&mut path,inside,radii.map(|v|(v-inset).max(0.)));
                let Some(path)=path.finish() else {return;};
                let mut paint=Paint::default();
                paint.set_color(color(ink));
                let step=width.max((r.w+r.h)/1024.);
                let (pattern,line_cap)=if dots {
                    (vec![step*0.01,step*1.99],LineCap::Round)
                }else{(vec![step*3.,step*2.],LineCap::Butt)};
                let stroke=Stroke{width,line_cap,dash:StrokeDash::new(pattern,0.),..Stroke::default()};
                pix.stroke_path(&path,&paint,&stroke,Transform::from_scale(scale,scale),None);
            }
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

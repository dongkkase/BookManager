use crate::{Rect,Size};
use super::container::Archive;
use image::{ImageReader, Limits};
use resvg::usvg;
use std::{collections::HashMap, io::Cursor};
use tiny_skia::{FilterQuality,Pixmap,PixmapPaint,Transform};

enum Image {
    Raster(Vec<u8>),
    Vector(Box<usvg::Tree>),
}

struct Asset {
    source:Image,
    size:Size,
}

#[derive(Default)]
pub struct Pictures {
    paths:HashMap<String,Option<usize>>,
    assets:Vec<Asset>,
    captions:HashMap<usize,String>,
}

fn parse_svg(data:&[u8])->Option<Asset> {
    if data.len()>4*1024*1024 || data.starts_with(&[31,139]) {return None;}
    let mut options=usvg::Options::default();
    // Only the EPUB container may resolve links. No disk, data URI or network loading.
    options.image_href_resolver.resolve_string=Box::new(|_,_|None);
    options.image_href_resolver.resolve_data=Box::new(|_,_,_|None);
    let tree=usvg::Tree::from_data(data,&options).ok()?;
    let size=Size{w:tree.size().width(),h:tree.size().height()};
    Some(Asset{source:Image::Vector(Box::new(tree)),size})
}

fn parse_bitmap(data:Vec<u8>)->Option<Asset> {
    let (w,h)=ImageReader::new(Cursor::new(&data)).with_guessed_format().ok()?.into_dimensions().ok()?;
    if w==0 || h==0 || u64::from(w)*u64::from(h)>40_000_000 {return None;}
    let size=Size{w:w as f32,h:h as f32};
    Some(Asset{source:Image::Raster(data),size})
}

impl Pictures {
    pub fn get(&mut self, archive:&mut Archive, key:&str, inline:Option<&str>)->Option<(usize,Size)> {
        if let Some(index)=self.paths.get(key) {return index.map(|i|(i,self.assets[i].size));}
        if self.paths.len()>12000 {return None;}
        self.paths.insert(key.to_string(),None);
        let asset=if let Some(xml)=inline {
            parse_svg(xml.as_bytes())?
        } else {
            let data=archive.data(key,40*1024*1024).ok()?;
            if key.to_ascii_lowercase().ends_with(".svg") || data.starts_with(b"<svg") {
                parse_svg(&data)?
            } else {
                parse_bitmap(data)?
            }
        };
        let i=self.assets.len();
        let size=asset.size;
        self.assets.push(asset);
        self.paths.insert(key.to_string(),Some(i));
        Some((i,size))
    }

    pub fn caption(&mut self,id:usize,alt:&str) {
        let alt=alt.trim();
        if !alt.is_empty() {self.captions.entry(id).or_insert_with(||alt.chars().take(256).collect());}
    }

    pub fn enlarge(&self,id:usize)->Option<(crate::Raster,String)> {
        let asset=self.assets.get(id)?;
        let size=match asset.source {
            Image::Raster(_)=>asset.size,
            Image::Vector(_)=>asset.size.fit(Size{w:2800.,h:2800.}),
        };
        let (width,height)=size.raster();
        let mut pixmap=Pixmap::new(width,height)?;
        pixmap.fill(tiny_skia::Color::WHITE);
        self.paint(&mut pixmap,id,Rect{x:0.,y:0.,w:width as f32,h:height as f32},1.)?;
        Some((crate::Raster::from_rgba(width,height,pixmap.take()),self.captions.get(&id).cloned().unwrap_or_default()))
    }

    pub fn paint(&self,pixmap:&mut Pixmap, i:usize, rect:Rect, scale:f32)->Option<()> {
        let asset=self.assets.get(i)?;
        let x=rect.x*scale;
        let y=rect.y*scale;
        let w=(rect.w*scale).round().max(1.);
        let h=(rect.h*scale).round().max(1.);
        match &asset.source {
            Image::Vector(tree)=>{
                let transform=Transform::from_row(w/asset.size.w,0.,0.,h/asset.size.h,x,y);
                resvg::render(tree,transform,&mut pixmap.as_mut());
            }
            Image::Raster(data)=>{
                let mut input=ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
                let mut limits=Limits::default();
                limits.max_alloc=Some(192*1024*1024);
                limits.max_image_width=Some(24_000);
                limits.max_image_height=Some(24_000);
                input.limits(limits);
                let bitmap=input.decode().ok()?;
                let resized=if asset.size.w>1.6*w && asset.size.h>1.6*h {
                    bitmap.thumbnail_exact(w as u32,h as u32).into_rgba8()
                } else {
                    bitmap.into_rgba8()
                };
                let (iw,ih)=resized.dimensions();
                let mut bytes=resized.into_raw();
                for p in bytes.as_chunks_mut::<4>().0 {
                    if p[3]==255 {continue;}
                    for n in 0..3 {p[n]=((p[n] as u16*p[3] as u16+127)/255) as u8;}
                }
                let pix=Pixmap::from_vec(bytes,tiny_skia::IntSize::from_wh(iw,ih)?)?;
                let paint=PixmapPaint {quality:FilterQuality::Bilinear,..Default::default()};
                let t=Transform::from_row(w/iw as f32,0.,0.,h/ih as f32,x,y);
                pixmap.draw_pixmap(0,0,pix.as_ref(),&paint,t,None);
            }
        }
        Some(())
    }
}

pub fn svg_size(data:&[u8])->Option<Size> {
    let size=parse_svg(data)?.size;
    (size.w.is_finite() && size.h.is_finite() && size.w>0. && size.h>0.).then_some(size)
}

pub fn svg_pixels(data:&[u8],width:u32,height:u32,white:bool)->Option<Vec<u8>> {
    if width==0 || height==0 || width as u64*height as u64>32_000_000 {return None;}
    let asset=parse_svg(data)?;
    let Image::Vector(tree)=asset.source else {return None;};
    let mut bitmap=Pixmap::new(width,height)?;
    if white {bitmap.fill(tiny_skia::Color::WHITE);}
    let transform=Transform::from_scale(width as f32/asset.size.w,height as f32/asset.size.h);
    resvg::render(&tree,transform,&mut bitmap.as_mut());
    if !white {
        for pixel in bitmap.data_mut().as_chunks_mut::<4>().0 {
            let a=pixel[3] as u16;
            if a>0 && a<255 {
                for channel in &mut pixel[..3] {*channel=((*channel as u16*255+a/2)/a).min(255) as u8;}
            }
        }
    }
    Some(bitmap.take())
}

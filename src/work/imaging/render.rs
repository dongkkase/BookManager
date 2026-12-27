use super::recipe::*;
use super::super::{bitmap,Progress};
use crate::publication::artwork::Candidate;
use image::{RgbaImage,ImageFormat,ImageEncoder,imageops::{self,FilterType}};
use anyhow::{Result,ensure};

mod effects;

#[derive(Clone,Copy)]
pub(super) struct Output {
    pub png_only:bool,
    pub max:usize,
}

impl Output {
    pub const COVER:Self=Self{png_only:false,max:16<<20};

    fn encode(self,bitmap:&RgbaImage,source:ImageFormat)->Result<Vec<u8>> {
        let (w,h)=bitmap.dimensions();
        let transparent=bitmap.pixels().any(|v|v[3]<255);
        if source!=ImageFormat::Jpeg || transparent || self.png_only {
            let mut png=Vec::new();
            image::codecs::png::PngEncoder::new(&mut png).write_image(bitmap,w,h,image::ExtendedColorType::Rgba8)?;
            if png.len()<=self.max {return Ok(png);}
            ensure!(!transparent && !self.png_only,"투명도와 PNG 형식을 보존하려면 결과 크기를 줄여 주세요.");
        }
        let rgb=bitmap.pixels().flat_map(|v|[v[0],v[1],v[2]]).collect::<Vec<_>>();
        for quality in [95,90,85,80] {
            let mut jpeg=Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg,quality)
                .encode(&rgb,w,h,image::ExtendedColorType::Rgb8)?;
            if jpeg.len()<=self.max {return Ok(jpeg);}
        }
        anyhow::bail!("결과가 {} MiB보다 큽니다. 가로 또는 세로 크기를 줄여 주세요.",self.max>>20)
    }
}

fn fit((w,h):Size,max:u32)->Size {
    let scale=(max as f64/w.max(h) as f64).min(1.);
    (((w as f64*scale).round() as u32).max(1),((h as f64*scale).round() as u32).max(1))
}

fn alpha(pixels:&mut RgbaImage,premultiply:bool) {
    for p in pixels.pixels_mut() {
        let a=p[3] as u16;
        if a==255 {continue;}
        for ch in &mut p.0[..3] {
            *ch=if premultiply || a==0 {((*ch as u16*a+127)/255) as u8}
                else {((*ch as u16*255+a/2)/a).min(255) as u8};
        }
    }
}

fn resize(mut input:RgbaImage,(w,h):Size)->RgbaImage {
    if input.dimensions()==(w,h) {return input;}
    alpha(&mut input,true);
    let mut out=imageops::resize(&input,w,h,FilterType::CatmullRom);
    alpha(&mut out,false);
    out
}

// Downsample before uploading to the GPU. The desktop renderer otherwise
// samples the edges of a large, transparent image without mipmaps.
pub(super) fn preview(image: RgbaImage, limit: u32) -> RgbaImage {
    let size = fit(image.dimensions(), limit);
    resize(image, size)
}

pub(super) fn reduced(candidate:&Candidate)->Result<RgbaImage> {
    let image=bitmap::decode(&candidate.bytes()?)?.into_rgba8();
    Ok(resize(image,fit(candidate.dimensions(),1000)))
}

pub(super) fn apply(mut image:RgbaImage,recipe:&Recipe,preview:bool,canvas:bool,p:&Progress)->Result<RgbaImage> {
    ensure!(recipe.masks.len()<=MAX_MASKS && recipe.filter<FILTERS.len() && recipe.border<BORDERS.len(),"편집 옵션을 확인하세요.");
    ensure!(preview || limited(recipe.size)==recipe.size,"이미지 해상도 한도를 확인하세요.");
    ensure!(!p.stopped(),"편집을 취소했습니다.");
    match recipe.turns%4 {
        1=>image=imageops::rotate90(&image),
        2=>imageops::rotate180_in_place(&mut image),
        3=>image=imageops::rotate270(&image),
        _=>{}
    }
    if recipe.flip_x {imageops::flip_horizontal_in_place(&mut image);}
    if recipe.flip_y {imageops::flip_vertical_in_place(&mut image);}
    effects::color(&mut image,recipe);
    for mask in &recipe.masks {
        ensure!(!p.stopped(),"편집을 취소했습니다.");
        effects::mask(&mut image,*mask);
    }
    if canvas {return Ok(image);}
    let (x,y,w,h)=recipe.crop.pixels(image.dimensions());
    if (w,h)!=image.dimensions() {
        image=imageops::crop_imm(&image,x,y,w,h).to_image();
    }
    let output=if preview {fit(recipe.size,1000)} else {recipe.size};
    ensure!(!p.stopped(),"편집을 취소했습니다.");
    image=resize(image,output);
    let scale=(output.0 as f32/recipe.size.0 as f32).min(output.1 as f32/recipe.size.1 as f32);
    Ok(effects::frame(image,recipe,scale))
}

pub(super) fn save(original:&Candidate,recipe:&Recipe,output:Output,p:&Progress)->Result<Candidate> {
    ensure!(original.dimensions()==recipe.source,"편집할 원본이 바뀌었습니다.");
    let pixels=bitmap::decode(&original.bytes()?)?.into_rgba8();
    let result=apply(pixels,recipe,false,false,p)?;
    let bytes=output.encode(&result,original.format())?;
    drop(result);
    ensure!(!p.stopped(),"편집을 취소했습니다.");
    Candidate::new(&bytes)
}

//! Native BGRA textures. Compute once for each opened cover, then use a small
//! projection surface while the pointer moves.
use crate::Picture;
use gpui::RenderImage;
use image::{RgbaImage,Rgba,Frame};
use std::sync::Arc;

fn texture(pixels:RgbaImage)->Picture {
    Arc::new(RenderImage::new([Frame::new(pixels)]))
}

pub fn dimensions(source:&Picture)->(u32,u32) {
    let size=source.size(0);
    (size.width.into(),size.height.into())
}

fn paint_edges(bytes:&[u8],sw:u32,sh:u32)->RgbaImage {
    let scale=(360./sw.max(sh) as f32).min(1.);
    let w=((sw as f32*scale) as u32).max(1);
    let h=((sh as f32*scale) as u32).max(1);
    let edge=|length:u32| ((length as f32*0.04).round() as u32).min(length/4).max(1);
    let (ew,eh)=(edge(sw),edge(sh));
    let (gw,gh)=((w*55).div_ceil(100),(h*55).div_ceil(100));
    RgbaImage::from_fn(w,h,|x,y|{
        let mut base=[5.,5.,5.];
        let mut blend=|sx:u32,sy:u32,weight:f32| {
            let i=((sy*sw+sx)*4) as usize;
            let alpha=weight*bytes[i+3] as f32/255.;
            for j in 0..3 {base[j]+=(bytes[i+j] as f32-base[j])*alpha;}
        };
        if y<gh {blend(x*sw/w,y*eh/gh,1.);}
        if y>=h-gh {blend(x*sw/w,sh-eh+(y+gh-h)*eh/gh,1.);}
        if x<gw {blend(x*ew/gw,y*sh/h,0.9);}
        if x>=w-gw {blend(sw-ew+(x+gw-w)*ew/gw,y*sh/h,0.9);}
        let luma=0.072*base[0]+0.715*base[1]+0.213*base[2];
        let lit=base.map(|v|(((v-luma)*1.45+luma-128.)*1.05+128.).clamp(0.,255.) as u8);
        Rgba([lit[0],lit[1],lit[2],255])
    })
}

pub struct Halo {
    pub image:Picture,
    pub width:f32,
    pub height:f32,
}

pub fn ambient(source:&Picture,display_height:f32)->Option<Halo> {
    let (w,h)=dimensions(source);
    if w==0 || h==0 {return None;}
    let edges=paint_edges(source.as_bytes(0)?,w,h);
    let scale=edges.height() as f32/display_height.max(1.);
    let sigma=(74.*scale).clamp(2.,65.);
    let pad=(sigma*2.75).ceil() as u32;
    let width=edges.width()+2*pad;
    let height=edges.height()+2*pad;
    let mut dst=RgbaImage::new(width,height);
    image::imageops::replace(&mut dst,&edges,i64::from(pad),i64::from(pad));
    let mut glow=image::imageops::fast_blur(&dst,sigma);
    // Sampling straight alpha in GPUI requires undoing premultiplication at the margins.
    for p in glow.pixels_mut() {
        let alpha=u16::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c=(u16::from(*c)*255).checked_div(alpha).unwrap_or(0).min(255) as u8;
        }
    }
    Some(Halo {image:texture(glow),width:width as f32/edges.width() as f32,
        height:height as f32/edges.height() as f32})
}

pub const PAD:f32=1.14;

pub fn tilt(source:Picture,point:(f32,f32),height:f32)->Option<Picture> {
    let (w,h)=dimensions(&source);
    if w==0 || h==0 {return None;}
    let src=source.as_bytes(0)?;
    let scale=(1080./w.max(h) as f32).min(1.);
    let ow=(w as f32*scale*PAD).ceil() as u32;
    let oh=(h as f32*scale*PAD).ceil() as u32;
    let mut out=RgbaImage::new(ow,oh);
    let (sx,cx)=(-point.1*6f32.to_radians()).sin_cos();
    let (sy,cy)=(point.0*6f32.to_radians()).sin_cos();
    let focal=1200.*h as f32/height.max(1.);
    for (x,y,pixel) in out.enumerate_pixels_mut() {
        let u=(x as f32+0.5-ow as f32*0.5)/scale;
        let v=(y as f32+0.5-oh as f32*0.5)/scale;
        // Invert the perspective projection of the rotated page in camera space.
        let inverse=1./(cy*cx+(v*sx-u*sy*cx)/focal);
        let a=(u*cx-v*sy*sx)*inverse+(w as f32-1.)*0.5;
        let b=v*cy*inverse+(h as f32-1.)*0.5;
        if a<0. || a>=w as f32 || b<0. || b>=h as f32 {continue;}
        let (ix,iy)=(a as u32,b as u32);
        let left=(iy*w+ix) as usize*4;
        let right=left+usize::from(ix+1<w)*4;
        let next=usize::from(iy+1<h)*w as usize*4;
        let (fx,fy)=(a-ix as f32,b-iy as f32);
        for k in 0..4 {
            let blend=|i:usize|src[left+i+k] as f32*(1.-fx)+src[right+i+k] as f32*fx;
            pixel.0[k]=(blend(0)*(1.-fy)+blend(next)*fy).round() as u8;
        }
    }
    Some(texture(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_color_cover_has_distinct_edges_and_a_transparent_border() {
        let mut img=RgbaImage::from_pixel(480,720,Rgba([96,96,96,255]));
        for (x,_,p) in img.enumerate_pixels_mut() {
            if x<20 {p.0=[255,0,0,255];}
            if x>=460 {p.0=[0,0,255,255];}
        }
        let edges=paint_edges(img.as_raw(),480,720);
        assert_eq!(edges.dimensions(),(240,360));
        assert_eq!(edges.get_pixel(3,120)[0],255);
        assert_eq!(edges.get_pixel(234,120)[2],255);
        let picture=texture(img);
        let halo=ambient(&picture,660.).unwrap();
        assert!(halo.width>1. && halo.height>1.);
        let result=tilt(picture,(1.,-0.5),620.).unwrap();
        assert_eq!(result.as_bytes(0).unwrap()[3],0);
        assert_eq!(paint_edges(&[255,255,255,0],1,1).get_pixel(0,0)[0],0);
    }
}

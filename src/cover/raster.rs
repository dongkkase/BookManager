//! Native BGRA textures. Compute once for each opened cover, then use a small
//! projection surface while the pointer moves.
use crate::Picture;
use gpui::RenderImage;
use image::{RgbaImage,Rgba,Frame};
use std::sync::Arc;

pub(super) fn texture(pixels:RgbaImage)->Picture {
    Arc::new(RenderImage::new([Frame::new(pixels)]))
}

pub fn dimensions(source:&Picture)->(u32,u32) {
    let size=source.size(0);
    (size.width.into(),size.height.into())
}

pub(crate) fn journey_height(width: f32, height: f32) -> u32 {
    (height / width * 128.).round().clamp(1., 128.) as u32
}

// Center crop before blurring. The 24 px blur only needs a small sample of
// the cover, even on large displays. Source and destination both use BGRA.
pub(crate) fn journey_art(source: &Picture, width: f32, height: f32) -> Option<Picture> {
    let (sw, sh) = dimensions(source);
    let bytes = source.as_bytes(0)?;
    if sw == 0 || sh == 0 || width <= 0. || height <= 0. { return None; }
    let w = 128;
    let h = journey_height(width, height);
    let scale = (sw as f32 / w as f32).min(sh as f32 / h as f32);
    let sample = |i: u32, extent: u32, src: u32| {
        let pos = (i as f32 + 0.5 - extent as f32 * 0.5) * scale + src as f32 * 0.5;
        (pos as u32).min(src - 1)
    };
    let pixels = RgbaImage::from_fn(w, h, |x, y| {
        let index = ((sample(y, h, sh) * sw + sample(x, w, sw)) * 4) as usize;
        let alpha = 0.75 * f32::from(bytes[index + 3]) / 255.;
        let blend = |i: usize, bg: f32| (bg + (f32::from(bytes[index + i]) - bg) * alpha) as u8;
        Rgba([blend(0, 50.), blend(1, 25.), blend(2, 15.), 255])
    });
    let mut bg = image::imageops::fast_blur(&pixels, 24. * w as f32 / width);
    let slope = 10f32.to_radians().tan();
    for (x, y, pixel) in bg.enumerate_pixels_mut() {
        let t = (x as f32 + slope * y as f32) / (w as f32 + slope * h as f32);
        let stop = (t / 0.49).min(1.);
        let alpha = (238. - 51. * stop) * ((1. - t) / 0.51).min(1.) / 255.;
        let tint = [45. - 7. * stop, 15. + stop, 8. + 4. * stop];
        for (channel, value) in pixel.0.iter_mut().zip(tint) {
            *channel = (f32::from(*channel) * (1. - alpha) + value * alpha) as u8;
        }
    }
    Some(texture(bg))
}

fn paint_edges(bytes:&[u8],sw:u32,sh:u32,limit:f32)->RgbaImage {
    let scale=(limit/sw.max(sh) as f32).min(1.);
    let w=((sw as f32*scale) as u32).max(1);
    let h=((sh as f32*scale) as u32).max(1);
    let edge=|length:u32| ((length as f32*0.04).round() as u32).min(length/4).max(1);
    let (ew,eh)=(edge(sw),edge(sh));
    let (gw,gh)=((w*55).div_ceil(100),(h*55).div_ceil(100));
    RgbaImage::from_fn(w,h,|x,y|{
        // viewerAmbient.js fills the canvas with #050505 before drawing the edges.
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
        let [b, g, r] = base.map(|v| v.round() as u8);
        Rgba([b, g, r, 255])
    })
}

pub struct Halo {
    pub image:Picture,
    pub width:f32,
    pub height:f32,
    pub(crate) display_height: f32,
}

pub fn ambient(source:&Picture,display_height:f32)->Option<Halo> {
    blurred_edges(source,display_height,360.)
}

// The viewer can show several pages at once. Keep each cached glow small,
// retaining the same blur radius in logical screen pixels as the cover.
pub(crate) fn page_ambient(source:&Picture,display_height:f32)->Option<Halo> {
    blurred_edges(source,display_height,144.)
}

// A tiled PNG arrives as one small sample of the entire page. Restore
// its aspect ratio before blurring so the side edges light the viewport
// continuously, even when only a few source bands are decoded.
pub(crate) fn strip_ambient(source: &Picture, width: f32, height: f32) -> Option<Halo> {
    let (w, h) = dimensions(source);
    if w == 0 || h == 0 || width <= 0. || height <= 0. { return None; }
    let edges = paint_edges(source.as_bytes(0)?, w, h, 360.);
    // Bound the blur texture even for a 100,000-row page at maximum zoom.
    let scale = (1. / 20_f32).min(2048. / height).min(144. / width);
    let raster = |size: f32| (size * scale).round().max(1.) as u32;
    let edges = image::imageops::resize(&edges, raster(width), raster(height), image::imageops::FilterType::Triangle);
    Some(blur_halo(edges, (74. * scale).max(0.5), height))
}

fn blurred_edges(source:&Picture,display_height:f32,limit:f32)->Option<Halo> {
    let (w,h)=dimensions(source);
    if w==0 || h==0 {return None;}
    // At low zoom reduce the sample size instead of shrinking the CSS blur.
    // Keep the transparent border inside the same texture budget.
    let max_sigma = limit * 65. / 360.;
    let max_height = display_height.max(1.) * max_sigma / 74.;
    let sample = limit.min(max_height * w.max(h) as f32 / h as f32);
    let edges = paint_edges(source.as_bytes(0)?, w, h, sample);
    let scale = edges.height() as f32 / display_height.max(1.);
    let sigma = (74. * scale).clamp(0.5, max_sigma);
    Some(blur_halo(edges, sigma, display_height))
}

fn blur_halo(edges: RgbaImage, sigma: f32, display_height: f32) -> Halo {
    let pad=(sigma*2.75).ceil() as u32;
    let width=edges.width()+2*pad;
    let height=edges.height()+2*pad;
    let mut dst=RgbaImage::new(width,height);
    image::imageops::replace(&mut dst,&edges,i64::from(pad),i64::from(pad));
    let mut glow=image::imageops::fast_blur(&dst,sigma);
    // CSS blurs the painted canvas before saturating it. Clipping bright
    // channels earlier loses color where two edges meet. GPUI samples BGRA
    // with straight alpha, so undo the premultiplication at the margins.
    for p in glow.pixels_mut() {
        let [b, g, r, alpha] = p.0.map(f32::from);
        if alpha == 0. { continue; }
        let scale = 255. / alpha;
        let luma = 0.072 * b + 0.715 * g + 0.213 * r;
        for c in &mut p.0[..3] {
            let saturated = ((f32::from(*c) - luma) * 1.45 + luma) * scale;
            *c = ((saturated - 127.5) * 1.05 + 127.5).round() as u8;
        }
    }
    Halo {image:texture(glow),width:width as f32/edges.width() as f32,
        height:height as f32/edges.height() as f32,display_height}
}

pub const PAD:f32=1.14;

#[derive(Clone, Copy)]
pub(super) struct Projection {
    x: (f32, f32),
    y: (f32, f32),
    focal: f32,
    source: [f32; 2],
    extent: [f32; 2],
}

impl Projection {
    // Invert the rotation for both rasterization and pointer hit testing.
    // The transparent margin around the texture belongs to the backdrop.
    fn unproject(self, u: f32, v: f32) -> (f32, f32) {
        let (sx, cx) = self.x;
        let (sy, cy) = self.y;
        let inverse = 1. / (cy * cx + (v * sx - u * sy * cx) / self.focal);
        ((u * cx - v * sy * sx) * inverse, v * cy * inverse)
    }

    pub(super) fn contains(self, [x, y]: [f32; 2]) -> bool {
        let (a, b) = self.unproject(x * self.extent[0], y * self.extent[1]);
        a.abs() <= self.source[0] && b.abs() <= self.source[1]
    }
}

pub(super) fn tilt(source:Picture,point:(f32,f32),height:f32)->Option<(Picture, Projection)> {
    let (w,h)=dimensions(&source);
    if w==0 || h==0 {return None;}
    let src=source.as_bytes(0)?;
    let scale=(1080./w.max(h) as f32).min(1.);
    let ow=(w as f32*scale*PAD).ceil() as u32;
    let oh=(h as f32*scale*PAD).ceil() as u32;
    let mut out=RgbaImage::new(ow,oh);
    let projection = Projection {
        x: (-point.1 * 6f32.to_radians()).sin_cos(),
        y: (point.0 * 6f32.to_radians()).sin_cos(),
        focal: 1200. * h as f32 / height.max(1.),
        source: [w as f32 * 0.5, h as f32 * 0.5],
        extent: [ow as f32, oh as f32].map(|n| n / (2. * scale * PAD)),
    };
    for (x,y,pixel) in out.enumerate_pixels_mut() {
        let u=(x as f32+0.5-ow as f32*0.5)/scale;
        let v=(y as f32+0.5-oh as f32*0.5)/scale;
        let (a, b) = projection.unproject(u, v);
        let a = a + (w as f32 - 1.) * 0.5;
        let b = b + (h as f32 - 1.) * 0.5;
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
    Some((texture(out), projection))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_page_light_keeps_the_top_and_bottom_colors_at_bounded_resolution() {
        let sample = texture(RgbaImage::from_fn(180, 360, |_, y| {
            if y < 180 { Rgba([180, 30, 10, 255]) } else { Rgba([10, 30, 180, 255]) }
        }));
        for height in [20480., 125000., 1000000.] {
            let halo = strip_ambient(&sample, 640., height).unwrap();
            let (w, h) = dimensions(&halo.image);
            assert!(w <= 168 && h <= 2072);
            let data = halo.image.as_bytes(0).unwrap();
            let top = ((h / 4 * w + w / 2) * 4) as usize;
            let bottom = ((h * 3 / 4 * w + w / 2) * 4) as usize;
            assert!(data[top] > data[top + 2]);
            assert!(data[bottom] < data[bottom + 2]);
        }
    }

    #[test]
    fn two_color_cover_has_distinct_edges_and_a_transparent_border() {
        let mut img=RgbaImage::from_pixel(480,720,Rgba([96,96,96,255]));
        for (x,_,p) in img.enumerate_pixels_mut() {
            if x<20 {p.0=[255,0,0,255];}
            if x>=460 {p.0=[0,0,255,255];}
        }
        let edges=paint_edges(img.as_raw(),480,720,360.);
        assert_eq!(edges.dimensions(),(240,360));
        assert_eq!(edges.get_pixel(3,120)[0],255);
        assert_eq!(edges.get_pixel(234,120)[2],255);
        let picture=texture(img);
        let halo=ambient(&picture,660.).unwrap();
        assert!(halo.width>1. && halo.height>1.);
        let (result, projection) = tilt(picture, (1., -0.5), 620.).unwrap();
        assert_eq!(result.as_bytes(0).unwrap()[3],0);
        assert!(projection.contains([0., 0.]));
        assert!(projection.contains([-1.005, 0.]));
        assert!(!projection.contains([0.99, 0.]));
        assert!(!projection.contains([-1.1, 0.]));
        assert!(!projection.contains([0., 1.1]));
    }

    #[test]
    fn page_light_keeps_its_screen_radius_at_different_zoom_levels() {
        let page = texture(RgbaImage::from_fn(480, 720, |x, _| {
            if x < 240 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) }
        }));
        for display_height in [144., 360., 720., 1440.] {
            let halo = page_ambient(&page, display_height).unwrap();
            let radius = (halo.height - 1.) * display_height / (2. * 2.75);
            assert!((radius - 74.).abs() < 4., "{display_height}: {radius}");
            let (w, h) = dimensions(&halo.image);
            assert!(w <= 288 && h <= 288);
        }
    }

    #[test]
    fn page_light_blurs_colors_before_saturating() {
        // Alternating primaries mix to purple. Applying the filters in the
        // opposite order would leave both channels near 127 instead of 170.
        let edges = RgbaImage::from_fn(64, 64, |x, _| {
            if x % 2 == 0 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) }
        });
        let halo = blur_halo(edges, 5., 950.);
        let (w, h) = dimensions(&halo.image);
        let center = ((h / 2 * w + w / 2) * 4) as usize;
        let color = &halo.image.as_bytes(0).unwrap()[center..center + 4];
        assert!(color[0].abs_diff(170) <= 6 && color[1] == 0 && color[2].abs_diff(170) <= 6, "{color:?}");
    }

    #[test]
    fn transparent_edges_keep_the_dark_canvas_behind_the_cover() {
        let blank = RgbaImage::from_pixel(16, 16, Rgba([255, 255, 255, 0]));
        let edges = paint_edges(blank.as_raw(), 16, 16, 360.);
        assert!(edges.pixels().all(|pixel| pixel.0 == [5, 5, 5, 255]));
        let halo = blur_halo(edges, 1., 16.);
        let (w, h) = dimensions(&halo.image);
        let center = ((h / 2 * w + w / 2) * 4) as usize;
        assert_eq!(&halo.image.as_bytes(0).unwrap()[center..center + 4], &[0, 0, 0, 255]);
        let partial = RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 128]));
        let edges = paint_edges(partial.as_raw(), 16, 16, 360.);
        assert_eq!(edges.get_pixel(0, 0)[3], 255);
        assert!(edges.get_pixel(0, 0)[0] > edges.get_pixel(0, 0)[1]);
    }
}

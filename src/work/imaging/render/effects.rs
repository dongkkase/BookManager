use super::*;
use image::{Rgba,Pixel};

pub(super) fn color(image:&mut RgbaImage,recipe:&Recipe) {
    if recipe.filter==0 && recipe.adjust==[0;5] {return;}
    let preset=FILTERS[recipe.filter].1;
    let value=|i:usize|(preset[i]+recipe.adjust[i]).clamp(-100,100) as f32;
    let light=value(0)*2.55;
    let contrast=2f32.powf(value(1)/50.);
    let saturation=1.+value(2)/100.;
    let warm=value(3)*0.5;
    let shade=value(4).max(0.)*0.0085;
    let tint=preset[5] as f32;
    let (w,h)=image.dimensions();
    let distance=|p:u32,n:u32|((p as f32+0.5)/n as f32-0.5).powi(2)*2.;
    let xs=(0..w).map(|x|distance(x,w)).collect::<Vec<_>>();
    for (y,row) in image.rows_mut().enumerate() {
        let dy=distance(y as u32,h);
        for (x,p) in row.enumerate() {
            if p[3]==0 {continue;}
            let adjusted=|v:u8|(v as f32-127.5)*contrast+127.5+light;
            let rgb=[adjusted(p[0])+warm+tint*0.3,adjusted(p[1])-tint*0.6,adjusted(p[2])-warm+tint*0.3];
            let luma=0.2126*rgb[0]+0.7152*rgb[1]+0.0722*rgb[2];
            let factor=if shade==0. {1.} else {1.-(xs[x]+dy).powf(1.4)*shade};
            for i in 0..3 {p[i]=((luma+(rgb[i]-luma)*saturation)*factor).round() as u8;}
        }
    }
}

pub(super) fn mask(image:&mut RgbaImage,v:Mask) {
    let (w,h)=image.dimensions();
    let (x,y,a,b)=v.area.pixels((w,h));
    let strength=v.strength as f32/100.;
    let inside=|i:u32,j:u32|!v.ellipse || {
        let u=(i as f32+0.5)/a as f32*2.-1.;
        let t=(j as f32+0.5)/b as f32*2.-1.;
        u*u+t*t<=1.
    };
    if v.blur {
        let radius=(w.min(h) as f32*(0.001+0.035*strength)).max(0.5);
        let pad=(radius*3.).ceil() as u32;
        let (left,top)=(x.saturating_sub(pad),y.saturating_sub(pad));
        let mut part=imageops::crop_imm(image,left,top,(x+a+pad).min(w)-left,(y+b+pad).min(h)-top).to_image();
        alpha(&mut part,true);
        let mut blurred=imageops::fast_blur(&part,radius);
        drop(part);
        alpha(&mut blurred,false);
        for j in 0..b {
            for i in 0..a {
                if inside(i,j) {image.put_pixel(x+i,y+j,*blurred.get_pixel(x+i-left,y+j-top));}
            }
        }
    } else {
        let step=(w.min(h) as f32*(0.002+strength.powi(2)*0.09)).round().max(2.) as u32;
        for sy in (0..b).step_by(step as usize) {
            for sx in (0..a).step_by(step as usize) {
                let (right,bottom)=((sx+step).min(a),(sy+step).min(b));
                let mut sum=[0u64;4];
                for j in sy..bottom {
                    for i in sx..right {
                        let p=image.get_pixel(x+i,y+j);
                        for k in 0..3 {sum[k]+=u64::from(p[k])*u64::from(p[3]);}
                        sum[3]+=u64::from(p[3]);
                    }
                }
                let mut pixel=Rgba([0,0,0,0]);
                for k in 0..3 {pixel[k]=((sum[k]+sum[3]/2)/sum[3].max(1)) as u8;}
                pixel[3]=(sum[3]/u64::from((right-sx)*(bottom-sy))) as u8;
                for j in sy..bottom {
                    for i in sx..right {
                        if inside(i,j) {image.put_pixel(x+i,y+j,pixel);}
                    }
                }
            }
        }
    }
}

pub(super) fn frame(mut image:RgbaImage,v:&Recipe,scale:f32)->RgbaImage {
    if v.border==0 {return image;}
    let (w,h)=image.dimensions();
    let short=w.min(h) as f32;
    let depth=(v.width as f32*scale).max(1.).min(short/3.);
    let fill=Rgba([((v.color>>16)&255) as u8,((v.color>>8)&255) as u8,(v.color&255) as u8,255]);
    let radius=(v.radius as f32*scale).min(short*0.5);
    if matches!(v.border,1|5) {
        let shadow=v.border==5;
        let inset=if shadow {(depth*1.5).min(short/4.)} else {depth};
        let inset=(inset.round() as u32).min((w.min(h)-1)/2);
        let size=(w-inset*2,h-inset*2);
        let scaled=resize(image,size);
        let mut canvas=if shadow {
            RgbaImage::from_fn(w,h,|x,y|{
                let edge=|i:f32,n:u32|(inset as f32-i.min(n as f32-i-1.)).max(0.);
                let r=edge(x as f32,w).powi(2)+edge(y as f32-depth*0.35,h).powi(2);
                Rgba([0,0,0,(153.*(-r/(depth*depth*0.62)).exp()).round() as u8])
            })
        } else {RgbaImage::from_pixel(w,h,fill)};
        for (x,y,p) in scaled.enumerate_pixels() {
            let dst=canvas.get_pixel_mut(x+inset,y+inset);
            if shadow {*dst=Rgba([255;4]);}
            dst.blend(p);
        }
        return canvas;
    }
    let jagged=|n:u32,side:u32|{
        let n=n.wrapping_add(side.wrapping_mul(0x67ab71f1));
        let noise=(n^(n>>12)).wrapping_mul(2654435761);
        (0.32+0.68*(noise>>16) as f32/65535.)*depth
    };
    for (x,y,p) in image.enumerate_pixels_mut() {
        let (dx,dy)=(x.min(w-x-1) as f32+0.5,y.min(h-y-1) as f32+0.5);
        let d=dx.min(dy);
        match v.border {
            2 if dx<radius && dy<radius=>{
                let factor=(radius+0.5-(radius-dx).hypot(radius-dy)).clamp(0.,1.);
                p[3]=(p[3] as f32*factor).round() as u8;
                if p[3]==0 {*p=Rgba([0;4]);}
            }
            3 if d<=depth=>*p=fill,
            4 if d<=(depth/3.).max(0.5) || (d-depth).abs()<=(depth/6.).max(0.5)=>*p=fill,
            6|7 if d<depth && (dx<jagged(y,u32::from(x>w/2)) || dy<jagged(x,2+u32::from(y>h/2)))=>{
                let tone=if v.border==6 {17} else {255};
                *p=Rgba([tone,tone,tone,255]);
            }
            _=>{}
        }
    }
    image
}

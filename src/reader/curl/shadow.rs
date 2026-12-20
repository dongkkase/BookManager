//! All casters share one alpha field. Blurring separate shadows and blending
//! them successively produces a dark knot near the grabbed corner.
use super::{Fold,P,p,unit,smooth,elevation,PI};
use tiny_skia::{LineCap,LineJoin,Paint,PathBuilder,Pixmap,Stroke,Transform};

const CAST:P=P{x:0.6401844,y:0.76822126};

struct Mask {
    pix:Pixmap,
    transform:Transform,
    paint:Paint<'static>,
}

impl Mask {
    fn fill(&mut self,b:PathBuilder) {
        if let Some(path)=b.finish() {
            self.pix.fill_path(&path,&self.paint,tiny_skia::FillRule::Winding,self.transform,None);
        }
    }

    fn band(&mut self,pairs:&[(P,P)]) {
        let mut path=PathBuilder::new();
        let mut last=None;
        for &(a,b) in pairs {
            if let Some((c,d))=last {
                let c:P=c;
                let d:P=d;
                path.move_to(c.x,c.y);
                path.line_to(d.x,d.y);
                path.line_to(b.x,b.y);
                path.line_to(a.x,a.y);
                path.close();
            }
            last=Some((a,b));
        }
        self.fill(path);
    }

    fn contact(&mut self,f:&Fold,blur:f32) {
        let Some((start,end))=f.intersections(f.arc*0.5) else {return};
        let hinge=f.front(start);
        let length=(f.front(end)-hinge).length();
        let taper=(0.35*length).min((f.width*0.1).max(blur*6.)).max(1.);
        let mut band=vec![];
        for i in 0..=8 {
            let lower=i/2;
            let s=|j|0.5-0.5*(PI*j as f32/4.).cos();
            let ratio=if i%2==0 {s(lower)} else {(s(lower)+s(lower+1))*0.5};
            let base=f.front(start.mix(end,ratio));
            let depth=blur*2.5*smooth((base-hinge).length()/taper);
            band.push((base,base+f.n*depth));
        }
        self.band(&band);
    }

    fn edge(&mut self,f:&Fold,visibility:f32,height:f32) {
        let corner=f.corner;
        let hinge=p(corner.x,f.height-corner.y);
        let start=if f.depth(hinge)<0. {hinge.mix(corner,-f.depth(hinge)/(f.depth(corner)-f.depth(hinge)))} else {hinge};
        let ref_n=f.n*(-1.);
        let inward=f.width.min(f.height)*0.012;
        let dx=p(if corner.x==0. {1.}else{-1.},0.)*inward.max(2.);
        let mut band=vec![];
        for i in 0..=9 {
            let t=i as f32/9.;
            let src=start.mix(corner,t);
            let a=f.map(src,f.landing);
            let b=f.map(src+dx,f.landing);
            let n=(a-b).normal(ref_n);
            let mix=0.5*smooth((ref_n.dot(n)-0.35)/0.65);
            let normal=ref_n.mix(n,mix).normal(ref_n);
            let local=elevation(f.depth(src)-f.arc*0.1,f.arc*0.8);
            let k=smooth(local/height.max(0.001))*smooth((t-0.18)/0.82)*smooth((1.-t)/0.18);
            band.push((a,a-normal*(f.width*0.055*visibility*k)));
        }
        self.band(&band);
        let dy=p(0.,if corner.y==0. {1.}else{-1.})*inward.max(2.);
        let caster=|src:P| {
            let a=f.map(src,f.landing);
            let b=f.map(src+dy,f.landing);
            a+(a-b).normal(ref_n)*(f.width*0.015*visibility)-CAST*(f.width*0.008*visibility)
        };
        if let Some((a,b))=f.intersections(0.) {
            let end=if (a.y-corner.y).abs()<(b.y-corner.y).abs() && (a.y-corner.y).abs()<=0.5 {a}else{b};
            let mut line=PathBuilder::new();
            for i in 0..=9 {
                let v=caster(corner.mix(end,i as f32/9.));
                if i==0 {line.move_to(v.x,v.y);}else{line.line_to(v.x,v.y);}
            }
            let style=Stroke{width:(f.width*0.032).clamp(8.,22.)*f.opacity,
                line_cap:LineCap::Round,line_join:LineJoin::Round,..Default::default()};
            if let Some(path)=line.finish(){self.pix.stroke_path(&path,&self.paint,&style,self.transform,None);}
        }
        let tip=caster(corner);
        let mut circle=PathBuilder::new();
        circle.push_circle(tip.x,tip.y,f.width*0.026*visibility);
        self.fill(circle);
    }
}

pub(super) struct Shadow {
    alpha:Vec<u8>,
    width:usize,
    step:f32,
    strength:f32,
}

// A separable, variance-matched triple box approximation. Keep contact shadows
// at finer resolution than the diffuse shadow in the middle of the turn.
fn pass(src:&[u8],dst:&mut [u8],w:usize,h:usize,r:usize) {
    let window=(r*2+1) as i32;
    for y in 0..h {
        let row=&src[y*w..(y+1)*w];
        let mut sum=row[..r.min(w)].iter().map(|&v|v as i32).sum::<i32>();
        for x in 0..w {
            if x+r<w {sum+=row[x+r] as i32;}
            if x>r {sum-=row[x-r-1] as i32;}
            dst[x*h+y]=((sum+window/2)/window) as u8;
        }
    }
}

impl Shadow {
    pub fn new(f:&Fold)->Self {
        let max=f.width*0.28*2./PI;
        let height=elevation(f.depth(f.corner),f.arc);
        let visibility=smooth(height/max)*(1.-f.landing);
        let blur=(f.width*0.002).max(0.6)+f.width*0.037*unit(height*(1.-f.landing)/max.max(1.));
        let scale=(blur/2.6).clamp(2.,8.);
        let w=(2.*f.width/scale).ceil() as usize+2;
        let h=(f.height/scale).ceil() as usize+2;
        let offset=CAST*(f.width*0.008*visibility/scale);
        let mut mask=Mask {
            pix:Pixmap::new(w as u32,h as u32).unwrap(),
            transform:Transform::from_row(1./scale,0.,0.,1./scale,1.+offset.x,1.+offset.y),
            paint:Paint::default(),
        };
        mask.contact(f,blur);
        mask.edge(f,visibility,height);
        let mut alpha:Vec<_>=mask.pix.data().as_chunks::<4>().0.iter().map(|p|p[3]).collect();
        let mut tmp=vec![0;w*h];
        let sigma=blur/scale;
        let target=(4.*sigma*sigma+1.).sqrt();
        let small=(((target-1.)*0.5).floor() as usize).min(w.min(h)/2);
        let large=small+1;
        let n=((3.*sigma*sigma-(small*(small+1)) as f32*3.)/(2*large) as f32).round() as usize;
        for i in 0..3 {
            let r=if i<n {large}else{small};
            if r==0 {continue;}
            pass(&alpha,&mut tmp,w,h,r);
            pass(&tmp,&mut alpha,h,w,r);
        }
        Self{alpha,width:w,step:1./scale,strength:f.opacity*0.5}
    }

    pub fn row(&self,row:&mut [u8],y:usize) {
        let v=(y as f32+0.5)*self.step+0.5;
        let iy=v as usize;
        let m=v.fract();
        let w=self.width;
        let a=&self.alpha[iy*w..];
        for (x,pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let u=(x as f32+0.5)*self.step+0.5;
            let ix=u as usize;
            if (a[ix]|a[ix+1]|a[ix+w]|a[ix+w+1])==0 {continue;}
            let l=a[ix] as f32*(1.-m)+a[ix+w] as f32*m;
            let r=a[ix+1] as f32*(1.-m)+a[ix+w+1] as f32*m;
            let alpha=((l+(r-l)*u.fract())*self.strength+0.5) as u16;
            if alpha>0 {
                for ch in &mut pixel[..3] {*ch=((*ch as u16*(255-alpha)+127)/255) as u8;}
            }
        }
    }
}

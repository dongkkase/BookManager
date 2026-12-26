//! All casters share one alpha field. Blurring separate shadows and blending
//! them successively produces a dark knot near the grabbed corner.
use super::{Fold,P,p,unit,smooth,elevation,PI};
use tiny_skia::{LineCap,LineJoin,PathBuilder,Stroke,Transform};

const CAST:P=P{x:0.6401844,y:0.76822126};

struct Mask {
    pix:tiny_skia::Mask,
    transform:Transform,
}

impl Mask {
    fn fill(&mut self,b:PathBuilder) {
        if let Some(path)=b.finish() {
            self.pix.fill_path(&path,tiny_skia::FillRule::Winding,true,self.transform);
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
            if let Some(path)=line.finish()
                && let Some(stroke)=path.stroke(&style,self.transform.sx.max(self.transform.sy))
            {
                self.pix.fill_path(&stroke,tiny_skia::FillRule::Winding,true,self.transform);
            }
        }
        let tip=caster(corner);
        let mut circle=PathBuilder::new();
        circle.push_circle(tip.x,tip.y,f.width*0.026*visibility);
        self.fill(circle);
    }
}

pub(super) struct Shadow {
    alpha:Vec<u8>,
    spans:Vec<std::ops::Range<usize>>,
    width:usize,
    step:P,
    bias:P,
    strength:f32,
}

// A separable, variance-matched triple box approximation. Keep contact shadows
// at finer resolution than the diffuse shadow in the middle of the turn.
// The usual 3, 5, 7 and 9 tap filters can read consecutive pixels in
// both passes. Preserve the integer rounding after each pass and use
// a zero row beyond the mask. At most nine bytes contribute to a sum.
fn small_blur<const R: usize>(alpha:&mut [u8],scratch:&mut [u8],sums:&mut [u16],h:usize,pitch:usize) {
    let w = sums.len();
    let (tmp, padding) = scratch.split_at_mut(w * h);
    debug_assert!(R<=4 && w>2*R && padding.len()==w);
    let normalize = |v: u16| ((v+R as u16)/(R*2+1) as u16) as u8;
    let add = |v: &[u8]| v.iter().map(|&v|v as u16).sum::<u16>();
    for y in 0..h {
        let row=&alpha[y*pitch..][..w];
        let dst=&mut tmp[y*w..][..w];
        for x in 0..R {
            dst[x]=normalize(add(&row[..x+R+1]));
            dst[w-1-x]=normalize(add(&row[w-1-x-R..]));
        }
        for (v,span) in dst[R..w-R].iter_mut().zip(row.windows(R*2+1)) {
            *v=normalize(add(span));
        }
    }
    sums.fill(0);
    for row in tmp.chunks_exact(w).take(R) {
        for (v,&a) in sums.iter_mut().zip(row) {*v+=a as u16;}
    }
    for y in 0..h {
        let entering=if y+R<h {&tmp[(y+R)*w..][..w]} else {&*padding};
        let leaving=if y>R {&tmp[(y-R-1)*w..][..w]} else {&*padding};
        let dst=&mut alpha[y*pitch..][..w];
        for x in 0..w {
            sums[x]=sums[x]+entering[x] as u16-leaving[x] as u16;
            dst[x]=normalize(sums[x]);
        }
    }
}

fn pass(src:&[u8],dst:&mut [u8],w:usize,h:usize,pitch:(usize,usize),r:usize) {
    let window=(r*2+1) as i32;
    for y in 0..h {
        let row=&src[y*pitch.0..y*pitch.0+w];
        let mut sum=row[..r.min(w)].iter().map(|&v|v as i32).sum::<i32>();
        for x in 0..w {
            if x+r<w {sum+=row[x+r] as i32;}
            if x>r {sum-=row[x-r-1] as i32;}
            dst[x*pitch.1+y]=((sum+window/2)/window) as u8;
        }
    }
}

// Blur the shadow's support, including each box pass's reach. Near either
// end of a turn the contact shadow can cover very little of a large page.
fn blur_mask(alpha:&mut [u8],w:usize,h:usize,radii:[usize;3]) {
    let reach=radii.iter().sum::<usize>();
    if reach==0 {return;}
    let mut bounds=(0,w,0,h);
    if w*h>10_000 {
        let (mut left,mut right,mut top,mut bottom)=(w,0,h,0);
        for (y,row) in alpha.chunks_exact(w).enumerate() {
            if let Some(x)=row.iter().position(|&v|v!=0) {
                top=top.min(y);
                bottom=y+1;
                left=left.min(x);
                right=right.max(row.iter().rposition(|&v|v!=0).unwrap()+1);
            }
        }
        if right==0 {return;}
        bounds=(left.saturating_sub(reach), (right+reach).min(w),
            top.saturating_sub(reach), (bottom+reach).min(h));
    }
    let (left,right,top,bottom)=bounds;
    let (width,height)=(right-left,bottom-top);
    // The input retains the full row pitch. All three passes reuse the
    // same scratch space and leave its last row clear for vertical padding.
    let work=&mut alpha[top*w+left..];
    let mut tmp = vec![0; width * (height + 1)];
    let mut sums = vec![0u16; width];
    for radius in radii {
        match radius {
            0 => continue,
            1 if width >= 3 => small_blur::<1>(work, &mut tmp, &mut sums, height, w),
            2 if width >= 5 => small_blur::<2>(work, &mut tmp, &mut sums, height, w),
            3 if width >= 7 => small_blur::<3>(work, &mut tmp, &mut sums, height, w),
            4 if width >= 9 => small_blur::<4>(work, &mut tmp, &mut sums, height, w),
            _ => {
                pass(work,&mut tmp,width,height,(w,height),radius);
                pass(&tmp,work,height,width,(height,w),radius);
            }
        }
    }
}

impl Shadow {
    pub fn new(f:&Fold)->Self {
        let max=f.width*0.28*2./PI;
        let height=elevation(f.depth(f.corner),f.arc);
        let visibility=smooth(height/max)*(1.-f.landing);
        let blur=(f.width*0.002).max(0.6)+f.width*0.037*unit(height*(1.-f.landing)/max.max(1.));
        // Keep about seven samples across each of the three box filters.
        // Smaller contact shadows keep the finer grid at the ends of a turn.
        let scale=(blur/3.6).clamp(2.,8.);
        // Clip the unshifted caster to the actual canvas, including a
        // single-page canvas. Map both far edges to a whole mask pixel.
        let canvas=p(if f.spread {2.*f.width}else{f.width},f.height);
        let cols=(canvas.x/scale).round().max(1.) as usize;
        let rows=(canvas.y/scale).round().max(1.) as usize;
        let step=p(cols as f32/canvas.x,rows as f32/canvas.y);
        let mut mask=Mask {
            pix:tiny_skia::Mask::new(cols as u32,rows as u32).unwrap(),
            transform:Transform::from_scale(step.x,step.y),
        };
        mask.contact(f,blur);
        mask.edge(f,visibility,height);
        let sigma=blur/scale;
        let target=(4.*sigma*sigma+1.).sqrt();
        let small=(((target-1.)*0.5).floor() as usize).min(cols.min(rows)/2);
        let large=small+1;
        let n=((3.*sigma*sigma-(small*(small+1)) as f32*3.)/(2*large) as f32).round() as usize;
        // The receiving page clips the result, but the blur needs transparent
        // space beyond the caster. A sample can travel two box radii out and
        // back during the three passes. Apply projection when sampling so it
        // doesn't change which part of the caster was clipped.
        let offset=CAST*(f.width*0.008*visibility);
        let shift=p(offset.x*step.x,offset.y*step.y);
        let pad=1+shift.x.max(shift.y).ceil() as usize+large*2;
        let (w,h)=(cols+2*pad,rows+2*pad);
        let mut alpha=vec![0;w*h];
        for (src,dst) in mask.pix.data().chunks_exact(cols).zip(alpha[pad*w..].chunks_exact_mut(w)) {
            dst[pad..pad+cols].copy_from_slice(src);
        }
        drop(mask);
        let bias=p(pad as f32-0.5,pad as f32-0.5)-shift;
        blur_mask(&mut alpha,w,h,std::array::from_fn(|i|if i<n {large}else{small}));
        // Only sample the span that can contain shadow. The two neighbouring
        // mask rows are combined below. Round outwards for bilinear filtering.
        let spans=alpha.chunks_exact(w).map(|row| {
            let start=row.iter().position(|&a|a!=0).unwrap_or(w);
            let end=row.iter().rposition(|&a|a!=0).map_or(0,|i|i+1);
            let left=((start as f32-1.-bias.x)/step.x).floor() as usize;
            let right=((end as f32-bias.x)/step.x).ceil() as usize;
            left..right
        }).collect();
        Self{alpha,spans,width:w,step,bias,strength:f.opacity*0.5}
    }

    pub fn row(&self,row:&mut [u8],y:usize) {
        let v=(y as f32+0.5)*self.step.y+self.bias.y;
        let iy=v as usize;
        let m=v.fract();
        let w=self.width;
        let a=&self.alpha[iy*w..];
        let (upper,lower)=(&self.spans[iy],&self.spans[iy+1]);
        let first=upper.start.min(lower.start);
        let last=upper.end.max(lower.end).min(row.len()/4);
        if first>=last {return;}
        for (offset,pixel) in row[4*first..4*last].as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x=first+offset;
            let u=(x as f32+0.5)*self.step.x+self.bias.x;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curl::Turn;

    #[test]
    fn row_major_blur_preserves_rounding_at_every_edge() {
        for w in 1..=19 {
            for h in [1,2,3,4,8,15,27] {
                for radii in [[1,0,0],[2,2,2],[3,4,4],[4,1,3],[5,2,4]] {
                    let mut original:Vec<u8>=(0..w*h).map(|i| ((i*89+i*i*17+w*43)%256) as u8).collect();
                    let mut actual=original.clone();
                    blur_mask(&mut actual,w,h,radii);
                    let mut tmp=vec![0;w*h];
                    for r in radii {
                        if r!=0 {
                            pass(&original,&mut tmp,w,h,(w,h),r);
                            pass(&tmp,&mut original,h,w,(h,w),r);
                        }
                    }
                    assert_eq!(actual,original,"{w} x {h} {radii:?}");
                }
            }
        }
    }

    #[test]
    fn contact_blur_keeps_edges_and_matches_the_full_mask() {
        let (w,h)=(293,167);
        for points in [&[][..],&[(0,0)],&[(292,166)],&[(111,0),(117,50),(110,84)],
            &[(12,164),(98,163)],&[(0,146),(292,130)],&[(0,166),(292,0)]] {
            for radii in [[0,0,0],[1,0,0],[3,3,2],[6,5,5]] {
                let mut full=vec![0;w*h];
                for &(x,y) in points {
                    for row in y..(y+4).min(h) {
                        for col in x..(x+6).min(w) {full[row*w+col]=227;}
                    }
                }
                let mut cropped=full.clone();
                blur_mask(&mut cropped,w,h,radii);
                let mut tmp=vec![0;w*h];
                for radius in radii {
                    if radius==0 {continue;}
                    pass(&full,&mut tmp,w,h,(w,h),radius);
                    pass(&tmp,&mut full,h,w,(h,w),radius);
                }
                assert!(full==cropped,"{points:?} {radii:?}");
            }
        }
    }

    #[test]
    fn shadow_spans_include_every_sample_at_fractional_scales() {
        for (width,height,spread) in [(2,2,false),(13,19,true),(317,451,true),
            (517,366,false),(1021,16,false),(4096,3,true),(6,4096,false)] {
            for left in [false,true] {
                for (top,touch,progress) in [(false,0.9,0.03),(true,0.04,0.22),
                    (true,0.35,0.53),(false,0.67,0.85),(true,0.28,0.96)] {
                    let turn=Turn{progress,left,top,touch};
                    let fold=Fold::new(width as f32,height as f32,turn,spread);
                    let mut shadow=Shadow::new(&fold);
                    let bytes=width*if spread {8}else{4};
                    let render=|s:&Shadow| {
                        let mut image=vec![255;bytes*height];
                        for (y,row) in image.chunks_exact_mut(bytes).enumerate() {
                            s.row(row,y);
                        }
                        image
                    };
                    let bounded=render(&shadow);
                    shadow.spans.fill(0..bytes/4);
                    assert!(bounded==render(&shadow),"{width}x{height} {turn:?}");
                }
            }
        }
    }
}

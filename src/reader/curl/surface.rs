use super::{Fold,P,p,parallel,smooth,unit,Turn,Raster,shadow::Shadow,*};

#[derive(Clone,Copy)]
pub struct Leaf<'a> {
    pub width:u32,
    pub height:u32,
    pub pixels:&'a [u8],
}

impl<'a> Leaf<'a> {
    pub fn from_page(image:&'a Raster)->Self {
        Self{width:image.width,height:image.height,pixels:&image.pixels}
    }

    // Four opaque BGRA texels, independent packed two-channel lanes.
    #[inline(always)]
    fn sample(&self,x:f32,y:f32)->u32 {
        // Saturating casts clamp negative coordinates. Leave room for the right
        // and lower texels, keeping the same eight fractional bits per axis.
        let u=((x*256.) as u32).min((self.width-1)*256-1);
        let v=((y*256.) as u32).min((self.height-1)*256-1);
        let i=((v>>8)*self.width+(u>>8)) as usize*4;
        let j=i+self.width as usize*4;
        let fx=u&255;
        let fy=v&255;
        let a=u64::from_le_bytes(self.pixels[i..i+8].try_into().unwrap());
        let b=u64::from_le_bytes(self.pixels[j..j+8].try_into().unwrap());
        // Uniform paper and solid ink are invariant under both interpolations.
        if a==b && a as u32==(a>>32) as u32 {
            return a as u32 | 0xff000000;
        }
        #[inline(always)]
        fn mix(a:u32,b:u32,k:u32)->u32 {
            const RB:u32=0xff00ff;
            let rb=(((a&RB)*(256-k)+(b&RB)*k+0x800080)>>8)&RB;
            let g=(((a&0xff00)*(256-k)+(b&0xff00)*k+0x8000)>>8)&0xff00;
            0xff000000|rb|g
        }
        mix(mix(a as u32,(a>>32) as u32,fx),mix(b as u32,(b>>32) as u32,fx),fy)
    }
}

pub struct Book<'a> {
    width:usize,
    height:usize,
    pages:[Leaf<'a>;4],
    spread:bool,
}

#[derive(Clone,Copy)]
struct Vertex {
    xy:P,
    uv:P,
    shade:f32,
    outline:u8,
}

#[derive(Clone,Copy)]
struct Triangle {
    a:Vertex,
    b:Vertex,
    c:Vertex,
    du:P,
    dv:P,
    shade_x:f32,
    shade_y:f32,
    flat_origin:Option<usize>,
}

fn shade(s:f32)->f32 {
    const STOPS:[(f32,f32);10]=[
        (0.,-0.28),(0.08,-0.25),(0.18,-0.17),(0.30,-0.065),(0.42,0.),
        (0.56,0.045),(0.68,0.10),(0.82,0.04),(0.93,0.01),(1.,0.),
    ];
    if s>=1. {return 0.;}
    let x=unit(s);
    for pair in STOPS.windows(2) {
        let [(a,c),(b,d)]=pair else {unreachable!()};
        if x<=*b {return c+(d-c)*(x-a)/(b-a);}
    }
    0.
}

fn clip(f:&Fold,polygon:&[P],threshold:f32,side:f32)->Vec<P> {
    let mut out=Vec::with_capacity(6);
    if let Some(&end)=polygon.last() {
        let mut prev=end;
        let mut prev_d=(f.depth(prev)-threshold)*side;
        for &pt in polygon {
            let d=(f.depth(pt)-threshold)*side;
            if (d<0.)!=(prev_d<0.) {out.push(prev.mix(pt,prev_d/(prev_d-d)));}
            if d>=0. {out.push(pt);}
            prev=pt;
            prev_d=d;
        }
    }
    out
}

fn mesh(f:&Fold,texture:Leaf<'_>,back:bool)->Vec<Triangle> {
    let mut triangles=Vec::with_capacity(64);
    let min=f.rect.iter().map(|&v|f.depth(v)).fold(f32::INFINITY,f32::min);
    let max=f.rect.iter().map(|&v|f.depth(v)).fold(f32::NEG_INFINITY,f32::max);
    let crest=f.arc*0.5;
    let mut ranges=vec![];
    if back {
        // The opaque back overlaps the front at the crest. Extend this
        // strip toward the spine as the sheet lands.
        ranges.push(f.join+(min-f.join)*f.finish);
        ranges.push(crest);
        // Subdivide through both the highlight and the penumbra, including
        // the start of the flat back plane. Edges share exact source depths.
        for i in 1..=22 {ranges.push(crest+f.arc*0.52*(i as f32/22.));}
        ranges.push(max+1.);
    } else {
        ranges.push(min-1.);
        for i in 0..=13 {ranges.push(crest*(i as f32/13.));}
    }
    let ox=f.rect[0].x;
    let project=|src:P|{
        let u=(src.x-ox)/f.width;
        let v=src.y/f.height;
        let uv=p((if back && f.spread {1.-u}else{u})*texture.width as f32-0.5,v*texture.height as f32-0.5);
        let xy=if back {f.map(src,f.landing)}else{f.front(src)};
        let light=f.light_at(xy);
        let shade=if back {
            shade(light)*f.light*0.92
        } else {
            let curved=smooth(2.*(f.depth(src)-f.arc*0.1)/(f.arc*0.8).max(0.001));
            -0.22*f.light*(1.-smooth(light/0.36))*curved
        };
        // Distinct bits for the four paper edges and the folded seam.
        // Only a shared bit on both vertices identifies an outer edge.
        let mut outline=0;
        if back {
            if u.abs()<0.00001 {outline|=1;}
            if v.abs()<0.00001 {outline|=2;}
            if (1.-u).abs()<0.00001 {outline|=4;}
            if (1.-v).abs()<0.00001 {outline|=8;}
            if (f.depth(src)-ranges[0]).abs()<0.001 {outline|=16;}
        }
        Vertex{xy,uv,shade,outline}
    };
    for pair in ranges.windows(2) {
        if pair[1]<=pair[0] || pair[1]<min || pair[0]>max {continue;}
        let poly=clip(f,&clip(f,&f.rect,pair[0],1.),pair[1],-1.);
        if poly.len()<3 {continue;}
        // The unbent part of the front page still lies on its original
        // pixel grid. Preserve the ink there even when the crease moves.
        let flat_origin=(!back && pair[1]<=0. && texture.width as f32==f.width
            && texture.height as f32==f.height).then_some(ox as usize);
        let first=project(poly[0]);
        for i in 1..poly.len()-1 {
            let mut a=first;
            let mut b=project(poly[i]);
            let mut c=project(poly[i+1]);
            if a.xy.y>b.xy.y {std::mem::swap(&mut a,&mut b);}
            if b.xy.y>c.xy.y {std::mem::swap(&mut b,&mut c);}
            if a.xy.y>b.xy.y {std::mem::swap(&mut a,&mut b);}
            let u=b.xy-a.xy;
            let v=c.xy-a.xy;
            let det=u.x*v.y-u.y*v.x;
            if det.abs()<0.00001 {continue;}
            let r=det.recip();
            let du=((b.uv-a.uv)*v.y-(c.uv-a.uv)*u.y)*r;
            let dv=((c.uv-a.uv)*u.x-(b.uv-a.uv)*v.x)*r;
            let shade_x=((b.shade-a.shade)*v.y-(c.shade-a.shade)*u.y)*r;
            let shade_y=((c.shade-a.shade)*u.x-(b.shade-a.shade)*v.x)*r;
            triangles.push(Triangle{a,b,c,du,dv,shade_x,shade_y,flat_origin});
        }
    }
    triangles
}

// Composite an antialiased paper edge over another page or a transparent
// viewer margin. GPUI expects straight alpha, including in the margin.
fn edge_pixel(pixel:&mut [u8;4],below:[u8;4],uncovered:f32) {
    let gap=(unit(uncovered)*255.+0.5) as u16;
    if gap==255 {*pixel=below;return;}
    let front=255-gap;
    let back=(gap*below[3] as u16+127)/255;
    let alpha=front+back;
    for i in 0..3 {
        pixel[i]=((pixel[i] as u16*front+below[i] as u16*back+alpha/2)/alpha) as u8;
    }
    pixel[3]=alpha as u8;
}

impl Triangle {
    #[inline]
    fn row(&self,tex:Leaf<'_>,row:&mut [u8],y:f32,x_origin:f32) {
        let Self{a,b,c,du,dv,shade_x,shade_y,flat_origin}=*self;
        if y<a.xy.y || y>=c.xy.y {return;}
        let edge=|l:P,r:P|l.x+(r.x-l.x)*((y-l.y)/(r.y-l.y));
        let x=edge(a.xy,c.xy);
        let z=if y<b.xy.y {edge(a.xy,b.xy)}else{edge(b.xy,c.xy)};
        let mut start=(x.min(z)+x_origin-0.5).ceil() as usize;
        let mut end=((x.max(z)+x_origin-0.5).ceil() as usize).min(row.len()/4);
        let (mut left,mut right)=(0.,0.);
        let side=a.outline&c.outline;
        let other=if y<b.xy.y {a.outline&b.outline}else{b.outline&c.outline};
        if side|other!=0 {
            // Only the silhouette gets fractional coverage. Keep the internal
            // strip edges on the same pixel grid. Allow a subpixel overlap at
            // the seam like the opaque canvas texture in the original viewer.
            const OVERLAP:f32=0.2;
            let (lo,hi)=if x<=z {(side,other)}else{(other,side)};
            if lo!=0 {
                let bound=x.min(z)+x_origin-OVERLAP;
                start=bound as usize;
                left=(bound-start as f32).max(0.);
            }
            if hi!=0 {
                let bound=x.max(z)+x_origin+OVERLAP;
                end=(bound.ceil() as usize).min(row.len()/4);
                right=(end as f32-bound).max(0.);
            }
        }
        if start>=end {return;}
        if let Some(origin)=flat_origin {
            let left=x_origin as usize+origin;
            let width=tex.width as usize;
            if start>=left && end<=left+width && (0.0..tex.height as f32).contains(&y) {
                let first=y as usize*width+start-left;
                let src=&tex.pixels[4*first..4*(first+end-start)];
                let dst=&mut row[4*start..4*end];
                for (out,pixel) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
                    *out=[pixel[0],pixel[1],pixel[2],255];
                }
                return;
            }
        }
        let dx=start as f32+0.5-a.xy.x-x_origin;
        let dy=y-a.xy.y;
        let mut uv=a.uv+du*dx+dv*dy;
        let mut shade=a.shade+shade_x*dx+shade_y*dy;
        let pixels=row[4*start..4*end].as_chunks_mut::<4>().0;
        let before=pixels[0];
        let after=pixels[end-start-1];
        if shade_x.abs()<1e-8 && shade.abs()<0.001 {
            for pixel in pixels.iter_mut() {
                *pixel=tex.sample(uv.x,uv.y).to_le_bytes();
                uv=uv+du;
            }
        } else {
            for pixel in pixels.iter_mut() {
                let mut color=tex.sample(uv.x,uv.y).to_le_bytes();
                let a=(shade.abs()*255.+0.5) as u16;
                let k=if shade>0. {255*a}else{0};
                for ch in &mut color[..3] {*ch=(((*ch as u16)*(255-a)+k+127)/255) as u8;}
                *pixel=color;
                uv=uv+du;
                shade+=shade_x;
            }
        }
        if end-start==1 {
            if left+right>0. {edge_pixel(&mut pixels[0],before,left+right);}
        } else {
            if left>0. {edge_pixel(&mut pixels[0],before,left);}
            if right>0. {edge_pixel(&mut pixels[end-start-1],after,right);}
        }
    }
}

impl<'a> Book<'a> {
    /// Textures are in visual order: current left/right, destination left/right.
    pub fn new(width:u32,height:u32,pages:[Leaf<'a>;4])->Option<Self> {
        if !(2..=4096).contains(&width) || !(2..=4096).contains(&height) || width*height>4_000_000 {return None;}
        for t in pages {
            if t.width<2 || t.height<2 || t.width>8192 || t.height>8192
                || t.pixels.len()!=(t.width*t.height*4) as usize {return None;}
        }
        Some(Self{width:width as usize,height:height as usize,pages,spread:true})
    }

    // In single-page mode the original page is seen through its back as it
    // exits the clipping rectangle. There is no landing on the opposite side.
    pub fn single(width:u32,height:u32,from:Leaf<'a>,to:Leaf<'a>)->Option<Self> {
        let mut scene=Self::new(width,height,[from,from,to,to])?;
        scene.spread=false;
        Some(scene)
    }

    fn row_bytes(&self)->usize {
        self.width*if self.spread {8}else{4}
    }

    pub fn render(&self,turn:Turn)->Raster {
        let mut pixels=vec![0u8;self.row_bytes()*self.height];
        self.render_to(turn,&mut pixels);
        Raster{width:(self.row_bytes()/4) as u32,height:self.height as u32,pixels}
    }

    /// Allow the curled corners to extend beyond the flat paper. Only the
    /// foreground travels through this transparent margin. Shadows are clipped
    /// to the receiver, so the stage color never darkens at the boundary.
    pub fn render_padded(&self, turn: Turn, margin: (u32, u32)) -> Option<Raster> {
        let (x, y) = margin;
        if x>4096 || y>4096 {return None;}
        let width = (self.row_bytes()/4) as u32 + x*2;
        let height = self.height as u32 + y*2;
        if width>8192 || height>8192 || width*height>8_000_000 {
            return None;
        }
        let mut pixels = vec![0; (width*height*4) as usize];
        self.paint(turn, &mut pixels, x as usize, y as usize);
        Some(Raster {width, height, pixels})
    }

    pub fn render_to(&self,turn:Turn,pixels:&mut [u8]) {
        self.paint(turn, pixels, 0, 0);
    }

    fn paint(&self,turn:Turn,pixels:&mut [u8],mx:usize,my:usize) {
        let w=self.width;
        let h=self.height;
        let stride=self.row_bytes()+8*mx;
        assert_eq!(pixels.len(),stride*(h+2*my));
        let turn=turn.raster_pose(self.spread);
        let current=if self.spread && !turn.left {1}else{0};
        let front=self.pages[current];
        let back=if self.spread {self.pages[3-current]}else{front};
        let mut base=[self.pages[0],self.pages[1]];
        let mut faces=vec![];
        let mut rear=vec![];
        let mut shadow=None;
        if turn.progress==1. {
            base=[self.pages[2],self.pages[3]];
        } else if turn.progress>0. {
            base[current]=self.pages[current+2];
            let fold=Fold::new(w as f32,h as f32,turn,self.spread);
            faces=mesh(&fold,front,false);
            rear=mesh(&fold,back,true);
            if fold.opacity>0.004 {shadow=Some(Shadow::new(&fold));}
        }
        let paper = 4*mx..4*mx+self.row_bytes();
        parallel(||pixels.par_chunks_mut(stride).enumerate().for_each(|(line,row)| {
            let scan_y = line as f32 + 0.5 - my as f32;
            if line < my || line >= my+h {
                for tri in &faces {tri.row(front,row,scan_y,mx as f32);}
                for tri in &rear {tri.row(back,row,scan_y,mx as f32);}
                return;
            }
            let y=line-my;
            for (image,half) in base.iter().zip(row[paper.clone()].chunks_exact_mut(w*4)) {
                if image.width==w as u32 && image.height==h as u32 {
                    half.copy_from_slice(&image.pixels[y*w*4..(y+1)*w*4]);
                } else {
                    let v=(y as f32+0.5)*image.height as f32/h as f32-0.5;
                    let dx=image.width as f32/w as f32;
                    for (x,pixel) in half.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        *pixel=image.sample((x as f32+0.5)*dx-0.5,v).to_le_bytes();
                    }
                }
            }
            for tri in &faces {tri.row(front,row,scan_y,mx as f32);}
            if let Some(shadow)=&shadow {shadow.row(&mut row[paper.clone()],y);}
            for tri in &rear {tri.row(back,row,scan_y,mx as f32);}
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_preserve_the_texel_and_its_eight_fractional_bits() {
        for (width,height) in [(2,2),(91,37),(8192,2),(2,8192)] {
            let pixels=(0..width*height*4).map(|i|(i*97+i/7) as u8).collect::<Vec<_>>();
            let tex=Leaf{width,height,pixels:&pixels};
            let axis=|len:u32|[-4.,-0.01,0.,0.003,1./256.,0.5,0.999,1.125,len as f32*0.713,
                len as f32-1.5,len as f32-1.001,len as f32-1.,len as f32+0.5];
            for y in axis(height) {
                for x in axis(width) {
                    let u=x.clamp(0.,width as f32-1.001);
                    let v=y.clamp(0.,height as f32-1.001);
                    let pos=(v as usize*width as usize+u as usize)*4;
                    let mix=|a:u8,b:u8,coord:f32|{
                        let weight=(coord.fract()*256.) as u32;
                        ((a as u32*(256-weight)+b as u32*weight+128)/256) as u8
                    };
                    let color=tex.sample(x,y).to_le_bytes();
                    for (ch,&value) in color.iter().take(3).enumerate() {
                        let row=|i:usize|mix(pixels[i+ch],pixels[i+ch+4],u);
                        assert_eq!(value,mix(row(pos),row(pos+4*width as usize),v));
                    }
                    assert_eq!(color[3],255);
                }
            }
        }
    }

    #[test]
    fn solid_paper_and_thin_ink_keep_every_fractional_sample() {
        let paper=[251,244,227,255];
        let ink=[3,72,186,255];
        for square in [
            [paper;4], [ink;4], [[49,122,5,0];4],
            [paper,ink,paper,ink], [ink,ink,paper,paper],
            [paper,paper,paper,ink], [ink,paper,paper,ink],
        ] {
            let tex=Leaf{width:2,height:2,pixels:square.as_flattened()};
            for v in 0..256 {
                for u in 0..256 {
                    let actual=tex.sample(u as f32/256.,v as f32/256.).to_le_bytes();
                    let mut expected=[255;4];
                    for (channel,value) in expected[..3].iter_mut().enumerate() {
                        let [a,b,c,d]=square.map(|color|u32::from(color[channel]));
                        let mix=|x:u32,y:u32,t:u32|(x*(256-t)+y*t+128)/256;
                        *value=mix(mix(a,b,u),mix(c,d,u),v) as u8;
                    }
                    assert_eq!(actual,expected);
                }
            }
        }
    }

    #[test]
    fn folded_edge_keeps_straight_alpha_over_the_margin() {
        let ink=[21,91,249,255];
        let edge=|bg,gap|{let mut pixel=ink;edge_pixel(&mut pixel,bg,gap);pixel};
        assert_eq!(edge([0;4],0.),ink);
        assert_eq!(edge([0;4],0.5),[21,91,249,127]);
        assert_eq!(edge([255;4],0.5),[138,173,252,255]);
        assert_eq!(edge([21,91,249,128],0.5),[21,91,249,191]);
        assert_eq!(edge([0;4],1.),[0;4]);
    }
}

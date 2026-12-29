//! Visible source strips, in original PNG row coordinates. Adjacent pieces
//! share the rounded boundary so fractional zoom never leaves a seam.
use super::*;
use leaf::comic::BAND;
use std::ops::Range;

fn range(source:u32,top:f32,height:f32,viewport:f32)->Option<Range<u32>> {
    let count=source.div_ceil(BAND);
    if count==0 || height<=0. {return None;}
    let scale=source as f64/(f64::from(height)*f64::from(BAND));
    let start=((-top as f64*scale).floor() as u32).min(count-1);
    let end=(((viewport-top) as f64*scale).ceil() as u32).clamp(start+1,count);
    if end-start>8 {return None;}
    let mut remaining=8-(end-start);
    let before=start.min(remaining.min(2));
    remaining-=before;
    Some(start-before..count.min(end+remaining.min(2)))
}

impl Reader {
    pub(super) fn strips(&self,index:usize,frame:Rect,viewport:f32,out:&mut Vec<Place>)->bool {
        if !self.facing.tiled.contains(&index) {return false;}
        let natural=self.meta.sizes[index];
        let source=natural.h as u32;
        let Some(bands)=range(source,frame.y,frame.h,viewport) else {return false;};
        let edge=|row:u32|(f64::from(frame.y)+f64::from(frame.h)*(row as f64/source as f64)).round() as f32;
        let scale=(frame.w*self.scale/natural.w).min(1.);
        let pixels=Size{w:natural.w*scale,h:BAND as f32*scale};
        let (w,_)=pixels.raster();
        let w=w.clamp(1,natural.w as u32);
        for id in bands {
            let start=id*BAND;
            let end=source.min(start+BAND);
            let y=edge(start);
            let bottom=edge(end);
            if bottom<=y {continue;}
            let target=(w as f64*(end-start) as f64/f64::from(natural.w)).round() as u32;
            let h=target.clamp(1,end-start).min((8_000_000/w).max(1));
            let rect=Rect{x:frame.x.round(),y,w:frame.w,h:bottom-y};
            let key=Key{index,w,h,band:Some(start),small:false,generation:self.generation,search:0,notes:0,selection:None};
            out.push(Place{key,index,rect});
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_strips_include_each_edge_and_the_short_tail() {
        let height=125000;
        let viewport=860.;
        for zoom in [0.2,0.66,1.,2.5,5.] {
            let scaled=height as f32*zoom;
            for offset in [0.,400.,2048.,8192.,scaled*0.5,scaled-viewport] {
                let r=range(height,-offset,scaled,viewport).unwrap();
                assert!(r.start*BAND<=(offset/zoom).ceil() as u32);
                assert!(r.end*BAND>=((offset+viewport)/zoom).floor() as u32);
                assert!(r.len()<=8 && r.end<=height.div_ceil(BAND));
            }
        }
        assert_eq!(range(height,-124640.,125000.,400.).unwrap().end,62);
        assert!(range(height,0.,1200.,1000.).is_none());
    }
}

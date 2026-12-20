//! Row streaming for tall, static comic PNGs. Keep a single decoder on
//! the file worker. Forward scrolling resumes at the next scanline.
use super::*;

pub const BAND:u32=2048;

struct Compressed(Arc<Vec<u8>>);

impl AsRef<[u8]> for Compressed {
    fn as_ref(&self)->&[u8] {self.0.as_slice()}
}

pub(super) struct Scan {
    page:usize,
    next:u32,
    rows:png::Reader<Cursor<Compressed>>,
}

pub(super) fn eligible(bytes:&[u8],size:Size)->bool {
    if size.w>8192. || (size.h<=16_384. && size.w*size.h<=32_000_000.)
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {return false;}
    let Ok(header)=png::Decoder::new(Cursor::new(bytes)).read_info() else {return false;};
    let info=header.info();
    info.animation_control.is_none() && !info.interlaced && info.size()==(size.w as u32,size.h as u32)
}

impl Scan {
    fn start(page:usize,bytes:Arc<Vec<u8>>)->Result<Self> {
        let mut decoder=png::Decoder::new(Cursor::new(Compressed(bytes)));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let rows=decoder.read_info()?;
        ensure!(!rows.info().interlaced && rows.info().animation_control.is_none(),"정적 PNG가 아닙니다.");
        Ok(Self{page,next:0,rows})
    }

    fn draw(&mut self,top:u32,bounds:Size,cancelled:&dyn Fn()->bool)->Result<Option<Raster>> {
        let (sw,height)=self.rows.info().size();
        ensure!(top.is_multiple_of(BAND) && top<height && self.next<=top && sw<=8192,"이미지 영역을 확인하세요.");
        let sh=(height-top).min(BAND);
        let (w,h)=bounds.raster();
        ensure!(w>0 && h>0 && w<=sw && h<=sh,"PNG 표시 크기를 확인하세요.");
        let (format,depth)=self.rows.output_color_type();
        ensure!(depth==png::BitDepth::Eight && format!=png::ColorType::Indexed,"PNG 색 형식 오류");
        let channels=format.samples();
        let mut target=vec![0;w as usize*h as usize*4];
        let mut bins=vec![[0u64;4];w as usize];
        let columns=(0..sw).map(|x|(x*w/sw) as usize).collect::<Vec<_>>();
        while self.next<top+sh {
            if self.next.is_multiple_of(32) && cancelled() {return Ok(None);}
            let y=self.next;
            let row=self.rows.next_row()?.context("PNG 행을 읽을 수 없습니다.")?;
            self.next+=1;
            if y<top {continue;}
            let y=y-top;
            let dest=y*h/sh;
            if channels==4 && w==sw && h==sh {
                let offset=dest as usize*w as usize*4;
                target[offset..offset+w as usize*4].copy_from_slice(row.data());
                continue;
            }
            for (&x,p) in columns.iter().zip(row.data().chunks_exact(channels)) {
                let (rgb,a)=match channels {
                    1=>([p[0];3],255),
                    2=>([p[0];3],p[1]),
                    3=>([p[0],p[1],p[2]],255),
                    _=>([p[0],p[1],p[2]],p[3]),
                };
                let a=u64::from(a);
                for (dst,value) in bins[x][..3].iter_mut().zip(rgb) {*dst+=u64::from(value)*a;}
                bins[x][3]+=a;
            }
            if (y+1)*h/sh==dest {continue;}
            let line=(dest as usize*w as usize)*4;
            let n=(y+1) as u64-(u64::from(dest)*u64::from(sh)).div_ceil(u64::from(h));
            for (x,sum) in bins.iter_mut().enumerate() {
                let offset=line+x*4;
                let m=(u64::from(x as u32+1)*u64::from(sw)).div_ceil(u64::from(w))
                    -(x as u64*u64::from(sw)).div_ceil(u64::from(w));
                let a=sum[3];
                for c in 0..3 {target[offset+c]=(sum[c]/a.max(1)) as u8;}
                target[offset+3]=(a/(n*m).max(1)) as u8;
                *sum=[0;4];
            }
        }
        if self.next==height {self.rows.finish()?;}
        Ok(Some(Raster::from_rgba(w,h,target)))
    }
}

impl Document {
    pub(super) fn read_band(&mut self,page:usize,top:u32,bounds:Size,stop:&dyn Fn()->bool)->Result<Option<Raster>> {
        ensure!(self.pages.get(page).is_some_and(|p|p.tiled),"나눠 읽을 수 없는 페이지입니다.");
        if stop() {return Ok(None);}
        let mut cursor=match self.scan.take() {
            Some(cursor) if cursor.page==page && cursor.next<=top=>cursor,
            _=>Scan::start(page,self.page_bytes(page)?)?,
        };
        let result=cursor.draw(top,bounds,stop)?;
        if cursor.next<cursor.rows.info().height {self.scan=Some(cursor);}
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn cropped_png_resumes_protects_alpha_and_restarts_after_a_reverse_jump()->Result<()> {
        let dir=tempfile::tempdir()?;
        let path=dir.path().join("tall.cbz");
        let mut zip=zip::ZipWriter::new(File::create(&path)?);
        let pixels=RgbaImage::from_fn(176,19_501,|x,y|image::Rgba([(y/BAND) as u8,40,x as u8,180]));
        let mut bytes=Cursor::new(vec![]);
        pixels.write_to(&mut bytes,ImageFormat::Png)?;
        zip.start_file("1.png",zip::write::SimpleFileOptions::default())?;
        zip.write_all(bytes.get_ref())?;
        zip.finish()?;
        let mut doc=Document::open(&path)?;
        assert_eq!(doc.measure(0)?,Some(Size{w:176.,h:19_501.}));
        assert!(doc.pages[0].tiled);
        let size=Size{w:87.,h:777.};
        let first=doc.read_band(0,0,size,&||false)?.unwrap();
        assert_eq!(doc.scan.as_ref().unwrap().next,BAND);
        assert!(doc.read_band(0,BAND,size,&||true)?.is_none());
        let next=doc.read_band(0,BAND,size,&||false)?.unwrap();
        assert_eq!(doc.scan.as_ref().unwrap().next,BAND*2);
        assert_ne!(first.pixels,next.pixels);
        let end=doc.read_band(0,BAND*9,Size{w:176.,h:1069.},&||false)?.unwrap();
        assert_eq!(end.height,1069);
        assert!(end.pixels.as_chunks::<4>().0.iter().all(|p|p[3]==180));
        assert!(doc.scan.is_none());
        assert_eq!(first.pixels,doc.read_band(0,0,size,&||false)?.unwrap().pixels);
        assert!(doc.read_band(0,12,size,&||false).is_err());
        Ok(())
    }
}

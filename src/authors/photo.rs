use crate::{Picture,art};
use anyhow::{Result,ensure};
use image::{DynamicImage,ImageDecoder,ImageFormat,ImageReader,RgbaImage,imageops};
use std::{fs::File,io::{Cursor,Read},path::Path,sync::Arc};

pub const MAX:u64=16*1024*1024;

pub fn bytes(path:&Path)->Result<Vec<u8>> {
    let info=path.symlink_metadata()?;
    ensure!(info.is_file() && info.len()<=MAX,"16 MB 이하의 사진 한 장을 선택하세요.");
    let mut data=Vec::new();
    File::open(path)?.take(MAX+1).read_to_end(&mut data)?;
    ensure!(data.len()<=MAX as usize,"16 MB 이하의 사진을 선택하세요.");
    Ok(data)
}

pub fn decode(bytes:&[u8],size:u32)->Result<RgbaImage> {
    ensure!(bytes.len()<=MAX as usize,"16 MB 이하의 사진을 선택하세요.");
    let mut reader=ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    ensure!(matches!(reader.format(), Some(ImageFormat::Jpeg|ImageFormat::Png|ImageFormat::WebP|ImageFormat::Gif|ImageFormat::Bmp)),
        "JPG, PNG, WebP, GIF 또는 BMP 파일을 선택하세요.");
    let mut limits=image::Limits::default();
    limits.max_image_width=Some(12000);
    limits.max_image_height=Some(12000);
    limits.max_alloc=Some(128<<20);
    reader.limits(limits);
    let mut decoder=reader.into_decoder()?;
    let (w,h)=decoder.dimensions();
    ensure!(w>0 && h>0 && u64::from(w)*u64::from(h)<=32_000_000,"사진의 가로·세로 크기를 확인하세요.");
    let orientation=decoder.orientation()?;
    let mut decoded=DynamicImage::from_decoder(decoder)?;
    decoded.apply_orientation(orientation);
    if w.max(h)>size {decoded=decoded.thumbnail(size,size);}
    Ok(decoded.into_rgba8())
}

pub fn thumbnail(data:&[u8])->Result<Picture> {
    Ok(art::texture(decode(data,240)?))
}

#[derive(Clone)]
pub struct Edit {
    pub raster: Arc<RgbaImage>,
    pub image: Picture,
    pub zoom:f32,
    pub position:[f32;2],
}

impl Edit {
    pub fn new(bytes:&[u8])->Result<Self> {
        let raster=decode(bytes,1500)?;
        Ok(Self {image:art::texture(raster.clone()),raster:Arc::new(raster),zoom:1.,position:[0.5;2]})
    }

    pub fn rotate(&mut self) {
        let image=imageops::rotate90(self.raster.as_ref());
        self.raster=Arc::new(image.clone());
        self.image=art::texture(image);
        self.position=[1.-self.position[1],self.position[0]];
    }

    pub fn bounds(&self)->[u32;3] {
        let (w,h)=self.raster.dimensions();
        let edge=((w.min(h) as f32/self.zoom.clamp(1.,4.)).round() as u32).max(1);
        let start=|dim:u32,i:usize| ((dim-edge) as f32*self.position[i].clamp(0.,1.)).round() as u32;
        [start(w,0),start(h,1),edge]
    }

    pub fn crop(&self)->Result<Vec<u8>> {
        let [x,y,edge]=self.bounds();
        let area=imageops::crop_imm(self.raster.as_ref(),x,y,edge,edge);
        let output=if edge>512 {imageops::thumbnail(&*area,512,512)} else {area.to_image()};
        let mut bytes=Cursor::new(Vec::new());
        output.write_to(&mut bytes,ImageFormat::Png)?;
        Ok(bytes.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_photo_input_crop_and_rotation_match_the_preview()->Result<()> {
        let image=RgbaImage::from_fn(120,80,|x,y|image::Rgba([x as u8,y as u8,7,255]));
        for format in [ImageFormat::Png,ImageFormat::Jpeg,ImageFormat::WebP,ImageFormat::Gif,ImageFormat::Bmp] {
            let mut data=Cursor::new(vec![]);
            DynamicImage::ImageRgba8(image.clone()).write_to(&mut data,format)?;
            let mut edit=Edit::new(data.get_ref())?;
            assert_eq!(edit.bounds(),[20,0,80]);
            edit.position=[1.,0.];
            edit.zoom=2.;
            assert_eq!(edit.bounds(),[80,0,40]);
            edit.rotate();
            assert_eq!(edit.bounds(),[40,80,40]);
            let result=decode(&edit.crop()?,512)?;
            assert_eq!(result.dimensions(),(40,40));
            if format==ImageFormat::Png {assert_eq!(result.get_pixel(0,0).0,[80,39,7,255]);}
        }
        let folder=tempfile::tempdir()?;
        let path=folder.path().join("bytes.png");
        let file=File::create(&path)?;
        file.set_len(MAX)?;
        assert_eq!(bytes(&path)?.len(),MAX as usize);
        file.set_len(MAX+1)?;
        assert!(bytes(&path).is_err());
        assert!(Edit::new(b"invalid").is_err());
        Ok(())
    }
}

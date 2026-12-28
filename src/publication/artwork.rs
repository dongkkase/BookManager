//! Validated cover drafts. Keep the source bytes on a private temporary
//! file. Several books can refer to a single draft without retaining a full
//! decoded bitmap for each copy. Drop the file with the last reference.
use crate::{art::{self,Picture},work::bitmap};
use anyhow::{Context,Result,ensure};
use image::{DynamicImage,ImageFormat,GenericImageView};
use sha2::{Sha256,Digest};
use std::{fs,io::{Read,Write,Cursor},path::Path,sync::Arc};

pub const LIMIT:u64=32<<20;
pub(crate) mod epub;
pub(crate) mod comic;

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Adjustment {
    pub page_offset:Option<usize>,
    pub previous_section:Option<usize>,
}

pub fn audio(path:&Path,dest:&Path,candidate:&Candidate)->Result<()> {
    let empty=super::info::Fields::new();
    super::sound::write(path,dest,&empty,&empty,Some(candidate))
}

pub fn embedded_audio(path:&Path)->Result<Vec<u8>> {super::sound::original(path, LIMIT)}
pub(crate) fn audio_thumbnail(path: &Path) -> Result<Vec<u8>> {super::sound::original(path, 12 << 20)}

#[derive(Clone)]
pub struct Candidate(Arc<Asset>);

struct Asset {
    path:tempfile::TempPath,
    entry:Option<String>,
    digest:[u8;32],
    size:u64,
    dims:(u32,u32),
    format:ImageFormat,
}

#[derive(Clone,Default)]
pub enum Change {
    #[default]
    Keep,
    Remove,
    Set(Candidate),
}

impl Change {
    pub fn changed(&self)->bool {!matches!(self,Self::Keep)}
}

pub fn read(path:&Path)->Result<Vec<u8>> {
    let before=fs::symlink_metadata(path).context("이미지를 열지 못했습니다.")?;
    ensure!(before.is_file() && before.len()<=LIMIT,"일반 이미지 파일을 32 MiB 이하로 선택하세요.");
    let mut data=Vec::with_capacity(before.len() as usize);
    fs::File::open(path)?.take(LIMIT+1).read_to_end(&mut data)?;
    ensure!(data.len() as u64==before.len(),"이미지 파일이 변경되었습니다.");
    Ok(data)
}

pub fn extension(format:ImageFormat)->&'static str {
    match format {
        ImageFormat::Jpeg=>"jpg",ImageFormat::Png=>"png",ImageFormat::WebP=>"webp",
        ImageFormat::Bmp=>"bmp",ImageFormat::Gif=>"gif",_=>"",
    }
}

pub fn encode(image:DynamicImage,format:ImageFormat,quality:u8)->Result<Vec<u8>> {
    let mut output=Vec::new();
    if format==ImageFormat::Jpeg {
        let mut rgb=image.into_rgba8();
        for pixel in rgb.pixels_mut() {
            let alpha=pixel[3] as u16;
            if alpha<255 {
                for i in 0..3 {pixel[i]=(255-((255-pixel[i] as u16)*alpha+127)/255) as u8;}
                pixel[3]=255;
            }
        }
        let image=DynamicImage::ImageRgba8(rgb).into_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output,quality).encode_image(&image)?;
    } else {
        ensure!(!extension(format).is_empty(),"저장할 이미지 형식을 확인하세요.");
        image.write_to(&mut Cursor::new(&mut output),format)?;
    }
    ensure!(output.len() as u64<=LIMIT,"표지 크기를 32 MiB 이하로 줄이세요.");
    Ok(output)
}

impl Candidate {
    pub fn new(bytes:&[u8])->Result<Self> { Self::create(bytes,None) }

    pub(crate) fn from_entry(bytes: &[u8], entry: &str) -> Result<Self> {
        Self::create(bytes, Some(entry.to_owned()))
    }

    pub(crate) fn entry(&self) -> Option<&str> { self.0.entry.as_deref() }

    fn create(bytes:&[u8],entry:Option<String>)->Result<Self> {
        ensure!(!bytes.is_empty() && bytes.len() as u64<=LIMIT,"표지 파일 크기는 최대 32 MiB입니다.");
        if leaf::comic::extended::recognized(bytes) || image::guess_format(bytes).ok() == Some(ImageFormat::Tiff) {
            let raster = bitmap::decode(bytes)?;
            return Self::create(&encode(raster, ImageFormat::Png, 100)?, entry);
        }
        let format=image::guess_format(bytes)?;
        let ext=extension(format);
        ensure!(!ext.is_empty(),"JPEG, PNG, WebP, GIF, BMP 이미지를 선택하세요.");
        let dims=bitmap::decode(bytes).context("손상되었거나 해상도가 너무 높은 이미지입니다.")?.dimensions();
        ensure!(dims.0>0 && dims.1>0,"이미지 크기를 확인하세요.");
        let mut temp=tempfile::Builder::new().prefix("bm-cover-").suffix(&format!(".{ext}")).tempfile()?;
        temp.write_all(bytes)?;
        temp.flush()?;
        Ok(Self(Arc::new(Asset{path:temp.into_temp_path(),entry,digest:Sha256::digest(bytes).into(),size:bytes.len() as u64,dims,format})))
    }

    pub fn local(path:&Path)->Result<Self> {Self::new(&read(path)?)}

    pub fn bytes(&self)->Result<Vec<u8>> {
        let bytes=read(&self.0.path)?;
        let hash:[u8;32]=Sha256::digest(&bytes).into();
        ensure!(hash==self.0.digest,"작업 중인 표지 이미지가 변경되었습니다. 다시 선택하세요.");
        Ok(bytes)
    }

    pub fn format(&self)->ImageFormat {self.0.format}
    pub fn matches(&self,other:&Self)->bool {self.0.digest==other.0.digest}
    pub fn size(&self)->u64 {self.0.size}
    pub fn dimensions(&self)->(u32,u32) {self.0.dims}

    pub fn render(&self,format:ImageFormat)->Result<Vec<u8>> {
        let data=self.bytes()?;
        if self.format()==format {return Ok(data);}
        let output=encode(bitmap::decode(&data)?,format,94)?;
        ensure!(bitmap::decode(&output)?.dimensions()==self.0.dims,"표지 변환 크기가 다릅니다.");
        Ok(output)
    }

    pub fn preview(&self)->Result<Picture> {
        let image=bitmap::decode(&self.bytes()?)?;
        let (width,height)=image.dimensions();
        Ok(art::texture(image.thumbnail(width.min(550),height.min(760)).into_rgba8()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_images_are_shared_checked_and_released_after_the_last_reference()->Result<()> {
        let original=DynamicImage::new_rgba8(39,56);
        let data=encode(original,ImageFormat::Png,95)?;
        let cover=Candidate::new(&data)?;
        let copy=cover.clone();
        let path=cover.0.path.to_path_buf();
        assert_eq!(cover.render(ImageFormat::Png)?,data);
        assert_eq!(image::guess_format(&cover.render(ImageFormat::Jpeg)?)?,ImageFormat::Jpeg);
        drop(cover);
        assert!(path.is_file());
        fs::write(&path,b"invalid")?;
        assert!(copy.bytes().is_err());
        drop(copy);
        assert!(!path.exists());
        assert!(Candidate::new(b"invalid").is_err());
        Ok(())
    }
}

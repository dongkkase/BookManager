use crate::{Picture,art};
use anyhow::{Result,ensure};
use image::{DynamicImage,ImageDecoder,ImageFormat,ImageReader,RgbaImage};
use std::{fs::File,io::{Cursor,Read},path::Path};

pub const MAX:u64=16*1024*1024;
pub const FILE_HINT: &str = "16MB 이하의 이미지 파일 하나를 선택해 주세요.";

pub fn bytes(path:&Path)->Result<Vec<u8>> {
    let info=path.symlink_metadata()?;
    ensure!(info.is_file() && (1..=MAX).contains(&info.len()), FILE_HINT);
    let mut data=Vec::new();
    File::open(path)?.take(MAX+1).read_to_end(&mut data)?;
    ensure!(data.len()<=MAX as usize,FILE_HINT);
    Ok(data)
}

pub fn decode(bytes:&[u8],size:u32)->Result<RgbaImage> {
    ensure!(bytes.len()<=MAX as usize,FILE_HINT);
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

// The square crop belongs only to the small avatar. Keep the rectangular
// photo for the profile detail and the next editing session.
pub fn normalized(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    decode(bytes, 512)?.write_to(&mut output, ImageFormat::Png)?;
    Ok(output.into_inner())
}

pub struct Edit {
    pub asset: crate::publication::artwork::Candidate,
    pub image: Picture,
    pub png: Vec<u8>,
    pub modified: bool,
    pub file_name: Option<String>,
}

impl Edit {
    pub fn from_file(path: &Path) -> Result<Self> {
        let mut photo = Self::new(&bytes(path)?)?;
        photo.file_name = path.file_name().map(|name| name.to_string_lossy().into_owned());
        Ok(photo)
    }

    pub fn new(bytes: &[u8]) -> Result<Self> {
        let png = normalized(bytes)?;
        let asset = crate::publication::artwork::Candidate::new(bytes)?;
        Self::preview(asset, png, false)
    }

    pub fn edited(asset: crate::publication::artwork::Candidate) -> Result<Self> {
        let png = normalized(&asset.bytes()?)?;
        Self::preview(asset, png, true)
    }

    fn preview(asset: crate::publication::artwork::Candidate, png: Vec<u8>, modified: bool) -> Result<Self> {
        let image = art::texture(decode(&png, 512)?);
        Ok(Self { asset, image, png, modified, file_name: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn author_photo_keeps_the_full_frame_and_fits_the_storage_limit() -> Result<()> {
        for (w, h, expected) in [(120, 80, (120, 80)), (800, 400, (512, 256)), (400, 800, (256, 512))] {
            let source = RgbaImage::from_fn(w, h, |x, y| image::Rgba([(255*x/w) as u8, (255*y/h) as u8, 7, 255]));
            let mut data = Cursor::new(Vec::new());
            source.write_to(&mut data, ImageFormat::Png)?;
            let draft = Edit::new(data.get_ref())?;
            assert_eq!(draft.asset.dimensions(), (w, h));
            let result = decode(&draft.png, 512)?;
            assert_eq!(result.dimensions(), expected);
            assert!(result.get_pixel(0, 0)[0] < 4);
            assert!(result.get_pixel(expected.0 - 1, expected.1 - 1)[1] > 250);
        }
        Ok(())
    }

    #[test]
    fn bounded_photo_input_supports_the_upload_formats() -> Result<()> {
        let image = RgbaImage::from_pixel(120, 80, image::Rgba([22, 94, 7, 255]));
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif, ImageFormat::Bmp] {
            let mut data = Cursor::new(vec![]);
            DynamicImage::ImageRgba8(image.clone()).write_to(&mut data, format)?;
            let edit = Edit::new(data.get_ref())?;
            assert_eq!(decode(&edit.png, 512)?.dimensions(), (120, 80));
        }
        let folder=tempfile::tempdir()?;
        let path=folder.path().join("bytes.png");
        let file=File::create(&path)?;
        assert_eq!(bytes(&path).unwrap_err().to_string(), FILE_HINT);
        file.set_len(MAX)?;
        assert_eq!(bytes(&path)?.len(),MAX as usize);
        file.set_len(MAX+1)?;
        assert_eq!(bytes(&path).unwrap_err().to_string(), FILE_HINT);
        image.save(&path)?;
        let photo = Edit::from_file(&path)?;
        assert_eq!(photo.file_name.as_deref(), Some("bytes.png"));
        assert!(Edit::new(b"invalid").is_err());
        Ok(())
    }
}

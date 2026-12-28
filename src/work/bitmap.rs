//! Only replace a page with an image we can decode, of matching dimensions.
//! Avoid rasterizing a JPEG when all we need to remove is a metadata segment.
use anyhow::{Result,ensure,Context};
use image::{
    DynamicImage,ImageEncoder,ImageDecoder,ImageFormat,ImageReader,
    codecs::{jpeg::JpegEncoder,png::{CompressionType,FilterType,PngEncoder},webp::WebPEncoder},
};
use std::io::Cursor;

pub const MAX_BYTES:u64=96<<20;

#[derive(Clone,Copy,Default)]
pub struct Policy {
    pub webp:bool,
    pub optimize:bool,
    pub strip:bool,
    pub quality:u8,
}

impl Policy {
    pub fn enabled(self)->bool {self.webp || self.optimize || self.strip}
}

fn jpeg(data:&[u8])->Result<Vec<u8>> {
    let mut out=data[..2].to_vec();
    let mut at=2;
    loop {
        let start=at;
        ensure!(data.get(at)==Some(&255),"JPEG 헤더를 확인하세요.");
        while data.get(at)==Some(&255) {at+=1;}
        let code=*data.get(at).context("잘린 JPEG입니다.")?;
        at+=1;
        if matches!(code,0xda|0xd9) {out.extend_from_slice(&data[start..]);break;}
        if matches!(code,0x01|0xd0..=0xd8) {out.extend_from_slice(&data[start..at]);continue;}
        let len=u16::from_be_bytes(data.get(at..at+2).context("잘린 JPEG 헤더")?.try_into()?) as usize;
        ensure!(len>=2 && at+len<=data.len(),"JPEG 구간 길이를 확인하세요.");
        at+=len;
        if !matches!(code,0xe1..=0xed|0xef|0xfe) {out.extend_from_slice(&data[start..at]);}
    }
    Ok(out)
}

fn chunks(data:&[u8],png:bool)->Result<(Vec<u8>,bool)> {
    let mut at=if png {8} else {12};
    let mut out=data.get(..at).context("잘린 이미지 헤더")?.to_vec();
    let mut animated=false;
    while at<data.len() {
        let head=data.get(at..at+8).context("이미지 헤더 손상")?;
        let (kind,end,remove)=if png {
            let n=u32::from_be_bytes(head[..4].try_into()?) as usize;
            let kind=&head[4..];
            animated|=kind==b"acTL";
            (kind,at+12+n,matches!(kind,b"eXIf"|b"iCCP"|b"iTXt"|b"tEXt"|b"zTXt"))
        } else {
            let n=u32::from_le_bytes(head[4..].try_into()?) as usize;
            let kind=&head[..4];
            animated|=kind==b"ANIM" || kind==b"ANMF";
            (kind,at+8+n+(n&1),matches!(kind,b"EXIF"|b"ICCP"|b"XMP "))
        };
        ensure!(end<=data.len(),"이미지 데이터가 잘렸습니다.");
        if !remove {
            let start=out.len();
            out.extend_from_slice(&data[at..end]);
            if !png && kind==b"VP8X" && end>at+8 {out[start+8]&=!0x2c;}
        }
        at=end;
    }
    if !png {
        let len=u32::try_from(out.len()-8)?;
        out[4..8].copy_from_slice(&len.to_le_bytes());
    }
    Ok((out,animated))
}

pub fn decode(bytes:&[u8])->Result<DynamicImage> {
    if leaf::comic::extended::recognized(bytes) {
        return leaf::comic::extended::decode(bytes, 20_000, 24_000, 40 << 20);
    }
    let mut reader=ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits=image::Limits::default();
    limits.max_alloc=Some(224<<20);
    limits.max_image_width=Some(20_000);
    limits.max_image_height=Some(24_000);
    reader.limits(limits);
    let decoder=reader.into_decoder()?;
    ensure!(decoder.total_bytes()<=160<<20,"이미지의 해상도가 너무 높습니다.");
    Ok(DynamicImage::from_decoder(decoder)?)
}

// Only an explicit archive conversion below quality 100 enables VP8 loss.
// Existing WebP pages and the separate EPUB optimizer keep the lossless path.
fn lossy_webp(img:DynamicImage,quality:u8,metadata:Option<&[u8]>)->Result<Vec<u8>> {
    let (w,h)=(img.width(),img.height());
    ensure!(w<=16383 && h<=16383,"WebP 변환 크기 한도를 넘었습니다.");
    let mut encoder=webp_lossy::Encoder::new(webp_lossy::Config::new(f32::from(quality)));
    if let Some(bytes)=metadata {
        let mut decoder=ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
        if let Some(exif)=decoder.exif_metadata()? {encoder.set_exif(exif);}
        if let Some(profile)=decoder.icc_profile()? {encoder.set_icc_profile(profile);}
        if let Some(xmp)=decoder.xmp_metadata()? {encoder.set_xmp(xmp);}
    }
    let data=if img.color().has_alpha() {
        encoder.encode_rgba(w,h,img.into_rgba8().as_raw())?
    } else {
        encoder.encode_rgb(w,h,img.into_rgb8().as_raw())?
    };
    Ok(data)
}

pub(crate) fn encode(img:DynamicImage,format:ImageFormat,quality:u8,metadata:Option<&[u8]>)->Result<Vec<u8>> {
    fn keep<E:ImageEncoder>(mut encoder:E,original:Option<&[u8]>)->Result<E> {
        if let Some(bytes)=original {
            let mut decoder=ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
            if let Some(exif)=decoder.exif_metadata()? {encoder.set_exif_metadata(exif)?;}
            if let Some(profile)=decoder.icc_profile()? {encoder.set_icc_profile(profile)?;}
        }
        Ok(encoder)
    }
    let mut out=Vec::new();
    let (w,h)=(img.width(),img.height());
    match format {
        ImageFormat::Jpeg=>keep(JpegEncoder::new_with_quality(&mut out,quality),metadata)?.encode_image(&img)?,
        ImageFormat::Png=>keep(PngEncoder::new_with_quality(&mut out,CompressionType::Best,FilterType::Adaptive),metadata)?
            .write_image(img.as_bytes(),w,h,img.color().into())?,
        ImageFormat::WebP=>{
            let image=img.into_rgba8();
            keep(WebPEncoder::new_lossless(&mut out),metadata)?.write_image(&image,w,h,image::ExtendedColorType::Rgba8)?;
        }
        _=>anyhow::bail!("이미지 출력 형식을 확인하세요."),
    }
    Ok(out)
}

pub fn has_tags(data:&[u8])->Result<bool> {
    match image::guess_format(data)? {
        ImageFormat::Jpeg=>Ok(jpeg(data)?.len()!=data.len()),
        ImageFormat::Png=>Ok(chunks(data,true)?.0.len()!=data.len()),
        ImageFormat::WebP=>Ok(chunks(data,false)?.0.len()!=data.len()),
        _=>Ok(false),
    }
}

pub fn edit(original:&[u8],mode:Policy)->Result<Option<(Vec<u8>,bool)>> {
    if !mode.enabled() {return Ok(None);}
    ensure!(original.len() as u64<=MAX_BYTES,"이미지 크기 한도를 넘었습니다.");
    let Ok(format)=image::guess_format(original) else {return Ok(None);};
    let (stripped,animated)=match format {
        ImageFormat::Jpeg if mode.strip=>(jpeg(original)?,false),
        ImageFormat::Jpeg|ImageFormat::Bmp=>(Vec::new(),false),
        ImageFormat::Png|ImageFormat::WebP=>chunks(original,format==ImageFormat::Png)?,
        _=>return Ok(None),
    };
    let best=if mode.strip && !stripped.is_empty() && stripped!=original {Some((stripped,false))} else {None};
    let convert=mode.webp && format!=ImageFormat::WebP;
    let recompress=mode.optimize && (matches!(format,ImageFormat::Png|ImageFormat::WebP)
        || format==ImageFormat::Jpeg && mode.quality<100);
    if best.is_none() && (animated || !convert && !recompress) {return Ok(None);}
    let image=decode(original)?;
    let dimensions=(image.width(),image.height());
    let larger_depth=image.color().bits_per_pixel()>image.color().channel_count() as u16*8;
    if !animated && (convert || recompress) && !larger_depth {
        let target=if convert {ImageFormat::WebP} else {format};
        let metadata=(!mode.strip).then_some(original);
        let encoded=if convert && (1..100).contains(&mode.quality) {
            lossy_webp(image,mode.quality,metadata)
        } else {encode(image,target,mode.quality.clamp(1,100),metadata)};
        if let Ok(bytes)=encoded && bytes.len()<best.as_ref().map_or(original.len(),|v|v.0.len())
            && image::guess_format(&bytes).ok()==Some(target)
            && let Ok(verified)=decode(&bytes)
            && dimensions==(verified.width(),verified.height()) {
            return Ok(Some((bytes,convert)));
        }
    } else {drop(image);}
    if let Some((out,converted))=&best {
        let expected=if *converted {ImageFormat::WebP} else {format};
        ensure!(image::guess_format(out)?==expected,"변환된 형식이 올바르지 않습니다.");
        let verified=decode(out)?;
        ensure!(dimensions==(verified.width(),verified.height()),"이미지의 크기가 바뀌었습니다.");
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_preserves_jpeg_scan_webp_pixel_data_and_non_metadata_segments()->Result<()> {
        let mut jpg=Vec::new();
        let mut encoder=JpegEncoder::new(&mut jpg);
        encoder.set_exif_metadata(b"example".to_vec())?;
        encoder.encode_image(&DynamicImage::new_rgb8(32,32))?;
        let policy=Policy{strip:true,..Default::default()};
        let (without,_)=edit(&jpg,policy)?.unwrap();
        assert!(without.len()<jpg.len() && without.ends_with(&jpg[jpg.len()-20..]));
        assert!(edit(&without,policy)?.is_none());
        let mut webp=vec![];
        let mut encoder=WebPEncoder::new_lossless(&mut webp);
        encoder.set_exif_metadata(b"example".to_vec())?;
        encoder.write_image(&[0;16],2,2,image::ExtendedColorType::Rgba8)?;
        let (result,_)=edit(&webp,policy)?.unwrap();
        assert_eq!(decode(&webp)?,decode(&result)?);
        assert_eq!(result.len()-8,u32::from_le_bytes(result[4..8].try_into()?) as usize);
        assert!(edit(&webp[..webp.len()-3],policy).is_err());
        Ok(())
    }

    #[test]
    fn webp_quality_preserves_alpha_and_tags_unless_removed()->Result<()> {
        let image=image::RgbaImage::from_fn(157,113,|x,y|image::Rgba([
            (x*4+y*11) as u8,(y*2+23) as u8,(x*15+y*7) as u8,(x+y*3) as u8]));
        let mut png=vec![];
        let mut encoder=PngEncoder::new_with_quality(&mut png,CompressionType::Fast,FilterType::NoFilter);
        encoder.set_exif_metadata(b"test metadata".to_vec())?;
        encoder.write_image(image.as_raw(),157,113,image::ExtendedColorType::Rgba8)?;
        let convert=|quality,strip|edit(&png,Policy{webp:true,quality,strip,..Default::default()});
        let (low,true)=convert(20,false)?.context("low quality")? else {panic!()};
        let (high,true)=convert(94,true)?.context("high quality")? else {panic!()};
        for output in [&low,&high] {
            assert!(output.len()<png.len() && output.windows(4).any(|v|v==b"VP8 "));
            let result=decode(output)?.into_rgba8();
            assert_eq!(image.dimensions(),result.dimensions());
            assert!(image.pixels().zip(result.pixels()).all(|(a,b)|a[3]==b[3]));
        }
        assert!(low.len()<high.len());
        assert!(has_tags(&low)? && !has_tags(&high)?);
        let (full,true)=convert(100,false)?.context("lossless")? else {panic!()};
        assert!(full.windows(4).any(|v|v==b"VP8L"));
        let full=decode(&full)?.into_rgba8();
        assert!(image.pixels().zip(full.pixels()).all(|(a,b)|a==b || a[3]==0 && b[3]==0));
        assert!(edit(&low,Policy{webp:true,quality:25,..Default::default()})?.is_none());
        Ok(())
    }

    #[test]
    fn larger_and_oversized_webp_candidates_leave_the_original()->Result<()> {
        let policy=Policy{webp:true,quality:82,..Default::default()};
        let mut bytes=Cursor::new(vec![]);
        DynamicImage::new_rgb8(16_384,1).write_to(&mut bytes,ImageFormat::Bmp)?;
        assert!(edit(bytes.get_ref(),policy)?.is_none());
        let mut small=Cursor::new(vec![]);
        let pixel=DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1,1,image::Rgb([216,13,149])));
        pixel.write_to(&mut small,ImageFormat::Bmp)?;
        let data=lossy_webp(pixel,policy.quality,None)?;
        assert!(data.len()>=small.get_ref().len());
        assert!(edit(small.get_ref(),policy)?.is_none());
        Ok(())
    }

    #[test]
    fn webp_only_when_decodable_and_smaller()->Result<()> {
        let mut out=Cursor::new(Vec::new());
        DynamicImage::new_rgb8(128,128).write_to(&mut out,ImageFormat::Bmp)?;
        let (data,changed)=edit(out.get_ref(),Policy{webp:true,..Default::default()})?.unwrap();
        assert!(changed && data.len()<out.get_ref().len());
        assert_eq!(image::guess_format(&data)?,ImageFormat::WebP);
        Ok(())
    }
}

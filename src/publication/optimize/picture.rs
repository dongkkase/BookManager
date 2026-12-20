use super::*;
use image::{GenericImageView,ImageFormat,imageops::FilterType};
use crate::work::bitmap;

const BAD:&str="이미지 형식을 확인할 수 없습니다.";

fn jpeg(data:&[u8])->Result<(u32,u32)> {
    ensure!(data.starts_with(&[255,216]),BAD);
    let mut at=2;
    let mut size=None;
    while at<data.len() {
        ensure!(data[at]==255,BAD);
        while data.get(at)==Some(&255) {at+=1;}
        let marker=*data.get(at).context(BAD)?;
        at+=1;
        if marker==0xda {return size.context(BAD);}
        ensure!(at+2<=data.len(),BAD);
        let n=u16::from_be_bytes([data[at],data[at+1]]) as usize;
        ensure!(n>=2 && n<=data.len()-at,BAD);
        let bytes=&data[at+2..at+n];
        ensure!(marker!=0xe2 || !bytes.starts_with(b"MPF\0"),"다중 이미지 JPEG입니다.");
        if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
            ensure!(bytes.len()>=6 && size.is_none(),BAD);
            ensure!(matches!(marker,0xc0..=0xc2) && bytes[0]==8 && matches!(bytes[5],1|3),
                "지원하지 않는 비트 깊이 또는 색상 구성입니다.");
            size=Some((u16::from_be_bytes([bytes[3],bytes[4]]) as u32,u16::from_be_bytes([bytes[1],bytes[2]]) as u32));
        }
        at+=n;
    }
    bail!(BAD)
}

fn png(data:&[u8])->Result<(u32,u32)> {
    ensure!(data.len()>=33 && data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),BAD);
    ensure!(data[24]<=8,"8비트를 초과하는 PNG입니다.");
    let read=|i:usize|u32::from_be_bytes(data[i..i+4].try_into().unwrap());
    let mut at=8;
    let mut pixels=false;
    while at+12<=data.len() {
        let kind=&data[at+4..at+8];
        let end=at+12+read(at) as usize;
        ensure!(end<=data.len(),BAD);
        ensure!(kind!=b"acTL","애니메이션 PNG입니다.");
        if kind==b"IDAT" {pixels=true;}
        if kind==b"IEND" {
            ensure!(pixels && end==data.len(),BAD);
            return Ok((read(16),read(20)));
        }
        at=end;
    }
    bail!(BAD)
}

pub(super) fn dimensions(data:&[u8],media:&str)->Result<(u32,u32)> {
    let (w,h)=match media {"image/jpeg"=>jpeg(data)?,"image/png"=>png(data)?,_=>bail!(BAD)};
    ensure!(w>0 && h>0 && w<=16384 && h<=16384 && u64::from(w)*u64::from(h)<=32<<20,"이미지 해상도가 너무 큽니다.");
    Ok((w,h))
}

pub(super) fn transform(data:&[u8],media:&str,options:Action)->Result<Vec<u8>> {
    let (w,h)=dimensions(data,media)?;
    let mut image=bitmap::decode(data)?;
    ensure!(image.dimensions()==(w,h),BAD);
    let max=w.max(h);
    let n=options.dimension;
    if n!=0 && n<max {
        let scaled=|v:u32|((v*n+max/2)/max).max(1);
        image=image.resize_exact(scaled(w),scaled(h),FilterType::Lanczos3);
    }
    let format=if media=="image/png" {ImageFormat::Png} else {ImageFormat::Jpeg};
    let dims=image.dimensions();
    let alpha=image.color().has_alpha();
    let output=bitmap::encode(image,format,options.quality,Some(data))?;
    ensure!(output.len() as u64<=ASSET && dimensions(&output,media)?==dims,BAD);
    let verify=bitmap::decode(&output)?;
    ensure!(verify.dimensions()==dims && (!alpha || verify.color().has_alpha()),"변환 후 투명도와 해상도를 확인하세요.");
    Ok(output)
}

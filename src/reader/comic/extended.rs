//! Still-image codecs supplied by the OS. Never send arbitrary archive
//! members to system format detection. Check dimensions before copying pixels.
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, RgbaImage};

#[path = "ycbcr.rs"]
mod ycbcr;

pub fn recognized(data: &[u8]) -> bool {
    (data.starts_with(b"II*\0") || data.starts_with(b"MM\0*")) && ycbcr::recognized(data)
        || data.starts_with(b"\xff\x0a") || data.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n")
        || data.get(4..8) == Some(b"ftyp") && matches!(data.get(8..12),
            Some(b"avif" | b"avis" | b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"))
}

#[derive(Clone, Copy)]
struct Bounds(u32, u32, u64);

impl Bounds {
    fn validate(self, width: u32, height: u32) -> Result<usize> {
        let pixels = u64::from(width) * u64::from(height);
        ensure!(pixels != 0 && width <= self.0 && height <= self.1 && pixels <= self.2.min(super::PIXEL_LIMIT),
            "이미지 크기가 한도를 넘었습니다.");
        Ok(pixels as usize * 4)
    }
}

pub(super) fn dimensions(data: &[u8]) -> Result<(u32, u32)> {
    let (width, height, _) = read(data, Bounds(65_536, 200_000, super::PIXEL_LIMIT), false)?;
    Ok((width, height))
}

fn read(data: &[u8], bounds: Bounds, render: bool) -> Result<(u32, u32, Vec<u8>)> {
    if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        return ycbcr::read(data, bounds, render);
    }
    system(data, bounds, render)
}

pub fn decode(data: &[u8], width: u32, height: u32, pixels: u64) -> Result<DynamicImage> {
    ensure!(recognized(data), "지원하지 않는 이미지입니다.");
    let (w, h, rgba) = read(data, Bounds(width, height, pixels), true)?;
    Ok(DynamicImage::ImageRgba8(RgbaImage::from_raw(w, h, rgba).context("이미지 크기를 확인하세요.")?))
}

#[cfg(target_os = "macos")]
fn system(data: &[u8], bounds: Bounds, render: bool) -> Result<(u32, u32, Vec<u8>)> {
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    use std::{ffi::c_void, ptr};

    type Ref = *const c_void;
    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        fn CFDataCreate(allocator: Ref, bytes: *const u8, length: isize) -> Ref;
        fn CFRelease(value: Ref);
        fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
        fn CGImageSourceCreateImageAtIndex(src: Ref, index: usize, options: Ref) -> Ref;
        fn CGImageGetWidth(image: Ref) -> usize;
        fn CGImageGetHeight(image: Ref) -> usize;
        fn CGImageGetAlphaInfo(image: Ref) -> u32;
        fn CGColorSpaceCreateDeviceRGB() -> Ref;
        fn CGBitmapContextCreate(base: *mut u8, w: usize, h: usize, bits: usize, stride: usize, space: Ref, flags: u32) -> Ref;
        fn CGContextDrawImage(ctx: Ref, rect: CGRect, image: Ref);
    }

    struct Owned(Ref);
    impl Drop for Owned {
        fn drop(&mut self) {
            // Every reference below was returned at +1 by a Create function.
            unsafe { CFRelease(self.0) }
        }
    }
    fn owned(value: Ref) -> Result<Owned> {
        ensure!(!value.is_null(), "시스템에서 이미지를 열 수 없습니다. 파일과 이미지 코덱을 확인하세요.");
        Ok(Owned(value))
    }

    // CFDataCreate copies the input. The bitmap context is dropped before its
    // backing vector can move, and all dependent objects outlive the draw.
    unsafe {
        let bytes = owned(CFDataCreate(ptr::null(), data.as_ptr(), data.len() as isize))?;
        let source = owned(CGImageSourceCreateWithData(bytes.0, ptr::null()))?;
        let image = owned(CGImageSourceCreateImageAtIndex(source.0, 0, ptr::null()))?;
        let (w, h) = (CGImageGetWidth(image.0), CGImageGetHeight(image.0));
        let (width, height) = (u32::try_from(w)?, u32::try_from(h)?);
        let len = bounds.validate(width, height)?;
        if !render { return Ok((width, height, Vec::new())); }
        let mut rgba = vec![0; len];
        let space = owned(CGColorSpaceCreateDeviceRGB())?;
        // kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big
        let ctx = owned(CGBitmapContextCreate(rgba.as_mut_ptr(), w, h, 8, w * 4, space.0, 1 | (4 << 12)))?;
        let rect = CGRect::new(&CGPoint::new(0., 0.), &CGSize::new(w as f64, h as f64));
        CGContextDrawImage(ctx.0, rect, image.0);
        drop(ctx);
        // ImageIO may defer decoding until draw time. An opaque frame cannot
        // legitimately leave the entire transparent destination untouched.
        if matches!(CGImageGetAlphaInfo(image.0), 0 | 5 | 6) {
            ensure!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0), "시스템에서 이미지 데이터를 읽지 못했습니다.");
        }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let a = u16::from(pixel[3]);
            if a > 0 && a < 255 {
                for c in &mut pixel[..3] { *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8; }
            }
        }
        Ok((width, height, rgba))
    }
}

#[cfg(windows)]
fn system(data: &[u8], bounds: Bounds, render: bool) -> Result<(u32, u32, Vec<u8>)> {
    use windows::Win32::{Foundation::RPC_E_CHANGED_MODE, Graphics::Imaging::*, System::Com::*};
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) { unsafe { CoUninitialize() } }
    }

    // A UI thread may already be STA. Only balance our own successful COM
    // initialization. The input slice stays alive until WIC releases its stream.
    ensure!(data.len() <= u32::MAX as usize, "이미지 파일이 너무 큽니다.");
    unsafe {
        let status = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _apartment = if status == RPC_E_CHANGED_MODE { None } else { status.ok()?; Some(Apartment) };
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(data)?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .context("Windows에서 이미지를 열 수 없습니다. 파일과 이미지 코덱 설치 여부를 확인하세요.")?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let len = bounds.validate(w, h)?;
        if !render { return Ok((w, h, Vec::new())); }
        let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame)?;
        let mut rgba = vec![0; len];
        source.CopyPixels(std::ptr::null(), w * 4, &mut rgba)?;
        Ok((w, h, rgba))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system(_: &[u8], _: Bounds, _: bool) -> Result<(u32, u32, Vec<u8>)> {
    anyhow::bail!("현재 운영체제에서 지원하지 않는 이미지입니다.")
}

//! Subsampled TIFF pages from scanners. The image crate handles RGB/gray
//! TIFF but does not accept YCbCr. Decode one strip at a time, including
//! edge padding, without turning a second frame into another book page.
use super::*;
use std::{borrow::Cow, io::Cursor};
use tiff::{ColorType, decoder::{Decoder, ifd::Value}, tags::Tag};

type Reader<'a> = Decoder<Cursor<&'a [u8]>>;
const INVALID: &str = "TIFF 이미지의 색상 또는 압축 정보를 확인하세요.";

pub(super) fn recognized(data: &[u8]) -> bool {
    matches!(Decoder::new(Cursor::new(data)).and_then(|mut d| d.colortype()), Ok(ColorType::YCbCr(_)))
}

fn values<const N: usize>(reader: &mut Reader<'_>, tag: u16, mut defaults: [f32; N]) -> Result<[f32; N]> {
    if let Some(value) = reader.find_tag(Tag::Unknown(tag))? {
        let Value::List(list) = value else { anyhow::bail!(INVALID); };
        ensure!(list.len() == N, INVALID);
        for (out, element) in defaults.iter_mut().zip(list) {
            let Value::Rational(num, den) = element else { anyhow::bail!(INVALID); };
            ensure!(den > 0, INVALID);
            *out = num as f32 / den as f32;
        }
    }
    Ok(defaults)
}

fn unpack(mut input: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    while let Some((&control, rest)) = input.split_first() {
        input = rest;
        match control {
            128 => continue,
            0..=127 => {
                let n = control as usize + 1;
                ensure!(out.len() + n <= expected && input.len() >= n, INVALID);
                out.extend_from_slice(&input[..n]);
                input = &input[n..];
            }
            _ => {
                let n = 257 - control as usize;
                ensure!(out.len() + n <= expected && !input.is_empty(), INVALID);
                out.resize(out.len() + n, input[0]);
                input = &input[1..];
            }
        }
    }
    ensure!(out.len() == expected, INVALID);
    Ok(out)
}

pub(super) fn read(data: &[u8], bounds: Bounds, render: bool) -> Result<(u32, u32, Vec<u8>)> {
    let mut reader = Decoder::new(Cursor::new(data))?;
    let (width, height) = reader.dimensions()?;
    let len = bounds.validate(width, height)?;
    let orientation = reader.find_tag_unsigned::<u8>(Tag::Orientation)?.unwrap_or(1);
    let (w, h) = if (5..=8).contains(&orientation) { (height, width) } else { (width, height) };
    bounds.validate(w, h)?;
    let compression = reader.find_tag_unsigned::<u16>(Tag::Compression)?.unwrap_or(1);
    if !matches!(reader.colortype()?, ColorType::YCbCr(8)) || !matches!(compression, 1 | 32773)
        || reader.find_tag_unsigned::<u16>(Tag::PlanarConfiguration)?.unwrap_or(1) != 1
        || reader.find_tag_unsigned::<u16>(Tag::Predictor)?.unwrap_or(1) != 1
        || reader.find_tag(Tag::TileOffsets)?.is_some() {
        return super::system(data, bounds, render);
    }
    if !render { return Ok((w, h, Vec::new())); }
    let sampling = reader.find_tag_unsigned_vec::<u16>(Tag::ChromaSubsampling)?.unwrap_or_else(|| vec![2, 2]);
    let &[sx, sy] = sampling.as_slice() else { anyhow::bail!(INVALID); };
    ensure!(matches!(sx, 1 | 2 | 4) && matches!(sy, 1 | 2 | 4), INVALID);
    let (sx, sy) = (sx as usize, sy as usize);
    let (width, height) = (width as usize, height as usize);
    let rows = reader.find_tag_unsigned::<u32>(Tag::RowsPerStrip)?.unwrap_or(u32::MAX) as usize;
    ensure!(rows > 0 && (rows >= height || rows.is_multiple_of(sy)), INVALID);
    let offsets = reader.get_tag_u64_vec(Tag::StripOffsets)?;
    let counts = reader.get_tag_u64_vec(Tag::StripByteCounts)?;
    ensure!(offsets.len() == height.div_ceil(rows) && offsets.len() == counts.len(), INVALID);
    let compressed = counts.iter().try_fold(0u64, |total, &n| total.checked_add(n)).context(INVALID)?;
    ensure!(compressed <= data.len() as u64, INVALID);
    let [kr, kg, kb] = values(&mut reader, 529, [0.299, 0.587, 0.114])?;
    let [y0, y1, cb0, cb1, cr0, cr1] = values(&mut reader, 532, [0., 255., 128., 255., 128., 255.])?;
    ensure!(kg > 0. && (kr + kg + kb - 1.).abs() < 0.01 && y1 > y0 && cb1 > cb0 && cr1 > cr0, INVALID);
    let mut rgba = vec![0; len];
    let block = sx * sy;
    let across = width.div_ceil(sx);
    for (i, (offset, count)) in offsets.into_iter().zip(counts).enumerate() {
        let end = offset.checked_add(count).context(INVALID)?;
        let raw = data.get(usize::try_from(offset)?..usize::try_from(end)?).context(INVALID)?;
        let lines = rows.min(height - i * rows);
        let bytes = lines.div_ceil(sy) * across * (block + 2);
        ensure!(bytes <= 160 << 20, "TIFF 이미지 조각이 너무 큽니다.");
        let strip = if compression == 1 { Cow::Borrowed(raw) } else { Cow::Owned(unpack(raw, bytes)?) };
        ensure!(strip.len() == bytes, INVALID);
        for (j, samples) in strip.chunks_exact(block + 2).enumerate() {
            let cb = (samples[block] as f32 - cb0) * 127. / (cb1 - cb0);
            let cr = (samples[block + 1] as f32 - cr0) * 127. / (cr1 - cr0);
            let dr = (2. - 2. * kr) * cr;
            let db = (2. - 2. * kb) * cb;
            let dg = -(kr * dr + kb * db) / kg;
            for (k, &luma) in samples[..block].iter().enumerate() {
                let x = (j % across) * sx + k % sx;
                let y = (j / across) * sy + k / sx;
                if x >= width || y >= lines { continue; }
                let at = ((i * rows + y) * width + x) * 4;
                let value = (luma as f32 - y0) * 255. / (y1 - y0);
                let component = |delta: f32| (value + delta).round() as u8;
                rgba[at..at + 4].copy_from_slice(&[component(dr), component(dg), component(db), 255]);
            }
        }
    }
    if let Some(transform) = image::metadata::Orientation::from_exif(orientation).filter(|_| orientation != 1) {
        let mut img = DynamicImage::ImageRgba8(RgbaImage::from_raw(width as u32, height as u32, rgba).context(INVALID)?);
        img.apply_orientation(transform);
        rgba = img.into_rgba8().into_raw();
    }
    Ok((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(compression: u32, strip: &[u8]) -> Vec<u8> {
        // A 2x1 scan with 2x2 subsampling and a padded bottom row.
        let tags = [
            (256u16, 4u16, 1u32, 2u32), (257, 4, 1, 1), (258, 3, 3, 146),
            (259, 3, 1, compression), (262, 3, 1, 6), (273, 4, 1, 152),
            (277, 3, 1, 3), (278, 4, 1, 2), (279, 4, 1, strip.len() as u32),
            (284, 3, 1, 1), (530, 3, 2, 2 + (2 << 16)),
        ];
        let mut data = b"II*\0\x08\0\0\0".to_vec();
        data.extend_from_slice(&(tags.len() as u16).to_le_bytes());
        for (key, ty, n, value) in tags {
            data.extend_from_slice(&key.to_le_bytes());
            data.extend_from_slice(&ty.to_le_bytes());
            data.extend_from_slice(&n.to_le_bytes());
            data.extend_from_slice(&value.to_le_bytes());
        }
        data.extend_from_slice(&[0, 0, 0, 0, 8, 0, 8, 0, 8, 0]);
        data.extend_from_slice(strip);
        data
    }

    #[test]
    fn subsampled_tiff_strips_respect_padding_limits_and_packbits_runs() -> Result<()> {
        for image in [scan(1, &[0, 255, 32, 32, 128, 128]), scan(32773, &[1, 0, 255, 255, 32, 255, 128])] {
            assert!(recognized(&image));
            let (w, h, rgba) = read(&image, Bounds(2, 1, 2), true)?;
            assert_eq!((w, h), (2, 1));
            assert_eq!(rgba, [0, 0, 0, 255, 255, 255, 255, 255]);
            assert!(read(&image, Bounds(2, 1, 1), true).is_err());
            assert!(read(&image[..image.len()-1], Bounds(2, 1, 2), true).is_err());
        }
        assert!(unpack(&[252, 0], 4).is_err());
        assert!(unpack(&[3, 0, 0], 4).is_err());
        Ok(())
    }
}

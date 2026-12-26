//! Convert bounded WOFF and WOFF2 files into SFNT for shaping and painting.
use flate2::read::ZlibDecoder;
use std::io::Read;

fn u32_at(input: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(input.get(offset..offset+4)?.try_into().ok()?) as usize)
}

// The SFNT directory and the Brotli payload have independent declared
// sizes. Bound both before decoding and verify the actual bytes afterwards.
fn unpack_v2(input:&[u8],limit:usize)->Option<Vec<u8>> {
    if input.len()<48 || input.len()>limit || u32_at(input,8)?!=input.len() {return None;}
    let count=u16::from_be_bytes(input[12..14].try_into().ok()?) as usize;
    let size=u32_at(input,16)?;
    let stream=u32_at(input,20)?;
    if !(1..=4095).contains(&count) || !(12+16*count..=limit).contains(&size)
        || stream==0 || stream>input.len()-48 || &input[4..8]==b"ttcf" {return None;}
    let font=wuff::decompress_woff2_with_custom_brotli(input,&mut |compressed,expected|{
        if expected==0 || expected>limit {return Err("WOFF2 table size".into());}
        let mut data=Vec::with_capacity(expected.min(1024*1024));
        brotli_decompressor::Decompressor::new(compressed,8192).take(expected as u64+1).read_to_end(&mut data)?;
        if data.len()!=expected {return Err("WOFF2 stream size".into());}
        Ok(data)
    }).ok()?;
    if font.len()>limit {return None;}
    ttf_parser::Face::parse(&font,0).ok()?;
    Some(font)
}

pub fn unpack(input: &[u8], limit: usize) -> Option<Vec<u8>> {
    if input.starts_with(b"wOF2") {return unpack_v2(input,limit);}
    if input.len() < 44 || &input[..4] != b"wOFF" || u32_at(input, 8)? != input.len() {
        return None;
    }
    let n = u16::from_be_bytes(input[12..14].try_into().ok()?);
    let directory = 44 + n as usize * 20;
    let header = 12 + n as usize * 16;
    let total = u32_at(input, 16)?;
    if !(1..=4095).contains(&n) || directory > input.len() || !(header..=limit).contains(&total) {
        return None;
    }
    let mut output = vec![0; header];
    output[..4].copy_from_slice(&input[4..8]);
    let power = n.ilog2() as u16;
    let search = 16 << power;
    for (index, value) in [n, search, power, 16*n-search].into_iter().enumerate() {
        output[4+index*2..6+index*2].copy_from_slice(&value.to_be_bytes());
    }
    // WOFF directory order is alphabetical. Physical SFNT order follows the
    // table offsets, which matter for the original checksum adjustment.
    let mut order=input[44..directory].as_chunks::<20>().0.iter().enumerate().collect::<Vec<_>>();
    order.sort_unstable_by_key(|(_,row)|u32_at(*row,4));
    let mut end=directory;
    for (index,row) in order {
        let offset = u32_at(row, 4)?;
        let compressed = u32_at(row, 8)?;
        let original = u32_at(row, 12)?;
        let start = output.len();
        if compressed > original || offset < end || original > total-start {
            return None;
        }
        end=offset.checked_add(compressed)?;
        let data = input.get(offset..end)?;
        let record = &mut output[12+index*16..28+index*16];
        record[..4].copy_from_slice(&row[..4]);
        record[4..8].copy_from_slice(&row[16..20]);
        record[8..12].copy_from_slice(&(start as u32).to_be_bytes());
        record[12..16].copy_from_slice(&row[12..16]);
        if original == compressed {
            output.extend_from_slice(data);
        } else {
            let mut decoder = ZlibDecoder::new(data);
            decoder.by_ref().take(original as u64+1).read_to_end(&mut output).ok()?;
            if output.len()!=start+original || decoder.total_in() as usize != data.len() {
                return None;
            }
        }
        let aligned = output.len().next_multiple_of(4);
        if aligned > total { return None; }
        output.resize(aligned, 0);
    }
    (total == output.len()).then_some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression,write::ZlibEncoder};
    use std::io::Write;

    #[test]
    fn woff2_limits_apply_to_the_stream_and_to_the_reconstructed_font() {
        let src=include_bytes!("../../../docs/home/fonts/dm-sans.woff2");
        let data=unpack(src,512<<10).unwrap();
        let parsed=ttf_parser::Face::parse(&data,0).unwrap();
        assert!(parsed.glyph_index('A').is_some());
        let expected=u32_at(src,16).unwrap();
        assert!(expected>src.len());
        assert!(unpack(src,expected-1).is_none());
        assert!(unpack(&src[..src.len()-4],512<<10).is_none());
        for (offset,value) in [(8,0),(12,0),(16,u32::MAX),(20,u32::MAX)] {
            let mut bad=src.to_vec();
            bad[offset..offset+4].copy_from_slice(&value.to_be_bytes());
            assert!(unpack(&bad,512<<10).is_none());
        }
        let mut broken=src.to_vec();
        broken[48..].fill(0);
        assert!(unpack(&broken,512<<10).is_none());
    }

    #[test]
    fn bounded_tables_and_truncation() {
        let mut zip = ZlibEncoder::new(Vec::new(),Compression::fast());
        zip.write_all(&[7;128]).unwrap();
        let bytes = zip.finish().unwrap();
        let mut input = vec![0;64];
        input[0..4].copy_from_slice(b"wOFF");
        input[8..12].copy_from_slice(&(64+bytes.len() as u32).to_be_bytes());
        input[13]=1;
        input[19]=156;
        input[44..48].copy_from_slice(b"test");
        input[51]=64;
        input[55]=bytes.len() as u8;
        input[59]=128;
        input.extend_from_slice(&bytes);
        assert_eq!(&unpack(&input,156).unwrap()[28..], &[7;128]);
        assert!(unpack(&input,155).is_none());
        for n in 0..input.len() { assert!(unpack(&input[..n],156).is_none()); }
        input[59]=127;
        assert!(unpack(&input,156).is_none());
        input[59]=128;
        input[48]=255;
        assert!(unpack(&input,156).is_none());
    }
}

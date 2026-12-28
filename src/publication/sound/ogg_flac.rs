//! The Ogg FLAC mapping carries native FLAC metadata blocks as packets.
//! Only repaginate these headers. Preserve every audio segment and granule
//! position, and reject chained or damaged streams before publishing.
use super::{File, FlacFile, ParseOptions, Path, Result, TagExt, VorbisComments, WriteOptions, ensure};
use anyhow::Context;
use lofty::{config::ParsingMode, ogg::OggPictureStorage, prelude::AudioFile};
use ogg_pager::{Page, crc32};
use std::io::{BufRead, BufReader, BufWriter, Cursor, Read, Write};

const INVALID: &str = "Ogg FLAC 헤더나 오디오 페이지가 올바르지 않습니다.";
const LIMIT: usize = 32 << 20;
const SIGNATURE: &[u8] = b"\x7fFLAC\x01\x00";

pub(super) fn matches(path: &Path) -> Result<bool> {
    if !matches!(super::super::extension(path).as_str(), "ogg" | "oga") { return Ok(false); }
    let mut prefix = [0; 33];
    let mut file = File::open(path)?;
    Ok(file.read_exact(&mut prefix).is_ok() && &prefix[..4] == b"OggS" && &prefix[28..] == b"\x7fFLAC")
}

struct Headers {
    serial: u32,
    next: u32,
    mapping: Vec<u8>,
    blocks: Vec<Vec<u8>>,
}

fn checked(input: &mut BufReader<File>, serial: u32, next: u32) -> Result<Page> {
    let mut page = Page::read(input)?;
    let header = page.header();
    ensure!(header.stream_serial == serial && header.sequence_number == next, INVALID);
    let expected = header.checksum();
    page.gen_crc();
    ensure!(page.header().checksum() == expected, INVALID);
    Ok(page)
}

fn headers(input: &mut BufReader<File>) -> Result<Headers> {
    let mut first = Page::read(input)?;
    let original = first.header().checksum();
    first.gen_crc();
    let header = first.header();
    ensure!(header.checksum() == original && header.header_type_flag() == 2 && header.sequence_number == 0, INVALID);
    let serial = header.stream_serial;
    let mapping = first.take_content();
    ensure!(mapping.len() == 51 && mapping.starts_with(SIGNATURE) && &mapping[9..17] == b"fLaC\x00\x00\x00\x22", INVALID);
    let count = u16::from_be_bytes([mapping[7], mapping[8]]) as usize;
    let mut blocks = Vec::new();
    let mut packet = Vec::new();
    let mut next = 1;
    let mut total = 0;
    loop {
        let page = checked(input, serial, next)?;
        next += 1;
        let bytes = page.as_bytes();
        ensure!(bytes[5] == u8::from(!packet.is_empty()), INVALID);
        total += page.content().len();
        ensure!(total <= LIMIT && next <= 8192, "Ogg FLAC 메타데이터가 너무 큽니다.");
        let mut start = 0;
        for &size in &bytes[27..27 + bytes[26] as usize] {
            let end = start + size as usize;
            packet.extend_from_slice(&page.content()[start..end]);
            start = end;
            if size == 255 { continue; }
            ensure!(packet.len() >= 4 && blocks.len() < 4096, INVALID);
            let kind = packet[0] & 127;
            let last = packet[0] & 128 != 0;
            let length = u32::from_be_bytes([0, packet[1], packet[2], packet[3]]) as usize;
            ensure!(packet.len() == length + 4 && (1..127).contains(&kind), INVALID);
            ensure!((kind == 4) == blocks.is_empty(), "Ogg FLAC에 하나의 기본 태그가 필요합니다.");
            blocks.push(std::mem::take(&mut packet));
            if last {
                ensure!((count == 0 || blocks.len() == count) && end == page.content().len(), INVALID);
                return Ok(Headers { serial, next, mapping, blocks });
            }
        }
    }
}

pub(super) fn read(path: &Path, artwork: bool) -> Result<FlacFile> {
    let head = headers(&mut BufReader::new(File::open(path)?))?;
    let mut bytes = head.mapping[9..].to_vec();
    for block in head.blocks { bytes.extend_from_slice(&block); }
    let options = ParseOptions::new().read_properties(false).read_cover_art(artwork).parsing_mode(ParsingMode::Strict);
    Ok(FlacFile::read_from(&mut Cursor::new(bytes), options)?)
}

fn block(kind: u8, payload: &[u8]) -> Result<Vec<u8>> {
    ensure!(payload.len() < 1 << 24, "FLAC의 메타데이터 블록 크기를 초과했습니다.");
    let mut bytes = (payload.len() as u32).to_be_bytes().to_vec();
    bytes[0] = kind;
    bytes.extend_from_slice(payload);
    Ok(bytes)
}

fn packet(out: &mut impl Write, data: &[u8], serial: u32, next: &mut u32) -> Result<()> {
    // A packet ending on a 255-byte boundary needs a final zero segment.
    let mut rest = data;
    loop {
        let length = rest.len().min(ogg_pager::MAX_CONTENT_SIZE);
        let complete = length < ogg_pager::MAX_CONTENT_SIZE;
        let flags = if *next == 0 { 2 } else { u8::from(rest.len() != data.len()) };
        let granule = if complete { 0 } else { u64::MAX };
        let mut page = b"OggS\0".to_vec();
        page.push(flags);
        page.extend_from_slice(&granule.to_le_bytes());
        page.extend_from_slice(&serial.to_le_bytes());
        page.extend_from_slice(&next.to_le_bytes());
        page.extend_from_slice(&[0; 4]);
        page.push((length / 255 + usize::from(complete)) as u8);
        page.resize(27 + length / 255, 255);
        if complete { page.push((length % 255) as u8); }
        page.extend_from_slice(&rest[..length]);
        let crc = crc32(&page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        out.write_all(&page)?;
        *next += 1;
        if complete { return Ok(()); }
        rest = &rest[length..];
    }
}

pub(super) fn write(path: &Path, dest: &Path, mut tags: VorbisComments) -> Result<()> {
    let mut input = BufReader::new(File::open(path)?);
    let Headers { serial, mut next, mut mapping, mut blocks } = headers(&mut input)?;
    let pictures = tags.remove_pictures();
    let mut bytes = Vec::new();
    tags.dump_to(&mut bytes, WriteOptions::new().preferred_padding(0))?;
    blocks[0] = block(4, &bytes)?;
    blocks.retain(|b| b[0] & 127 != 6);
    for (picture, info) in pictures {
        blocks.push(block(6, &picture.as_flac_bytes(info, false))?);
    }
    ensure!(blocks.len() <= 4096 && blocks.iter().map(Vec::len).sum::<usize>() <= LIMIT, INVALID);
    for item in &mut blocks { item[0] &= 127; }
    blocks.last_mut().context(INVALID)?[0] |= 128;
    mapping[7..9].copy_from_slice(&(blocks.len() as u16).to_be_bytes());
    let mut out = BufWriter::new(File::create(dest)?);
    let mut sequence = 0;
    packet(&mut out, &mapping, serial, &mut sequence)?;
    for item in blocks { packet(&mut out, &item, serial, &mut sequence)?; }
    loop {
        let mut page = checked(&mut input, serial, next)?;
        ensure!(page.header().header_type_flag() & !5 == 0, INVALID);
        page.header_mut().sequence_number = sequence;
        page.gen_crc();
        out.write_all(&page.as_bytes())?;
        if page.header().header_type_flag() & 4 != 0 { break; }
        next = next.checked_add(1).context(INVALID)?;
        sequence = sequence.checked_add(1).context(INVALID)?;
    }
    ensure!(input.fill_buf()?.is_empty(), "이어 붙인 Ogg 스트림은 수정하지 않습니다.");
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn changed_headers_keep_other_blocks_and_audio_and_reject_damaged_streams() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let source = tmp.path().join("original.oga");
        let dest = tmp.path().join("changed.ogg");
        let mut data = Vec::new();
        let mut seq = 0;
        let mut id = b"\x7fFLAC\x01\x00\x00\x02fLaC\x00\x00\x00\x22".to_vec();
        id.extend_from_slice(&[9, 0, 9, 0, 0, 0, 0, 0, 18, 21, 5, 98, 32, 240]);
        id.resize(51, 0);
        packet(&mut data, &id, 71, &mut seq)?;
        packet(&mut data, &block(4, &[0; 8])?, 71, &mut seq)?;
        // End the padding exactly on a page boundary, including the block header.
        let padding = block(129, &vec![0; ogg_pager::MAX_CONTENT_SIZE - 4])?;
        packet(&mut data, &padding, 71, &mut seq)?;
        let payload = b"unchanged_audio_payload";
        let mut last = ogg_pager::paginate([payload.as_slice()], 71, 509, 4)?.remove(0);
        last.header_mut().sequence_number = seq;
        last.gen_crc();
        data.extend_from_slice(&last.as_bytes());
        fs::write(&source, &data)?;
        assert!(matches(&source)?);
        let mut tags = VorbisComments::default();
        tags.insert("TITLE".into(), "소리".repeat(13000));
        tags.insert("BOOKMANAGER_RATING".into(), "7".into());
        write(&source, &dest, tags.clone())?;
        let opened = read(&dest, false)?;
        let fields = opened.vorbis_comments().unwrap();
        assert_eq!(fields.get("BOOKMANAGER_RATING"), Some("7"));
        assert_eq!(fields.get("TITLE"), Some("소리".repeat(13000).as_str()));
        let mut input = BufReader::new(File::open(&dest)?);
        let head = headers(&mut input)?;
        assert_eq!(head.blocks[1], padding);
        let audio = checked(&mut input, 71, head.next)?;
        assert_eq!(audio.content(), payload);
        assert_eq!(audio.header().abgp, 509);
        assert_eq!(fs::read(&source)?, data);
        fs::write(&source, data.repeat(2))?;
        assert!(write(&source, &dest, tags.clone()).is_err());
        *data.last_mut().unwrap() ^= 1;
        fs::write(&source, &data)?;
        assert!(write(&source, &dest, tags).is_err());
        assert_eq!(fs::read(&source)?, data);
        Ok(())
    }
}

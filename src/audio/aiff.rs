//! AIFF's SSND length includes the offset and block-size fields. The
//! decoder consumes both before reading that length, so an ID3 chunk
//! following the sound can otherwise become eight bytes of extra samples.
use super::{Decoder, Result, Stream};
use std::{fs::File, io::{self, BufReader, Read, Seek, SeekFrom, Take}};

struct Sound {
    reader: Take<BufReader<File>>,
    end: u64,
}

impl Read for Sound {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.reader.read(out)
    }
}

impl Seek for Sound {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let pos = match pos {
            SeekFrom::End(delta) => SeekFrom::Start(self.end.checked_add_signed(delta)
                .ok_or(io::ErrorKind::InvalidInput)?),
            other => other,
        };
        let at = self.reader.get_mut().seek(pos)?;
        self.reader.set_limit(self.end.saturating_sub(at));
        Ok(at)
    }
}

fn sound_end(file: &mut BufReader<File>, len: u64) -> io::Result<u64> {
    let mut header = [0; 12];
    file.read_exact(&mut header)?;
    if &header[..4] != b"FORM" || !matches!(&header[8..], b"AIFF" | b"AIFC") {
        return Ok(len);
    }
    let mut offset = 12;
    for _ in 0..4096 {
        if offset + 8 > len { break; }
        let mut chunk = [0; 8];
        file.read_exact(&mut chunk)?;
        let size = u64::from(u32::from_be_bytes(chunk[4..].try_into().unwrap()));
        let end = offset + 8 + size;
        if &chunk[..4] == b"SSND" { return Ok(end.min(len)); }
        // Chunks start on even boundaries. A pad byte is never sound.
        let skip = size + (size & 1);
        offset += 8 + skip;
        file.seek_relative(skip as i64)?;
    }
    Ok(len)
}

pub(super) fn open(file: File) -> Result<Stream> {
    let len = file.metadata()?.len();
    let mut input = BufReader::new(file);
    let end = sound_end(&mut input, len)?;
    input.rewind()?;
    let sound = Sound { reader: input.take(end), end };
    Ok(Box::new(Decoder::builder().with_data(sound).with_byte_len(end).with_seekable(true).build()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};

    #[test]
    fn trailing_tags_are_not_sound_even_after_seeking() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("tagged.aiff");
        // 8000 mono samples, 16-bit PCM. Include an odd-length name chunk.
        let mut data = b"FORM\0\0\0\0AIFFNAME\0\0\0\x01A\0COMM\0\0\0\x12\0\x01\0\0\x1f\x40\0\x10".to_vec();
        data.extend_from_slice(b"\x40\x0b\xfa\0\0\0\0\0\0\0SSND\0\0\x3e\x88\0\0\0\0\0\0\0\0");
        data.resize(data.len() + 16000, 0);
        data.extend_from_slice(b"ID3 \0\0\0\x0aID3\x04\0\0\0\0\0\0");
        let len = (data.len() - 8) as u32;
        data[4..8].copy_from_slice(&len.to_be_bytes());
        fs::write(&path, &data)?;
        let mut source = super::super::open(&path, 0.)?;
        assert_eq!(source.sample_rate().get(), 8000);
        let samples = source.by_ref().collect::<Vec<_>>();
        assert_eq!(samples.len(), 8000);
        assert!(samples.iter().all(|&v| v == 0.));
        source.try_seek(Duration::from_millis(500))?;
        assert_eq!(source.count(), 4000);
        assert_eq!(fs::read(&path)?, data);
        fs::write(&path, &data[..8])?;
        let err = super::super::open(&path, 0.).err().expect("truncated form");
        assert_eq!(err.to_string(), "지원하지 않거나 손상된 오디오입니다.");
        Ok(())
    }
}

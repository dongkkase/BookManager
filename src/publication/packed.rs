//! Rewrite selected entries without decoding the images, normalizing filenames
//! or discarding the ZIP comment and application-specific bytes after it.
use anyhow::{Context, Result, ensure};
use flate2::{Compression, Crc, write::DeflateEncoder};
use std::{
    collections::BTreeMap, fs::File, io::{self, Read, Seek, SeekFrom, Write}, path::Path,
};
use zip::ZipArchive;

pub(crate) mod rewrite;
pub(crate) mod tags;
pub(crate) mod epub;

pub const MAX_XML: u64 = 8 << 20;

pub fn read_text(archive: &mut ZipArchive<File>, name: &str) -> Result<String> {
    let file = archive.by_name(name)?;
    ensure!(file.size() <= MAX_XML && !file.is_symlink(), "메타데이터 파일이 너무 크거나 올바르지 않습니다.");
    let mut xml = String::new();
    file.take(MAX_XML + 1).read_to_string(&mut xml)?;
    ensure!(xml.len() <= MAX_XML as usize, "메타데이터가 너무 큽니다.");
    Ok(xml)
}

fn word(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes(bytes[at..at+2].try_into().unwrap()) as usize
}

fn long(bytes: &[u8], at: usize) -> u64 {
    u32::from_le_bytes(bytes[at..at+4].try_into().unwrap()) as u64
}

fn put(bytes: &mut [u8], at: usize, value: u64) -> Result<()> {
    bytes[at..at+4].copy_from_slice(&u32::try_from(value).context("ZIP64 형식은 편집할 수 없습니다.")?.to_le_bytes());
    Ok(())
}

struct Record {
    name: String,
    unicode_path: bool,
    header: Vec<u8>,
    local: u64,
    end: u64,
}

fn take_extra<'a>(bytes: &mut &'a [u8]) -> Result<&'a [u8]> {
    ensure!(bytes.len() >= 4, "압축 파일의 확장 정보가 잘렸습니다.");
    let len = 4 + word(bytes, 2);
    ensure!(len <= bytes.len(), "압축 파일의 확장 크기가 다릅니다.");
    let (field, rest) = bytes.split_at(len);
    *bytes = rest;
    Ok(field)
}

// zip 4 replaces name_raw() with the UTF-8 payload of the Info-ZIP Unicode
// Path field. The two on-disk headers still carry the original filename.
fn unicode_path<'a>(raw: &[u8], mut extra: &'a [u8]) -> Result<Option<&'a [u8]>> {
    let mut path = None;
    while !extra.is_empty() {
        let field = take_extra(&mut extra)?;
        if word(field, 0) != 0x7075 { continue; }
        let mut crc = Crc::new();
        crc.update(raw);
        ensure!(path.is_none() && field.len() > 9 && field[4] == 1 && long(field, 5) == u64::from(crc.sum()),
            "ZIP 항목의 경로가 일치하지 않습니다.");
        path = Some(&field[9..]);
    }
    Ok(path)
}

fn safe_relative_path(name: &[u8]) -> bool {
    let path = name.strip_suffix(b"/").or_else(|| name.strip_suffix(b"\\")).unwrap_or(name);
    !path.contains(&0) && !path.contains(&b':')
        && path.split(|&b| matches!(b, b'/' | b'\\')).all(|part| !matches!(part, b"" | b"." | b".."))
}

fn directory(file: &mut File, zip: &mut ZipArchive<File>) -> Result<(Vec<Record>, Vec<u8>)> {
    let cd = zip.central_directory_start();
    let length = file.metadata()?.len();
    ensure!(zip.offset() == 0 && length <= u32::MAX as u64 && cd < length && length-cd <= 64 << 20,
        "분할 압축, 실행 파일 또는 대형 ZIP64 파일은 편집할 수 없습니다.");
    ensure!(zip.len() < u16::MAX as usize, "압축 항목 수가 너무 많습니다.");
    file.seek(SeekFrom::Start(cd))?;
    let mut records = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let item = zip.by_index_raw(i)?;
        let mut header = vec![0;46];
        file.read_exact(&mut header)?;
        let n = word(&header, 28);
        let len = 46 + n + word(&header, 30) + word(&header, 32);
        ensure!(header.starts_with(b"PK\x01\x02") && word(&header,34) == 0
            && long(&header,42) == item.header_start() && !item.encrypted()
            && long(&header,20) == item.compressed_size() && long(&header,24) == item.size()
            && long(&header,16) == item.crc32() as u64 && n > 0,
            "압축 항목이 암호화됐거나 중앙 디렉터리가 일치하지 않습니다.");
        header.resize(len,0);
        file.read_exact(&mut header[46..])?;
        let raw = &header[46..46+n];
        let mapped = item.name_raw() != raw;
        if mapped {
            let extra = &header[46+n..46+n+word(&header,30)];
            let decoded = item.name().as_bytes();
            ensure!(word(&header,8) & 0x800 == 0 && decoded == item.name_raw()
                && unicode_path(raw, extra)? == Some(decoded)
                && safe_relative_path(raw) && safe_relative_path(decoded)
                && matches!(raw.last(), Some(b'/' | b'\\')) == item.is_dir(),
                "ZIP 항목의 경로가 일치하지 않습니다.");
        }
        records.push(Record { name: item.name().to_owned(), unicode_path: mapped, header, local: item.header_start(), end: 0 });
    }
    let footer_start = file.stream_position()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    ensure!(tail.len() >= 22 && tail.starts_with(b"PK\x05\x06") && long(&tail,4) == 0
        && word(&tail,8) == records.len() && word(&tail,10) == records.len()
        && long(&tail,12) == footer_start-cd && long(&tail,16) == cd
        && tail.len() >= 22 + word(&tail,20), "잘렸거나 중복된 ZIP 항목이 있습니다.");
    let mut order = (0..records.len()).collect::<Vec<_>>();
    order.sort_unstable_by_key(|&i|records[i].local);
    let mut limit = cd;
    for i in order.into_iter().rev() {
        let entry = &mut records[i];
        let header = &entry.header;
        file.seek(SeekFrom::Start(entry.local))?;
        let mut local = [0;30];
        file.read_exact(&mut local)?;
        let n = word(&local,26);
        let mut name = vec![0;n];
        file.read_exact(&mut name)?;
        let data_end = entry.local + 30 + (n + word(&local,28)) as u64 + long(header,20);
        ensure!(local.starts_with(b"PK\x03\x04") && n == word(header,28)
            && name == header[46..46+n] && local[6..10] == header[8..12] && data_end <= limit,
            "압축 파일의 내부 경로나 범위가 잘못됐습니다.");
        if entry.unicode_path && word(&local,28) > 0 {
            let mut extra = vec![0; word(&local,28)];
            file.read_exact(&mut extra)?;
            ensure!(unicode_path(&name, &extra)?.is_none_or(|path| path == entry.name.as_bytes()),
                "ZIP 항목의 경로가 일치하지 않습니다.");
        }
        if word(&local,6) & 8 == 0 {
            ensure!(local[14..26] == header[16..28], "ZIP 항목의 크기가 다릅니다.");
        } else {
            file.seek(SeekFrom::Start(data_end))?;
            let mut descriptor = [0;12];
            file.read_exact(&mut descriptor)?;
            if descriptor.starts_with(b"PK\x07\x08") {
                file.seek(SeekFrom::Start(data_end + 4))?;
                file.read_exact(&mut descriptor)?;
            }
            ensure!(file.stream_position()? <= limit && descriptor == header[16..28], "ZIP 데이터 설명자가 잘못됐습니다.");
        }
        entry.end = limit;
        limit = entry.local;
    }
    if limit!=0 {
        // In a CBZ with ComicInfo first, an append-only edit retires the
        // original local record. No other preamble is accepted.
        file.seek(SeekFrom::Start(0))?;
        let mut local=[0u8;30];
        file.read_exact(&mut local)?;
        let n=word(&local,26);
        ensure!(local.starts_with(b"PK\x03\x04") && word(&local,6)&1==0 && matches!(word(&local,8),0|8)
            && 30+(n+word(&local,28)) as u64+long(&local,18)<=limit,"ZIP 앞에 추가 데이터가 있습니다.");
        let mut name=vec![0;n];
        file.read_exact(&mut name)?;
        ensure!(name.rsplit(|&b|b==b'/').next().is_some_and(|v|v.eq_ignore_ascii_case(b"ComicInfo.xml"))
            && records.iter().any(|r|r.name.as_bytes()==name),"ZIP 앞의 항목이 교체된 만화 정보와 다릅니다.");
    }
    Ok((records, tail))
}

fn write_data(output: &mut File, name: &str, data: &[u8], old: Option<&[u8]>) -> Result<Vec<u8>> {
    encode_data(output,name,data,old,Some(Compression::fast()))
}

fn encode_data(output:&mut (impl Write+Seek),name:&str,data:&[u8],old:Option<&[u8]>,level:Option<Compression>)->Result<Vec<u8>> {
    ensure!(name.len() < u16::MAX as usize && !name.is_empty() && !name.starts_with('/')
        && !name.contains(['\\', ':', '\0']) && !name.split('/').any(|s|matches!(s, ""|"."|"..")),
        "압축 항목 이름이 올바르지 않습니다.");
    let mut header = vec![0u8;46];
    header[..4].copy_from_slice(b"PK\x01\x02");
    header[4] = 20;
    header[6] = 20;
    header[9] = 8;
    header[10] = if level.is_some() {8} else {0};
    header[14] = 33;
    if let Some(original) = old {
        header[12..16].copy_from_slice(&original[12..16]);
        header[36..42].copy_from_slice(&original[36..42]);
        header[4..6].copy_from_slice(&original[4..6]);
    }
    let mut crc = Crc::new();
    crc.update(data);
    let payload;
    let encoded=if let Some(level)=level {
        let mut encoder=DeflateEncoder::new(Vec::new(),level);
        encoder.write_all(data)?;
        payload=encoder.finish()?;
        payload.as_slice()
    } else {data};
    put(&mut header,16,crc.sum() as u64)?;
    put(&mut header,20,encoded.len() as u64)?;
    put(&mut header,24,data.len() as u64)?;
    header[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
    put(&mut header,42,output.stream_position()?)?;
    header.extend_from_slice(name.as_bytes());
    if let Some(old) = old {
        let comment_len = word(old,32);
        header[32..34].copy_from_slice(&old[32..34]);
        header.extend_from_slice(&old[old.len()-comment_len..]);
    }
    output.write_all(b"PK\x03\x04")?;
    output.write_all(&header[6..32])?;
    output.write_all(name.as_bytes())?;
    output.write_all(encoded)?;
    Ok(header)
}

pub fn replace(source: &Path, destination: &Path, updates: BTreeMap<String, Vec<u8>>) -> Result<()> {
    replace_entries(source,destination,updates,None)
}

pub(super) fn replace_comic(source:&Path,destination:&Path,old:Option<&str>,data:Vec<u8>)->Result<()> {
    let previous=old.filter(|name|*name!="ComicInfo.xml");
    replace_entries(source,destination,[("ComicInfo.xml".into(),data)].into(),previous)
}

fn replace_entries(source:&Path,destination:&Path,updates:BTreeMap<String,Vec<u8>>,previous:Option<&str>)->Result<()> {
    ensure!(source != destination && !updates.is_empty(), "수정할 항목을 확인해 주세요.");
    let mut input = File::open(source)?;
    let mut zip = ZipArchive::new(File::open(source)?)?;
    let (mut entries, mut tail) = directory(&mut input, &mut zip)?;
    let mut output = File::create(destination)?;
    let mut order = (0..entries.len()).collect::<Vec<_>>();
    order.sort_unstable_by_key(|&i|entries[i].local);
    for index in order {
        let item = &mut entries[index];
        if previous==Some(item.name.as_str()) {
            ensure!(!zip.by_index_raw(index)?.is_symlink(),"압축 링크를 바꿀 수 없습니다.");
            continue;
        }
        if let Some(data) = updates.get(&item.name) {
            ensure!(!zip.by_index_raw(index)?.is_symlink(), "압축 파일의 링크는 변경하지 않습니다.");
            item.header = write_data(&mut output, &item.name, data, Some(&item.header))?;
        } else {
            put(&mut item.header,42,output.stream_position()?)?;
            input.seek(SeekFrom::Start(item.local))?;
            let length = item.end - item.local;
            ensure!(io::copy(&mut (&mut input).take(length), &mut output)? == length, "ZIP 원본이 잘렸습니다.");
        }
    }
    let mut headers: Vec<_> = entries.into_iter().filter(|item|previous!=Some(item.name.as_str())).map(|e|e.header).collect();
    for (name, data) in &updates {
        if zip.index_for_name(name).is_none() {
            headers.push(write_data(&mut output, name, data, None)?);
        }
    }
    ensure!(headers.len() < u16::MAX as usize, "ZIP 항목 수 한도를 넘었습니다.");
    let cd = output.stream_position()?;
    for header in &headers { output.write_all(header)?; }
    tail[8..10].copy_from_slice(&(headers.len() as u16).to_le_bytes());
    tail[10..12].copy_from_slice(&(headers.len() as u16).to_le_bytes());
    put(&mut tail,12,output.stream_position()? - cd)?;
    put(&mut tail,16,cd)?;
    output.write_all(&tail)?;
    drop(output);
    let mut result = ZipArchive::new(File::open(destination)?)?;
    ensure!(result.len() == headers.len() && result.comment() == zip.comment(), "압축 파일 구조 검증에 실패했습니다.");
    if let Some(name)=previous {ensure!(result.index_for_name(name).is_none(),"이전 메타데이터가 남아 있습니다.");}
    let (_, after) = directory(&mut File::open(destination)?, &mut result)?;
    ensure!(tail == after, "ZIP 주석과 후행 데이터가 다릅니다.");
    for (name, expected) in updates {
        let mut bytes = Vec::new();
        result.by_name(&name)?.take(expected.len() as u64 + 1).read_to_end(&mut bytes)?;
        ensure!(bytes == expected, "저장한 압축 항목이 원본과 다릅니다.");
    }
    Ok(())
}

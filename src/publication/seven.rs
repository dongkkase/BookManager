use super::{markup,metadata::comic, packed::MAX_XML};
use anyhow::{Result, ensure};
use sevenz_rust2::{ArchiveEntry, ArchiveReader, ArchiveWriter, BlockDecoder, Password};
use std::{fs::File, io, path::Path};

const MEMORY_KB: usize = 96 * 1024;

fn open(path: &Path) -> Result<ArchiveReader<File>> {
    let reader = ArchiveReader::new_with_memory_limit(File::open(path)?, Password::empty(), MEMORY_KB)?;
    let archive = reader.archive();
    ensure!(archive.files.len() < 65536 && !archive.files.iter().enumerate()
        .any(|(i,f)|f.is_anti_item || archive.is_file_encrypted(i)), "암호화 또는 특수 7z는 수정할 수 없습니다.");
    Ok(reader)
}

pub fn rate(path: &Path, dest: &Path, score: u8) -> Result<()> {
    revise(path,dest,false,|old|markup::comic_rating(old,score))
}

pub fn revise(path:&Path,dest:&Path,root:bool,change:impl FnOnce(&str)->Result<String>)->Result<()> {
    let mut reader = open(path)?;
    let archive = reader.archive();
    let name = markup::comic_name(archive.files.iter().map(|f|f.name.as_str()))?.unwrap_or("ComicInfo.xml".to_owned());
    ensure!(!name.starts_with(['/', '\\']) && !name.contains(':') && !name.split(['/', '\\']).any(|s|s == ".."),
        "7z의 ComicInfo.xml 경로가 올바르지 않습니다.");
    let target=if root {"ComicInfo.xml"} else {&name};
    let index = archive.files.iter().position(|f|f.name == name);
    let old = if let Some(i) = index {
        ensure!(archive.files[i].size <= MAX_XML && !archive.files[i].is_directory, "ComicInfo.xml을 읽을 수 없습니다.");
        String::from_utf8(reader.read_file(&name)?)?
    } else if let Some(legacy)=comic::member(archive.files.iter().map(|f|f.name.as_str()))? {
        ensure!(archive.files.iter().find(|f|f.name==legacy).is_some_and(|f|f.size<=MAX_XML && !f.is_directory),
            "기존 메타데이터를 읽을 수 없습니다.");
        comic::convert(&legacy,&String::from_utf8(reader.read_file(&legacy)?)?)?
    } else {
        markup::EMPTY_COMIC.to_owned()
    };
    let data=change(&old)?;
    ensure!(data.len() as u64<=MAX_XML,"ComicInfo.xml이 너무 큽니다.");
    let archive = reader.archive();
    let changed_block = index.and_then(|i|archive.stream_map.file_block_index[i]);
    let mut file = File::open(path)?;
    let mut writer = ArchiveWriter::new(File::create(dest)?)?;
    for (i, f) in archive.files.iter().enumerate() {
        if !f.has_stream && Some(i) != index { writer.push_archive_entry(f.clone(), None::<io::Empty>)?; }
    }
    for block in 0..archive.blocks.len() {
        if Some(block) != changed_block {
            writer.push_raw_block(archive, block, &mut file, |f|f.name.clone())?;
            continue;
        }
        let bytes = archive.files.iter().enumerate().filter(|(i,_)|archive.stream_map.file_block_index[*i] == Some(block))
            .fold(0u64,|n,(_,f)|n.saturating_add(f.size));
        ensure!(bytes <= 512 << 20, "단일 압축 블록이 너무 큽니다.");
        BlockDecoder::new_with_memory_limit(1, MEMORY_KB, block, archive, &Password::empty(), &mut file)
            .for_each_entries(&mut |entry, stream| {
                if entry.name == name {
                    io::copy(stream, &mut io::sink())?;
                    let mut next=entry.clone();
                    next.name=target.to_owned();
                    writer.push_archive_entry(next, Some(data.as_bytes()))?;
                } else {
                    writer.push_archive_entry(entry.clone(), Some(stream))?;
                }
                Ok(true)
            })?;
    }
    if changed_block.is_none() {
        writer.push_archive_entry(ArchiveEntry::new_file(target), Some(data.as_bytes()))?;
    }
    writer.finish()?;
    let mut verify = open(dest)?;
    let manifest = |a: &sevenz_rust2::Archive,name:&str| {
        let mut items: Vec<_> = a.files.iter().filter(|f| f.name != name)
            .map(|f|(f.name.clone(),f.size,f.crc,f.is_directory)).collect();
        items.sort_unstable();
        items
    };
    ensure!(manifest(verify.archive(),target) == manifest(archive,&name) && verify.read_file(target)? == data.as_bytes(),
        "7z 쓰기 결과가 원본과 다릅니다.");
    Ok(())
}

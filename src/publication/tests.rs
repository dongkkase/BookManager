use super::*;
use std::{fs,io::{Read, Write}};
use zip::{ZipWriter,write::SimpleFileOptions};

fn edit(original: &Path, dest: &Path) -> Result<()> {
    let first = fs::read(original)?;
    write_rating(original,dest,8)?;
    assert_eq!(fs::read(original)?,first);
    assert_ne!(fs::read(dest)?,first);
    Ok(())
}

#[test]
fn bundled_documents_stay_readable_after_two_ratings() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let pdf = Path::new("examples/books/01 Coast.pdf");
    let epub = Path::new("examples/books/02 바다를 걷는 시간.epub");
    let next = temp.path().join("book.pdf");
    edit(pdf,&next)?;
    assert!(fs::read(&next)?.starts_with(&fs::read(pdf)?));
    write_rating(&next,&temp.path().join("second.pdf"),2)?;
    let next = temp.path().join("book.epub");
    edit(epub,&next)?;
    let last = temp.path().join("second.epub");
    write_rating(&next,&last,2)?;
    let mut zip = ZipArchive::new(File::open(last)?)?;
    let name = markup::package(&mut zip)?;
    let opf = packed::read_text(&mut zip,&name)?;
    assert_eq!(opf.matches("calibre:rating").count(),1);
    assert!(opf.contains("content=\"2\""));
    assert_eq!(zip.by_index(0)?.name(), "mimetype");
    let mut original = ZipArchive::new(File::open(epub)?)?;
    assert_eq!(zip.len(),original.len());
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        let old = original.by_index(i)?;
        assert_eq!(entry.name(),old.name());
        if entry.name() != name { assert_eq!(entry.crc32(),old.crc32()); }
    }
    Ok(())
}

#[test]
fn zip_keeps_raw_images_comment_and_trailer_and_rejects_damage() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("comic.cbz");
    let dest = temp.path().join("out.cbz");
    let next = temp.path().join("new.cbz");
    let mut writer = ZipWriter::new(File::create(&path)?);
    let opts = SimpleFileOptions::default();
    writer.start_file("한글/그림.jpg",opts)?;
    writer.write_all(b"mock image")?;
    writer.set_comment("publisher");
    writer.finish()?.write_all(b"\0legacy trailer")?;
    edit(&path,&dest)?;
    write_rating(&dest,&next,9)?;
    let bytes = fs::read(&next)?;
    assert!(bytes.ends_with(b"publisher\0legacy trailer"));
    let mut after = ZipArchive::new(File::open(&next)?)?;
    let old = fs::read(&path)?;
    let raw = ZipArchive::new(File::open(&path)?)?.central_directory_start() as usize;
    assert_eq!(old[..raw],bytes[..raw]);
    assert_eq!(after.len(),2);
    let mut image = Vec::new();
    after.by_index(0)?.read_to_end(&mut image)?;
    assert_eq!(image,b"mock image");
    assert!(packed::read_text(&mut after,"ComicInfo.xml")?.contains("<CommunityRating>9</CommunityRating>"));
    let mut damage = old.clone();
    damage[30] ^= 1;
    fs::write(&path,&damage)?;
    assert!(write_rating(&path,&dest,3).is_err());
    fs::write(&path,&old[..old.len()-17])?;
    assert!(write_rating(&path,&dest,3).is_err());
    Ok(())
}

#[test]
fn seven_zip_copies_blocks_and_updates_existing_comicinfo() -> Result<()> {
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, ArchiveReader, Password};
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("book.cb7");
    let dest = temp.path().join("out.cb7");
    let next = temp.path().join("new.cb7");
    let mut writer = ArchiveWriter::new(File::create(&path)?)?;
    writer.push_archive_entry(ArchiveEntry::new_file("01.jpg"),Some(&b"mock image"[..]))?;
    writer.finish()?;
    edit(&path,&dest)?;
    write_rating(&dest,&next,9)?;
    let mut reader = ArchiveReader::open(next,Password::empty())?;
    assert_eq!(reader.read_file("01.jpg")?, b"mock image");
    assert!(String::from_utf8(reader.read_file("ComicInfo.xml")?)?.contains("<CommunityRating>9</CommunityRating>"));
    Ok(())
}

fn wav() -> Vec<u8> {
    let mut data = b"RIFF".to_vec();
    data.extend_from_slice(&8036u32.to_le_bytes());
    data.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    data.extend_from_slice(&8000u32.to_le_bytes());
    data.extend_from_slice(&16000u32.to_le_bytes());
    data.extend_from_slice(b"\x02\0\x10\0data");
    data.extend_from_slice(&8000u32.to_le_bytes());
    data.resize(8044,0);
    data
}

#[test]
fn rating_wav_keeps_samples_and_replaces_existing_custom_frame() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("book.wav");
    let dest = temp.path().join("out.wav");
    let next = temp.path().join("second.wav");
    fs::write(&path,wav())?;
    edit(&path,&dest)?;
    write_rating(&dest,&next,2)?;
    let result = fs::read(&next)?;
    assert!(result.windows(8000).any(|s|s.iter().all(|&n|n==0)));
    assert_eq!(result.windows(18).filter(|&s|s == b"BOOKMANAGER_RATING").count(),1);
    Ok(())
}

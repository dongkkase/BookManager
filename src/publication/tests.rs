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
    assert!(packed::read_text(&mut after,"ComicInfo.xml")?.contains("<CommunityRating>4.5</CommunityRating>"));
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
    assert!(String::from_utf8(reader.read_file("ComicInfo.xml")?)?.contains("<CommunityRating>4.5</CommunityRating>"));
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
    let mut scanned = info::Fields::new();
    info::scan(&next, &mut scanned)?;
    for (key, expected) in [("rating", "2"), ("bitrate", "128000"), ("codec", "PCM"),
        ("sample_rate", "8000"), ("channels", "1"), ("mime_type", "audio/wav")] {
        assert_eq!(scanned[key], expected, "{key}");
    }
    assert_eq!(info::bitrate_label(&scanned["bitrate"]), info::bitrate_label("128"));
    Ok(())
}

#[test]
fn mp3_info_frame_does_not_inflate_cbr_and_xing_keeps_average() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("short.mp3");
    // MPEG-2 mono, 22,050 Hz. The 56 kbps index precedes 12 audio
    // frames at 32 kbps, alternating between padded and unpadded.
    let mut data = vec![0; 182];
    data[..4].copy_from_slice(&[0xff, 0xf3, 0x70, 0xc0]);
    data[13..29].copy_from_slice(b"Info\0\0\0\x03\0\0\0\x0c\0\0\x05\x9c");
    for padding in [0, 1].repeat(6) {
        data.extend_from_slice(&[0xff, 0xf3, 0x40 | (padding << 1), 0xc0]);
        data.resize(data.len() + 100 + usize::from(padding), 0);
    }
    let bitrate = |bytes: &[u8]| -> Result<String> {
        fs::write(&path, bytes)?;
        let mut fields = info::Fields::new();
        info::scan(&path, &mut fields)?;
        Ok(fields["bitrate"].clone())
    };
    assert_eq!(bitrate(&data)?, "32000");
    let mut tagged = b"ID3\x04\0\0\0\0\x01\0".to_vec();
    tagged.resize(138, 0);
    tagged.extend_from_slice(&data);
    assert_eq!(bitrate(&tagged)?, "32000");
    data[13..17].copy_from_slice(b"Xing");
    assert_eq!(bitrate(&data)?, "36000");
    Ok(())
}

#[test]
fn updating_audio_credits_preserves_samples_and_custom_rating()->Result<()> {
    let dir=tempfile::tempdir()?;
    let source=dir.path().join("book.wav");
    let rated=dir.path().join("rated.wav");
    let result=dir.path().join("result.wav");
    fs::write(&source,wav())?;
    write_rating(&source,&rated,6)?;
    let fields=[("title","별".to_string()),("series","소설".into()),("writer","저자".into()),("summary","설명".into()),
        ("track_number","4".into()),("track_total","10".into()),("album","모음".into()),("publisher","출판".into()),
        ("genre","과학".into()),("tags","우주".into()),("year","2025".into())].into();
    sound::write(&rated,&result,&fields,&fields,None)?;
    let bytes=fs::read(&result)?;
    assert!(bytes.windows(8000).any(|s|s.iter().all(|&n|n==0)));
    assert_eq!(bytes.windows(18).filter(|&s|s==b"BOOKMANAGER_RATING").count(),1);
    let mut actual=info::Fields::new();
    info::supplement(&result,&mut actual)?;
    assert_eq!(actual["genre"],"과학");
    assert_eq!(actual["tags"],"우주");
    assert_eq!(actual["rating"], "6");
    Ok(())
}

#[test]
fn rating_migrates_comet_and_keeps_source_while_full_save_relocates_only_comicinfo()->Result<()> {
    let temp=tempfile::tempdir()?;
    let xml="<comet><writer>가</writer><writer>나</writer><readingDirection>rtl</readingDirection><title>봄</title></comet>";
    for nested in [false,true] {
        let path=temp.path().join("원본.cbz");
        let mut writer=ZipWriter::new(File::create(&path)?);
        let opts=SimpleFileOptions::default();
        writer.start_file("First/CoMet.xml",opts)?;
        writer.write_all(xml.as_bytes())?;
        if nested {
            writer.start_file("Second/comicinfo.xml",opts)?;
            writer.write_all(b"<ComicInfo><Title>second</Title><Pages><Page Image=\"1\"/></Pages></ComicInfo>")?;
        }
        writer.start_file("001.jpg",opts)?;
        writer.write_all(b"unchanged")?;
        writer.finish()?;
        let next=temp.path().join("평점.cbz");
        let end=temp.path().join("전체.cbz");
        write_rating(&path,&next,3)?;
        let before=metadata::read(&next)?;
        assert_eq!(before["title"],if nested {"second"} else {"봄"});
        if !nested {
            assert_eq!(before["writer"],"가, 나");
            assert_eq!(before["manga"],"YesAndRightToLeft");
        }
        assert_eq!(before["rating"],"3");
        let mut change=before.clone();
        change.insert("title","새 제목".into());
        metadata::write(&next,&end,&change,&before,None)?;
        let mut result=ZipArchive::new(File::open(&end)?)?;
        assert_eq!(result.len(),3);
        assert_eq!(packed::read_text(&mut result,"First/CoMet.xml")?,xml);
        assert_eq!(packed::read_text(&mut result,"001.jpg")?,"unchanged");
        let updated=packed::read_text(&mut result,"ComicInfo.xml")?;
        assert!(updated.contains("새 제목"));
        assert_eq!(updated.contains("<Pages>"),nested);
    }
    Ok(())
}

#[test]
fn saved_audio_cover_preserves_back_art_and_remains_after_rating()->Result<()> {
    use lofty::{config::WriteOptions,id3::v2::Id3v2Tag,picture::{Picture,PictureType},prelude::TagExt};
    use image::{DynamicImage,ImageFormat};
    let temp=tempfile::tempdir()?;
    let source=temp.path().join("audio.wav");
    let first=temp.path().join("first.wav");
    let second=temp.path().join("second.wav");
    fs::write(&source,wav())?;
    let back=artwork::encode(DynamicImage::new_rgb8(53,60),ImageFormat::Png,90)?;
    let mut image=Picture::from_reader(&mut std::io::Cursor::new(&back))?;
    image.set_pic_type(PictureType::CoverBack);
    let mut tag=Id3v2Tag::default();
    tag.insert_picture(image);
    tag.save_to_path(&source,WriteOptions::new())?;
    let front=artwork::encode(DynamicImage::new_rgb8(32,48),ImageFormat::Jpeg,90)?;
    let candidate=artwork::Candidate::new(&front)?;
    let fields=info::Fields::from([("title","바다".into())]);
    sound::write(&source,&first,&fields,&fields,Some(&candidate))?;
    write_rating(&first,&second,7)?;
    assert_eq!(artwork::embedded_audio(&second)?,front);
    let bytes=fs::read(second)?;
    assert!(bytes.windows(back.len()).any(|b|b==back));
    assert!(bytes.windows(8000).any(|b|b.iter().all(|n|*n==0)));
    Ok(())
}

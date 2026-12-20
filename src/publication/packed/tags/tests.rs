use super::*;
use zip::{ZipWriter,write::SimpleFileOptions};

fn book(entries:&[(&str,&str)])->Result<File> {
    let mut writer=ZipWriter::new(tempfile::tempfile()?);
    writer.set_comment("주석");
    writer.start_file("01.jpg",SimpleFileOptions::default())?;
    writer.write_all(&[35;6000])?;
    for (name,xml) in entries {
        writer.start_file(*name,SimpleFileOptions::default())?;
        writer.write_all(xml.as_bytes())?;
    }
    Ok(writer.finish()?)
}

fn scan(file:&mut File)->Result<Book> {
    let size=file.metadata()?.len();
    Book::read(file,size)
}

#[test]
fn repeated_appends_preserve_raw_records_previous_lengths_text_and_images()->Result<()> {
    let before=r#"<?xml version="1.0"?><ComicInfo><Pages><Page Image="0" /></Pages>
 <Genre a="a > b">원본</Genre>  <Tags/>   <Private a="x"/><!--Memo--></ComicInfo>"#;
    let mut file=book(&[("Data/ComicInfo.xml",before)])?;
    let mut prior=scan(&mut file)?;
    for (genre,tags) in [("판타지 <중> & 새 장르","태그/하나"),("","둘"),("복귀","")] {
        let patch=Fields::from([("genre",genre.to_owned()),("tags",tags.to_owned()),("number","3.5".to_owned())]);
        let packet=prior.prepare(&patch)?;
        file.seek(SeekFrom::End(0))?;
        file.write_all(&packet.bytes)?;
        let old=Book::read(&mut file,prior.before.size)?;
        assert_eq!(old.before,prior.before);
        let next=scan(&mut file)?;
        assert_eq!(next.before,packet.result);
        assert_eq!(prior.zip.record(0),next.zip.record(0));
        assert_eq!(next.zip.name(1),b"Data/ComicInfo.xml");
        assert_eq!(get(&next.fields,"genre"),genre);
        assert_eq!(get(&next.fields,"tags"),tags);
        assert!(next.text.contains(r#"<Pages><Page Image="0" /></Pages>"#));
        assert!(next.text.contains(r#"   <Private a="x"/><!--Memo-->"#));
        if genre.is_empty() {assert!(!next.text.contains("<Genre"));}
        next.verify_all(&mut file,&||false)?;
        let mut zip=ZipArchive::new(&mut file)?;
        assert_eq!(zip.len(),2);
        assert_eq!(zip.comment(),"주석".as_bytes());
        assert_eq!(io::copy(&mut zip.by_index(0)?,&mut io::sink())?,6000);
        prior=next;
    }
    Ok(())
}

#[test]
fn appends_new_info_and_retains_predecessor_metadata_and_image()->Result<()> {
    for entry in [None,Some(("CoMet.xml","<comet><title>제목</title><genre>옛 장르</genre></comet>")),
        Some(("ComicBook.xml","<ComicBook><Title>제목</Title><Genre>옛 장르</Genre></ComicBook>"))] {
        let mut file=book(entry.as_slice())?;
        let old=scan(&mut file)?;
        assert!(!old.exists);
        let p=old.prepare(&Fields::from([("tags","완결".into())]))?;
        file.seek(SeekFrom::End(0))?;
        file.write_all(&p.bytes)?;
        let new=scan(&mut file)?;
        assert!(new.exists);
        assert_eq!(new.before,p.result);
        assert_eq!(new.zip.entries.len(),old.zip.entries.len()+1);
        if entry.is_some() {
            assert!(new.text.contains("<Title>제목</Title>"));
            assert_eq!(get(&new.fields,"genre"),"옛 장르");
            assert_eq!(old.zip.record(1),new.zip.record(1));
        }
    }
    Ok(())
}

#[test]
fn rejects_nested_duplicate_unsafe_xml_trailer_and_unknown_patch()->Result<()> {
    for xml in ["<ComicInfo><Genre><Text>abc</Text></Genre></ComicInfo>","<ComicInfo><Genre/><genre/></ComicInfo>",
        "<!DOCTYPE comicinfo><ComicInfo/>","<coMet/>","<?xml version='1.0' encoding='cp949'?><ComicInfo/>"] {
        assert!(scan(&mut book(&[("ComicInfo.xml",xml)])?).is_err());
    }
    assert!(scan(&mut book(&[("ComicInfo.xml","<ComicInfo/>"),("extra/comicinfo.XML","<ComicInfo/>")])?).is_err());
    let mut file=book(&[("ComicInfo.xml","<ComicInfo/>")])?;
    let input=scan(&mut file)?;
    assert!(input.prepare(&Fields::from([("title","임의 변경".into())])).is_err());
    file.seek(SeekFrom::End(0))?;
    file.write_all(b"tail")?;
    assert!(scan(&mut file).is_err());
    Ok(())
}

#[test]
fn list_does_not_inflate_images_and_recovery_rejects_damaged_data()->Result<()> {
    let mut file=book(&[("ComicInfo.xml","<ComicInfo/>")])?;
    let old=scan(&mut file)?;
    let mut zip=ZipArchive::new(&mut file)?;
    let pos=zip.by_index(0)?.data_start();
    drop(zip);
    file.seek(SeekFrom::Start(pos))?;
    file.write_all(b"bad")?;
    let now=scan(&mut file)?;
    assert_eq!(old.before,now.before);
    assert!(now.verify_all(&mut file,&||false).is_err());
    Ok(())
}

#[test]
fn metadata_first_cbz_is_editable_after_append_update()->Result<()> {
    let dir=tempfile::tempdir()?;
    let path=dir.path().join("first.cbz");
    let dest=dir.path().join("rated.cbz");
    let mut writer=ZipWriter::new(File::create(&path)?);
    writer.start_file("ComicInfo.xml",SimpleFileOptions::default())?;
    writer.write_all(b"<ComicInfo><Genre>first</Genre></ComicInfo>")?;
    writer.start_file("01.jpg",SimpleFileOptions::default())?;
    writer.write_all(b"image")?;
    writer.finish()?.sync_all()?;
    let mut file=File::options().read(true).append(true).open(&path)?;
    let original=scan(&mut file)?;
    let packet=original.prepare(&Fields::from([("tags","new".into())]))?;
    file.write_all(&packet.bytes)?;
    drop(file);
    comic::write(&path,&dest,&Fields::from([("writer","edited".into())]))?;
    let mut zip=ZipArchive::new(File::open(&dest)?)?;
    let xml=super::super::read_text(&mut zip,"ComicInfo.xml")?;
    assert!(xml.contains("<Writer>edited</Writer>") && xml.contains("<Tags>new</Tags>"));
    assert_eq!(io::copy(&mut zip.by_name("01.jpg")?,&mut io::sink())?,5);
    Ok(())
}

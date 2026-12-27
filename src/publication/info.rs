//! Read only the selected item, supplementing missing catalog fields.
use super::{markup, packed};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs::File, path::Path};
use zip::ZipArchive;

pub type Fields = BTreeMap<&'static str,String>;

pub fn set(fields:&mut Fields, key:&'static str, text:&str) {
    let text=text.trim();
    if text.is_empty() || fields.contains_key(key) {return;}
    let max=if key=="summary" {65536} else {4096};
    fields.insert(key,text.chars().filter(|&c|!c.is_control() || c=='\n').take(max).collect());
}

fn audio(path:&Path, fields:&mut Fields) -> Result<()> {
    let tags=audio_tags(path,fields);
    if (tags.is_err() || !fields.contains_key("duration_seconds")) && crate::audio::supports(path)
        && let Ok(source)=leaf::audiobook::open(path,0.) {
        set(fields,"container",&super::extension(path).to_ascii_uppercase());
        set(fields,"channels",&source.channels().get().to_string());
        set(fields,"sample_rate",&source.sample_rate().get().to_string());
        if let Some(length)=source.total_duration().filter(|d|!d.is_zero()) {
            set(fields,"duration_seconds",&length.as_secs_f64().to_string());
        }
        return Ok(());
    }
    tags
}

fn audio_tags(path:&Path, fields:&mut Fields) -> Result<()> {
    use lofty::{config::ParseOptions,prelude::*,probe::Probe};
    let file=Probe::open(path)?.guess_file_type()?.options(ParseOptions::new().read_cover_art(false)).read()?;
    let props=file.properties();
    set(fields,"container",&format!("{:?}",file.file_type()));
    let duration=props.duration().as_secs_f64();
    if duration>0. {set(fields,"duration_seconds",&duration.to_string());}
    for (key,value) in [("sample_rate",props.sample_rate()),("bitrate",props.audio_bitrate()),
        ("channels",props.channels().map(u32::from))] {
        if let Some(n)=value {set(fields,key,&n.to_string());}
    }
    if let Some(tag)=file.primary_tag().or_else(||file.first_tag()) {
        for (key,item) in [("album",ItemKey::AlbumTitle),("album_artist",ItemKey::AlbumArtist),
            ("title",ItemKey::TrackTitle),("writer",ItemKey::TrackArtist),("series",ItemKey::ContentGroup),
            ("composer",ItemKey::Composer),("language",ItemKey::Language),("summary",ItemKey::Comment),
            ("publisher",ItemKey::Publisher),("publisher",ItemKey::Label),("summary",ItemKey::Description)] {
            if let Some(text)=tag.get_string(item) {set(fields,key,text);}
        }
        let genres=tag.get_strings(ItemKey::Genre).flat_map(|v|v.split([',',';','\0'])).map(str::trim)
            .filter(|s|!s.is_empty()).collect::<Vec<_>>();
        if let Some((first,rest))=genres.split_first() {
            set(fields,"genre",first);
            set(fields,"tags",&rest.join(", "));
        }
        for (key,value) in [("publish_date",tag.date().map(|v|u32::from(v.year))),("track_number",tag.track()),("track_total",tag.track_total()),
            ("disc_number",tag.disk()),("disc_total",tag.disk_total())] {
            if let Some(n)=value {set(fields,key,&n.to_string());}
        }
    }
    Ok(())
}

pub(super) fn pdf(bytes:&[u8],fields:&mut Fields)->Result<()> {
    let info=lopdf::Document::load_metadata_mem(bytes)?;
    set(fields,"pdf_version",&info.version);
    if info.page_count>0 {set(fields,"page_count",&info.page_count.to_string());}
    for (key,value) in [("creator",info.creator),("producer",info.producer),("title",info.title),
        ("writer",info.author),("trapped",info.trapped),("subject",info.subject),("tags",info.keywords),
        ("pdf_creation",info.creation_date),("pdf_modified",info.modification_date)] {
        if let Some(s)=value {set(fields,key,if key.starts_with("pdf_") {s.trim_start_matches("D:")} else {&s});}
    }
    Ok(())
}

pub fn comic(xml:&str, fields:&mut Fields)->Result<()> {
    for (key,value) in super::metadata::comic::parse(xml)? {set(fields,key,&value);}
    Ok(())
}

pub fn supplement(path:&Path, fields:&mut Fields)->Result<()> {
    read_fields(path, fields, false)
}

pub(crate) fn read_fields(path: &Path, fields: &mut Fields, display: bool) -> Result<()> {
    let (actual,info)=leaf::book_file::locate(path)?;
    ensure!(info.is_file(),"일반 도서 파일이 아닙니다.");
    let ext=super::extension(path);
    match ext.as_str() {
        "cbr"|"rar"|"cbz"|"zip" if leaf::rar::signature(&mut File::open(&actual)?)?=>{
            let reader=leaf::rar::Reader::open(&actual)?;
            if let Some(name)=super::metadata::comic::member(reader.members.iter().map(|f|f.name.as_str()))? {
                let m=reader.members.iter().find(|m|m.name==name).context("ComicInfo.xml이 없습니다.")?;
                comic(&String::from_utf8(reader.read(m.index,packed::MAX_XML)?)?,fields)?;
            }
        }
        "epub"|"zip"|"cbz"|"cbr"|"rar"=>{
            let mut zip=ZipArchive::new(File::open(actual)?)?;
            if ext=="epub" {
                let name=markup::package(&mut zip)?;
                let xml = packed::read_text(&mut zip, &name)?;
                for (key, value) in super::metadata::epub::parse_fields(&xml, display)? {
                    set(fields, key, &value);
                }
            } else if let Some(name)=super::metadata::comic::member(zip.file_names())? {
                comic(&packed::read_text(&mut zip,&name)?,fields)?;
            }
        }
        "7z"|"cb7"=>{
            let mut reader=sevenz_rust2::ArchiveReader::new_with_memory_limit(File::open(actual)?,sevenz_rust2::Password::empty(),64*1024)?;
            reader.set_thread_count(1);
            let entries=&reader.archive().files;
            if let Some(name)=super::metadata::comic::member(entries.iter().map(|f|f.name.as_str()))? {
                let i=entries.iter().position(|f|f.name==name).context("ComicInfo.xml이 없습니다.")?;
                ensure!(entries[i].size <= packed::MAX_XML && entries.iter().take(i+1)
                    .fold(0u64,|n,f|n.saturating_add(f.size))<=128<<20,"만화의 서지 정보가 너무 큽니다.");
                comic(&String::from_utf8(reader.read_file(&name)?)?,fields)?;
            }
        }
        "pdf" if info.len()<=leaf::preview_bytes::MAX => {
            let bytes=leaf::preview_bytes::read(File::open(actual)?)?;
            pdf(bytes.as_ref(),fields)?;
        }
        ext if crate::inspect::audio_format(ext) => audio(&actual,fields)?,
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_keep_partial_dates_roles_and_existing_catalog_values()->Result<()> {
        let mut fields=Fields::new();
        set(&mut fields,"title","수정한 제목");
        comic("<ComicInfo><Title>원본</Title><Year>2025</Year><Colorist>채색</Colorist><Manga>YesAndRightToLeft</Manga></ComicInfo>",&mut fields)?;
        assert_eq!(fields["publish_date"],"2025");
        assert_eq!(fields["title"],"수정한 제목");
        assert_eq!(fields["colorist"],"채색");
        assert_eq!(fields["manga"],"YesAndRightToLeft");
        let mut fields=Fields::new();
        supplement(Path::new("examples/books/01 Coast.pdf"),&mut fields)?;
        assert!(fields.contains_key("pdf_version") && fields.contains_key("page_count"));
        Ok(())
    }
}

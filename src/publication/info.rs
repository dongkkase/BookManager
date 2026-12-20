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
            ("title",ItemKey::TrackTitle),("writer",ItemKey::TrackArtist),("genre",ItemKey::Genre),
            ("composer",ItemKey::Composer),("language",ItemKey::Language),("summary",ItemKey::Comment),
            ("publisher",ItemKey::Publisher)] {
            if let Some(text)=tag.get_string(item) {set(fields,key,text);}
        }
        for (key,value) in [("publish_date",tag.date().map(|v|u32::from(v.year))),("track_number",tag.track()),("track_total",tag.track_total()),
            ("disc_number",tag.disk()),("disc_total",tag.disk_total())] {
            if let Some(n)=value {set(fields,key,&n.to_string());}
        }
    }
    Ok(())
}

fn pdf(path:&Path, fields:&mut Fields)->Result<()> {
    let info=lopdf::Document::load_metadata(path)?;
    set(fields,"pdf_version",&info.version);
    if info.page_count>0 {set(fields,"page_count",&info.page_count.to_string());}
    for (key,value) in [("creator",info.creator),("producer",info.producer),("title",info.title),
        ("writer",info.author),("trapped",info.trapped),("subject",info.subject),("tags",info.keywords),
        ("pdf_creation",info.creation_date),("pdf_modified",info.modification_date)] {
        if let Some(s)=value {set(fields,key,if key.starts_with("pdf_") {s.trim_start_matches("D:")} else {&s});}
    }
    Ok(())
}

pub fn opf(xml:&str, fields:&mut Fields)->Result<()> {
    let doc=roxmltree::Document::parse(xml)?;
    let metadata=doc.root_element().children().find(|n|n.is_element() && n.tag_name().name()=="metadata")
        .context("EPUB 서지 정보가 없습니다.")?;
    for node in metadata.children().filter(|n|n.is_element()) {
        let text=node.text().unwrap_or_default();
        let key=match node.tag_name().name() {
            "title"=>"title", "creator"=>"writer", "date"=>"publish_date", "publisher"=>"publisher",
            "description"=>"summary", "language"=>"language", "subject"=>"tags", "rights"=>"rights",
            "identifier" if text.to_ascii_lowercase().starts_with("urn:isbn:")=>{
                set(fields,"isbn",&text[9..]);continue;
            }
            "meta" => {
                let tag=node.attribute("name").or_else(||node.attribute("property")).unwrap_or_default();
                let key=match tag.to_ascii_lowercase().as_str() {
                    "calibre:series"|"belongs-to-collection"=>"series",
                    "calibre:series_index"|"group-position"=>"number",
                    "schema:ratingvalue"|"calibre:rating"|"rating"|"communityrating"|"community-rating"=>"rating",
                    _=>continue,
                };
                set(fields,key,node.attribute("content").unwrap_or(text));
                continue;
            }
            _=>continue,
        };
        set(fields,key,text);
    }
    Ok(())
}

pub fn comic(xml:&str, fields:&mut Fields)->Result<()> {
    let doc=roxmltree::Document::parse(xml)?;
    let mut date=[String::new(),String::new(),String::new()];
    for node in doc.root_element().children().filter(|n|n.is_element()) {
        let text=node.text().unwrap_or_default();
        let key=match node.tag_name().name().to_ascii_lowercase().as_str() {
            "title"=>"title","series"=>"series","number"=>"number","volume"=>"volume","count"=>"volume_count",
            "publisher"=>"publisher","imprint"=>"imprint","genre"=>"genre","tags"=>"tags",
            "writer"=>"writer","penciller"=>"penciller","inker"=>"inker","colorist"=>"colorist","letterer"=>"letterer",
            "coverartist"=>"cover_artist","editor"=>"editor","translator"=>"translator","languageiso"=>"language",
            "format"=>"format","pagecount"=>"page_count","manga"=>"manga","agerating"=>"age_rating",
            "characters"=>"characters","teams"=>"teams","locations"=>"locations","storyarc"=>"story_arc",
            "seriesgroup"=>"series_group","summary"=>"summary","notes"=>"notes","web"=>"web","communityrating"=>"rating",
            "year"=>{date[0]=text.to_owned();continue;}
            "month"=>{date[1]=text.to_owned();continue;}
            "day"=>{date[2]=text.to_owned();continue;}
            _=>continue,
        };
        set(fields,key,text);
    }
    let date=date.into_iter().take_while(|s|!s.is_empty()).collect::<Vec<_>>().join("-");
    set(fields,"publish_date",&date);
    Ok(())
}

pub fn supplement(path:&Path, fields:&mut Fields)->Result<()> {
    let (actual,info)=leaf::book_file::locate(path)?;
    ensure!(info.is_file(),"일반 도서 파일이 아닙니다.");
    let ext=super::extension(path);
    match ext.as_str() {
        "cbr"|"rar"|"cbz"|"zip" if leaf::rar::signature(&mut File::open(&actual)?)?=>{
            let reader=leaf::rar::Reader::open(&actual)?;
            if let Some(name)=markup::comic_name(reader.members.iter().map(|f|f.name.as_str()))? {
                let m=reader.members.iter().find(|m|m.name==name).context("ComicInfo.xml이 없습니다.")?;
                comic(&String::from_utf8(reader.read(m.index,packed::MAX_XML)?)?,fields)?;
            }
        }
        "epub"|"zip"|"cbz"|"cbr"|"rar"=>{
            let mut zip=ZipArchive::new(File::open(actual)?)?;
            if ext=="epub" {
                let name=markup::package(&mut zip)?;
                opf(&packed::read_text(&mut zip,&name)?,fields)?;
            } else if let Some(name)=markup::comic_name(zip.file_names())? {
                comic(&packed::read_text(&mut zip,&name)?,fields)?;
            }
        }
        "7z"|"cb7"=>{
            let mut reader=sevenz_rust2::ArchiveReader::new_with_memory_limit(File::open(actual)?,sevenz_rust2::Password::empty(),64*1024)?;
            reader.set_thread_count(1);
            let entries=&reader.archive().files;
            if let Some(name)=markup::comic_name(entries.iter().map(|f|f.name.as_str()))? {
                let i=entries.iter().position(|f|f.name==name).context("ComicInfo.xml이 없습니다.")?;
                ensure!(entries[i].size <= packed::MAX_XML && entries.iter().take(i+1)
                    .fold(0u64,|n,f|n.saturating_add(f.size))<=128<<20,"만화의 서지 정보가 너무 큽니다.");
                comic(&String::from_utf8(reader.read_file(&name)?)?,fields)?;
            }
        }
        "pdf" if info.len()<=128<<20 => pdf(&actual,fields)?,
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

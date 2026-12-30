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

/// Keep the small set of fields used in a visible shelf row. The inspector
/// loads long descriptions and the rest of the record only on selection.
#[derive(PartialEq, Eq)]
pub(crate) struct ShelfCaption {
    pub title: String,
    pub series: String,
    pub writer: String,
    pub publisher: String,
    pub genre: String,
    pub tags: String,
    pub pages: Option<u32>,
    pub resolution: Option<(u32, u32)>,
}

impl ShelfCaption {
    pub(crate) fn series_or<'a>(&'a self, stem: &'a str) -> &'a str {
        if self.series.is_empty() { stem } else { &self.series }
    }

    pub(crate) fn epub(doc: &roxmltree::Document<'_>) -> Option<Self> {
        let fields = super::metadata::epub::document_fields(doc, true).ok()?;
        Self::new(fields)
    }

    pub(crate) fn pdf(pdf: &leaf::pdf::Pdf, path: &Path, resolution: Option<(u32, u32)>) -> Option<Self> {
        let mut fields = super::metadata::document::shelf_fields(pdf);
        let stem = path.file_stem().and_then(|v| v.to_str()).unwrap_or_default();
        set(&mut fields, "title", stem);
        let mut caption = Self::new(fields)?;
        if caption.series.is_empty() { caption.series = caption.title.clone(); }
        caption.pages = u32::try_from(pdf.pages().len()).ok().filter(|n| *n > 0);
        caption.resolution = resolution;
        Some(caption)
    }

    fn new(fields: Fields) -> Option<Self> {
        let field = |key: &str| {
            use unicode_normalization::UnicodeNormalization;
            fields.get(key).map(String::as_str).unwrap_or_default().trim().nfc()
                .filter(|c| !c.is_control()).take(4096).collect::<String>()
        };
        let title = field("title");
        (!title.is_empty()).then(|| Self {
            title, series: field("series"), writer: field("writer"), publisher: field("publisher"),
            genre: field("genre"), tags: field("tags"), pages: None, resolution: None,
        })
    }
}

fn audio(path:&Path, fields:&mut Fields) -> Result<()> {
    set(fields, "mime_type", audio_mime(&super::extension(path)));
    let tags=audio_tags(path,fields);
    if !fields.contains_key("codec") && let Some(codec) = crate::audio::codec(path) {
        set(fields, "codec", &codec);
    }
    if (tags.is_err() || ["duration_seconds", "channels", "sample_rate"].iter().any(|k| !fields.contains_key(k)))
        && crate::audio::supports(path)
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

pub(crate) fn audio_mime(ext: &str) -> &'static str {
    match ext {
        "3gp" => "audio/3gpp", "aac" => "audio/aac", "aif" | "aiff" => "audio/aiff",
        "amr" => "audio/amr", "caf" => "audio/x-caf", "flac" => "audio/flac",
        "m4a" | "m4b" => "audio/mp4", "mp3" => "audio/mpeg", "oga" | "ogg" => "audio/ogg",
        "opus" => "audio/opus", "wav" | "wave" => "audio/wav", "webm" => "audio/webm",
        "ape" => "audio/ape", "mka" => "audio/x-matroska",
        _ => "",
    }
}

pub(crate) fn bitrate_label(value: &str) -> String {
    // Older native catalogues stored rounded kbps. Electron stores bits per second.
    match value.trim().parse::<f64>() {
        Ok(rate) if rate.is_finite() && rate >= 1000. => format!("{:.0} kbps", rate / 1000.),
        _ => format!("{value} kbps"),
    }
}

fn audio_tags(path:&Path, fields:&mut Fields) -> Result<()> {
    use lofty::prelude::*;
    let file = super::sound::inspect(path, fields)?;
    let props=file.properties();
    set(fields,"container",&format!("{:?}",file.file_type()));
    let duration=props.duration().as_secs_f64();
    if duration>0. {set(fields,"duration_seconds",&duration.to_string());}
    for (key,value) in [("sample_rate",props.sample_rate()),("bitrate",props.audio_bitrate().filter(|v| *v > 0).map(|v| v.saturating_mul(1000))),
        ("channels",props.channels().map(u32::from))] {
        if let Some(n)=value.filter(|v| *v != 0) {set(fields,key,&n.to_string());}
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

pub fn supplement(path:&Path, fields:&mut Fields)->Result<()> {
    read_fields(path, fields, false)
}

pub(crate) fn read_fields(path: &Path, fields: &mut Fields, display: bool) -> Result<()> {
    read(path, fields, display, None)
}

pub(crate) fn scan(path: &Path, fields: &mut Fields) -> Result<()> {
    let mut pages = 0;
    let result = read(path, fields, false, Some(&mut pages));
    // A catalogue tracks readable pages. Leave any publisher-supplied
    // count intact in the metadata editor and the source XML.
    if pages > 0 { fields.insert("page_count", pages.to_string()); }
    result
}

struct Records {
    names: Vec<String>,
    catalogue: bool,
}

// A collection can retain a separate XML for each volume even when the
// pages were flattened. Only import fields that all records agree on.
// Edits must always have one unambiguous target.
fn records<'a>(names: impl Iterator<Item = &'a str>, count: Option<&mut usize>) -> Result<Records> {
    use super::metadata::comic;
    let Some(count) = count else {
        return Ok(Records { names: comic::member(names)?.into_iter().collect(), catalogue: false });
    };
    let mut nested = Vec::new();
    let mut root = false;
    let selected = comic::member(names.inspect(|name| {
        if leaf::comic::page_name(name) { *count += 1; }
        if !leaf::comic::visible(name.as_bytes()) { return; }
        if name.eq_ignore_ascii_case("ComicInfo.xml") { root = true; }
        if nested.len() <= 16 && name.rsplit_once(['/', '\\']).is_some_and(|(_, file)| file.eq_ignore_ascii_case("ComicInfo.xml")) {
            nested.push((*name).to_owned());
        }
    }));
    let names = match selected {
        Ok(name) => name.into_iter().collect(),
        Err(_) if !root && (2..=16).contains(&nested.len()) => {
            let mut unique = std::collections::HashSet::new();
            ensure!(nested.iter().all(|name| unique.insert(leaf::comic::order_key(name))),
                "같은 폴더에 ComicInfo.xml 항목이 여러 개입니다.");
            nested
        }
        Err(error) => return Err(error),
    };
    Ok(Records { names, catalogue: true })
}

impl Records {
    fn import(&self, fields: &mut Fields, mut fetch: impl FnMut(&str) -> Result<String>) -> Result<()> {
        use super::metadata::comic;
        let mut common = Fields::new();
        let mut size = 0;
        for (i, name) in self.names.iter().enumerate() {
            let text = fetch(name)?;
            size += text.len() as u64;
            ensure!(size <= packed::MAX_XML, "만화의 서지 정보가 너무 큽니다.");
            let data = if self.catalogue { comic::catalogue(&text)? } else { comic::parse(&text)? };
            if i == 0 { common = data; } else {
                common.retain(|key, value| matches!(*key, "title" | "series" | "writer" | "publisher" | "language" | "genre" | "tags" | "rating")
                    && data.get(key) == Some(value));
            }
        }
        for (key, value) in common { set(fields, key, &value); }
        Ok(())
    }
}

fn read(path: &Path, fields: &mut Fields, display: bool, count: Option<&mut usize>) -> Result<()> {
    let (actual,info)=leaf::book_file::locate(path)?;
    ensure!(info.is_file(),"일반 도서 파일이 아닙니다.");
    let ext=super::extension(path);
    match ext.as_str() {
        "cbr"|"rar"|"cbz"|"zip" if leaf::rar::signature(&mut File::open(&actual)?)?=>{
            let reader=leaf::rar::Reader::open(&actual)?;
            records(reader.members.iter().filter(|f| !f.directory).map(|f|f.name.as_str()), count)?.import(fields, |name| {
                let m=reader.members.iter().find(|m|m.name==name).context("ComicInfo.xml이 없습니다.")?;
                Ok(String::from_utf8(reader.read(m.index,packed::MAX_XML)?)?)
            })?;
        }
        "epub"|"zip"|"cbz"|"cbr"|"rar"=>{
            let mut zip=ZipArchive::new(File::open(actual)?)?;
            if ext=="epub" {
                let name=markup::package(&mut zip)?;
                let xml = packed::read_text(&mut zip, &name)?;
                for (key, value) in super::metadata::epub::parse_fields(&xml, display)? {
                    set(fields, key, &value);
                }
            } else {
                records(zip.file_names(), count)?.import(fields, |name| packed::read_text(&mut zip, name))?;
            }
        }
        "7z"|"cb7"=>{
            let mut reader=sevenz_rust2::ArchiveReader::new_with_memory_limit(File::open(actual)?,sevenz_rust2::Password::empty(),64*1024)?;
            reader.set_thread_count(1);
            let names = reader.archive().files.iter().filter(|f| !f.is_directory && !f.is_anti_item).map(|f|f.name.as_str());
            let mut remaining = 128u64 << 20;
            records(names, count)?.import(fields, |name| {
                let entries=&reader.archive().files;
                let i=entries.iter().position(|f|f.name==name).context("ComicInfo.xml이 없습니다.")?;
                let size = entries.iter().take(i+1).fold(0u64,|n,f|n.saturating_add(f.size));
                ensure!(entries[i].size <= packed::MAX_XML && size <= remaining,"만화의 서지 정보가 너무 큽니다.");
                remaining -= size;
                Ok(String::from_utf8(reader.read_file(name)?)?)
            })?;
        }
        "pdf" if info.len()<=leaf::preview_bytes::MAX => {
            for (key, value) in super::metadata::document::catalogue(&actual)? {
                set(fields, key, &value);
            }
            if let Some(rights) = fields.get("rights").cloned() {
                set(fields, "notes", &rights);
            }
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
    fn collections_only_import_matching_metadata_and_editing_remains_strict() -> Result<()> {
        let names = ["one/ComicInfo.xml", "two/ComicInfo.xml", "1.jpg", "2.heif", ".old/ComicInfo.xml"];
        let mut pages = 0;
        let mut fields = Fields::new();
        records(names.into_iter(), Some(&mut pages))?.import(&mut fields, |name| {
            Ok(format!("<ComicInfo><Title>{name}</Title><Series>Set</Series><CommunityRating>3.5</CommunityRating></ComicInfo>"))
        })?;
        assert_eq!(pages, 2);
        assert_eq!(fields["series"], "Set");
        assert_eq!(fields["rating"], "7");
        assert!(!fields.contains_key("title"));
        assert!(records(names.into_iter(), None).is_err());
        assert!(records(["a/ComicInfo.xml", "a/COMICINFO.XML"].into_iter(), Some(&mut pages)).is_err());
        let mut different = Fields::new();
        records(names.into_iter(), Some(&mut pages))?.import(&mut different, |name| {
            let score = if name.starts_with("one") { 4 } else { 5 };
            Ok(format!("<ComicInfo><CommunityRating>{score}</CommunityRating></ComicInfo>"))
        })?;
        assert!(different.is_empty());
        Ok(())
    }

    #[test]
    fn documents_keep_partial_dates_roles_and_existing_catalog_values()->Result<()> {
        let mut fields=Fields::new();
        set(&mut fields,"title","수정한 제목");
        let xml = "<ComicInfo><Title>원본</Title><Year>2025</Year><Colorist>채색</Colorist><Manga>YesAndRightToLeft</Manga></ComicInfo>";
        records(["ComicInfo.xml"].into_iter(), None)?.import(&mut fields, |_| Ok(xml.to_owned()))?;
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

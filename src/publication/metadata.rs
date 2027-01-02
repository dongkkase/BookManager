//! Metadata shared by the editor, native file writers and the existing catalogue.
use super::{extension,info::{self,Fields},markup,packed};
use anyhow::{Context,Result,ensure};
use std::{path::Path,fs::File};
use zip::ZipArchive;
mod schema;
pub(super) mod comic;
pub(crate) use comic::{AGES,age as comic_age};
pub(super) mod epub;
pub(super) mod document;
pub(crate) use schema::*;

pub fn get<'a>(fields:&'a Fields,k:&str)->&'a str {
    fields.get(k).map(String::as_str).unwrap_or("")
}

pub(super) fn xml_text(text:&str)->Result<String> {
    ensure!(!text.chars().any(|c|c.is_control() && !matches!(c,'\n'|'\r'|'\t') || matches!(c,'\u{fffe}'|'\u{ffff}')),
        "메타데이터에 저장할 수 없는 문자가 있습니다.");
    Ok(text.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;"))
}

pub fn publish_date(fields:&Fields)->String {
    ["year","month","day"].into_iter().filter_map(|key|{
        let value=get(fields,key).trim();
        if value.is_empty() {None} else if key=="year" {Some(value.to_string())} else {Some(format!("{value:0>2}"))}
    }).collect::<Vec<_>>().join("-")
}

pub fn split_date(fields:&mut Fields,date:&str) {
    let parts=date.trim().split(['T',' ']).next().unwrap_or_default();
    for (key,value) in ["year","month","day"].into_iter().zip(parts.split(['-','/','.'])) {
        if let Ok(n)=value.parse::<u32>() {fields.insert(key,n.to_string());}
    }
}

pub fn supported(path:&Path,size:u64)->Option<Key> {
    match extension(path).as_str() {
        "rar"|"cbr"=>Some("RAR·CBR 원본에는 메타데이터를 기록할 수 없습니다."),
        "pdf" if size>leaf::preview_bytes::MAX=>Some("PDF는 1 GiB까지 기록합니다."),
        "txt"=>None,
        _ if super::can_rate(path)=>None,
        _=>Some("현재 형식은 메타데이터 읽기만 가능합니다."),
    }
}

pub fn read(path:&Path)->Result<Fields> {
    let mut fields=Fields::new();
    let media=Media::of(path);
    if media==Media::Pdf {return document::read(path);}
    let result=info::supplement(path,&mut fields);
    if media!=Media::Audio || super::can_rate(path) {result?;}
    if let Some(date)=fields.get("publish_date").cloned() {split_date(&mut fields,&date);}
    if media==Media::Audio && !fields.contains_key("series") && let Some(album)=fields.get("album").cloned() {
        fields.insert("series",album);
    }
    Ok(fields)
}

pub fn write(path:&Path,dest:&Path,fields:&Fields,before:&Fields,cover:Option<&super::artwork::Candidate>)->Result<(Fields,Option<super::artwork::Adjustment>)> {
    let media=Media::of(path);
    ensure!(path!=dest && supported(path,path.metadata()?.len()).is_none(),"이 파일은 읽기 전용입니다.");
    let mut patch=Fields::new();
    for k in media.keys() {
        let value=get(fields,k).trim();
        if value==get(before,k) {continue;}
        ensure!(value.chars().count()<=if k=="summary" {65536} else {4096},
            "{}의 길이를 줄여 주세요.",media.label(k));
        ensure!(!value.contains('\0'),"메타데이터에 사용할 수 없는 문자가 있습니다.");
        if k=="rating" && !value.is_empty() {
            ensure!(value.parse::<f64>().is_ok_and(|n|(0.0..=10.).contains(&n)),"평점은 0점부터 10점까지 입력하세요.");
        }
        patch.insert(k,value.to_owned());
    }
    let mut adjustment=None;
    match media {
        Media::Comic => {
            // The old ComicZip writer stored UTC to whole seconds without a
            // suffix. These are save timestamps, independent of publication.
            let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let added = get(before, "added").trim();
            // Use the legacy spelling on save even if the original tag
            // was lowercase, keeping its date and attributes.
            patch.insert("added", if added.is_empty() || added.eq_ignore_ascii_case("null") {
                now.clone()
            } else { added.to_owned() });
            patch.insert("modified", now);
            comic::write(path, dest, &patch)?;
        }
        Media::Book=>adjustment=epub::write(path,dest,fields,&patch,cover)?,
        Media::Pdf=>document::write(path,dest,fields,&patch)?,
        Media::Audio=>super::sound::write(path,dest,fields,&patch,cover)?,
        Media::Text=>anyhow::bail!("텍스트 파일은 원본에 기록하지 않습니다."),
    }
    let result=read(dest).context("기록한 메타데이터를 다시 열 수 없습니다.")?;
    Ok((result,adjustment))
}

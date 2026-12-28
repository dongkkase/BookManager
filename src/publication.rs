//! Container-specific metadata edits. Only write to a verified temporary file.
pub mod info;
pub(crate) mod artwork;
pub(crate) mod metadata;
mod markup;
pub(crate) mod packed;
pub(crate) mod optimize;
mod pdf;
mod seven;
mod sound;
pub(crate) mod replace;

use anyhow::{Result, ensure};
use std::{fs::File, path::Path};
use zip::ZipArchive;

pub(crate) fn extension(path: &Path) -> String {
    path.extension().and_then(|s|s.to_str()).unwrap_or_default().to_ascii_lowercase()
}

pub fn can_rate(path: &Path) -> bool {
    matches!(extension(path).as_str(), "epub"|"zip"|"cbz"|"cb7"|"7z"|"pdf"|"aac"|"aif"|"aiff"|"flac"
        |"m4a"|"m4b"|"mp3"|"oga"|"ogg"|"opus"|"wav"|"wave")
}

pub fn write_rating(path: &Path, dest: &Path, score: u8) -> Result<()> {
    ensure!((1..=10).contains(&score) && path != dest, "평점과 파일을 확인해 주세요.");
    let ext = extension(path);
    match ext.as_str() {
        "epub"|"zip"|"cbz" => {
            let mut zip = ZipArchive::new(File::open(path)?)?;
            let (name, xml) = if ext == "epub" {
                ensure!(!zip.file_names().any(|s|s.eq_ignore_ascii_case("META-INF/signatures.xml")),
                    "서명된 EPUB은 수정하지 않습니다.");
                let name = markup::package(&mut zip)?;
                let old = packed::read_text(&mut zip,&name)?;
                (name, markup::epub_rating(&old,score)?)
            } else if let Some(name) = markup::comic_name(zip.file_names())? {
                let old = packed::read_text(&mut zip,&name)?;
                (name, markup::comic_rating(&old,score)?)
            } else {
                let converted=metadata::comic::legacy_zip(&mut zip)?;
                ("ComicInfo.xml".into(), markup::comic_rating(&converted,score)?)
            };
            drop(zip);
            packed::replace(path,dest,[(name,xml.into_bytes())].into())
        }
        "7z"|"cb7" => seven::rate(path,dest,score),
        "pdf" => pdf::rate(path,dest,score),
        _ => sound::rate(path,dest,&ext,score),
    }?;
    let mut verified = info::Fields::new();
    info::scan(dest, &mut verified)?;
    ensure!(verified.get("rating").and_then(|value| value.parse::<f64>().ok()) == Some(f64::from(score)),
        "저장한 파일의 평점을 서재에서 다시 확인하지 못했습니다.");
    Ok(())
}

#[cfg(test)]
mod tests;

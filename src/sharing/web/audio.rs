use super::{Session,catalog};
use anyhow::Result;
use lofty::prelude::{Accessor,AudioFile,TaggedFileExt};
use serde_json::{Value,json};
use std::{fs::File,io::BufReader,path::Path};
use base64::{Engine as _,engine::general_purpose::STANDARD};

pub(super) fn metadata(service:&Session,path:&Path,file:File)->Result<Value> {
    let mut value=json!({"title":path.file_stem().unwrap_or_default().to_string_lossy(),"artworkDataUrl":""});
    if let Ok(parsed)=lofty::probe::Probe::new(BufReader::new(file)).guess_file_type().and_then(|probe|
        probe.read().map_err(std::io::Error::other)) {
        let props=parsed.properties();
        value["durationSeconds"]=json!(props.duration().as_secs_f64());
        value["sampleRateHz"]=json!(props.sample_rate());
        value["channels"]=json!(props.channels());
        value["bitrateBitsPerSecond"]=json!(props.audio_bitrate().map(|v|v.saturating_mul(1000)));
        if let Some(tag)=parsed.primary_tag().or_else(||parsed.first_tag()) {
            if let Some(title)=tag.title() {value["title"]=json!(title);}
            value["artist"]=json!(tag.artist());
            value["album"]=json!(tag.album());
            value["genre"]=json!(tag.genre());
            value["trackNumber"]=json!(tag.track());
            value["trackTotal"]=json!(tag.track_total());
            value["discNumber"]=json!(tag.disk());
            if let Some(pic)=tag.pictures().iter().find(|pic|pic.data().len()<=8<<20) {
                let mime=pic.mime_type().map(|m|m.as_str()).unwrap_or("image/jpeg");
                if matches!(mime,"image/jpeg"|"image/png"|"image/webp"|"image/gif") {
                    value["artworkDataUrl"]=json!(format!("data:{mime};base64,{}",STANDARD.encode(pic.data())));
                }
            }
        }
    }
    let db=service.link.read()?;
    let display=service.scope.display(path)?;
    if let Some(key)=crate::shared::file_key(&db,&display)? {
        db.query_row("SELECT * FROM files WHERE path=?",[key],|row|{
            if catalog::field(row,"metadata_override")=="1" {
                for (target,column) in [("title","title"),("album","album"),("albumArtist","album_artist"),
                    ("artist","writer"),("writer","writer"),("composer","composer"),("publisher","publisher"),
                    ("genre","genre"),("tags","tags"),("description","summary")] {
                    value[target]=json!(catalog::field(row,column));
                }
            }
            Ok(())
        })?;
    }
    Ok(value)
}

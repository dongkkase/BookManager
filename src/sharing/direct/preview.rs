use super::*;
use super::{browse::Target,files::{Entry,Shelf}};
use crate::sharing::catalog;
use base64::{engine::general_purpose::STANDARD,Engine as _};
use rusqlite::{Connection,OptionalExtension,Row,types::ValueRef};
use std::{io::{Read,Cursor},path::Path};

const FIELDS:&[(&str,&str)]=&[
    ("Title","title"),("Series","series"),("SeriesGroup","series_group"),("Volume","volume"),
    ("Number","number"),("Writer","writer"),("Creator","creators"),("Penciller","penciller"),
    ("Inker","inker"),("Colorist","colorist"),("Letterer","letterer"),("CoverArtist","cover_artist"),
    ("Editor","editor"),("Publisher","publisher"),("Imprint","imprint"),("Genre","genre"),
    ("Count","volume_count"),("PageCount","page_count"),("Format","format"),("Manga","manga"),
    ("LanguageISO","language"),("CommunityRating","rating"),("AgeRating","age_rating"),("Summary","summary"),
    ("Characters","characters"),("Teams","teams"),("Locations","locations"),("StoryArc","story_arc"),
    ("Tags","tags"),("Notes","notes"),("Web","web"),("ISBN","isbn"),
    ("Resolution","resolution"),
];

fn record(row:&Row<'_>,entry:&Entry)->bool {
    let size=catalog::field(row,"size").parse::<u64>().ok();
    let time=catalog::field(row,"mtime").parse::<f64>().unwrap_or_default();
    let modified=entry.rev["mtimeMs"].as_f64().unwrap_or(-1.);
    size==Some(entry.meta.len()) && time>0. && ((time-modified).abs()<1. || (time*1000.-modified).abs()<1.)
}

fn metadata(row:&Row<'_>)->Value {
    let mut data=json!({});
    let mut bytes=2;
    for &(name,key) in FIELDS {
        let value=match row.get_ref(key) {
            Ok(ValueRef::Integer(v))=>json!(v),
            Ok(ValueRef::Real(v)) if v.is_finite()=>json!(v),
            Ok(ValueRef::Text(text))=>{
                let text=String::from_utf8_lossy(text);
                if text.trim().is_empty(){continue;}
                let cap=if matches!(name,"Summary"|"Notes"){8192}else{2048};
                let mut remaining:usize=cap;
                Value::from(text.trim().chars().take_while(|ch|{
                    if remaining<ch.len_utf16(){return false;}
                    remaining-=ch.len_utf16();
                    true
                }).collect::<String>())
            }
            _=>continue,
        };
        bytes+=value.to_string().len()+name.len()+4;
        if bytes>65536 {break;}
        data[name]=value;
    }
    let date=catalog::field(row,"publish_date");
    let parts=date.split('-').collect::<Vec<_>>();
    if bytes<65460 && parts.len()<=3 && parts[0].len()==4 && parts.iter().all(|p|!p.is_empty() && p.bytes().all(|b|b.is_ascii_digit()))
        && parts.iter().skip(1).all(|p|p.len()<=2) {
        data["Year"]=parts[0].into();
        if let Some(&m)=parts.get(1).filter(|n|matches!(n.parse::<u8>(),Ok(1..=12))) {
            data["Month"]=m.into();
            if let Some(&d)=parts.get(2).filter(|n|matches!(n.parse::<u8>(),Ok(1..=31))) {data["Day"]=d.into();}
        }
    }
    if data.as_object().is_some_and(|map|!map.is_empty()){data}else{Value::Null}
}

fn thumbnail(link:&Shared,path:&str)->Option<Value> {
    let (real,file)=link.readive_thumbnail(Path::new(path)).ok()?;
    let meta=file.metadata().ok()?;
    if meta.len()==0 || meta.len()>512*1024 {return None;}
    let before=files::revision(&real,&meta).ok()?;
    let mut data=Vec::new();
    file.take(meta.len()+1).read_to_end(&mut data).ok()?;
    if data.len() as u64!=meta.len() || files::revision(&real,&real.symlink_metadata().ok()?).ok()?!=before {return None;}
    let fmt=image::guess_format(&data).ok()?;
    if !matches!(fmt,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::Bmp|image::ImageFormat::WebP|image::ImageFormat::Gif){return None;}
    let (w,h)=image::ImageReader::with_format(Cursor::new(&data),fmt).into_dimensions().ok()?;
    if w==0 || h==0 || w>2048 || h>2048 {return None;}
    Some(json!({"mimeType":fmt.to_mime_type(),"width":w,"height":h,"byteLength":data.len(),
        "sha256":hash(&data),"base64":STANDARD.encode(data)}))
}

fn details(db:&Connection,shelf:&Shelf,link:&Shared,entry:&Entry)->Result<(Value,Value,Value)> {
    if entry.meta.is_file() {
        if let Some(key)=crate::shared::file_key(db,&entry.path)? {
            let result=db.prepare_cached("SELECT * FROM files WHERE path=?1")?.query_row([key],|row|{
                Ok(record(row,entry).then(||(metadata(row),thumbnail(link,&catalog::field(row,"thumb_path")).unwrap_or_default())))
            }).optional()?.flatten();
            if let Some((data,thumb))=result {return Ok((data,thumb,Value::Null));}
        }
    } else {
        let prefix=format!("{}{}",entry.path.to_string_lossy(),std::path::MAIN_SEPARATOR)
            .replace('\\',"\\\\").replace('%',"\\%").replace('_',"\\_");
        let mut query=db.prepare_cached("SELECT path, size, mtime, thumb_path FROM files
            WHERE path LIKE ?1 ESCAPE '\\' AND thumb_path IS NOT NULL AND thumb_path<>'' ORDER BY path LIMIT 32")?;
        let mut rows=query.query([format!("{prefix}%")])?;
        while let Some(row)=rows.next()? {
            let path=catalog::field(row,"path");
            let Ok(child)=shelf.locate(Path::new(&path)) else{continue;};
            if !child.path.starts_with(&entry.path) || !child.meta.is_file() || !record(row,&child){continue;}
            let Some(thumb)=thumbnail(link,&catalog::field(row,"thumb_path")) else{continue;};
            if child.verify(shelf).is_err(){continue;}
            return Ok((Value::Null,thumb,json!({"path":child.relative,"identity":child.rev})));
        }
    }
    Ok((Value::Null,Value::Null,Value::Null))
}

impl Session {
    pub(super) fn preview(&self,db:&Connection,shelf:&Shelf,target:Target,id:&str,path:&str)->Result<Value> {
        let single=|entry:&Entry|->Result<Value>{
            let (metadata,thumbnail,representative)=details(db,shelf,&self.link,entry)?;
            entry.verify(&self.shelf()?)?;
            let version=hash(serde_json::to_vec(&json!({"version":1,"scope":entry.root.permission["approvalId"],
                "source":entry.rev,"representative":representative,"metadata":metadata,"thumbnail":thumbnail["sha256"]}))?);
            Ok(json!({"path":path,"sourceVersion":version,"metadata":metadata,"thumbnail":thumbnail}))
        };
        match target {
            Target::Single(entry)=>single(&entry),
            Target::Group(mut list)=>{
                list.sort_by_key(|item|item.directory);
                for item in list.iter().take(200) {
                    if let Ok(real)=shelf.locate(&item.path) && let Ok(mut value)=single(&real) && value["thumbnail"].is_object() {
                        value["metadata"]=Value::Null;
                        return Ok(value);
                    }
                }
                Ok(json!({"path":path,"sourceVersion":hash(format!("{id}:{path}:empty")),"metadata":null,"thumbnail":null}))
            }
        }
    }
}

//! Only new/changed files or an explicit metadata request need decoding. Keep
//! the write transaction short by preparing the rows in a temporary table.
use super::*;
use crate::{art,publication::{extension,info::{self,Fields}}};
use image::codecs::jpeg::JpegEncoder;
use rayon::prelude::*;

fn cover(path:&Path)->Option<Vec<u8>> {
    let image=art::local_cover(path)?;
    let size=image.size(0);
    let mut rgb=Vec::new();
    for px in image.as_bytes(0)?.as_chunks::<4>().0 {rgb.extend([px[2],px[1],px[0]]);}
    let mut data=Vec::new();
    JpegEncoder::new_with_quality(&mut data,88).encode(&rgb,size.width.0 as u32,size.height.0 as u32,image::ExtendedColorType::Rgb8).ok()?;
    Some(data)
}

#[derive(Default)]
pub(super) struct Thumbnails {
    pending:Vec<tempfile::TempPath>,
}

impl Thumbnails {
    fn stage(&mut self,link:&Shared,bytes:&[u8],old:&str)->Result<String> {
        use std::io::Write;
        let folder=link.0.source.join("thumbnails");
        ensure!(!folder.is_symlink(),"표지 폴더를 확인하세요.");
        fs::create_dir_all(&folder)?;
        let old=Path::new(old);
        if old.parent()==Some(folder.as_path()) && old.symlink_metadata().is_ok_and(|m|m.is_file() && m.len()==bytes.len() as u64)
            && fs::read(old).is_ok_and(|v|v==bytes) {return key(old);}
        let mut file=tempfile::Builder::new().prefix("bm-cover-").suffix(".jpg").tempfile_in(folder)?;
        file.write_all(bytes)?;
        let path=key(file.path())?;
        self.pending.push(file.into_temp_path());
        Ok(path)
    }

    pub fn save(mut self) {
        for p in self.pending.drain(..) {let _=p.keep();}
    }
}

struct Target<'a> {
    index: usize,
    entry:&'a Entry,
    path:String,
    previous:String,
    want_cover:bool,
}

#[derive(Default)]
struct Parsed {
    fields:Fields,
    cover:Option<Vec<u8>>,
    failed:bool,
}

fn extract(target:&Target)->Parsed {
    std::panic::catch_unwind(||{
        let path=Path::new(&target.path);
        let mut fields=Fields::new();
        let failed=info::scan(path,&mut fields).is_err();
        let cover=if target.want_cover {cover(path)} else {None};
        Parsed{fields,cover,failed}
    }).unwrap_or_else(|_|Parsed{failed:true,..Default::default()})
}

pub(super) fn prepare(db:&Connection,files:&[Entry],force:bool,optimize:bool,stage:&mut Stage,report:&mut Report)->Result<Thumbnails> {
    db.execute_batch("CREATE TEMP TABLE parsed(path TEXT PRIMARY KEY,ms REAL,bytes INTEGER,data TEXT,cover TEXT,has_info INTEGER,birth REAL)")?;
    let mut thumbs=Thumbnails::default();
    let mut current=db.prepare("SELECT path,coalesce(size,-1),coalesce(mtime,0),coalesce(thumb_path,''),
        coalesce(cover_override_path,''),coalesce(has_metadata,0),coalesce(metadata_override,0)
        FROM files WHERE path IN (?1,?2) ORDER BY path=?1 DESC LIMIT 1")?;
    let mut add=db.prepare("INSERT INTO temp.parsed VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
    let threads=std::thread::available_parallelism().map_or(1,|n|n.get().clamp(1,3));
    let pool=rayon::ThreadPoolBuilder::new().num_threads(threads).build()?;
    let mut processed=0;
    for chunk in files.chunks(64) {
        let mut batch=Vec::new();
        stage.tick()?;
        stage.progress.optimizing(&chunk[0].path, processed, files.len());
        for (index, entry) in chunk.iter().enumerate() {
            let mut target=Target{index:processed + index,entry,path:entry.path.clone(),previous:String::new(),want_cover:true};
            let mut rows=current.query(params![entry.path,entry.path.nfc().collect::<String>()])?;
            if let Some(r)=rows.next()? {
                let ms=r.get::<_,f64>(2)?;
                target.path=r.get(0)?;
                target.previous=r.get(3)?;
                let has_custom=!r.get_ref(4)?.as_str()?.is_empty();
                let changed=!entry.same(r.get::<_,f64>(1)? as u64,if ms>=1e11 {ms} else {ms*1000.});
                target.want_cover=!has_custom && (force || changed || target.previous.is_empty()
                    || (optimize && !Path::new(&target.previous).is_file()));
                if !force && !changed && (!optimize || (r.get::<_,bool>(5)? || r.get::<_,bool>(6)?)
                    && (!target.want_cover || !art::native_cover_format(&extension(Path::new(&target.path)).to_ascii_uppercase()))) {
                    stage.sample(target.index, entry);
                    continue;
                }
            }
            batch.push(target);
        }
        for group in batch.chunks(threads*2) {
            stage.tick()?;
            stage.progress.optimizing(&group[0].entry.path, group[0].index, files.len());
            let result=pool.install(||group.par_iter().map(extract).collect::<Vec<_>>());
            for (item,value) in group.iter().zip(result) {
                let e=item.entry;
                let latest=Entry::read(Path::new(&item.path))?;
                ensure!(e.same(latest.size,latest.modified),"읽는 동안 도서가 바뀌었습니다. 다시 갱신하세요.");
                let cover=if let Some(bytes)=&value.cover {
                    report.covers+=1;
                    Some(thumbs.stage(stage.link,bytes,&item.previous)?)
                } else {None};
                stage.progress.preview(Path::new(&item.path),value.cover);
                let has=value.fields.keys().any(|&k|matches!(k,"title"|"writer"|"genre"|"series"|"publisher"|"album"|"summary"|"rating"));
                add.execute(params![item.path,e.modified,e.size,serde_json::to_string(&value.fields)?,cover,has,e.created])?;
                report.processed+=1;
                report.failed+=usize::from(value.failed);
            }
        }
        processed+=chunk.len();
    }
    Ok(thumbs)
}

pub(super) fn apply(db:&Connection)->Result<()> {
    const DATA:&[&str]=&["title","writer","genre","publisher","page_count","rating","series","series_group","volume",
        "number","creators","imprint","volume_count","format","manga","language","age_rating","publish_date","summary",
        "characters","teams","locations","story_arc","tags","notes","web","isbn","book_type","penciller","inker","colorist",
        "letterer","cover_artist","editor","album","album_artist","composer","duration_seconds","bitrate","sample_rate",
        "codec","container","channels","track_number","track_total","disc_number","disc_total","mime_type"];
    let fields=db.prepare("SELECT * FROM files LIMIT 0")?;
    let names=fields.column_names();
    let mut columns=String::new();
    let mut params=String::new();
    let mut assignments=String::new();
    for &name in DATA.iter().filter(|c|names.contains(c)) {
        columns.push_str(&format!(",{name}"));
        params.push_str(&format!(",json_extract(?5,'$.{name}')"));
        // Audio metadata overrides protect edits, not old measurements.
        if name != "format" && crate::publication::metadata::TECH.contains(&name) {
            assignments.push_str(&format!(",{name}=coalesce(excluded.{name},files.{name})"));
            continue;
        }
        let override_rating = if name == "rating" && names.contains(&"rating_override") {
            "WHEN coalesce(files.rating_override,'')<>'' THEN files.rating_override"
        } else { "" };
        assignments.push_str(&format!(",{name}=CASE {override_rating} WHEN coalesce(files.metadata_override,0)=1 THEN files.{name}
            ELSE coalesce(excluded.{name},files.{name}) END"));
    }
    if names.contains(&"added_at") {
        columns.push_str(",added_at");
        params.push_str(",?8");
    }
    let mut update=db.prepare(&format!("INSERT INTO files(path,mtime,size,ext,thumb_path,has_metadata{columns})
        VALUES(?1,?2,?3,?4,?6,?7{params}) ON CONFLICT(path) DO UPDATE SET
        size=excluded.size,mtime=excluded.mtime,ext=excluded.ext,
        thumb_path=CASE WHEN coalesce(files.cover_override_path,'')<>'' THEN files.thumb_path ELSE coalesce(excluded.thumb_path,files.thumb_path) END,
        has_metadata=max(coalesce(files.has_metadata,0),excluded.has_metadata){assignments}"))?;
    let mut q=db.prepare("SELECT path,ms/1000.0,bytes,data,cover,has_info,birth FROM temp.parsed")?;
    let mut rows=q.query([])?;
    while let Some(r)=rows.next()? {
        let path=r.get_ref(0)?.as_str()?;
        let ext=format!(".{}",extension(Path::new(path)));
        let values=params![path,r.get::<_,f64>(1)?,r.get::<_,i64>(2)?,ext,r.get_ref(3)?.as_str()?,r.get::<_,Option<String>>(4)?,r.get::<_,bool>(5)?,r.get::<_,f64>(6)?];
        update.execute(&values[..update.parameter_count()])?;
    }
    db.execute_batch("UPDATE reading_file_activity SET added_at=coalesce(strftime('%Y-%m-%dT%H:%M:%fZ',p.birth/1000.,'unixepoch'),added_at),
        updated_at=max(coalesce(strftime('%Y-%m-%dT%H:%M:%fZ',p.ms/1000.,'unixepoch'),''),coalesce(metadata_updated_at,''))
        FROM temp.parsed p WHERE p.path=reading_file_activity.path AND p.birth>0")?;
    Ok(())
}

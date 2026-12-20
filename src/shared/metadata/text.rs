use super::*;
use std::io::Read;
use sha2::{Digest,Sha256};

#[derive(Clone,Debug,PartialEq)]
pub(super) struct Record {
    pub metadata:Value,
    pub record:Value,
    pub cover:String,
    updated:String,
}

pub(super) fn digest(path:&Path,stamp:&Identity,p:&Job)->Result<String> {
    ensure!(extension(path)=="txt","텍스트 파일만 해시로 연결할 수 있습니다.");
    text_digest(path,stamp,p)
}

pub(crate) fn text_digest(path:&Path,stamp:&Identity,p:&Job)->Result<String> {
    check(path,stamp)?;
    let mut file=fs::File::open(path)?;
    ensure!(file.metadata()?.is_file(),"일반 텍스트 파일이 아닙니다.");
    let mut hash=Sha256::new();
    let mut data=vec![0u8;128<<10];
    loop {
        ensure!(!p.stopped(),"작업 중단");
        let len=file.read(&mut data)?;
        if len==0 {break;}
        hash.update(&data[..len]);
    }
    check(path,stamp)?;
    Ok(hex_digest(&hash.finalize()))
}

pub(crate) fn hex_digest(data:&[u8])->String {
    use std::fmt::Write;
    let mut hex=String::with_capacity(data.len()*2);
    for byte in data {write!(hex,"{byte:02x}").unwrap();}
    hex
}

pub(super) fn read(db:&Connection,hash:&str)->Result<Option<Record>> {
    if !paths::has(db,"text_metadata","content_hash")? {return Ok(None);}
    let result=db.query_row("SELECT metadata_json,record_json,cover_path,updated_at FROM text_metadata WHERE content_hash=?1",
        [hash],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).optional()?;
    let Some((metadata,record,cover,updated))=result else {return Ok(None);};
    ensure!(metadata.len()+record.len()<=16<<20,"기존 TXT 정보가 너무 큽니다.");
    let metadata:Value=serde_json::from_str(&metadata)?;
    let record:Value=serde_json::from_str(&record)?;
    ensure!(metadata.is_object() && record.is_object(),"TXT 메타데이터가 올바르지 않습니다.");
    Ok(Some(Record{metadata,record,cover,updated}))
}

pub(super) fn link(db:&Connection,path:&Path)->Result<Option<String>> {
    if !paths::has(db,"text_metadata_paths","path")? {return Ok(None);}
    let file=key(path)?;
    Ok(db.query_row("SELECT content_hash FROM text_metadata_paths WHERE path IN (?1,?2,?3) ORDER BY path=?1 DESC LIMIT 1",
        params![path.to_str(),file,file.nfc().collect::<String>()],|r|r.get(0)).optional()?)
}

// Editing one copy of a TXT must not rewrite the metadata for the other
// copies sharing its old hash. A pre-existing destination hash owns its data.
pub(super) fn reconnect(tx:&Transaction,path:&Path,after:&Identity,previous:&str,current:&str)->Result<()> {
    if previous==current {return Ok(());}
    let Some(linked)=link(tx,path)? else {return Ok(());};
    ensure!(linked==previous,"서재와 원본 내용이 다릅니다. 파일 정보를 새로고침하세요.");
    let key=file_key(tx,path)?.unwrap_or(key(path)?);
    if read(tx,current)?.is_none() {
        let old=read(tx,previous)?.context("기존 TXT의 메타데이터 연결을 확인하세요.")?;
        let mut row=old.record;
        row["path"]=json!(key);
        row["size"]=json!(after.size);
        row["mtime"]=json!(after.modified_time());
        tx.execute("INSERT INTO text_metadata(content_hash,metadata_json,record_json,cover_path,updated_at)
            VALUES(?1,?2,?3,?4,?5)",params![current,old.metadata.to_string(),row.to_string(),old.cover,now()])?;
    }
    ensure!(tx.execute("UPDATE text_metadata_paths SET content_hash=?1
        WHERE path IN (?2,?3,?4) AND content_hash=?5",params![current,key,key.nfc().collect::<String>(),
            key.nfd().collect::<String>(),previous])?==1,"기존 TXT 메타데이터 경로가 달라졌습니다.");
    Ok(())
}

pub(super) struct Related {
    path:PathBuf,
    stamp:Identity,
    row:Value,
}

pub(super) fn related(db:&Connection,path:&Path,hash:&str,p:&Job)->Result<Vec<Related>> {
    let mut stmt=db.prepare("SELECT path FROM text_metadata_paths WHERE content_hash=?1")
        .context("기존 앱에서 TXT 메타데이터를 사용할 수 있는지 확인하세요.")?;
    let entries=stmt.query_map([hash],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    let mut items=vec![];
    for name in entries {
        let other=PathBuf::from(name);
        if snapshot::key(path)==snapshot::key(&other) || !other.is_absolute() {continue;}
        ensure!(!p.stopped(),"작업 중단");
        if let Ok(Some(stamp))=identity(&other) && digest(&other,&stamp,p).is_ok_and(|v|v==hash)
            && let Ok(row)=record::row(db,&other) {
            items.push(Related{path:other,stamp,row});
        }
    }
    Ok(items)
}

pub(super) fn save(tx:&Transaction,draft:&Draft,hash:&str,fields:Option<&Fields>,row:&mut Value,related:&[Related],cover:Option<&Path>)->Result<()> {
    let old=draft.state.text.as_ref();
    let mut metadata=old.map(|v|v.metadata.clone()).unwrap_or_else(||json!({}));
    if let Some(fields)=fields {
        for k in Media::Text.keys() {metadata[Media::Text.legacy(k)]=json!(get(fields,k));}
    }
    let cover=cover.and_then(Path::to_str).unwrap_or_default();
    row["cover_override_path"]=json!(cover);
    row["thumb_path"]=json!(cover);
    let mut stored=old.map(|v|v.record.clone()).unwrap_or_else(||{
        if fields.is_none() && draft.state.row.is_object() && draft.state.linked.as_deref().is_none_or(|id|id==hash)
            && draft.state.row["size"]==row["size"] && draft.state.row["mtime"].as_f64().zip(row["mtime"].as_f64())
                .is_some_and(|(a,b)|(a-b).abs()<0.001) {draft.state.row.clone()} else {json!({})}
    });
    stored.as_object_mut().unwrap().extend(row.as_object().unwrap().clone());
    tx.execute("INSERT INTO text_metadata(content_hash,metadata_json,record_json,cover_path,updated_at)
        VALUES(?1,?2,?3,?4,?5) ON CONFLICT(content_hash) DO UPDATE SET metadata_json=excluded.metadata_json,
        record_json=excluded.record_json,cover_path=excluded.cover_path,updated_at=excluded.updated_at",
        params![hash,serde_json::to_string(&metadata)?,serde_json::to_string(&stored)?,cover,now()])?;
    let target=draft.state.row["path"].as_str().or_else(||row["path"].as_str()).context("TXT 경로가 없습니다.")?;
    tx.execute("INSERT INTO text_metadata_paths(path,content_hash) VALUES(?1,?2)
        ON CONFLICT(path) DO UPDATE SET content_hash=excluded.content_hash",params![target,hash])?;
    for other in related {
        if check(&other.path,&other.stamp).is_err() || link(tx,&other.path)?.as_deref()!=Some(hash)
            || record::row(tx,&other.path)?!=other.row {continue;}
        let mut copy=row.clone();
        copy["path"]=json!(key(&other.path)?);
        copy["size"]=json!(other.stamp.size);
        copy["mtime"]=json!(other.stamp.modified_time());
        record::store(tx,&copy,&other.row)?;
    }
    Ok(())
}

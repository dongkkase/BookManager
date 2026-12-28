use super::*;

pub(super) fn row(db:&Connection,path:&Path)->Result<Value> {
    use rusqlite::types::ValueRef;
    let Some(key)=file_key(db,path)? else {return Ok(Value::Null);};
    let mut stmt=db.prepare_cached("SELECT * FROM files WHERE path=?1")?;
    let data=stmt.query_row([key],|r|{
        let mut result=json!({});
        for (i,name) in r.as_ref().column_names().into_iter().enumerate() {
            let v=match r.get_ref(i)? {
                ValueRef::Integer(v)=>json!(v),ValueRef::Real(v)=>json!(v),
                ValueRef::Text(v)=>json!(String::from_utf8_lossy(v)),
                _=>Value::Null,
            };
            result[name]=v;
        }
        Ok(result)
    })?;
    Ok(data)
}

pub(super) fn display(v:&Value)->Option<String> {
    match v {
        Value::Number(n)=>Some(n.to_string()),
        Value::String(v)=>Some(v.clone()),
        _=>None,
    }
}

fn library_key(media:Media,k:Key)->Key {
    match (media,k) {
        (Media::Pdf,"rights")=>"notes",
        _=>k,
    }
}

pub(super) fn fill(media:Media,row:&Value,preserve_empty:bool,data:&mut Fields) {
    let tech=if media==Media::Audio {metadata::TECH} else {&[]};
    for k in media.keys().chain(tech.iter().copied()).chain(["publish_date"]) {
        if tech.contains(&k) && data.get(k).is_some_and(|v| !v.is_empty()) { continue; }
        if let Some(value)=display(&row[library_key(media,k)]) && (preserve_empty || !value.trim().is_empty()) {
            if k=="publish_date" {metadata::split_date(data,&value);}
            data.insert(k,value);
        }
    }
}

pub(super) fn build(media:Media,fields:&Fields,stamp:&Identity,path:&Path,rating_changed:bool)->Result<Value> {
    let mut row=json!({
        "path":key(path)?,"mtime":stamp.modified_time(),"size":stamp.size,"ext":format!(".{}",extension(path)),
        "book_type":media.kind(),"has_metadata":1,"metadata_override":i64::from(matches!(media,Media::Audio|Media::Text)),
        "publish_date":metadata::publish_date(fields),
        "creators":(["creator","producer","writer","editor"].iter().map(|k|get(fields,k)).filter(|s|!s.is_empty()).collect::<Vec<_>>().join(", ")),
    });
    for k in media.keys() {
        if matches!(k,"year"|"month"|"day"|"creator"|"producer"|"pdf_creation"|"pdf_modified"|"trapped") {continue;}
        row[library_key(media,k)]=json!(get(fields,k));
    }
    if rating_changed {row["rating_override"]=json!("");}
    match media {
        Media::Comic=>{row["comicinfo_version"]=json!(2);}
        Media::Audio=>{
            for &k in metadata::TECH {
                if let Some(value)=fields.get(k) {row[k]=json!(value);}
            }
            for (k,from) in [("volume","disc_number"),("number","track_number"),("volume_count","disc_total")] {
                row[k]=json!(get(fields,from));
            }
        }
        Media::Pdf=>if let Some(count)=fields.get("page_count") {row["page_count"]=json!(count);},
        _=>{}
    }
    Ok(row)
}

// Only keys made by build() can enter the SET list. Old library schemas may
// lack some columns. Their unrelated values, timestamps and links stay intact.
pub(super) fn store(db:&Connection,data:&Value,previous:&Value)->Result<()> {
    let schema=db.prepare_cached("SELECT * FROM files LIMIT 0")?;
    let mut data=data.clone();
    if let Some(path)=previous["path"].as_str() {data["path"]=json!(path);}
    let path=data["path"].as_str().context("파일 경로가 없습니다.")?;
    let mut columns=Vec::new();
    let mut source=Vec::new();
    let mut changes=Vec::new();
    for name in data.as_object().context("메타데이터를 확인하세요.")?.keys() {
        if schema.column_index(name).is_err() {continue;}
        ensure!(name.bytes().all(|c|c.is_ascii_lowercase() || c==b'_'),"잘못된 필드입니다.");
        columns.push(name.as_str());
        source.push(format!("json_extract(?1,'$.{name}')"));
        if name!="path" {changes.push(format!("{name}=excluded.{name}"));}
    }
    let sql=format!("INSERT INTO files({}) VALUES({}) ON CONFLICT(path) DO UPDATE SET {}",
        columns.join(","),source.join(","),changes.join(","));
    ensure!(db.execute(&sql,[serde_json::to_string(&data)?])?==1,"서재 정보가 저장되지 않았습니다.");
    if paths::has(db,"dup_target_index","full_path")? {
        let time=data["mtime"].as_f64().unwrap_or_default()*1000.;
        db.execute("UPDATE dup_target_index SET size=?1,mtime=?2 WHERE full_path IN (?3,?4,?5)",
            params![data["size"].as_i64(),time,path,path.nfd().collect::<String>(),path.nfc().collect::<String>()])?;
    }
    mark_metadata(db,path)
}

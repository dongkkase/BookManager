//! Path changes span the live catalog, existing sidecars and the private undo stack.
//! Only temp tables and the Rust profile get new schemas.
use super::*;
use crate::{files::engine::{Change,Plan,Remap},work::Progress};

mod removal;
mod names;
mod outputs;

pub(super) fn has(db:&Connection,table:&str,column:&str)->Result<bool> {
    let mut sql=db.prepare(&format!("SELECT * FROM {table} LIMIT 0"));
    match &mut sql {
        Ok(q)=>Ok(q.column_names().contains(&column)),
        Err(rusqlite::Error::SqliteFailure(_,Some(msg))) if msg.starts_with("no such table:")=>Ok(false),
        _=>Err(sql.unwrap_err().into()),
    }
}

pub(super) fn attach(db:&Connection,alias:&str,path:&Path)->Result<bool> {
    ensure!(!path.parent().is_some_and(|p|p.is_symlink()),"연결할 DB의 상위 폴더를 확인하세요.");
    if identity(path)?.is_none() {return Ok(false);}
    let file=path.to_str().context("DB 경로를 확인하세요.")?;
    for ext in ["-wal","-shm","-journal"] {identity(Path::new(&format!("{file}{ext}")))?;}
    db.execute(&format!("ATTACH DATABASE ?1 AS {alias}"),[file])?;
    Ok(true)
}

struct Database {
    db:Connection,
    columns:Vec<(&'static str,&'static str)>,
    _reader:fs::File,
    _paths:fs::File,
}

impl Database {
    fn open(link:&Shared,root:&Path)->Result<Self> {
        profile::ensure_private(root)?;
        let guard=profile::open_private(&root.join(".changes-lock"))?;
        guard.try_lock().context("다른 창에서 파일을 변경하는 중입니다.")?;
        let reader=profile::open_private(&root.join(".annotations-lock"))?;
        reader.try_lock().context("열린 뷰어를 닫고 다시 시도하세요.")?;
        let db=link.connect(true)?;
        let mut fields=vec![
            ("files","path"),("reading_states","file_path"),("reading_file_activity","path"),
            ("reading_list_members","path"),("reading_activity_events","path"),
            ("reading_daily_activity","path"),("reading_completions","path"),
            ("reading_wishlist","path"),("reading_collection_items","path"),
            ("text_metadata_paths","path"),("dup_target_index","target_folder"),
            ("dup_target_index","full_path"),("library_scan_state","library_path"),
            ("library_folders","library_path"),("library_folders","folder_path"),
            ("library_folders","parent_path"),
        ];
        if attach(&db,"content",&link.content_path()?)? {
            fields.extend([("content.documents","library_path"),("content.documents","path")]);
        }
        if attach(&db,"reader",&root.join("Reader.sqlite"))? {
            fields.extend([("reader.storage","book"),("reader.completed","book"),("reader.activity","book"),
                ("reader.archived_highlights","book")]);
        }
        if attach(&db,"catalog",&root.join("Catalog.sqlite"))? {
            fields.extend([("catalog.book_edits","path"),("catalog.members","path")]);
        }
        let file=root.join("Changes.sqlite");
        profile::open_private(&file)?;
        ensure!(attach(&db,"history",&file)?,"경로 이력 파일을 열 수 없습니다.");
        db.execute_batch("CREATE TABLE IF NOT EXISTS history.operations(
            seq INTEGER PRIMARY KEY,id TEXT NOT NULL UNIQUE,source TEXT NOT NULL,changes BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS history.directories(operation_id TEXT PRIMARY KEY
                REFERENCES operations(id) ON DELETE CASCADE,paths BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS history.favorite_labels(
                operation_id TEXT REFERENCES operations(id) ON DELETE CASCADE,
                list TEXT NOT NULL,path TEXT NOT NULL,occurrence INTEGER NOT NULL,name TEXT NOT NULL,
                PRIMARY KEY(operation_id,list,path,occurrence))")?;
        let mut columns=Vec::new();
        for (table,field) in fields {
            if has(&db,table,field)? {columns.push((table,field));}
        }
        Ok(Self{db,columns,_reader:reader,_paths:guard})
    }
}

fn roots(config:&Value)->Result<Vec<PathBuf>> {
    Ok(config["libraries"].as_array().context("서재 목록을 확인하세요.")?.iter()
        .filter_map(|v|v.as_str().map(PathBuf::from)).collect())
}

fn rename_favorite_labels(raw: &mut Value, map: &Remap, tx: &Transaction, operation: &str, undo: bool) -> Result<()> {
    use crate::files::engine::label;

    for field in ["favorites", "folder_favorites"] {
        let Some(entries) = raw.get_mut(field).and_then(Value::as_array_mut) else { continue };
        let mut occurrences = std::collections::HashMap::new();
        for item in entries {
            let Some(name) = item.get("name").and_then(Value::as_str) else { continue };
            let Some(before) = item.get("path").and_then(Value::as_str).map(|p| Path::new(p.trim())) else { continue };
            let Some(after) = map.find(before) else { continue };
            if before.file_name() == after.file_name() { continue; }
            // An alias in either list, including a second entry for the same
            // path, can already equal the destination's default label.
            let path = key(if undo { before } else { &after })?;
            let occurrence = occurrences.entry(path.clone()).or_insert(0usize);
            *occurrence += 1;
            if !name.nfc().eq(label(before).chars()) { continue; }
            if undo {
                if let Some(original) = tx.query_row(
                    "SELECT name FROM history.favorite_labels WHERE operation_id=?1 AND list=?2 AND path=?3 AND occurrence=?4",
                    params![operation, field, path, *occurrence], |row| row.get::<_, String>(0),
                ).optional()? {
                    item["name"] = Value::String(original);
                }
            } else {
                tx.execute("INSERT INTO history.favorite_labels VALUES(?1,?2,?3,?4,?5)",
                    params![operation, field, path, *occurrence, name])?;
                item["name"] = Value::String(label(&after));
            }
        }
    }
    Ok(())
}

fn remap_settings(raw:&mut Value,map:&Remap)->Result<()> {
    let update=|item:&mut Value, favorite: bool|->Result<()> {
        let v=if item.is_object() {
            let Some(p)=item.get_mut("path") else {return Ok(())};
            p
        } else {item};
        if let Some(new)=v.as_str().and_then(|s|map.find(Path::new(if favorite { s.trim() } else { s }))) {
            *v=Value::String(key(&new)?);
        }
        Ok(())
    };
    for name in ["libraries","dup_check_folders","library_entries","favorites","folder_favorites","folder_goto_history"] {
        if let Some(list)=raw.get_mut(name).and_then(Value::as_array_mut) {
            let favorite = matches!(name, "favorites" | "folder_favorites");
            for entry in list {update(entry, favorite)?;}
        }
    }
    for name in ["folder_last_path","last_folder_path","last_selected_folder_path","last_selected_library","last_library_move_target"] {
        if let Some(v)=raw.get_mut(name) {update(v, false)?;}
    }
    Ok(())
}

fn candidates(db:&Connection,plan:&Plan)->Result<bool> {
    db.execute_batch("CREATE TEMP TABLE targets(path TEXT PRIMARY KEY) WITHOUT ROWID;
        CREATE TEMP TABLE edits(before TEXT PRIMARY KEY,slot TEXT UNIQUE,after TEXT UNIQUE,name TEXT,root TEXT) WITHOUT ROWID;")?;
    if plan.rows.iter().any(|r|r.version.folder) {return Ok(false);}
    let mut add=db.prepare("INSERT OR IGNORE INTO temp.targets(path) VALUES(?1)")?;
    for row in &plan.rows {
        for path in [&row.from,&row.to] {
            let text=path.to_str().unwrap();
            add.execute([text])?;
            add.execute([text.nfd().collect::<String>()])?;
            add.execute([text.nfc().collect::<String>()])?;
        }
    }
    Ok(true)
}

fn references(v:&Value,map:&Remap)->bool {
    match v {
        Value::String(path)=>map.find(Path::new(path)).is_some(),
        Value::Array(list)=>list.iter().any(|v|references(v,map)),
        Value::Object(entries)=>entries.iter().any(|(k,v)|map.find(Path::new(k)).is_some() || references(v,map)),
        _=>false,
    }
}

fn columns(db:&Connection,fields:&[(&str,&str)],plan:&Plan,map:&Remap,roots:&[PathBuf],progress:&Progress)->Result<()> {
    let filter=if candidates(db,plan)? {" IN (SELECT path FROM temp.targets)"} else {" IS NOT NULL"};
    let reverse=Remap::build(&plan.rows.iter().map(Change::reverse).collect::<Vec<_>>());
    let mut add=db.prepare("INSERT INTO temp.edits VALUES(?1,?2,?3,?4,?5)")?;
    let timestamp=now();
    let mut local=false;
    for (i,&(table,col)) in fields.iter().enumerate() {
        progress.mark("연결된 기록 확인","",i,fields.len());
        ensure!(!progress.stopped(),"중단");
        db.execute_batch("DELETE FROM temp.edits")?;
        let mut query=db.prepare(&format!("SELECT DISTINCT {col} FROM {table} WHERE {col}{filter}"))?;
        let mut paths=query.query([])?;
        let mut count=0;
        let mut scanned=0;
        while let Some(row)=paths.next()? {
            scanned+=1;
            if scanned%1024==0 {ensure!(!progress.stopped(),"중단");}
            let text=row.get_ref(0)?.as_str()?;
            let before=Path::new(text);
            if let Some(to)=map.find(before) {
                let next=if table.starts_with("reader.") || table.starts_with("catalog.") {
                    to.to_string_lossy().nfd().collect::<String>()
                } else {key(&to)?};
                let root=if (table=="content.documents" && col=="path") || (table=="dup_target_index" && col=="full_path") {
                    let path=snapshot::key(&to);
                    roots.iter().filter(|p|path.starts_with(snapshot::key(p))).max_by_key(|p|p.components().count())
                        .map(|r|key(r)).transpose()?
                } else {None};
                let name=Path::new(&next).file_name().unwrap_or_default().to_string_lossy();
                let slot=format!("bm-change:{}-{count}",plan.id);
                add.execute(params![text,slot,next,name,root]).context("서재에 같은 이름으로 연결된 기록이 있습니다.")?;
                count+=1;
            } else {
                ensure!(reverse.find(before).is_none(),"대상 경로에 기존 독서 기록이나 서재 정보가 남아 있습니다.");
            }
        }
        if count==0 {continue;}
        let extra=match (table,col) {
            ("reading_states",_)=>format!(",revision=revision+1,updated_at='{}'",timestamp),
            ("library_folders","folder_path") if has(db,table,"name")?=>
                format!(",name=(SELECT name FROM temp.edits WHERE slot={table}.{col})"),
            ("dup_target_index","full_path")=>format!(",name=(SELECT name FROM temp.edits WHERE slot={table}.{col}),
                target_folder=COALESCE((SELECT root FROM temp.edits WHERE slot={table}.{col}),target_folder)"),
            ("content.documents","path") if has(db,table,"library_path")?=>
                format!(",library_path=COALESCE((SELECT root FROM temp.edits WHERE slot={table}.{col}),library_path)"),
            _=>String::new(),
        };
        db.execute_batch(&format!("UPDATE {table} SET {col}=(SELECT slot FROM temp.edits WHERE before={table}.{col})
            WHERE {col} IN (SELECT before FROM temp.edits);
            UPDATE {table} SET {col}=(SELECT after FROM temp.edits WHERE slot={table}.{col}){extra}
            WHERE {col} IN (SELECT slot FROM temp.edits);"))?;
        local|=table.starts_with("catalog.");
    }
    if fields.contains(&("reader.storage","book")) && has(db,"reader.legacy_annotations","source_id")? {
        // Keep the old key as a tombstone. The untouched Chromium store may
        // still refer to the former occupant of a path after a swap or undo.
        let mut q=db.prepare("SELECT book,field,source_id FROM reader.legacy_annotations")?;
        let mut rows=q.query([])?;
        let mut pending=Vec::new();
        while let Some(row)=rows.next()? {
            if let Some(to)=map.find(Path::new(row.get_ref(0)?.as_str()?)) {
                pending.push((to.to_string_lossy().nfd().collect::<String>(),row.get::<_,String>(1)?,row.get::<_,String>(2)?));
            }
        }
        let mut put=db.prepare("INSERT OR IGNORE INTO reader.legacy_annotations(book,field,source_id) VALUES(?1,?2,?3)")?;
        for (path,field,id) in pending {put.execute(params![path,field,id])?;}
    }
    if local {db.execute("UPDATE catalog.catalog_state SET revision=revision+1",[])?;}
    if has(db,"dup_cache","a_path")? {
        let mut stale=Vec::new();
        let mut q=db.prepare("SELECT rowid,a_path,match_data FROM dup_cache")?;
        let mut entries=q.query([])?;
        while let Some(row)=entries.next()? {
            let path=row.get_ref(1)?.as_str()?;
            let data=row.get_ref(2)?.as_str().unwrap_or("");
            if map.find(Path::new(path)).is_some() || serde_json::from_str(data).is_ok_and(|v|references(&v,map)) {
                stale.push(row.get::<_,i64>(0)?);
            }
        }
        let mut delete=db.prepare("DELETE FROM dup_cache WHERE rowid=?1")?;
        for id in stale {delete.execute([id])?;}
    }
    Ok(())
}

impl Shared {
    pub(crate) fn undo_paths(&self,root:&Path)->Result<(String,Vec<Change>)> {
        let file=root.join("Changes.sqlite");
        let message="실행 취소할 이름 변경이나 이동 기록이 없습니다.";
        identity(&file)?.context(message)?;
        let db=open_existing(&file,false)?;
        let source=self.0.source.to_str().context("서재 경로를 확인하세요.")?;
        let (id,data):(String,Vec<u8>)=db.query_row("SELECT id,changes FROM operations
            WHERE source=?1 ORDER BY seq DESC LIMIT 1",[source],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.context(message)?;
        let rows:Vec<Change>=serde_json::from_slice(&data)?;
        Ok((id,rows.into_iter().map(|row|row.reverse()).collect()))
    }

    pub(crate) fn change_paths(&self,root:&Path,plan:&Plan,undo:Option<&str>,progress:&Progress)->Result<Remap> {
        ensure!(!undo.is_some_and(|id|id.starts_with("names-")),"파일명 최적화 취소로 복원하세요.");
        let mut settings=self.settings()?;
        let mut connection=Database::open(self,root)?;
        ensure!(!root.join("deletions.pending.json").try_exists()?,"완료되지 않은 삭제 기록을 먼저 정리하세요.");
        let registered=roots(&settings.value)?;
        let protected=&[root,&self.0.source,&self.0.backup];
        let mut prepared=crate::files::copy::Prepared::folders(plan,&registered,protected)?;
        plan.validate(&registered,protected,progress)?;
        prepared.copy_files(plan,progress,false)?;
        if let Some(target)=&plan.target {
            ensure!(registered.iter().any(|p|snapshot::key(p)==snapshot::key(target)),"이동할 서재를 다시 확인하세요.");
            settings.value["last_library_move_target"]=Value::String(key(target)?);
            settings.value["last_selected_library"]=Value::String(key(target)?);
        }
        let mut map=Remap::build(&plan.rows);
        let tx=connection.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let source=self.0.source.to_str().context("서재 경로를 확인하세요.")?;
        let mut cleanup=Vec::new();
        if let Some(id)=undo {
            let row=tx.query_row("SELECT id,changes FROM history.operations WHERE source=?1 ORDER BY seq DESC LIMIT 1",
                [source],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Vec<u8>>(1)?))).optional()?;
            let reversed=plan.rows.iter().map(Change::reverse).collect::<Vec<_>>();
            ensure!(row.is_some_and(|(last,data)|last==id && serde_json::to_vec(&reversed).ok()==Some(data)),
                "최근 변경 이력이 달라졌습니다. 다시 확인하세요.");
            if let Some(json)=tx.query_row("SELECT paths FROM history.directories WHERE operation_id=?1",
                [id],|r|r.get::<_,Vec<u8>>(0)).optional()? {
                cleanup=serde_json::from_slice::<Vec<PathBuf>>(&json)?;
            }
            if plan.rows.iter().any(|row| row.version.folder) {
                rename_favorite_labels(&mut settings.value, &map, &tx, id, true)?;
            }
            tx.execute("DELETE FROM history.operations WHERE id=?1",[id])?;
        } else {
            tx.execute("INSERT INTO history.operations(id,source,changes) VALUES(?1,?2,?3)",
                params![plan.id,source,serde_json::to_vec(&prepared.destination(plan))?])?;
            if plan.rows.iter().any(|row| row.version.folder) {
                rename_favorite_labels(&mut settings.value, &map, &tx, &plan.id, false)?;
            }
            if !prepared.dirs.is_empty() {
                tx.execute("INSERT INTO history.directories VALUES(?1,?2)",params![plan.id,serde_json::to_vec(&prepared.dirs)?])?;
            }
            tx.execute("DELETE FROM history.operations WHERE source=?1 AND seq NOT IN
                (SELECT seq FROM history.operations WHERE source=?1 ORDER BY seq DESC LIMIT 30)",[source])?;
        }
        remap_settings(&mut settings.value, &map)?;
        let next_roots=roots(&settings.value)?;
        columns(&tx,&connection.columns,plan,&map,&next_roots,progress)?;
        let changed=plan.rows.iter().filter(|row|row.from.parent()!=row.to.parent())
            .flat_map(|row|[row.from.as_path(),row.to.as_path()]).collect::<Vec<_>>();
        tree::refresh(&tx,&next_roots,&changed,"move")?;
        self.verify_paths()?;
        plan.execute(root,progress,&mut prepared,||settings.commit(||{
            self.verify_paths()?;
            tx.commit().context("서재 저장에 실패하여 이름 변경을 되돌립니다.")
        }))?;
        if plan.target.is_some() {cleanup.clone_from(&plan.cleanup);}
        if !cleanup.is_empty() {
            map.cleanup_warning=self.trim_moved(plan,&next_roots,&cleanup).is_err();
        }
        map.cleanup_warning|=root.join("changes.pending.json").exists();
        Ok(map)
    }

    fn trim_moved(&self,plan:&Plan,roots:&[PathBuf],cleanup:&[PathBuf])->Result<()> {
        use std::collections::HashSet;
        let cfg=self.settings()?;
        let paths=plan.rows.iter().flat_map(|row|row.from.ancestors().skip(1))
            .map(snapshot::key).collect::<HashSet<_>>();
        let mut directories=cleanup.iter().filter(|p|paths.contains(&snapshot::key(p)))
            .collect::<Vec<_>>();
        directories.sort_by_key(|p|std::cmp::Reverse(p.components().count()));
        let pins=["favorites","folder_favorites"].iter()
            .flat_map(|k|cfg.value[*k].as_array().into_iter().flatten())
            .filter_map(|v|v.as_str().or_else(||v["path"].as_str())).map(|p|snapshot::key(Path::new(p.trim())))
            .collect::<HashSet<_>>();
        self.write(|tx|{
            let mut changed=Vec::new();
            for folder in directories {
                let path=snapshot::key(folder);
                if pins.contains(&path) || !roots.iter().any(|r|path.starts_with(snapshot::key(r)))
                    || roots.iter().any(|r|snapshot::key(r).starts_with(&path))
                    || folder.is_symlink() || !folder.is_dir() || crate::files::engine::check_parent(folder).is_err() {
                    continue;
                }
                let value=key(folder)?;
                let linked:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM reading_list_members WHERE path=?1)",
                    [&value],|r|r.get(0))?;
                if linked {continue;}
                // remove_dir can only remove an empty folder, including when another
                // process adds a file after the preview. Never recurse from a target.
                if fs::remove_dir(folder).is_ok() {
                    tx.execute("DELETE FROM library_folders WHERE folder_path=?1",[&value])?;
                    changed.push(folder.as_path());
                }
            }
            tree::refresh(tx,roots,&changed,"move")?;
            Ok(())
        })
    }
}

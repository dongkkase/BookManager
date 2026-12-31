use super::*;
use crate::files::removal::{Action,Batch,Item,Removed};
use serde::{Deserialize,Serialize};

#[derive(Serialize,Deserialize)]
struct Journal {
    database:PathBuf,
    entries:Vec<Item>,
}

fn prune_settings(config:&mut Value,gone:&Removed) {
    let keep = |v: &Value, trim: bool| {
        !v.as_str().or_else(|| v.get("path")?.as_str())
            .is_some_and(|p| gone.includes(Path::new(if trim { p.trim() } else { p })))
    };
    for key in ["libraries", "library_entries", "folder_favorites", "favorites", "dup_check_folders", "folder_goto_history"] {
        if let Some(entries) = config.get_mut(key).and_then(Value::as_array_mut) {
            let trim = matches!(key, "favorites" | "folder_favorites");
            entries.retain(|v| keep(v, trim));
        }
    }
    for key in ["folder_last_path","last_folder_path","last_selected_folder_path","last_selected_library","last_library_move_target"] {
        if config.get(key).is_some_and(|v| !keep(v, false)) {config[key]=Value::String(String::new());}
    }
}

fn cleanup(db:&Connection,items:&[Item],gone:&Removed)->Result<()> {
    if items.is_empty() {return Ok(());}
    db.execute_batch("CREATE TEMP TABLE removed(path TEXT PRIMARY KEY) WITHOUT ROWID")?;
    let mut put=db.prepare("INSERT OR IGNORE INTO temp.removed VALUES(?1)")?;
    for item in items {
        let path=item.path.to_str().context("경로를 읽을 수 없습니다.")?;
        put.execute([path])?;
        put.execute([path.nfd().collect::<String>()])?;
        put.execute([path.nfc().collect::<String>()])?;
    }
    let recursive=items.iter().any(|i|i.version.folder);
    for (table,col) in [("files","path"),("reading_list_members","path"),("reading_wishlist","path"),
            ("reading_collection_items","path"),("text_metadata_paths","path"),("reading_file_activity","path"),
            ("dup_target_index","full_path"),("library_folders","folder_path"),("library_scan_state","library_path"),("reading_states","file_path"),
            ("content.documents","path"),("catalog.members","path")] {
        if !has(db,table,col)? {continue;}
        if recursive {
            let mut q=db.prepare(&format!("SELECT DISTINCT {col} FROM {table} WHERE {col} IS NOT NULL"))?;
            let mut cursor=q.query([])?;
            while let Some(row)=cursor.next()? {
                let path=row.get_ref(0)?.as_str()?;
                if gone.includes(Path::new(path)) {put.execute([path])?;}
            }
        }
        let filter=format!("{col} IN (SELECT path FROM temp.removed)");
        if table=="reading_states" {
            db.execute(&format!("UPDATE reading_states SET deleted_at=?1,updated_at=?1,revision=revision+1
                WHERE deleted_at='' AND {filter}"),[now()])?;
        } else {
            if table=="content.documents" && has(db,"content.document_terms_fts","tokens")? {
                db.execute(&format!("DELETE FROM content.document_terms_fts WHERE rowid IN
                    (SELECT document_id FROM content.documents WHERE {filter})"),[])?;
            }
            let count=db.execute(&format!("DELETE FROM {table} WHERE {filter}"),[])?;
            if table=="catalog.members" && count>0 {db.execute("UPDATE catalog.catalog_state SET revision=revision+1",[])?;}
        }
    }
    if has(db,"dup_cache","a_path")? {
        let mut q=db.prepare("SELECT rowid,a_path,match_data FROM dup_cache")?;
        let mut cursor=q.query([])?;
        let mut stale=Vec::new();
        fn obsolete(v:&Value,gone:&Removed)->bool {
            match v {
                Value::String(s)=>gone.includes(Path::new(s)),
                Value::Array(list)=>list.iter().any(|v|obsolete(v,gone)),
                Value::Object(map)=>map.iter().any(|(k,v)|gone.includes(Path::new(k)) || obsolete(v,gone)),
                _=>false,
            }
        }
        while let Some(row)=cursor.next()? {
            if gone.includes(Path::new(row.get_ref(1)?.as_str()?)) ||
                serde_json::from_str(row.get_ref(2)?.as_str().unwrap_or("")).is_ok_and(|v|obsolete(&v,gone)) {
                stale.push(row.get::<_,i64>(0)?);
            }
        }
        let mut delete=db.prepare("DELETE FROM dup_cache WHERE rowid=?1")?;
        for row in stale {delete.execute([row])?;}
    }
    Ok(())
}

impl Shared {
    pub(crate) fn pending_removals(&self,root:&Path)->Result<Option<Batch>> {
        let file=root.join("deletions.pending.json");
        let Some(meta)=identity(&file)? else {return Ok(None);};
        ensure!(meta.size<=128*1024*1024,"남은 삭제 기록이 너무 큽니다.");
        let journal:Journal=serde_json::from_slice(&fs::read(file)?)?;
        ensure!(journal.database==self.0.source,"다른 서재의 삭제 기록이 있습니다.");
        Ok(Some(Batch {items:journal.entries,action:Action::Reconcile,..Default::default()}))
    }

    pub(crate) fn remove_paths(&self,root:&Path,mut batch:Batch,progress:&Progress,
        trash:impl FnMut(&Item)->Result<()>)->Result<(Batch,Removed)> {
        let mut settings=self.settings()?;
        let mut connection=Database::open(self,root)?;
        ensure!(!root.join("changes.pending.json").try_exists()?,"완료되지 않은 이름 변경을 먼저 확인하세요.");
        let recovery=batch.action==Action::Reconcile;
        let path=root.join("deletions.pending.json");
        ensure!(path.try_exists()?==recovery,"남은 삭제 기록을 먼저 확인하세요.");
        ensure!(!batch.items.is_empty() && batch.action!=Action::Report,"삭제 대상이 없습니다.");
        let roots=roots(&settings.value)?.into_iter().map(|p|snapshot::key(&p)).collect::<Vec<_>>();
        let favorites = settings.value["favorites"].as_array().or_else(|| settings.value["folder_favorites"].as_array());
        for item in &batch.items {
            let p=snapshot::key(&item.path);
            // Check the live registration again after the confirmation dialog.
            // A normal child that became a root must not inherit this exception.
            let in_scope = if item.favorite_root {
                item.version.folder && (recovery || batch.action == Action::Trash && roots.contains(&p)
                    && favorites.into_iter().flatten().filter_map(|v| v.as_str().or_else(|| v["path"].as_str()))
                        .any(|s| snapshot::key(Path::new(s.trim())) == p))
            } else {
                roots.iter().any(|r| p.starts_with(r)) && !roots.iter().any(|r| r.starts_with(&p))
            };
            ensure!(in_scope && item.path.is_absolute() && item.path.file_name().is_some()
                && !item.path.components().any(|c|c==std::path::Component::ParentDir),
                "등록 루트나 상위 폴더를 삭제할 수 없습니다. 라이브러리 관리에서 연결을 확인하세요.");
            for protected in [root,&self.0.source,&self.0.backup] {
                let (a,b)=(crate::files::engine::folded(&p),crate::files::engine::folded(protected));
                ensure!(!a.starts_with(&b) && !b.starts_with(&a),"서재 데이터 폴더는 삭제할 수 없습니다.");
            }
        }
        let tx=connection.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        progress.mark("서재와 색인 확인","",0,batch.items.len());
        // First prove the whole cleanup can run, then operate on the successful subset.
        tx.execute_batch("SAVEPOINT dry_run")?;
        cleanup(&tx,&batch.items,&Removed::new(&batch.items)).context("연결된 DB에서 경로를 정리할 수 없습니다.")?;
        tx.execute_batch("ROLLBACK TO dry_run; RELEASE dry_run;")?;
        self.verify_paths()?;
        ensure!(!progress.stopped(),"중단");
        if !recovery {
            let record=Journal {database:self.0.source.clone(),entries:batch.items.clone()};
            let data=serde_json::to_vec(&record)?;
            ensure!(data.len()<=128*1024*1024,"선택한 경로가 많습니다. 나누어 처리하세요.");
            profile::publish(&path,&data)?;
        }
        let success=batch.process(progress,trash);
        progress.finish();
        progress.mark("성공한 항목 정리","",success.len(),success.len());
        let gone=Removed::new(&success);
        let publish=||->Result<()> {
            if !success.is_empty() {
                cleanup(&tx,&success,&gone)?;
                prune_settings(&mut settings.value,&gone);
                let changed=success.iter().map(|v|v.path.as_path()).collect::<Vec<_>>();
                let remaining = roots.into_iter().filter(|root| !gone.includes(root)).collect::<Vec<_>>();
                tree::refresh(&tx, &remaining, &changed, "delete")?;
                self.verify_paths()?;
                settings.commit(||Ok(tx.commit()?))?;
            }
            fs::remove_file(path)?;
            Ok(())
        };
        if publish().is_err() {
            batch.action=Action::Report;
            batch.errors.push("파일 처리는 끝났으나 서재 정리에 실패했습니다. 서재 연결 관리의 ‘삭제 기록 정리’로 다시 확인하세요.".into());
        }
        Ok((batch,gone))
    }
}

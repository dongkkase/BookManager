use super::*;
use crate::{work::Progress,shared::scan::{Registration,Scope}};

fn setup(snapshot:Option<&Path>)->Result<(Fixture,PathBuf)> {
    let f=sandbox(snapshot)?;
    let dir=f.link.0.source.parent().unwrap().join("테스트 서재");
    fs::create_dir_all(dir.join("책장/빈 폴더"))?;
    fs::create_dir(dir.join(".cache"))?;
    fs::write(dir.join(".cache/감춤.pdf"),b"unused")?;
    fs::write(dir.join("노트.txt"),b"text")?;
    fs::copy("examples/books/02 바다를 걷는 시간.epub",dir.join("책장/한글.epub"))?;
    fs::write(dir.join("책장/제외.dat"),b"data")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&dir,dir.join("책장/반복"))?;
    f.link.patch(|v|{
        v["libraries"]=json!([dir]);
        v["library_entries"]=json!([{"path":dir,"alias":"읽기","other":1}]);
        Ok(())
    })?;
    if snapshot.is_none() {
        f.link.write(|db|{
            db.execute_batch("DROP TABLE library_folders;
            CREATE TABLE library_folders(library_path,folder_path,parent_path,name,child_folder_count,direct_file_count,
                recursive_file_count,last_seen_at,PRIMARY KEY(library_path,folder_path));
            CREATE TABLE library_scan_state(library_path TEXT PRIMARY KEY,status,last_scanned_at,last_checked_at,last_error,scan_reason,
                root_mtime,fingerprint,file_count,indexed_count,added_count,updated_count,removed_count,last_changed_at);
            CREATE TABLE dup_target_index(full_path TEXT PRIMARY KEY,target_folder,name,size,mtime);")?;
            Ok(())
        })?;
    }
    Ok((f,dir))
}

#[test]
fn registry_keeps_unrelated_fields_rejects_duplicates_and_can_reopen_empty_catalog()->Result<()> {
    let (f,root)=setup(None)?;
    let before=f.link.registrations()?;
    let mut draft=before.clone();
    draft.push(Registration::new(root.join("책장")));
    draft[0].alias="별칭".into();
    draft[0].group="테스트".into();
    let scan=f.link.register(&before,&draft)?;
    assert_eq!(scan.len(),draft.len());
    assert!(f.link.register(&before,&[]).is_err());
    let saved=f.link.registrations()?;
    assert_eq!(saved[0].alias,"별칭");
    assert!(f.link.register(&saved,&[saved[1].clone(),saved[1].clone()]).is_err());
    let json:Value=serde_json::from_slice(&fs::read(f.link.0.source.join("config.json"))?)?;
    assert_eq!(json["libraries"],json["dup_check_folders"]);
    assert_eq!(json["library_entries"][0]["other"],1);
    assert_eq!(json["api_keys"]["service"],"kept");
    assert_eq!(json["last_tab_id"],"folder");
    assert_eq!(json["last_tab_index"],0);
    let mut renamed=saved.clone();
    renamed.reverse();
    renamed[0].alias="수정".into();
    renamed[1].group.clear();
    assert!(f.link.register(&saved,&renamed)?.is_empty());
    assert_eq!(f.link.registrations()?,renamed);
    assert_eq!(f.link.register(&renamed,&before)?,vec![before[0].path.clone()]);
    assert!(f.link.register(&before,&[])?.is_empty());
    assert!(f.link.load()?.roots.is_empty() && root.join("노트.txt").is_file());
    f.link.register(&[],&before)?;
    assert_eq!(f.link.load()?.roots.len(),1);
    Ok(())
}

#[test]
fn index_refresh_metadata_only_selection_cancellation_and_disconnection()->Result<()> {
    roundtrip(None)
}

#[test]
#[ignore="requires an immutable snapshot with the full schema and triggers"]
fn scan_private_copy_with_external_fixtures()->Result<()> {
    let snapshot=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
    roundtrip(Some(&snapshot))
}

fn roundtrip(snapshot:Option<&Path>)->Result<()> {
    let (f,dir)=setup(snapshot)?;
    let lib=&f.link;
    let book=dir.join("책장/한글.epub");
    let path=key(&book)?;
    let root=key(&dir)?;
    let scan=|metadata,force|Scope::Library{root:dir.clone(),metadata,priority:Some(dir.join("책장")),force};
    let run=|metadata,force|lib.scan(scan(metadata,force),&Progress::default());
    let cancelled=Progress::default();
    cancelled.cancel();
    assert!(lib.scan(scan(false,false),&cancelled).is_err());
    let progress=Progress::for_window(false);
    let first=lib.scan(scan(false,false),&progress)?;
    assert_eq!((first.total,first.added,first.processed,first.failed),(2,2,2,0));
    assert_eq!(first.covers,1);
    let db=lib.read()?;
    let thumb:String=db.query_row("SELECT thumb_path FROM files WHERE path=?1",[&path],|r|r.get(0))?;
    assert!(Path::new(&thumb).is_file());
    assert_eq!(progress.first_cover().unwrap().as_slice(),fs::read(&thumb)?);
    let get=|sql:&str|db.query_row(sql,[&root],|r|r.get::<_,i64>(0));
    assert_eq!(get("SELECT count(*) FROM library_folders WHERE library_path=?1")?,3);
    assert_eq!(get("SELECT recursive_file_count FROM library_folders WHERE library_path=?1 AND folder_path=?1")?,2);
    assert_eq!(get("SELECT count(*) FROM dup_target_index WHERE target_folder=?1")?,2);
    assert_eq!(run(false,false)?.processed,0);
    lib.write(|tx|{
        tx.execute("UPDATE files SET title='내 제목',metadata_override=1,rating_override='7' WHERE path=?1",[&path])?;
        Ok(())
    })?;
    fs::write(dir.join("추가.txt"),b"new")?;
    assert_eq!(run(true,true)?.total,2);
    let selected=lib.scan(Scope::Books(vec![book.clone(),book.clone()]),&Progress::default())?;
    assert_eq!(selected.processed,1);
    let updated=run(false,true)?;
    assert_eq!((updated.added,updated.updated,updated.removed),(1,0,0));
    assert_eq!(lib.load()?.registered().len(),3);
    let moved=dir.join("다른이름.dat");
    fs::rename(&book,&moved)?;
    let missing=run(false,false)?;
    assert_eq!((missing.removed,missing.hidden),(1,1));
    assert_eq!(lib.load()?.registered().len(),2);
    let pair=db.query_row("SELECT title,rating_override FROM files WHERE path=?1",[&path],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?;
    assert_eq!(pair,("내 제목".into(),"7".into()));
    fs::rename(moved,&book)?;
    assert_eq!(run(false,false)?.added,1);
    assert_eq!(lib.load()?.registered().len(),3);
    let disconnected=dir.with_file_name("연결 해제");
    fs::rename(&dir,&disconnected)?;
    assert!(run(false,false).is_err());
    assert_eq!(get("SELECT count(*) FROM dup_target_index WHERE target_folder=?1")?,3);
    assert_eq!(lib.load()?.scan_states[0].label,"연결 끊김");
    fs::rename(disconnected,&dir)?;
    assert_eq!(lib.load()?.scan_states[0].label,"오류");
    run(false,false)?;
    assert!(!lib.load()?.scan_states[0].retry);
    Ok(())
}

#[test]
fn staged_results_restore_files_and_database_on_failure_and_transfer_reading_history()->Result<()> {
    publish_results(None)
}

#[test]
#[ignore="requires an immutable copy of the existing catalog"]
fn publish_using_real_schema_with_generated_sources_only()->Result<()> {
    let snapshot=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
    publish_results(Some(&snapshot))
}

fn publish_results(snapshot:Option<&Path>)->Result<()> {
    use crate::files::output::Batch;
    let (f,folder)=setup(snapshot)?;
    let root=f.link.0.source.parent().unwrap().join("rust");
    profile::ensure_private(&root)?;
    let source=folder.join("책장/한글.epub");
    let first=folder.join("결과/1부.epub");
    let second=folder.join("결과/2부.epub");
    let backup=folder.join("책장/bak/한글.epub");
    let original=fs::read(&source)?;
    let lib=&f.link;
    lib.scan(Scope::Library{root:folder.clone(),priority:None,metadata:false,force:true},&Progress::default())?;
    let mut reader=super::Progress::begin(lib,&source)?.unwrap().0;
    reader.save("epub",&json!({"pageCount":10,"pageIndex":2}),5.)?;
    lib.list(ListEdit{key:"wishlist",expected_name:None,name:None,paths:&[(source.clone(),false)],include:true,remove:false})?;
    let prepare=||->Result<Batch>{
        let stamp=identity(&source)?.unwrap();
        let mut batch=Batch::default();
        batch.stage(&source,&stamp,&first,Some(8),|target|Ok(fs::write(target,b"first")?))?;
        batch.stage(&source,&stamp,&second,Some(6),|target|Ok(fs::write(target,b"second")?))?;
        batch.replace(&source,&stamp,&first,true)?;
        Ok(batch)
    };
    let failed=lib.publish(&root,prepare()?,&Progress::default(),|_|{
        ensure!(first.exists() && second.exists() && !source.exists());
        anyhow::bail!("injected failure")
    });
    assert!(matches!(failed,Err(err) if err.to_string()=="injected failure"));
    assert_eq!(fs::read(&source)?,original);
    assert!(!first.exists() && !second.exists() && !backup.exists() && !first.parent().unwrap().exists());
    let pending=prepare()?;
    fs::write(&second,b"occupied")?;
    assert!(lib.publish(&root,pending,&Progress::default(),|_|Ok(())).is_err());
    assert_eq!(fs::read(&second)?,b"occupied");
    fs::remove_file(&second)?;
    let pending=prepare()?;
    fs::write(&source,b"external change")?;
    assert!(lib.publish(&root,pending,&Progress::default(),|_|Ok(())).is_err());
    assert_eq!(fs::read(&source)?,b"external change");
    fs::write(&source,&original)?;
    let p=Progress::default();
    p.cancel();
    assert!(lib.publish(&root,prepare()?,&p,|_|Ok(())).is_err());
    let result=lib.publish(&root,prepare()?,&Progress::default(),|_|Ok(()))?;
    assert!(!result.cleanup_warning);
    assert_eq!(result.find(&source).as_deref(),Some(first.as_path()));
    assert!(!source.exists());
    assert_eq!(fs::read(&backup)?,original);
    assert_eq!(fs::read(&first)?,b"first");
    assert_eq!(fs::read(&second)?,b"second");
    let db=lib.read()?;
    let read=|sql:&str,path:&Path|->Result<i64>{Ok(db.query_row(sql,[key(path)?],|row|row.get(0))?)};
    assert_eq!(read("SELECT count(*) FROM reading_list_members WHERE path=?1",&first)?,1);
    assert_eq!(read("SELECT page_index FROM reading_states WHERE file_path=?1",&first)?,2);
    assert_eq!(read("SELECT count(*) FROM reading_states WHERE file_path=?1",&second)?,0);
    assert_eq!(read("SELECT CAST(size AS INTEGER) FROM dup_target_index WHERE full_path=?1",&first)?,5);
    assert_eq!(read("SELECT CAST(page_count AS INTEGER) FROM files WHERE path=?1",&second)?,6);
    assert_eq!(read("SELECT count(*) FROM files WHERE path=?1",&source)?,0);
    let mut same=Batch::default();
    let stamp=identity(&first)?.unwrap();
    same.stage(&first,&stamp,&first,None,|temp|Ok(fs::write(temp,b"changed")?))?;
    same.replace(&first,&stamp,&first,false)?;
    lib.publish(&root,same,&Progress::default(),|_|Ok(()))?;
    assert_eq!(fs::read(&first)?,b"changed");
    assert_eq!(fs::read_dir(first.parent().unwrap())?.count(),2);
    Ok(())
}

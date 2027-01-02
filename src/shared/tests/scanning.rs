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
fn rescan_refreshes_audio_measurements_without_overwriting_title_or_rating() -> Result<()> {
    let (f, folder) = setup(None)?;
    let path = folder.join("sound.wav");
    let mut wave = b"RIFF".to_vec();
    wave.extend(8036u32.to_le_bytes());
    wave.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wave.extend(8000u32.to_le_bytes());
    wave.extend(16000u32.to_le_bytes());
    wave.extend(b"\x02\0\x10\0data");
    wave.extend(8000u32.to_le_bytes());
    wave.resize(8044, 0);
    let original = folder.parent().unwrap().join("source.wav");
    fs::write(&original, wave)?;
    crate::publication::write_rating(&original, &path, 7)?;
    f.link.write(|db| {
        db.execute_batch("ALTER TABLE files ADD COLUMN bitrate;
            ALTER TABLE files ADD COLUMN mime_type;
            ALTER TABLE files ADD COLUMN codec;")?;
        Ok(())
    })?;
    f.link.scan(Scope::Library { root: folder.clone(), priority: None, metadata: false, force: true }, &Progress::default())?;
    let scan = || f.link.scan(Scope::Library { root: folder.clone(), priority: None, metadata: true, force: true }, &Progress::default());
    scan()?;
    let db = f.link.read()?;
    let name = key(&path)?;
    let rating = || db.query_row("SELECT CAST(rating AS TEXT) FROM files WHERE path=?1", [&name], |r| r.get::<_,String>(0));
    assert_eq!(rating()?, "7");
    f.link.write(|db| {
        db.execute("UPDATE files SET title='보존',rating='3',rating_override='3',metadata_override=1,
            bitrate=128,mime_type='',codec='' WHERE path=?1", [key(&path)?])?;
        Ok(())
    })?;
    scan()?;
    assert_eq!(rating()?, "3");
    let row = db.query_row("SELECT title,codec,mime_type,CAST(bitrate AS INTEGER) FROM files WHERE path=?1",
        [key(&path)?], |r| Ok((r.get::<_,String>(0)?, r.get::<_,String>(1)?, r.get::<_,String>(2)?, r.get::<_,i64>(3)?)))?;
    assert_eq!(row, ("보존".into(), "PCM".into(), "audio/wav".into(), 128000));
    Ok(())
}

#[test]
fn archive_page_changes_and_reader_bookmarks_commit_and_roll_back_together() -> Result<()> {
    use crate::{files::output::Batch, publication::artwork::comic::Map};
    let (f, folder) = setup(None)?;
    let book = folder.join("Pages.cbz");
    let root = folder.parent().unwrap().join("native");
    profile::ensure_private(&root)?;
    fs::write(&book, b"old")?;
    f.link.scan(Scope::Library { root: folder, priority: None, metadata: false, force: true }, &Progress::default())?;
    let mut reader = super::Progress::begin(&f.link, &book)?.unwrap().0;
    let state = json!({"pageCount":3,"pageIndex":2,"comicScrollPosition":{"pageIndex":2}});
    reader.save("comic", &state, 5.)?;
    let local = Connection::open(root.join("Reader.sqlite"))?;
    local.execute_batch("CREATE TABLE storage(book TEXT,field TEXT,json TEXT,updated INTEGER,PRIMARY KEY(book,field))")?;
    for (field, data) in [("state", state), ("bookmarks", json!([{"pageIndex":0,"label":"1p - 보존"}]))] {
        local.execute("INSERT INTO storage VALUES(?1,?2,?3,0)", params![snapshot::key(&book).to_str(), field, data.to_string()])?;
    }
    let prepare = || -> Result<Batch> {
        let mut batch = Batch::default();
        let stamp = identity(&book)?.unwrap();
        batch.stage(&book, &stamp, &book, Some(2), |target| Ok(fs::write(target, b"new")?))?;
        batch.outputs[0].page_map = Some(Map { pages: vec![1, 0, 0], total: 2 });
        batch.replace(&book, &stamp, &book, false)?;
        Ok(batch)
    };
    let notes = |field: &str| -> Result<Value> {
        let text: String = local.query_row("SELECT json FROM storage WHERE field=?1", [field], |r| r.get(0))?;
        Ok(serde_json::from_str(&text)?)
    };
    let db = f.link.read()?;
    let position = || -> Result<(i64, i64)> {
        Ok(db.query_row("SELECT page_index,page_count FROM reading_states WHERE file_path=?1",
            [key(&book)?], |r| Ok((r.get(0)?, r.get(1)?)))?)
    };
    let p = Progress::default();
    assert!(f.link.publish(&root, prepare()?, &p, |_| anyhow::bail!("rollback")).is_err());
    assert_eq!(fs::read(&book)?, b"old");
    assert_eq!(position()?, (2, 3));
    assert_eq!(notes("bookmarks")?[0]["pageIndex"], 0);
    f.link.publish(&root, prepare()?, &p, |_| Ok(()))?;
    assert_eq!(position()?, (0, 2));
    assert_eq!(notes("state")?["comicScrollPosition"]["pageIndex"], 0);
    assert_eq!(notes("bookmarks")?[0]["label"], "2p - 보존");
    Ok(())
}

#[test]
fn search_and_library_edits_share_the_same_commit_and_reject_stale_values()->Result<()> {
    use crate::providers::{Draft,Provider};
    let (f,_root)=setup(None)?;
    let (page,source,rows)=f.link.preferences()?;
    let before=page.general;
    let mut changed=before.clone();
    changed.font_scale=if before.font_scale==140 {145}else{140};
    let mut folders=rows.clone();
    folders[0].alias="새 서재".into();
    let mut api=Draft::new(page.search);
    api.current.disabled.insert(Provider::Kmas);
    api.replace("google",Some("placeholder"),false)?;
    let file=source.join("config.json");
    let mut external:Value=serde_json::from_slice(&fs::read(&file)?)?;
    external["api_keys"]["google"]=json!("different");
    fs::write(&file,serde_json::to_vec(&external)?)?;
    let kept=fs::read(&file)?;
    let mut speech=voice::Draft::new(page.voice);
    speech.stage(0,"fixture-speech")?;
    let edits=Services{search:api,voice:speech};
    assert!(f.link.apply_preferences(&before,&changed,Some((&rows,&folders)),Some(&edits)).is_err());
    assert_eq!(kept,fs::read(&file)?);
    assert_eq!(rows,f.link.registrations()?);
    let (page,_,_)=f.link.preferences()?;
    assert!(page.general==before);
    let mut fresh=Draft::new(page.search);
    fresh.current.disabled.insert(Provider::Kmas);
    fresh.replace("google",Some("accepted"),false)?;
    let mut speech=voice::Draft::new(page.voice);
    speech.stage(0,"fixture-speech")?;
    let edits=Services{search:fresh,voice:speech};
    let (stored,scan)=f.link.apply_preferences(&before,&changed,Some((&rows,&folders)),Some(&edits))?;
    assert!(stored.voice.present(0));
    assert!(stored.general==changed && scan.is_empty());
    assert!(stored.search.disabled.contains(&Provider::Kmas));
    let raw:Value=serde_json::from_slice(&fs::read(file)?)?;
    assert_eq!(raw["api_keys"]["service"],"kept");
    assert_eq!(raw["api_keys"]["google"],"accepted");
    assert_eq!(raw["api_keys"]["tts_openai_key"],"fixture-speech");
    let mut again=Draft::new(stored.search);
    again.replace("google",Some("next"),false)?;
    let edits=Services{search:again,voice:voice::Draft::new(stored.voice)};
    f.link.apply_preferences(&changed,&changed,None,Some(&edits))?;
    assert_eq!(folders,f.link.registrations()?);
    Ok(())
}

#[test]
fn folder_and_preference_changes_commit_together_or_preserve_both_originals()->Result<()> {
    let (f,root)=setup(None)?;
    let (settings,source,rows)=f.link.preferences()?;
    let before=settings.general;
    let file=source.join("config.json");
    let mut next=before.clone();
    next.font_scale=if before.font_scale==120 {125}else{120};
    let mut conflict=next.clone();
    conflict.font_scale=if before.font_scale==150 {155}else{150};
    let mut folders=rows.clone();
    folders[0].alias="저녁 독서".into();
    folders[0].group="모음".into();

    let mut external=rows.clone();
    external[0].alias="다른 창의 편집".into();
    f.link.register(&rows,&external)?;
    let changed=fs::read(&file)?;
    assert!(f.link.apply_preferences(&before,&next,Some((&rows,&folders)),None).is_err());
    assert_eq!(fs::read(&file)?,changed);
    assert!(f.link.preferences()?.0.general==before);
    f.link.register(&external,&rows)?;

    f.link.apply_preferences(&before,&next,None,None)?;
    let changed=fs::read(&file)?;
    assert!(f.link.apply_preferences(&before,&conflict,Some((&rows,&folders)),None).is_err());
    assert_eq!(fs::read(&file)?,changed);
    assert_eq!(f.link.registrations()?,rows);
    let mut invalid=folders.clone();
    invalid.push(Registration::new(root.join("없는 폴더")));
    assert!(f.link.apply_preferences(&next,&before,Some((&rows,&invalid)),None).is_err());
    assert_eq!(fs::read(&file)?,changed);

    let (saved,scan)=f.link.apply_preferences(&next,&before,Some((&rows,&folders)),None)?;
    assert!(saved.general==before && scan.is_empty());
    assert_eq!(f.link.registrations()?,folders);
    let mut new_folders=folders.clone();
    new_folders.push(Registration::new(root.join("책장")));
    let (_,scan)=f.link.apply_preferences(&before,&next,Some((&folders,&new_folders)),None)?;
    assert_eq!(scan,new_folders.iter().map(|r|r.path.clone()).collect::<Vec<_>>());
    let raw:Value=serde_json::from_slice(&fs::read(file)?)?;
    assert_eq!(raw["libraries"],raw["dup_check_folders"]);
    assert_eq!(raw["library_entries"][0]["other"],1);
    assert_eq!(raw["api_keys"]["service"],"kept");
    assert!(f.link.preferences()?.0.general==next);
    Ok(())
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
fn library_and_folder_scans_include_dot_books_but_skip_hidden_directories() -> Result<()> {
    let (f, root) = setup(None)?;
    let book = root.join(".volume.txt");
    fs::write(&book, "본문")?;
    let scan = Scope::Library { root: root.clone(), priority: None, metadata: false, force: false };
    let progress = Progress::default();
    assert_eq!(f.link.scan(scan, &progress)?.total, 3);
    let library = f.link.load()?;
    assert!(library.lookup(&book).is_some());
    assert!(library.lookup(&root.join(".cache/감춤.pdf")).is_none());

    let next = root.join(".next.txt");
    fs::write(&next, "다음 권")?;
    let folder = Scope::Folder { root: root.clone(), dir: root.clone(), recursive: false };
    let refresh = Progress::for_window(false);
    let report = f.link.scan(folder, &refresh)?;
    assert!(!refresh.previews_enabled());
    assert_eq!((report.added, report.removed), (1, 0));
    let library = f.link.load()?;
    assert!(library.lookup(&book).is_some() && library.lookup(&next).is_some());
    assert!(library.directory(&root.join(".cache")).is_none());
    Ok(())
}

#[test]
fn recursive_refresh_stops_at_a_separately_registered_root()->Result<()> {
    let (f,root)=setup(None)?;
    let lib=&f.link;
    let shelf=root.join("책장");
    let book=shelf.join("한글.epub");
    let registrations=lib.registrations()?;
    let mut updated=registrations.clone();
    updated.push(Registration::new(shelf.clone()));
    lib.register(&registrations,&updated)?;
    assert_eq!(lib.registrations()?.len(),2);
    lib.scan(Scope::Library{root:shelf.clone(),priority:None,metadata:false,force:false},&Progress::default())?;
    let other=shelf.join("새 책.txt");
    fs::write(&other,b"new")?;
    let top=Scope::Folder{root:root.clone(),dir:root.clone(),recursive:true};
    assert_eq!(lib.scan(top,&Progress::default())?.total,1);
    assert!(lib.load()?.lookup(&other).is_none());
    let db=lib.read()?;
    let target=||db.query_row("SELECT target_folder FROM dup_target_index WHERE full_path=?1",[key(&book).unwrap()],|row|row.get::<_,String>(0));
    assert_eq!(target()?,key(&shelf)?);
    let stale=Scope::Folder{root,dir:shelf.clone(),recursive:false};
    assert!(lib.scan(stale,&Progress::default()).is_err());
    let child=Scope::Folder{root:shelf.clone(),dir:shelf.clone(),recursive:false};
    let result=lib.scan(child,&Progress::default())?;
    assert_eq!((result.added,result.total),(1,2));
    assert_eq!(target()?,key(&shelf)?);
    assert!(lib.load()?.lookup(&other).is_some());
    Ok(())
}

#[test]
fn folder_refresh_keeps_other_indexes_history_overrides_and_shallow_counts()->Result<()> {
    folder_refresh(None)
}

#[test]
#[ignore="requires an immutable snapshot with the full schema and triggers"]
fn folder_refresh_on_private_schema_with_generated_books()->Result<()> {
    let snapshot=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
    folder_refresh(Some(&snapshot))
}

fn folder_refresh(snapshot:Option<&Path>)->Result<()> {
    let (f,dir)=setup(snapshot)?;
    let lib=&f.link;
    let shelf=dir.join("책장");
    let sibling=dir.join("책장 둘");
    let sub=shelf.join("빈 폴더");
    let nested=sub.join("위치.txt");
    let book=shelf.join("한글.epub");
    let path=key(&book)?;
    let root=key(&dir)?;
    fs::create_dir(&sibling)?;
    fs::write(sibling.join("유지.txt"),b"still indexed")?;
    fs::write(&nested,b"first")?;
    let initial=Scope::Library{root:dir.clone(),priority:None,metadata:false,force:false};
    assert_eq!(lib.scan(initial,&Progress::default())?.total,4);
    lib.write(|tx|{
        tx.execute("UPDATE files SET title='직접 입력',metadata_override=1,rating_override='7' WHERE path=?1",[&path])?;
        tx.execute("INSERT INTO reading_states(item_id,file_path,format,page_index,page_count,status,last_read_at,updated_at,revision)
            VALUES('refresh-sample',?1,'epub',5,21,'reading',?2,?2,4)",params![path,now()])?;
        Ok(())
    })?;
    let run=|folder:&Path,recursive:bool|lib.scan(Scope::Folder{root:dir.clone(),dir:folder.to_owned(),recursive},&Progress::default());
    let db=lib.read()?;
    let size=|file:&Path|Ok::<_,anyhow::Error>(db.query_row("SELECT cast(size as integer) FROM dup_target_index WHERE full_path=?1",[key(file)?],|r|r.get::<_,u64>(0))?);
    let counts=|p:&Path|Ok::<_,anyhow::Error>(db.query_row("SELECT child_folder_count,direct_file_count,recursive_file_count
        FROM library_folders WHERE library_path=?1 AND folder_path=?2",params![root,key(p)?],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?)))?);
    let initial_state=||db.query_row("SELECT last_scanned_at,fingerprint FROM library_scan_state WHERE library_path=?1",[&root],
        |r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)));
    let stamp=initial_state()?;
    let added=shelf.join("추가 폴더");
    fs::create_dir(&added)?;
    fs::write(added.join("새 파일.txt"),b"extra")?;
    fs::write(shelf.join("새 파일.txt"),b"added")?;
    fs::write(&nested,b"second version")?;
    fs::write(dir.join("노트.txt"),b"unrelated")?;
    fs::rename(&book,dir.join(".keep"))?;
    fs::rename(&sibling,dir.join(".other"))?;
    let direct=run(&shelf,false)?;
    assert_eq!((direct.total,direct.added,direct.updated,direct.removed,direct.hidden),(1,1,0,1,1));
    assert_eq!(size(&nested)?,5);
    assert_eq!(size(&dir.join("노트.txt"))?,4);
    assert_eq!(size(&sibling.join("유지.txt"))?,13);
    assert_eq!(counts(&shelf)?,(2,1,2));
    assert_eq!(counts(&added)?,(0,0,0));
    assert_eq!(counts(&dir)?,(2,1,4));
    assert!(lib.load()?.lookup(&book).is_none());
    assert_eq!(run(&shelf,false)?.processed,0);
    let full=run(&shelf,true)?;
    assert_eq!((full.total,full.added,full.updated,full.removed),(3,1,1,0));
    assert_eq!(size(&nested)?,14);
    assert_eq!(counts(&shelf)?,(2,1,3));
    assert_eq!(counts(&dir)?,(2,1,5));
    fs::rename(dir.join(".keep"),&book)?;
    fs::rename(&added,dir.join(".moved"))?;
    let restored=run(&shelf,false)?;
    assert_eq!((restored.added,restored.removed,restored.hidden),(1,1,1));
    let view=lib.load()?;
    assert!(view.lookup(&book).is_some());
    assert!(view.directory(&added).is_none());
    assert_eq!(counts(&shelf)?,(1,2,3));
    assert_eq!(counts(&dir)?,(2,1,5));
    assert_eq!(initial_state()?,stamp);
    let original=db.query_row("SELECT title,rating_override,page_index,revision FROM files JOIN reading_states ON path=file_path
        WHERE path=?1",[&path],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?)))?;
    assert_eq!(original,("직접 입력".into(),"7".into(),5,4));
    assert!(run(&sibling,false).is_err());
    assert!(run(dir.parent().unwrap(),true).is_err());
    #[cfg(unix)]
    assert!(run(&shelf.join("반복"),true).is_err());
    let cancel=Progress::default();
    cancel.cancel();
    assert!(lib.scan(Scope::Folder{root:dir.clone(),dir:shelf,recursive:true},&cancel).is_err());
    assert_eq!(counts(&dir)?,(2,1,5));
    Ok(())
}

#[test]
fn sidebar_and_rescan_use_the_same_two_minute_heartbeat() -> Result<()> {
    let (fixture, dir) = setup(None)?;
    let link = &fixture.link;
    let last = chrono::Utc::now() - chrono::Duration::seconds(96);
    let stamp = last.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    link.write(|tx| {
        tx.execute("INSERT INTO library_scan_state(library_path,status,last_checked_at)
            VALUES (?1,'scanning',?2)", params![key(&dir)?, stamp])?;
        Ok(())
    })?;
    let mut lib = link.load()?;
    let root = &lib.registrations[0];
    let row = &mut lib.scan_states[0];
    assert!(row.running && !row.retry);
    let run = || link.scan(Scope::Library { root: dir.clone(), metadata: false, priority: None, force: true },
        &Progress::default());
    let error = run().unwrap_err();
    assert!(format!("{error:#}").contains("다른 창에서 이 라이브러리를 갱신 중입니다."));
    row.refresh(root, last.timestamp_millis() + 120_000);
    assert!(row.running && !row.retry);
    row.refresh(root, last.timestamp_millis() + 120_001);
    assert!(!row.running && row.retry);
    assert_eq!(row.label, "중단됨");
    link.write(|tx| {
        tx.execute("UPDATE library_scan_state SET last_checked_at='2000-01-01T00:00:00.000Z'", [])?;
        Ok(())
    })?;
    assert!(link.load()?.scan_states[0].retry);
    run()?;
    assert!(!link.load()?.scan_states[0].retry);
    Ok(())
}

#[test]
fn sidebar_trusts_a_completed_index_with_a_fingerprint_after_the_root_timestamp_changes() -> Result<()> {
    let (fixture, dir) = setup(None)?;
    let lib = &fixture.link;
    let scope = Scope::Library { root: dir, metadata: false, priority: None, force: false };
    lib.scan(scope, &Progress::default())?;
    lib.write(|tx| {
        tx.execute("UPDATE library_scan_state SET root_mtime = 0", [])?;
        Ok(())
    })?;
    assert!(!lib.load()?.scan_states[0].retry);
    lib.write(|tx| {
        tx.execute("UPDATE library_scan_state SET fingerprint = ''", [])?;
        Ok(())
    })?;
    assert!(lib.load()?.scan_states[0].retry);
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

#[test]
fn explicit_preview_refreshes_disk_metadata_but_only_indexes_registered_books() -> Result<()> {
    let (f, dir) = setup(None)?;
    let link = &f.link;
    let root = dir.parent().unwrap().join("작업 폴더");
    fs::create_dir(&root)?;
    let outside = root.join("수신.epub");
    let neighbor = root.join("이웃.epub");
    let inside = dir.join("책장/한글.epub");
    for path in [&outside, &neighbor] { fs::copy(&inside, path)?; }
    let refresh = |paths| link.scan(Scope::Previews(paths), &Progress::for_window(false));
    assert!(link.scan(Scope::Books(vec![outside.clone()]), &Progress::default()).is_err());
    let report = refresh(vec![outside.clone(), outside.clone(), inside.clone()])?;
    assert_eq!((report.processed, report.added, report.covers), (2, 1, 2));
    let db = link.read()?;
    let cached = |path: &Path| -> Result<Option<String>> {
        Ok(db.query_row("SELECT thumb_path FROM files WHERE path=?1", [key(path)?], |r| r.get(0)).optional()?)
    };
    assert!(Path::new(&cached(&outside)?.unwrap()).is_file());
    assert!(cached(&neighbor)?.is_none());
    assert_eq!(db.query_row("SELECT count(*) FROM dup_target_index WHERE full_path=?1",
        [key(&outside)?], |r| r.get::<_, i64>(0))?, 0);
    let state = link.load()?;
    assert!(state.lookup(&outside).is_none());
    assert!(state.lookup(&inside).is_some());
    assert_eq!(state.registered().len(), 1);
    assert!(refresh(vec![link.0.source.join("library.db")]).is_err());
    #[cfg(unix)]
    {
        let alias = root.join("alias.epub");
        std::os::unix::fs::symlink(&neighbor, &alias)?;
        assert!(refresh(vec![alias]).is_err());
    }
    Ok(())
}

#[test]
fn metadata_slides_resolve_relocated_cached_and_custom_covers_only_under_thumbnails() -> Result<()> {
    let (f, dir) = setup(None)?;
    let link = &f.link;
    let run = |metadata, force, progress: &Progress| link.scan(
        Scope::Library { root: dir.clone(), metadata, priority: None, force }, progress,
    );
    run(false, false, &Progress::default())?;
    let book = key(&dir.join("책장/한글.epub"))?;
    let original: String = link.read()?.query_row("SELECT thumb_path FROM files WHERE path=?1", [&book], |r| r.get(0))?;
    let folder = link.0.source.join("thumbnails");
    let cover = fs::read(&original)?;
    for (name, force) in [("표지.jpg", false), ("이전설치/thumbnails/표지.jpg", true)] {
        fs::write(folder.join("표지.jpg"), &cover)?;
        link.write(|db| {
            db.execute("UPDATE files SET cover_override_path=?1,thumb_path='' WHERE path=?2", params![name, book])?;
            Ok(())
        })?;
        let progress = Progress::for_window(false);
        run(true, force, &progress)?;
        let shown = progress.first_cover().expect("first usable cached cover");
        assert!(shown.as_ref() == &cover);
    }
    let outside = dir.join("private.jpg");
    fs::write(&outside, &cover)?;
    link.write(|db| {
        db.execute("UPDATE files SET cover_override_path=?1 WHERE path=?2", params![key(&outside)?, book])?;
        Ok(())
    })?;
    let progress = Progress::for_window(false);
    run(true, true, &progress)?;
    assert!(progress.first_cover().is_none());
    Ok(())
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
    assert_eq!(Path::new(&thumb).parent(), Some(lib.0.source.join("thumbnails").as_path()));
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
    let metadata = Progress::for_window(false);
    assert_eq!(lib.scan(scan(true, true), &metadata)?.total, 2);
    assert!(metadata.previews_enabled());
    let forced = Progress::for_window(false);
    let selected=lib.scan(Scope::Books(vec![book.clone(),book.clone()]),&forced)?;
    assert!(!forced.previews_enabled());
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
    lib.list(ListEdit{when:&now(),key:"wishlist",expected_name:None,name:None,paths:&[(source.clone(),false)],include:true,remove:false})?;
    let prepare=||->Result<Batch>{
        let stamp=identity(&source)?.unwrap();
        let mut batch=Batch::default();
        batch.stage(&source,&stamp,&first,Some(8),|target|Ok(fs::write(target,b"first")?))?;
        batch.stage(&source,&stamp,&second,Some(6),|target|Ok(fs::write(target,b"second")?))?;
        batch.replace(&source,&stamp,&first,true)?;
        Ok(batch)
    };
    let blocked=backup.parent().unwrap();
    fs::write(blocked,b"occupied backup directory")?;
    assert!(prepare().is_err());
    assert_eq!(fs::read(&source)?,original);
    assert_eq!(fs::read(blocked)?,b"occupied backup directory");
    assert!(!first.parent().unwrap().exists());
    fs::remove_file(blocked)?;
    {
        let mut batch=Batch::default();
        let stamp=identity(&source)?.unwrap();
        assert!(batch.stage(&source,&stamp,&first,Some(8),|target|{
            fs::write(target,b"partial conversion")?;
            anyhow::bail!("conversion failed")
        }).is_err());
    }
    assert!(!first.parent().unwrap().exists());
    assert_eq!(fs::read(&source)?,original);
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

#[cfg(any(target_os = "macos", windows))]
#[test]
fn local_tree_rename_follows_the_root_and_keeps_the_previous_undo_scope() -> Result<()> {
    use crate::files::engine::{Change, Plan, Version};
    let temp = tempfile::tempdir()?;
    let parent = temp.path().canonicalize()?;
    let profile = parent.join("profile");
    let old = parent.join("old");
    let new = parent.join("new");
    fs::create_dir(&old)?;
    fs::write(old.join("a.txt"), b"book")?;
    let progress = Progress::default();
    for (from, to) in [(old.join("a.txt"), old.join("b.txt")), (old.clone(), new.clone())] {
        let mut plan = Plan::new(vec![Change { version: Version::read(&from)?, from: from.clone(), to }]);
        plan.selected_paths.insert(from);
        change_local_paths(std::slice::from_ref(&old), &profile, &plan, None, &progress)?;
    }
    assert_eq!(fs::read(new.join("b.txt"))?, b"book");
    assert!(undo_local_paths(&[], &profile).is_err());
    for current in [&new, &old] {
        let folders = std::slice::from_ref(current);
        let (id, undo) = undo_local_paths(folders, &profile)?;
        change_local_paths(folders, &profile, &Plan::new(undo), Some(&id), &progress)?;
    }
    assert_eq!(fs::read(old.join("a.txt"))?, b"book");
    assert!(!new.exists());
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn disk_actions_without_a_shared_database_scope_undo_and_trash_to_the_selection() -> Result<()> {
    use crate::files::{engine::{Change, Plan, Version}, removal::Batch};
    let temp = tempfile::tempdir()?;
    let parent = temp.path().canonicalize()?;
    let profile = parent.join("profile");
    let work = parent.join("수신");
    let child = work.join("읽을 책");
    fs::create_dir_all(&child)?;
    let book = work.join("모험.txt");
    let renamed = work.join("모험 01권.txt");
    let neighbor = work.join("다른 책.txt");
    fs::write(&book, b"one")?;
    fs::write(&neighbor, b"two")?;
    fs::write(child.join("inside.txt"), b"nested")?;
    let mut plan = Plan::new(vec![Change {
        from: book.clone(), to: renamed.clone(), version: Version::read(&book)?,
    }]);
    plan.selected_paths.insert(book.clone());
    change_local_paths(&[], &profile, &plan, None, &Progress::default())?;
    assert_eq!(fs::read(&renamed)?, b"one");
    assert!(undo_local_paths(std::slice::from_ref(&work), &profile).is_err());
    let (id, undo) = undo_local_paths(&[], &profile)?;
    change_local_paths(&[], &profile, &Plan::new(undo), Some(&id), &Progress::default())?;
    assert_eq!(fs::read(&book)?, b"one");
    let bucket = parent.join("basket");
    fs::create_dir(&bucket)?;
    let mut batch = Batch::prepare(vec![book.clone(), child.clone(), child.join("inside.txt")], &Progress::default())?;
    assert_eq!(batch.items.len(), 2);
    for item in &mut batch.items { item.browsed = true; }
    let (report, gone) = remove_local_paths(&[], &profile, batch, &Progress::default(), |item| {
        Ok(fs::rename(&item.path, bucket.join(item.path.file_name().unwrap()))?)
    })?;
    assert_eq!(report.count, 2);
    assert!(gone.includes(&book) && gone.includes(&child.join("inside.txt")));
    assert_eq!(fs::read(bucket.join("읽을 책/inside.txt"))?, b"nested");
    assert_eq!(fs::read(&neighbor)?, b"two");
    assert!(pending_local_removals(&profile)?.is_none());
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn disk_selection_renames_and_moves_only_the_chosen_paths_and_undo_keeps_history_scoped() -> Result<()> {
    use crate::files::{engine::{Change, Plan, Version}, movement::Draft};
    let (f, library) = setup(None)?;
    let parent = library.parent().unwrap();
    let profile = parent.join("profile");
    let work = parent.join("작업 폴더");
    let folder = work.join("읽을 책");
    fs::create_dir_all(&folder)?;
    let book = work.join("모험 01권.epub");
    let next = work.join("모험 02권.epub");
    let destination = library.join("모험 01권.epub");
    fs::copy("examples/books/02 바다를 걷는 시간.epub", &book)?;
    let bytes = fs::read(&book)?;
    let apply = |plan: &Plan| f.link.change_paths(&profile, plan, None, &Progress::default());
    let undo = || -> Result<()> {
        let (id, changes) = f.link.undo_paths(&profile)?;
        let mut wrong = Plan::new(changes.clone());
        wrong.rows[0].to = work.join("다른 이름.epub");
        assert!(f.link.change_paths(&profile, &wrong, Some(&id), &Progress::default()).is_err());
        f.link.change_paths(&profile, &Plan::new(changes), Some(&id), &Progress::default())?;
        Ok(())
    };
    for (from, to) in [(&book, next.clone()), (&folder, work.join("읽은 책"))] {
        let mut plan = Plan::new(vec![Change { from: from.clone(), to: to.clone(), version: Version::read(from)? }]);
        assert!(apply(&plan).is_err());
        plan.selected_paths.insert(work.clone());
        assert!(apply(&plan).is_err());
        plan.selected_paths.insert(from.clone());
        apply(&plan)?;
        assert!(to.exists() && !from.exists());
        undo()?;
        assert!(from.exists() && !to.exists());
    }
    let parent = library.join("책장");
    let mut stale = Plan::new(vec![Change {
        from: parent.clone(), to: library.join("새 이름"), version: Version::read(&parent)?,
    }]);
    stale.selected_paths.insert(parent.clone());
    f.link.patch(|config| { config["libraries"] = json!([library, parent.join("빈 폴더")]); Ok(()) })?;
    assert!(apply(&stale).is_err());
    assert!(parent.join("빈 폴더").is_dir());
    f.link.patch(|config| { config["libraries"] = json!([library]); Ok(()) })?;
    let mut wrong = Plan::new(vec![Change { from: book.clone(), to: folder.join("임의.epub"), version: Version::read(&book)? }]);
    wrong.selected_paths.insert(book.clone());
    assert!(apply(&wrong).is_err());
    let mut series = Draft::build(std::slice::from_ref(&book), None, false, &Progress::default())?.plan(false)?;
    series.selected_paths.insert(book.clone());
    apply(&series)?;
    assert_eq!(fs::read(&series.rows[0].to)?, bytes);
    let sorted = series.rows[0].to.parent().unwrap();
    undo()?;
    assert!(!sorted.exists());
    fs::create_dir(sorted)?;
    apply(&series)?;
    undo()?;
    assert!(sorted.is_dir());
    let mut plan = Draft::build(std::slice::from_ref(&book), Some(library.clone()), false, &Progress::default())?.plan(true)?;
    assert!(apply(&plan).is_err());
    plan.selected_paths.insert(book.clone());
    let result = apply(&plan)?;
    assert!(!result.refresh_warning && !result.cleanup_warning);
    let loaded = f.link.load()?;
    let id = loaded.lookup(&destination).expect("imported file");
    assert!(loaded.snapshot.as_ref().unwrap().cover(id).unwrap().is_file());
    assert!(loaded.lookup(&library.join("노트.txt")).is_none());
    assert_eq!(fs::read(&destination)?, bytes);
    undo()?;
    assert!(f.link.load()?.lookup(&destination).is_none());
    assert_eq!(fs::read(&book)?, bytes);
    assert!(!destination.exists());
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn disk_selection_rechecks_root_changes_protected_paths_and_replacement_before_trash() -> Result<()> {
    use crate::files::removal::Batch;
    let (f, library) = setup(None)?;
    let parent = library.parent().unwrap();
    let profile = parent.join("profile");
    let work = parent.join("임시 작업");
    let selected = work.join("읽을 책");
    let file = work.join("첫 번째.txt");
    fs::create_dir_all(&selected)?;
    fs::write(&file, b"first")?;
    let prepare = |path: &Path| -> Result<Batch> {
        let mut batch = Batch::prepare(vec![path.to_owned()], &Progress::default())?;
        assert_eq!(batch.items.len(), 1);
        batch.items[0].browsed = true;
        Ok(batch)
    };
    let reject = |batch| f.link.remove_paths(&profile, batch, &Progress::default(), |_| panic!("protected path"));
    assert!(reject(Batch::prepare(vec![file.clone()], &Progress::default())?).is_err());
    assert!(reject(prepare(&library)?).is_err());
    assert!(reject(prepare(&profile)?).is_err());
    let batch = prepare(&selected)?;
    f.link.patch(|config| { config["libraries"] = json!([library, selected]); Ok(()) })?;
    assert!(reject(batch).is_err());
    assert!(reject(prepare(&work)?).is_err());
    let stale = prepare(&file)?;
    fs::rename(&file, work.join("first.old"))?;
    fs::write(&file, b"replacement")?;
    let (report, gone) = reject(stale)?;
    assert_eq!(report.errors.len(), 1);
    assert!(!gone.includes(&file));
    assert_eq!(fs::read(&file)?, b"replacement");
    f.link.patch(|config| { config["libraries"] = json!([library]); Ok(()) })?;
    for path in [&file, &selected] {
        let basket = profile.join(path.file_name().unwrap());
        let (report, gone) = f.link.remove_paths(&profile, prepare(path)?, &Progress::default(),
            |item| Ok(fs::rename(&item.path, &basket)?))?;
        assert_eq!(report.count, 1);
        assert!(gone.includes(path) && !path.exists() && basket.exists());
    }
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn moving_a_browsed_folder_indexes_its_subtree_and_undo_restores_the_original() -> Result<()> {
    use crate::files::{engine::Plan, movement::Draft};
    let (f, library) = setup(None)?;
    let parent = library.parent().unwrap();
    let profile = parent.join("profile");
    let source = parent.join("받은 책/시리즈");
    let destination = library.join("시리즈");
    let book = source.join("부록/한글.epub");
    let installed = destination.join("부록/한글.epub");
    fs::create_dir_all(book.parent().unwrap())?;
    fs::copy("examples/books/02 바다를 걷는 시간.epub", &book)?;
    let bytes = fs::read(&book)?;
    let make = || Draft::build(std::slice::from_ref(&source), Some(library.clone()), false, &Progress::default())?.plan(true);
    let plan = make()?;
    let mut unrelated = Plan::new(plan.rows.clone());
    unrelated.target = Some(library.clone());
    assert!(f.link.change_paths(&profile, &unrelated, None, &Progress::default()).is_err());
    assert!(book.exists() && !installed.exists());
    let result = f.link.change_paths(&profile, &plan, None, &Progress::default())?;
    assert!(!result.refresh_warning && !result.cleanup_warning);
    assert_eq!(fs::read(&installed)?, bytes);
    assert!(!source.exists());
    let loaded = f.link.load()?;
    let id = loaded.lookup(&installed).unwrap();
    assert!(loaded.snapshot.as_ref().unwrap().cover(id).unwrap().is_file());
    assert!(loaded.lookup(&library.join("노트.txt")).is_none());
    let (id, changes) = f.link.undo_paths(&profile)?;
    let mut wrong = Plan::new(changes.clone());
    wrong.rows[0].to = parent.join("다른 위치");
    assert!(f.link.change_paths(&profile, &wrong, Some(&id), &Progress::default()).is_err());
    assert!(installed.exists() && !wrong.rows[0].to.exists());
    f.link.change_paths(&profile, &Plan::new(changes), Some(&id), &Progress::default())?;
    assert!(!destination.exists());
    assert_eq!(fs::read(&book)?, bytes);
    assert!(f.link.load()?.lookup(&installed).is_none());
    let db = f.link.read()?;
    assert_eq!(db.query_row("SELECT count(*) FROM dup_target_index", [], |r| r.get::<_, i64>(0))?, 0);
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn moving_a_browsed_folder_into_an_existing_local_folder_preserves_conflicts_and_undo() -> Result<()> {
    use crate::files::{engine::Plan, movement::{Choice, Draft}};
    let dir = tempfile::tempdir()?;
    let parent = dir.path().canonicalize()?;
    let profile = parent.join("profile");
    let source = parent.join("다운로드/책장");
    let target = parent.join("서재");
    let destination = target.join("책장");
    fs::create_dir_all(source.join("하위"))?;
    fs::create_dir_all(&destination)?;
    fs::write(source.join("첫권.txt"), b"added")?;
    fs::write(source.join("하위/둘째.txt"), b"two")?;
    fs::write(destination.join("첫권.txt"), b"keep")?;
    let mut draft = Draft::build(std::slice::from_ref(&source), Some(target.clone()), false, &Progress::default())?;
    assert_eq!(draft.counts().1, 1);
    assert!(draft.plan(true).is_err());
    draft.choose(Choice::Rename, true);
    let plan = draft.plan(true)?;
    let folders = std::slice::from_ref(&target);
    let result = change_local_paths(folders, &profile, &plan, None, &Progress::default())?;
    assert!(!result.cleanup_warning);
    assert!(source.parent().unwrap().is_dir() && !source.exists());
    assert_eq!(fs::read(destination.join("첫권.txt"))?, b"keep");
    assert_eq!(fs::read(destination.join("첫권 (2).txt"))?, b"added");
    assert_eq!(fs::read(destination.join("하위/둘째.txt"))?, b"two");
    let (id, changes) = undo_local_paths(folders, &profile)?;
    change_local_paths(folders, &profile, &Plan::new(changes), Some(&id), &Progress::default())?;
    assert_eq!(fs::read(source.join("첫권.txt"))?, b"added");
    assert_eq!(fs::read(source.join("하위/둘째.txt"))?, b"two");
    assert_eq!(fs::read(destination.join("첫권.txt"))?, b"keep");
    assert_eq!(fs::read_dir(destination)?.count(), 1);
    Ok(())
}

use super::*;

fn paths(root:&Path)->Locations{
    let portable=root.join("portable").join("BookManagerData");
    Locations{active:root.join("support/BookManagerData"),older:vec![portable.clone(),root.join("data")],
        portable:Some(portable)}
}

fn store(dir:&Path)->Result<()>{
    ensure_private(dir)?;
    seed::create(dir)
}

#[test]
fn unrelated_data_directory_is_ignored_but_previous_library_config_requires_its_database()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let paths=paths(tmp.path());
    let data=&paths.older[1];
    ensure_private(data)?;
    fs::write(data.join("config.json"),br#"{"app":"other"}"#)?;
    assert!(old_library(&paths)?.is_none());
    fs::write(data.join("config.json"),br#"{"libraries":[]}"#)?;
    assert!(install(&paths,false).is_err());
    assert!(!paths.active.exists());
    Ok(())
}

#[test]
fn unsupported_portable_marker_or_schema_stays_in_original_location()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let paths=paths(tmp.path());
    let old=&paths.older[0];
    store(old)?;
    let marker=old.join(MARKER);
    fs::write(&marker,br#"{"version":2,"completed":true}"#)?;
    assert!(install(&paths,false).is_err());
    assert!(!paths.active.exists());
    fs::write(&marker,br#"{"version":1,"completed":true}"#)?;
    database(old)?.execute("ALTER TABLE reading_states RENAME COLUMN revision TO revision_old",[])?;
    assert!(install(&paths,false).is_err());
    assert!(!paths.active.exists() && marker.exists());
    Ok(())
}

#[test]
fn migrate_wal_cover_references_and_activity_without_modifying_original()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let paths=paths(tmp.path());
    let old=&paths.older[0];
    store(old)?;
    let src=old.join("thumbnails/표지.webp");
    let next=paths.active.join("thumbnails/표지.webp");
    ensure_private(src.parent().unwrap())?;
    fs::write(&src,b"cover")?;
    let external=tmp.path().join("other/preview.png");
    let db=database(old)?;
    db.execute_batch("PRAGMA wal_autocheckpoint=0;")?;
    db.execute("INSERT INTO files(path,title,thumb_path,cover_override_path) VALUES('book.epub','fixture',?1,?2)",
        [src.to_str(),external.to_str()])?;
    db.execute("INSERT INTO reading_states(item_id,file_path,page_index,page_count,last_read_at,updated_at)
        VALUES('entry','book.epub',25,47,'a','b')",[])?;
    let record=json!({"thumb_path":src,"cover_override_path":external,"other":true});
    db.execute("INSERT INTO text_metadata(content_hash,metadata_json,record_json,cover_path,updated_at)
        VALUES('test','{}',?1,?2,'now')",[record.to_string(),src.to_string_lossy().to_string()])?;
    let snapshot=||["config.json","library.db","library.db-wal"].map(|name|fs::read(old.join(name)).unwrap());
    let before=snapshot();
    assert!(!before[2].is_empty());
    assert_eq!(install(&paths,false)?,Origin::Migrated);
    assert_eq!(snapshot(),before);
    assert_eq!(fs::read(&src)?,fs::read(&next)?);
    let active=database(&paths.active)?;
    let info=active.query_row("SELECT thumb_path,cover_override_path FROM files",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?;
    assert_eq!((Path::new(&info.0),Path::new(&info.1)),(next.as_path(),external.as_path()));
    let json:String=active.query_row("SELECT record_json FROM text_metadata",[],|r|r.get(0))?;
    assert_eq!(serde_json::from_str::<Value>(&json)?,json!({"thumb_path":next,"cover_override_path":external,"other":true}));
    assert_eq!(active.query_row("SELECT page_index FROM reading_states",[],|r|r.get::<_,i32>(0))?,25);
    active.execute("UPDATE reading_states SET page_index=32",[])?;
    assert_eq!(install(&paths,false)?,Origin::Existing);
    assert_eq!(active.query_row("SELECT page_index FROM reading_states",[],|r|r.get::<_,i32>(0))?,32);
    assert_eq!(db.query_row("SELECT page_index FROM reading_states",[],|r|r.get::<_,i32>(0))?,25);
    Ok(())
}

#[test]
fn current_database_wins_and_valid_previous_settings_survive_recovery()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let paths=paths(tmp.path());
    store(&paths.active)?;
    store(&paths.older[0])?;
    let config=br#"{"libraries":[],"custom":{"mode":"saved"}}"#;
    fs::write(paths.active.join("config.json"),config)?;
    assert_eq!(install(&paths,false)?,Origin::Existing);
    let parent=paths.active.parent().unwrap();
    let pending=parent.join(PENDING);
    fs::write(&pending,"portable-data-migration")?;
    let backup=parent.join(BACKUP);
    fs::rename(&paths.active,&backup)?;
    assert_eq!(install(&paths,false)?,Origin::Restored);
    assert_eq!(fs::read(paths.active.join("config.json"))?,config);
    assert_eq!(fs::read(backup.join("config.json"))?,config);
    assert!(!pending.exists());
    fs::write(&pending,"portable-data-migration")?;
    assert_eq!(install(&paths,false)?,Origin::Existing);
    assert!(!pending.exists());
    fs::write(paths.active.join(MARKER),br#"{"version":1,"completed":false}"#)?;
    assert!(install(&paths,false).is_err());
    Ok(())
}

#[test]
fn missing_source_with_a_backup_or_failed_migration_never_becomes_a_blank_library()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let paths=paths(tmp.path());
    assert_eq!(install(&paths,true)?,Origin::Offline);
    assert!(!paths.active.exists());
    let parent=paths.active.parent().unwrap();
    ensure_private(parent)?;
    let pending=parent.join(PENDING);
    fs::write(&pending,"portable-data-migration")?;
    assert!(install(&paths,false).is_err());
    assert!(pending.exists() && !paths.active.exists());
    fs::remove_file(pending)?;
    let old=&paths.older[0];
    store(old)?;
    let original=fs::read(old.join("library.db"))?;
    fs::write(old.join("config.json"),b"{")?;
    assert!(install(&paths,false).is_err());
    assert_eq!(fs::read(old.join("library.db"))?,original);
    assert!(!paths.active.exists());
    assert_eq!(fs::read_dir(parent)?.count(),0);
    Ok(())
}

#[test]
fn empty_install_creates_a_library_once_and_isolated_test_paths_are_independent()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let locations=paths(tmp.path());
    assert_eq!(install(&locations,false)?,Origin::Created);
    validate_stage(&locations.active)?;
    let before=fs::read(locations.active.join("library.db"))?;
    assert_eq!(install(&locations,false)?,Origin::Existing);
    assert_eq!(fs::read(locations.active.join("library.db"))?,before);
    Ok(())
}

#[cfg(unix)]
#[test]
fn linked_entry_and_read_only_destination_leave_source_and_target_untouched()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let paths=paths(tmp.path());
    let old=&paths.older[0];
    store(old)?;
    let outside=tmp.path().join("outside");
    fs::write(&outside,b"outside")?;
    std::os::unix::fs::symlink(&outside,old.join("linked"))?;
    assert!(install(&paths,false).is_err());
    assert_eq!(fs::read(&outside)?,b"outside");
    assert!(!paths.active.exists());
    fs::remove_file(old.join("linked"))?;
    let parent=paths.active.parent().unwrap();
    fs::set_permissions(parent,fs::Permissions::from_mode(0o500))?;
    let result=install(&paths,false);
    fs::set_permissions(parent,fs::Permissions::from_mode(0o700))?;
    if !std::env::var("USER").is_ok_and(|u|u=="root") {
        assert!(result.is_err());
        assert!(!paths.active.exists());
    }
    assert!(old.join("library.db").is_file());
    Ok(())
}

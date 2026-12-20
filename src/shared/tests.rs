use super::*;
use crate::catalog::Details;
use serde_json::json;
use chrono::{Local, TimeZone};

struct Fixture {
    _folder: tempfile::TempDir,
    link: Shared,
    book: PathBuf,
}

fn sandbox(source: Option<&Path>) -> Result<Fixture> {
    let tmp = tempfile::tempdir()?;
    let parent = tmp.path().canonicalize()?;
    let live = parent.join("legacy");
    let copy = parent.join("copy");
    let library = parent.join("한글 자료");
    fs::create_dir(&live)?;
    fs::create_dir(&copy)?;
    let mut book = library.join("어제의 책.epub");
    let path = live.join("library.db");
    let mut prefs = if let Some(readonly) = source {
        ensure!(readonly.join("library.db").metadata()?.permissions().readonly());
        fs::copy(readonly.join("library.db"), &path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        }
        let db = Connection::open(&path)?;
        book = PathBuf::from(db.query_row("SELECT path FROM files WHERE lower(ext) IN ('epub','.epub')
            AND NOT EXISTS(SELECT 1 FROM reading_states WHERE file_path=files.path) LIMIT 1", [],
            |row| row.get::<_, String>(0))?);
        serde_json::from_slice::<Value>(&fs::read(readonly.join("preferences.json"))?)?
    } else {
        let db = Connection::open(&path)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE library_meta(key TEXT PRIMARY KEY,value TEXT);
            INSERT INTO library_meta VALUES('reading_device_id','test-device');
            CREATE TABLE files(path TEXT PRIMARY KEY, title, writer, genre, publisher, ext, size, mtime,
                page_count, rating_override, rating, has_metadata, thumb_path, cover_override_path,
                duration_seconds, metadata_override);
            CREATE TABLE library_folders(folder_path);
            CREATE TABLE reading_states(item_id TEXT PRIMARY KEY, file_path TEXT UNIQUE, format, locator_json,
                page_index, page_count, scroll_percent, position_seconds, duration_seconds, status,
                last_read_at, updated_at, device_id, revision INTEGER, deleted_at, retain_outside_library);
            CREATE TABLE reading_file_activity(path TEXT PRIMARY KEY,added_at TEXT DEFAULT '',updated_at, metadata_updated_at);
            CREATE TABLE reading_lists(id TEXT PRIMARY KEY,name,name_key TEXT UNIQUE,kind,created_at);
            INSERT INTO reading_lists VALUES('want-to-read','','','wishlist','');
            CREATE TABLE reading_list_members(list_id TEXT REFERENCES reading_lists(id) ON DELETE CASCADE,
                path,added_at,is_directory,PRIMARY KEY(list_id,path));
            CREATE TABLE reading_daily_activity(date,path,seconds,reading_epoch_id,PRIMARY KEY(date,path,reading_epoch_id));
            CREATE TABLE reading_completions(month,path,date,completed_at,reading_epoch_id,PRIMARY KEY(month,path,reading_epoch_id));
            CREATE TABLE reading_activity_events(event_id TEXT PRIMARY KEY,path,started_at,ended_at,reading_epoch_id);
            CREATE TABLE local_reading_activity_identity(current_epoch_id);
            INSERT INTO local_reading_activity_identity VALUES('active');
            CREATE TABLE reading_monthly_goals(month TEXT PRIMARY KEY,books,minutes);")?;
        db.execute("INSERT INTO files(path,ext,page_count,has_metadata) VALUES(?1,'.epub',12,0)", [key(&book)?])?;
        json!({"libraries":[library],"api_keys":{"service":"kept"},"untouched":[1,"example"]})
    };
    prefs["thumbnail_directory"] = json!(live.join("thumbnails"));
    fs::write(live.join("config.json"), serde_json::to_vec(&prefs)?)?;
    fs::write(copy.join("preferences.json"), serde_json::to_vec(&prefs)?)?;
    fs::copy(path, copy.join("library.db"))?;
    let link = Shared::bind(live, copy)?;
    Ok(Fixture { _folder: tmp, link, book })
}

#[test]
fn standalone_wal_database_opens_read_only_and_sees_live_changes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().canonicalize()?;
    let path = dir.join("분리한 서재.db");
    {
        let db = Connection::open(dir.join("origin.db"))?;
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE data(n); INSERT INTO data VALUES(1);
            PRAGMA wal_checkpoint(TRUNCATE);")?;
        fs::copy(dir.join("origin.db"),&path)?;
    }
    let before = fs::read(&path)?;
    let read = open_existing(&path,false)?;
    assert!(read.is_readonly("main")?);
    assert!(read.execute("DELETE FROM data",[]).is_err());
    let value = || read.query_row("SELECT n FROM data",[],|r|r.get::<_,i64>(0));
    assert_eq!(value()?,1);
    assert_eq!(fs::read(&path)?,before);
    let writer = Connection::open(&path)?;
    writer.execute("UPDATE data SET n=2",[])?;
    assert_eq!(value()?,2);
    assert!(open_existing(&dir.join("nonexistent"),false).is_err());
    assert!(!dir.join("nonexistent").exists());
    Ok(())
}

#[test]
fn clear_requires_an_unchanged_set_and_retains_documents_locators_and_statistics() -> Result<()> {
    let Fixture { link, book, _folder } = sandbox(None)?;
    let mut reader = Progress::begin(&link, &book)?.unwrap().0;
    let state = json!({"pageCount":12, "pageIndex":11, "completed":true});
    reader.save("epub", &state, 3.)?;
    let first = link.history()?;
    reader.save("epub", &state, 0.)?;
    assert!(link.clear_history(first).is_err());
    assert_eq!(link.clear_history(link.history()?)?, 1);
    assert_eq!(link.history()?.count(), 0);
    assert!(reader.save("epub", &state, 1.).is_err());
    let db = link.read()?;
    for table in ["files","reading_completions","reading_states","reading_daily_activity"] {
        assert_eq!(db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_,usize>(0))?, 1);
    }
    assert_eq!(db.query_row("SELECT page_index FROM reading_states", [], |r| r.get::<_,u32>(0))?, 11);
    Ok(())
}

#[test]
fn concurrent_reader_and_bulk_actions_use_one_state_and_preserve_activity() -> Result<()> {
    let Fixture { link, book, _folder } = sandbox(None)?;
    let mut reader = Progress::begin(&link, &book)?.unwrap().0;
    let mut other = reader.clone();
    let mut state = json!({"pageCount":12, "pageIndex":4, "nativeAnchor":[2,10],
        "nativeAddedCover":true, "nativeScrollFraction":0.41, "completed":false});
    reader.save("epub", &state, 10.)?;
    assert!(other.save("epub", &state, 12.).is_err());
    let (_, reopened) = Progress::begin(&link, &book)?.unwrap();
    assert_eq!(reopened["nativeAnchor"], state["nativeAnchor"]);
    assert_eq!(reopened["nativeScrollFraction"], 0.41);
    assert_eq!(reopened["locator"]["kind"], "normalized");
    state["completed"] = json!(true);
    reader.save("epub", &state, 0.)?;
    reader.save("epub", &state, 0.)?;
    let db = link.read()?;
    assert!(db.is_readonly("main")?);
    let (rows, rev, device, count, time): (i64,i64,String,i64,f64) = db.query_row(
        "SELECT count(*),revision,device_id,(SELECT count(*) FROM reading_completions),
        (SELECT sum(seconds) FROM reading_daily_activity) FROM reading_states", [],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    assert_eq!((rows,rev,device.as_str(),count,time), (1,3,"test-device",1,10.));
    for (action, percent) in [(Update::Reset,0), (Update::Read,100), (Update::Forget,0)] {
        link.update_reading(std::slice::from_ref(&book), action)?;
        assert_eq!(link.load()?.books[0].percent, percent);
    }
    assert!(other.save("epub", &state, 4.).is_err());
    let (id, rev, retained): (String,i64,i64) = db.query_row(
        "SELECT item_id,revision,retain_outside_library FROM reading_states WHERE deleted_at<>''",[],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    assert_eq!((id.len(),rev,retained),(36,6,0));
    assert!(link.update_reading(&[book.clone(),book.with_extension("missing")], Update::Read).is_err());
    assert!(link.load()?.recent.is_empty());
    assert_eq!(snapshot::open(&link.0.backup)?.query_row("SELECT count(*) FROM reading_states", [], |r| r.get::<_, usize>(0))?,0);
    Ok(())
}

#[test]
fn midnight_overlap_reset_epoch_and_stale_goal_are_handled_once() -> Result<()> {
    let Fixture { link, book, _folder } = sandbox(None)?;
    let path = key(&book)?;
    let midnight = Local.with_ymd_and_hms(2026, 6, 12, 0, 0, 0).unwrap().timestamp_millis();
    link.write(|db| {
        progress::activity(db, &path, midnight - 12_000, midnight + 5_000)?;
        progress::activity(db, &path, midnight - 5_000, midnight + 6_500)?;
        progress::activity(db, &path, midnight - 200, midnight + 100)?;
        Ok(())
    })?;
    link.goal("2026-06", None, [6,75])?;
    assert!(link.goal("2026-06", None, [8,240]).is_err());
    let lib = link.load()?;
    assert_eq!(lib.activity.days["2026-06-11"],12.);
    assert_eq!(lib.activity.days["2026-06-12"],6.5);
    assert_eq!(lib.activity.goals["2026-06"],[6,75]);
    link.write(|db| {
        db.execute("UPDATE local_reading_activity_identity SET current_epoch_id='next'", [])?;
        progress::activity(db, &path, midnight - 20, midnight + 20)
    })?;
    assert_eq!(link.load()?.activity.days["2026-06-12"],0.02);
    Ok(())
}

fn exercise_catalog(link: &Shared, book: &Path) -> Result<()> {
    let mut lib = link.load()?;
    let id = lib.lookup(book).context("책 연결 실패")?;
    let expected = Details::from(&lib.books[id]);
    lib.books[id].title = "이식 검사 전용".into();
    lib.books[id].rating = 85;
    let edited = Details::from(&lib.books[id]);
    edited.save_shared(link, book, &expected)?;
    assert!(edited.save_shared(link, book, &expected).is_err());
    let paths = [(book.to_owned(),false), (book.parent().unwrap().to_owned(),true)];
    let change = |id, name, previous, remove| link.list(ListEdit {
        key:id, expected_name:previous, name, paths:&paths, include:true, remove,
    });
    let key = change("local:1", Some("검사 전용 84"), None, false)?;
    change(&key, Some("이름 변경 84"), Some("검사 전용 84"), false)?;
    assert!(change(&key, None, Some("검사 전용 84"), true).is_err());
    change("wishlist", None, None, false)?;
    let lib = link.load()?;
    let id = lib.lookup(book).unwrap();
    assert!(lib.books[id].title == "이식 검사 전용");
    assert_eq!(lib.books[id].rating,85);
    assert!(lib.books[id].want);
    let list = lib.collections.iter().find(|l| l.key == key).unwrap();
    assert_eq!(list.folders, [lib.books[id].folder]);
    assert_eq!(list.files, [id]);
    change(&key, None, Some("이름 변경 84"), true)?;
    let mut progress = Progress::begin(link, book)?.unwrap().0;
    progress.save("epub", &json!({"pageCount":12,"pageIndex":6,"completed":false}), 7.)?;
    let db = link.read()?;
    assert!(db.prepare("SELECT 1 FROM files WHERE path=?1")?.exists([super::key(book)?])?);
    assert!(!db.prepare("SELECT 1 FROM reading_list_members WHERE list_id=?1")?
        .exists([key.trim_start_matches("legacy:")])?);
    assert_eq!(db.query_row("PRAGMA quick_check(1)",[], |r| r.get::<_, String>(0))?, "ok");
    Ok(())
}

#[test]
fn bidirectional_metadata_list_and_settings_edits_do_not_replace_other_values() -> Result<()> {
    let fixture = sandbox(None)?;
    let folder = fixture.book.parent().unwrap();
    let link = &fixture.link;
    exercise_catalog(link, &fixture.book)?;
    link.favorite(folder, true)?;
    assert_eq!(link.load()?.favorites.len(),1);
    link.favorite(folder, false)?;
    let prefs: Value = serde_json::from_slice(&fs::read(link.0.source.join("config.json"))?)?;
    assert_eq!(prefs["favorites"],json!([]));
    assert_eq!(prefs["api_keys"]["service"],"kept");
    assert_eq!(prefs["untouched"],json!([1,"example"]));
    let external = Connection::open(link.0.source.join("library.db"))?;
    external.execute("UPDATE files SET title='다른 창에서 변경'",[])?;
    assert_eq!(link.load()?.books[0].title, "다른 창에서 변경");
    Ok(())
}

#[test]
#[ignore = "requires an immutable, validated snapshot and a disposable working copy"]
fn disposable_full_catalog_round_trip() -> Result<()> {
    let original = PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").context("BM_AUDIT_SNAPSHOT")?);
    let fixture = sandbox(Some(&original))?;
    exercise_catalog(&fixture.link, &fixture.book)?;
    let db = fixture.link.read()?;
    let mut find = db.prepare("SELECT 1 FROM files_search_fts JOIN files_search_ids ids
        ON ids.search_id=files_search_fts.rowid WHERE files_search_fts MATCH ?1 AND ids.path=?2")?;
    assert!(find.exists(params![r#""이식 검사 전용""#, key(&fixture.book)?])?);
    assert!(find.exists(params![r#""검사 전""#, key(&fixture.book)?])?);
    Ok(())
}

use super::*;
use crate::catalog::Details;
use serde_json::json;
use chrono::{Local, TimeZone};
mod sharing;

mod scanning;
mod histories;
mod pending;
mod metadata_save;
mod compact;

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
fn appearance_edits_do_not_overwrite_another_window_or_inherit_invalid_values() -> Result<()> {
    use crate::appearance::Theme;
    let Fixture { _folder, link, .. } = sandbox(None)?;
    let file = link.0.source.join("config.json");
    let old = Theme::default();
    link.patch(|raw| {
        raw["app_surface_opacity"] = json!(86);
        raw["app_pattern_density"] = json!(0);
        raw["app_style"] = json!("unknown");
        Ok(())
    })?;
    let next = Theme { mode: 2, accent: 4, ..old };
    let saved = link.apply_appearance(old, next)?;
    assert_eq!(saved, Theme { density: Some(0), opacity: 86, ..next });
    let committed = fs::read(&file)?;
    let raw = serde_json::from_slice::<Value>(&committed)?;
    assert_eq!(raw["app_style"], "unknown");
    assert_eq!(raw["app_accent"], "orange");
    assert_eq!(raw["api_keys"]["service"], "kept");
    assert_eq!(raw["untouched"], json!([1, "example"]));
    assert!(link.apply_appearance(old, Theme { mode: 1, glow: 100, ..old }).is_err());
    assert_eq!(committed, fs::read(&file)?);
    assert_eq!(Theme::read(&import::settings(&file, &link.0.source)?), saved);
    Ok(())
}

#[test]
fn rating_edit_checks_file_and_db_and_rolls_back_on_commit_failure() -> Result<()> {
    use crate::catalog::rating::Source;
    let Fixture { _folder, link, book } = sandbox(None)?;
    fs::create_dir(book.parent().unwrap())?;
    let data = fs::read("examples/books/02 바다를 걷는 시간.epub")?;
    fs::write(&book,&data)?;
    let score = |source:&Source,rating| source.save(&book,rating,false,true,Some(&link),|_|unreachable!());
    let source = Source::read(&book,Some(&link),0)?;
    link.write(|tx|{
        tx.execute("UPDATE files SET rating='5'",[])?;
        Ok(())
    })?;
    assert!(score(&source,8).is_err());
    assert_eq!(fs::read(&book)?,data);
    assert!(Source::read(&book,Some(&link),0).is_err());
    let source = Source::read(&book,Some(&link),50)?;
    link.write(|tx|{
        tx.execute_batch("CREATE TABLE required(id INTEGER PRIMARY KEY);
            CREATE TABLE dependent(id INTEGER REFERENCES required(id) DEFERRABLE INITIALLY DEFERRED);
            CREATE TRIGGER fail_commit AFTER UPDATE ON files BEGIN INSERT INTO dependent VALUES(1); END;")?;
        Ok(())
    })?;
    assert!(score(&source,7).is_err());
    assert_eq!(fs::read(&book)?,data);
    assert_eq!(link.read()?.query_row("SELECT rating FROM files",[],|r|r.get::<_,String>(0))?,"5");
    link.write(|tx|{
        tx.execute_batch("DROP TRIGGER fail_commit")?;
        Ok(())
    })?;
    let source = Source::read(&book,Some(&link),50)?;
    let (changed,reason) = score(&source,9)?;
    assert!(reason.is_none());
    assert_eq!(changed.as_ref(),crate::import::identity(&book)?.as_ref());
    assert_ne!(fs::read(&book)?,data);
    let db = link.read()?;
    let row = db.query_row("SELECT rating,rating_override,size FROM files",[], |r|
        Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,u64>(2)?)))?;
    assert_eq!(row,("9".into(),"".into(),book.metadata()?.len()));
    assert_eq!(link.load()?.books[0].rating,90);
    let source = Source::read(&book,Some(&link),90)?;
    fs::write(&book,b"broken")?;
    assert!(score(&source,6).is_err());
    let source = Source::read(&book,Some(&link),90)?;
    let (changed,reason) = score(&source,6)?;
    assert!(changed.is_none() && reason.is_some());
    assert_eq!(fs::read(&book)?,b"broken");
    assert_eq!(db.query_row("SELECT rating_override FROM files",[],|r|r.get::<_,String>(0))?,"6");
    assert_eq!(link.load()?.books[0].rating,60);
    Ok(())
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
    assert!(link.clear_history(first, |_, _| Ok(())).is_err());
    assert_eq!(link.clear_history(link.history()?, |_, _| Ok(()))?, 1);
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
    for (action, percent) in [(Update::Reset,0), (Update::Read,100)] {
        link.update_reading(std::slice::from_ref(&book), action)?;
        assert_eq!(link.load()?.books[0].percent, percent);
    }
    assert!(link.update_reading(std::slice::from_ref(&book), Update::Forget).is_err());
    assert!(link.remove_recent(&book, |_, _| anyhow::bail!("no room")).is_err());
    assert_eq!(link.load()?.books[0].percent, 100);
    let mut stamp = String::new();
    link.remove_recent(&book, |items, removed| {
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].1, 5);
        stamp = removed.to_owned();
        Ok(())
    })?;
    assert_eq!(link.load()?.books[0].percent, 0);
    assert!(Snapshot::state_from(&db, &book)?.is_none());
    assert!(Snapshot::state_at_revision(&db, &book, "older")?.is_none());
    let saved_path = db.query_row("SELECT file_path FROM reading_states", [], |r| r.get::<_, String>(0))?;
    assert!(Snapshot::state_at_revision(&db, Path::new(&saved_path), &stamp)?.is_some());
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
    assert!(link.goal("2026-06", None, [8,240]).unwrap_err().is::<GoalChanged>());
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
        when: &now(), key:id, expected_name:previous, name, paths:&paths, include:true, remove,
    });
    let (key, added) = change("local:1", Some("검사 전용 84"), None, false)?;
    assert_eq!(added, 2);
    assert_eq!(change(&key, Some("이름 변경 84"), Some("검사 전용 84"), false)?.1, 0);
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
fn latest_shelf_keeps_millisecond_order_without_inventing_added_dates() -> Result<()> {
    let fixture = sandbox(None)?;
    let first = fixture.book.with_file_name("a.epub");
    let second = fixture.book.with_file_name("b.epub");
    fixture.link.write(|db| {
        db.execute("UPDATE files SET mtime=1700000000999", [])?;
        db.execute("INSERT INTO reading_file_activity(path,added_at) VALUES(?1,'2020-01-01T00:00:00Z')",
            [key(&fixture.book)?])?;
        db.execute("INSERT INTO files(path,ext,mtime) VALUES(?1,'.epub',1700000000100),(?2,'.epub',1700000000900)",
            params![key(&first)?, key(&second)?])?;
        Ok(())
    })?;
    let lib = fixture.link.load()?;
    let a = lib.lookup(&first).unwrap();
    let b = lib.lookup(&second).unwrap();
    assert_eq!(lib.activity.latest, [b, a, lib.lookup(&fixture.book).unwrap()]);
    assert_eq!(lib.activity.added_at[a], 0);
    assert_eq!(lib.books[b].modified_ms, 1_700_000_000_900);
    let earlier = crate::Entry::Book(a);
    let later = crate::Entry::Book(b);
    assert!(crate::Sort::Date.compare(earlier, later, &lib, false).is_lt());
    assert!(crate::Sort::Date.compare(earlier, later, &lib, true).is_gt());
    assert_eq!(crate::columns::table::text(&lib, later, 13, true, crate::Route::All), "2023-11-14T22:13:20.900Z");
    Ok(())
}

#[test]
fn dates_are_limited_after_scope_and_shortcuts_do_not_expand_the_catalog() -> Result<()> {
    let fixture = sandbox(None)?;
    let link = &fixture.link;
    let outside = link.0.source.join("외부 폴더");
    link.favorite(&outside,true)?;
    let before = link.load()?;
    assert!(link.changed(before.source_version.as_ref())?.is_none());
    link.write(|db| {
        let timestamp = now();
        let inside = (chrono::Utc::now()-chrono::Duration::days(3)).to_rfc3339_opts(chrono::SecondsFormat::Millis,true);
        let mut insert = db.prepare("INSERT INTO files(path,ext) VALUES(?1,'.epub')")?;
        let mut activity = db.prepare("INSERT INTO reading_file_activity(path,added_at,updated_at) VALUES(?1,?2,?3)")?;
        for i in 0..1001 {
            let p = key(&outside.join(format!("{i}.epub")))?;
            insert.execute([&p])?;
            activity.execute(params![p,timestamp,timestamp])?;
        }
        activity.execute(params![key(&fixture.book)?,inside,timestamp])?;
        Ok(())
    })?;
    let lib = link.changed(before.source_version.as_ref())?.context("expected a changed library")?;
    assert_eq!(lib.registered().len(),1);
    assert_eq!(lib.updated,[0]);
    assert_eq!(lib.added,[0]);
    assert!(lib.activity.dates[1][&0] < lib.activity.dates[2][&0]);
    assert!(link.changed(lib.source_version.as_ref())?.is_none());
    Ok(())
}

#[test]
fn collection_picker_orders_simultaneous_creations_by_name() -> Result<()> {
    let fixture = sandbox(None)?;
    fixture.link.write(|db| {
        db.execute_batch("INSERT INTO reading_lists VALUES
            ('one','여행','여행','collection','2026-05-02'),
            ('two','주말','주말','collection','2026-05-01'),
            ('three','A','a','collection','2026-05-02');")?;
        Ok(())
    })?;
    let lib = fixture.link.load()?;
    let names = lib.collections.iter().map(|list| list.name.as_str()).collect::<Vec<_>>();
    assert_eq!(names, ["주말", "A", "여행"]);
    Ok(())
}

#[test]
fn collection_art_keeps_file_priority_and_added_order_independent_of_display_and_wishes() -> Result<()> {
    use crate::browser::{Browser, Entry, Route};
    let fixture = sandbox(None)?;
    let folder = fixture.book.parent().unwrap().join("Volumes");
    let [a, b, z, note] = ["1.cbz", "2.cbz", "9.cbz", "notes.txt"].map(|name| folder.join(name));
    fixture.link.write(|db| {
        db.execute("INSERT INTO reading_lists VALUES('set','Set','set','collection','2026-01-01')", [])?;
        for (path, date, direct) in [
            (&note, "2026-01-01", true), (&z, "2026-01-02", true),
            (&b, "2026-01-02", true), (&a, "2026-01-03", false),
        ] {
            let ext = if path == &note { ".txt" } else { ".cbz" };
            let path = key(path)?;
            db.execute("INSERT INTO files(path,ext) VALUES(?1,?2)", params![path, ext])?;
            if ext != ".txt" {
                db.execute("INSERT INTO reading_list_members VALUES('want-to-read',?1,?2,0)", params![path, date])?;
            }
            if direct {
                db.execute("INSERT INTO reading_list_members VALUES('set',?1,?2,0)", params![path, date])?;
            }
        }
        db.execute("INSERT INTO reading_list_members VALUES('set',?1,'2025-12-01',1)", [key(&folder)?])?;
        Ok(())
    })?;
    for _ in 0..2 {
        let lib = fixture.link.load()?;
        let [first, second, last] = [&a, &b, &z].map(|p| lib.lookup(p).unwrap());
        let candidates = || Entry::Collection(0).cover_candidates(&lib);
        assert_eq!(candidates(), [second, last, first]);
        assert_eq!(lib.wanted, [first, second, last]);
        let mut shelf = Browser::default();
        shelf.visit(Route::Collection(0), &lib, true);
        assert_eq!(shelf.entries.len(), 4);
        assert_eq!(shelf.entries[0], Entry::Folder(lib.directory(&folder).unwrap()));
        shelf.descending = !shelf.descending;
        shelf.rebuild(&lib);
        assert_eq!(candidates(), [second, last, first]);
    }
    Ok(())
}

#[test]
fn missing_members_keep_exact_file_and_directory_types_across_reloads() -> Result<()> {
    let fixture = sandbox(None)?;
    let link = &fixture.link;
    let folder = link.0.source.join("오프라인").join("미분류");
    let file = folder.join("사라진 책.epub");
    link.write(|db| {
        db.execute("INSERT INTO reading_list_members VALUES('want-to-read',?1,'',1)",[folder.to_str()])?;
        db.execute("INSERT INTO reading_list_members VALUES('want-to-read',?1,'',0)",[file.to_str()])?;
        Ok(())
    })?;
    let lib = link.load()?;
    assert_eq!(lib.registered().len(),1);
    assert_eq!(lib.wishes(),2);
    assert_eq!(lib.folder_wishes,[lib.directory(&folder).unwrap()]);
    assert_eq!(lib.wanted,[lib.recent_file(&file).unwrap()]);
    let update = |path,dir| link.list(ListEdit {
        when: &now(), key:"wishlist", name:None, expected_name:None, paths:&[(path,dir)], include:false, remove:false
    });
    assert!(update(folder.clone(),false).is_err());
    update(folder,true)?;
    let lib = link.load()?;
    assert!(lib.folder_wishes.is_empty());
    assert_eq!(lib.wanted,[lib.recent_file(&file).unwrap()]);
    update(file,false)?;
    assert_eq!(link.load()?.wishes(),0);
    Ok(())
}

#[test]
fn marking_unopened_disk_books_keeps_shelf_counts_and_updates_more_than_fifty_rows() -> Result<()> {
    let fixture = sandbox(None)?;
    let link = &fixture.link;
    let directory = link.0.source.parent().unwrap().join("disk");
    fs::create_dir(&directory)?;
    let mut lib = link.load()?;
    let registered = lib.registered().len();
    let parent = lib.reference_folder(&directory).unwrap();
    let mut files = Vec::new();
    let mut ids = Vec::new();
    for index in 0..52 {
        let path = directory.join(format!("book-{index}.txt"));
        fs::write(&path, "text")?;
        let id = lib.unregistered_book(&path, Some(parent)).unwrap();
        lib.folders[parent].direct.push(id);
        ids.push(id);
        files.push(path);
    }
    for (action, percent) in [(Update::Read, 100), (Update::Reset, 0)] {
        link.update_reading(&files, action)?;
        Snapshot::reload_progress(&mut lib)?;
        assert!(ids.iter().all(|&id| lib.books[id].percent == percent));
        assert_eq!(lib.recent.len(), 50);
        assert!(lib.finished.is_empty() && lib.reading.is_empty());
        assert_eq!(lib.registered().len(), registered);
        assert_eq!(link.read()?.query_row("SELECT count(*) FROM reading_states WHERE retain_outside_library=1",
            [], |r| r.get::<_, usize>(0))?, files.len());
        assert!(file_key(&link.read()?, &files[0])?.is_none());
    }
    let missing = directory.join("lost.txt");
    assert!(link.update_reading(&[files[0].clone(), missing], Update::Read).is_err());
    Snapshot::reload_progress(&mut lib)?;
    assert_eq!(lib.books[ids[0]].percent, 0);
    Ok(())
}

#[test]
fn recent_includes_direct_files_without_adding_them_to_the_catalog() -> Result<()> {
    let fixture = sandbox(None)?;
    let link = &fixture.link;
    let file = link.0.source.join("외부 파일.pdf");
    fs::write(&file,b"example")?;
    let mut reader = Progress::begin(link,&file)?.unwrap().0;
    reader.save("pdf",&json!({"pageCount":12,"pageIndex":3}),3.)?;
    let db = link.read()?;
    assert_eq!(db.query_row("SELECT retain_outside_library FROM reading_states",[],|row|row.get::<_,u8>(0))?,1);
    assert_eq!(db.query_row("SELECT count(*) FROM files",[],|r|r.get::<_,usize>(0))?,1);
    let lib = link.load()?;
    assert_eq!(lib.registered().len(),1);
    assert_eq!(lib.recent.len(),1);
    assert_eq!(lib.recent_file(&file),Some(lib.recent[0]));
    assert!(lib.lookup(&file).is_none());
    assert!(lib.reading.is_empty());
    let mut browser = crate::Browser::default();
    browser.visit(crate::Route::All,&lib,true);
    assert_eq!(browser.entries,vec![crate::Entry::Book(0)]);
    assert_eq!(Progress::begin(link,&file)?.unwrap().1["pageIndex"],3);
    link.update_reading(std::slice::from_ref(&file),Update::Reset)?;
    let fresh = link.load()?;
    assert_eq!(fresh.books[fresh.recent[0]].percent,0);
    link.remove_recent(&file, |_, _| Ok(()))?;
    assert!(link.load()?.recent.is_empty());
    assert!(file.is_file());
    Ok(())
}

#[test]
fn favorites_prefer_the_primary_list_without_erasing_older_registrations() -> Result<()> {
    let fixture = sandbox(None)?;
    let link = &fixture.link;
    let root = fixture.book.parent().unwrap();
    let first = root.join("First");
    let other = root.join("Other");
    let old = json!({"path":other, "name":"이전 서가", "custom":123});
    link.patch(|prefs| {
        prefs["favorites"] = json!([
            {"path":format!(" {} ",first.display()),"name":"첫 서가"},
            {"path":root.join("FIRST/"),"name":"나중 이름"},
            first,
        ]);
        prefs["folder_favorites"] = json!([old]);
        Ok(())
    })?;
    let file = link.0.source.join("config.json");
    let before = fs::read(&file)?;
    let lib = link.load()?;
    assert_eq!(lib.favorites.len(),1);
    let id = lib.favorites[0];
    assert_eq!(lib.folders[id].path, first);
    assert_eq!(lib.favorite_names[&id], "첫 서가");
    assert_eq!(fs::read(&file)?, before);

    link.favorite(root,true)?;
    assert_eq!(link.load()?.favorites.len(),2);
    link.favorites(&[&first,root],false)?;
    assert!(link.load()?.favorites.is_empty());
    let saved: Value = serde_json::from_slice(&fs::read(&file)?)?;
    assert_eq!(saved["favorites"],json!([]));
    assert_eq!(saved["folder_favorites"],json!([old]));
    link.patch(|prefs| {
        prefs.as_object_mut().unwrap().remove("favorites");
        Ok(())
    })?;
    let fallback = link.load()?;
    assert_eq!(fallback.favorites.len(),1);
    assert_eq!(fallback.favorite_names[&fallback.favorites[0]],"이전 서가");
    Ok(())
}

#[test]
fn named_favorites_survive_mixed_entries_and_multi_remove_only_touches_the_registration() -> Result<()> {
    let fixture = sandbox(None)?;
    let link = &fixture.link;
    let root = fixture.book.parent().unwrap();
    let a = root.join("첫 폴더");
    let b = root.join("두 번째");
    fs::create_dir_all(&a)?;
    fs::create_dir_all(&b)?;
    let favorite = json!({"path":a,"name":"서가 별명","unchanged":123});
    link.patch(|prefs| {
        prefs["favorites"] = json!([a,b]);
        prefs["folder_favorites"] = json!([favorite]);
        Ok(())
    })?;
    link.favorite(root,true)?;
    let lib = link.load()?;
    assert_eq!(lib.favorites.len(),3);
    assert_eq!(lib.favorite_names[&lib.favorites[0]],"서가 별명");
    link.favorites(&[root,&b],false)?;
    let prefs: Value = serde_json::from_slice(&fs::read(link.0.source.join("config.json"))?)?;
    assert_eq!(prefs["folder_favorites"],json!([favorite]));
    assert_eq!(prefs["favorites"],prefs["folder_favorites"]);
    assert!(a.is_dir() && b.is_dir());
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
fn latest_books_keep_subsecond_order_with_both_legacy_file_time_units() -> Result<()> {
    let Fixture { link, book, _folder } = sandbox(None)?;
    let db = link.connect(true)?;
    let parent = book.parent().unwrap();
    let mut files = Vec::new();
    for (name, mtime) in [
        ("a", 1_770_000_000.0),
        ("b", 1_770_000_000.004_5),
        ("c", 1_770_000_000_004.75),
        ("d", 1_770_000_000_004.75),
        ("e", 1_770_000_000.008),
    ] {
        let path = parent.join(format!("{name}.txt"));
        db.execute("INSERT INTO files(path,title,ext,mtime) VALUES(?1,?2,'.txt',?3)", params![key(&path)?,name,mtime])?;
        files.push(path);
    }
    db.execute("INSERT INTO reading_file_activity(path,added_at) VALUES(?1,'2025-01-01T00:00:00Z')", [key(&files[4])?])?;
    let lib = link.load()?;
    let ids = files.iter().map(|p| lib.lookup(p).unwrap()).collect::<Vec<_>>();
    assert_eq!(&lib.activity.latest[..5], &[ids[2], ids[3], ids[1], ids[0], ids[4]]);
    for (id, millis) in ids.into_iter().zip([0, 4, 4, 4, 8]) {
        assert_eq!(lib.books[id].modified_ms, 1_770_000_000_000 + millis);
    }
    Ok(())
}

#[test]
fn dashboard_filters_devices_epochs_and_roots_and_keeps_activity_for_missing_books() -> Result<()> {
    let Fixture { link, book, _folder } = sandbox(None)?;
    let path = key(&book)?;
    let parent = book.parent().unwrap();
    let db = link.connect(true)?;
    db.execute_batch("ALTER TABLE local_reading_activity_identity ADD COLUMN source_id TEXT DEFAULT 'here';
        CREATE TABLE synced_reading_activity_days(local_date,device_id,duration_seconds,page_turn_count,book_keys_json,epoch_id,deleted_at);
        INSERT INTO synced_reading_activity_days VALUES
        ('2024-02-29','here',200,0,'[]','active',NULL),
        ('2024-02-29','tablet',60,1,'[\"1\",\"2\"]','active',NULL),
        ('2024-02-29','phone',12,3,'[\"1\"]','active',NULL),
        ('2024-02-29','other',82,5,'[]','active','2024-03-01'),
        ('2024-02-29','old',251,29,'[]','previous',NULL),
        ('2999-01-01','future',25,4,'[]','active',NULL);
        INSERT INTO library_meta VALUES('reading_activity_started_at','2024-02-01T00:00:00Z'),
          ('readive_reading_activity_synced_at','2024-03-03T00:00:00Z');")?;
    db.execute("INSERT INTO reading_daily_activity VALUES
        ('2024-02-29',?1,10.5,'active'),('2024-02-29',?2,4.9,'active'),
        ('2024-02-29',?1,600,'previous'),('2024-02-28',?1,0,'active')",
        params![path,key(&parent.join("missing.pdf"))?])?;
    db.execute("INSERT INTO reading_completions VALUES
        ('2024-02',?1,'2024-02-29','','active'),('2024-02',?2,'2024-02-29','','active'),
        ('2024-02',?3,'2024-02-29','','active'),('2024-02',?4,'2024-02-29','','previous')",
        params![path,key(&parent.join("unlinked.epub"))?,key(&parent.with_extension("bak").join("outside.pdf"))?,path])?;
    let activity = link.load()?.activity;
    let date = "2024-02-29";
    assert!(activity.active("2024-02-28"));
    assert!(!activity.active("2999-01-01"));
    assert_eq!(activity.seconds(date),87);
    assert_eq!(activity.completions[date],2);
    let entries = activity.entries_for_day(date);
    assert_eq!(entries.len(),3);
    assert!(entries[0].completed && entries[0].book == Some(0));
    assert_eq!((entries[1].book, entries[1].seconds, entries[1].completed), (None, 4, false));
    assert_eq!((entries[2].book, entries[2].seconds, entries[2].completed), (None, 0, true));
    assert_eq!(activity.stats.devices["2024-02"],2);
    let synced = &activity.stats.synced[date];
    assert_eq!((synced.seconds,synced.books,synced.turns),(72,2,4));
    assert!(!activity.stats.sync_error);
    db.execute("UPDATE synced_reading_activity_days SET book_keys_json='invalid' WHERE device_id='tablet'",[])?;
    let mut activity = link.load()?.activity;
    assert_eq!(activity.seconds(date),87);
    assert!(activity.stats.sync_error);
    db.execute("UPDATE synced_reading_activity_days SET book_keys_json='[\"2\"]',duration_seconds=90 WHERE device_id='tablet'", [])?;
    activity.apply_synced(crate::snapshot::Activity::read_synced(&link.read()?)?);
    assert!(!activity.stats.sync_error);
    assert_eq!(activity.seconds(date), 117);
    assert_eq!(activity.entries_for_day(date).len(), 3);
    assert_eq!(activity.completions[date], 2);
    assert_eq!(activity.stats.synced[date].books, 2);
    assert_eq!(activity.stats.last_sync, "2024-03-03T00:00:00Z");
    Ok(())
}

#[test]
#[ignore = "requires an immutable, validated snapshot and a disposable working copy"]
fn disposable_full_catalog_round_trip() -> Result<()> {
    let original = PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").context("BM_AUDIT_SNAPSHOT")?);
    let fixture = sandbox(Some(&original))?;
    let lib = fixture.link.load()?;
    crate::daily::audit(&lib);
    let db = fixture.link.read()?;
    let mut q = db.prepare("SELECT file_path FROM reading_states WHERE deleted_at='' ORDER BY last_read_at DESC, updated_at DESC LIMIT 50")?;
    let expected = q.query_map([], |r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(expected.len(),lib.recent.len());
    for (i,path) in expected.iter().enumerate() {
        ensure!(lib.recent_file(Path::new(path)) == Some(lib.recent[i]),"recent ordering mismatch at {i}");
    }
    let mut latest = db.prepare("SELECT f.path FROM files f LEFT JOIN reading_file_activity a ON a.path=f.path
        ORDER BY COALESCE(julianday(a.added_at),julianday(f.mtime / 1000.0,'unixepoch'),0) DESC,f.path")?;
    let mut rows = latest.query([])?;
    let mut target = Vec::new();
    while target.len()<12 {
        let Some(row) = rows.next()? else { break };
        if let Some(id) = lib.lookup(Path::new(row.get_ref(0)?.as_str()?)) { target.push(id); }
    }
    ensure!(lib.activity.latest == target,"latest shelf mismatch");
    drop(rows);
    drop(latest);
    let mut finished = db.prepare("SELECT f.path FROM reading_states s JOIN files f ON s.file_path=f.path
        WHERE s.deleted_at='' AND s.status='completed'
        ORDER BY COALESCE((SELECT MAX(completed_at) FROM reading_completions WHERE path=f.path),s.updated_at) DESC,f.path")?;
    let mut rows = finished.query([])?;
    let mut books = Vec::new();
    while let Some(row) = rows.next()? {
        if let Some(id) = lib.lookup(Path::new(row.get_ref(0)?.as_str()?)) { books.push(id); }
    }
    ensure!(lib.finished == books,"completed shelf mismatch");
    println!("dashboard latest={} finished={} activity_days={} synced_days={}",target.len(),books.len(),
        lib.activity.days.len(),lib.activity.stats.synced.len());
    drop(rows);
    drop(finished);
    println!("registered={} recent={} outside_recent={} added={} updated={}",lib.registered().len(),lib.recent.len(),
        lib.recent.iter().filter(|&&id|id>=lib.registered().len()).count(),lib.added.len(),lib.updated.len());
    drop(q);
    drop(db);
    drop(lib);
    exercise_catalog(&fixture.link, &fixture.book)?;
    let db = fixture.link.read()?;
    let mut find = db.prepare("SELECT 1 FROM files_search_fts JOIN files_search_ids ids
        ON ids.search_id=files_search_fts.rowid WHERE files_search_fts MATCH ?1 AND ids.path=?2")?;
    assert!(find.exists(params![r#""이식 검사 전용""#, key(&fixture.book)?])?);
    assert!(find.exists(params![r#""검사 전""#, key(&fixture.book)?])?);
    Ok(())
}

#[cfg(any(target_os="macos",windows))]
mod changes {
    use super::*;
    use crate::{files::engine::{Change,Plan,Version},work::Progress};

    fn movement(a:&Path,b:&Path)->Result<Change> {
        Ok(Change {from:a.to_owned(),to:b.to_owned(),version:Version::read(a)?})
    }

    fn temp(f:&Fixture)->Result<PathBuf> {
        let profile=f.link.0.source.parent().unwrap().join("rust");
        profile::ensure_private(&profile)?;
        Ok(profile)
    }

    #[test]
    fn archive_source_rename_checks_version_destination_and_undo_without_registering_a_folder()->Result<()> {
        let f=sandbox(None)?;
        let root=temp(&f)?;
        let outside=root.parent().unwrap().join("분리");
        fs::create_dir(&outside)?;
        let from=outside.join("원본.01.cbz");
        let to=outside.join("새 이름.01.cbz");
        let first=f.link.registrations()?;
        fs::write(&from,b"old")?;
        let before=identity(&from)?.unwrap();
        fs::write(&from,b"updated")?;
        let call=|to:&Path,version:&import::Identity|f.link.rename_source_file(&root,&from,to,version,&Progress::default());
        assert!(call(&to,&before).is_err());
        let current=identity(&from)?.unwrap();
        assert!(call(&to.with_extension("7z"),&current).is_err());
        assert!(call(&root.join("test.cbz"),&current).is_err());
        fs::write(&to,b"occupied")?;
        assert!(call(&to,&current).is_err());
        assert_eq!(fs::read(&to)?,b"occupied");
        fs::remove_file(&to)?;
        let p=Progress::default();
        p.cancel();
        assert!(f.link.rename_source_file(&root,&from,&to,&current,&p).is_err());
        assert!(f.link.undo_paths(&root).is_err());
        let result=call(&to,&current)?;
        assert_eq!(result.find(&from).as_ref(),Some(&to));
        assert!(call(&to,&current).is_err());
        assert_eq!(fs::read(&to)?,b"updated");
        assert!(!from.exists());
        assert_eq!(f.link.registrations()?,first);
        let (id,undo)=f.link.undo_paths(&root)?;
        assert!(id.starts_with("names-"));
        let reversed=f.link.optimize_names(&root,&Plan::new(undo),Some(&id),&Progress::default())?;
        assert_eq!(reversed.saved.len(),1);
        assert_eq!(fs::read(&from)?,b"updated");
        assert!(!to.exists());
        assert!(f.link.undo_paths(&root).is_err());
        Ok(())
    }

    #[test]
    fn optimizer_records_only_successful_names_including_files_outside_and_undo_checks_versions()->Result<()> {
        let f=sandbox(None)?;
        let root=temp(&f)?;
        let a=&f.book;
        fs::create_dir_all(a.parent().unwrap())?;
        fs::write(a,b"saved")?;
        let b=a.with_file_name("한글.epub");
        let outside=root.parent().unwrap().join("외부");
        fs::create_dir(&outside)?;
        let d=outside.join("ㅎㅏㄴㄱㅡㄹ.xyz");
        let e=outside.join("한글.xyz");
        let blocked=outside.join("제외.xyz");
        fs::write(&d,b"other")?;
        fs::write(&blocked,b"unchanged")?;
        let taken=outside.join("occupied.xyz");
        fs::write(&taken,b"occupied")?;
        f.link.write(|tx|{
            tx.execute("INSERT INTO reading_states(item_id,file_path,revision) VALUES('kept',?1,1)",[key(a)?])?;
            Ok(())
        })?;
        let plan=Plan::new(vec![movement(a,&b)?,movement(&d,&e)?,movement(&blocked,&taken)?]);
        let stopped=Progress::default();
        stopped.cancel();
        assert_eq!(f.link.optimize_names(&root,&plan,None,&stopped)?.stopped,3);
        assert!(f.link.undo_paths(&root).is_err());
        let changes=f.link.optimize_names(&root,&plan,None,&Progress::default())?;
        assert_eq!((changes.saved.len(),changes.errors.len()),(2,1));
        assert_eq!(fs::read(&e)?,b"other");
        assert_eq!(fs::read(&taken)?,b"occupied");
        let check=|path:&Path|->Result<()> {
            let current:String=f.link.read()?.query_row("SELECT file_path FROM reading_states WHERE item_id='kept'",[],|r|r.get(0))?;
            assert_eq!(snapshot::key(Path::new(&current)),snapshot::key(path));
            Ok(())
        };
        check(&b)?;
        let (id,undo)=f.link.undo_paths(&root)?;
        assert_eq!(changes.id.as_ref(),Some(&id));
        let undo=Plan::new(undo);
        assert!(f.link.optimize_names(&root,&undo,Some("names-invalid"),&Progress::default()).is_err());
        fs::write(&e,b"replacement")?;
        let partial=f.link.optimize_names(&root,&undo,Some(&id),&Progress::default())?;
        assert_eq!((partial.saved.len(),partial.errors.len()),(1,1));
        assert_eq!(fs::read(a)?,b"saved");
        assert_eq!(fs::read(&e)?,b"replacement");
        assert!(!d.exists());
        check(a)?;
        let (id2,remain)=f.link.undo_paths(&root)?;
        assert_eq!(id2,id);
        assert_eq!(remain.len(),1);
        assert_eq!(remain[0].from,e);
        assert!(!root.join("changes.pending.json").exists());
        Ok(())
    }

    #[test]
    fn optimizer_recovers_original_file_on_database_failure()->Result<()> {
        let f=sandbox(None)?;
        let root=temp(&f)?;
        let a=&f.book;
        fs::create_dir_all(a.parent().unwrap())?;
        fs::write(a,b"original")?;
        let b=a.with_file_name("복구.epub");
        f.link.write(|tx|{
            tx.execute_batch("CREATE TRIGGER reject_name BEFORE UPDATE OF path ON files BEGIN SELECT RAISE(ABORT,'test'); END")?;
            Ok(())
        })?;
        let plan=Plan::new(vec![movement(a,&b)?]);
        assert!(f.link.optimize_names(&root,&plan,None,&Progress::default()).is_err());
        assert_eq!(fs::read(a)?,b"original");
        assert!(!b.exists());
        assert!(f.link.undo_paths(&root).is_err());
        assert!(!root.join("changes.pending.json").exists());
        Ok(())
    }

    #[test]
    fn swap_undo_stale_version_collision_and_membership() -> Result<()> {
        let f=sandbox(None)?;
        let root=temp(&f)?;
        let a=&f.book;
        let b=a.with_file_name("다른.epub");
        fs::create_dir(a.parent().unwrap())?;
        fs::write(a,b"first")?;
        fs::write(&b,b"second")?;
        f.link.write(|tx| {
            tx.execute("INSERT INTO files(path,title) VALUES(?1,'Other')",[key(&b)?])?;
            tx.execute("INSERT INTO reading_states(item_id,file_path,revision) VALUES('original',?1,5)",[key(a)?])?;
            tx.execute("INSERT INTO reading_list_members VALUES('want-to-read',?1,'date',0)",[key(a)?])?;
            Ok(())
        })?;
        let next=||Ok::<_,anyhow::Error>(Plan::new(vec![movement(a,&b)?,movement(&b,a)?]));
        let single=Plan::new(vec![movement(a,&b)?]);
        let p=Progress::default();
        assert!(f.link.change_paths(&root,&single,None,&p).is_err());
        let cancelled=Progress::default();
        cancelled.cancel();
        assert!(f.link.change_paths(&root,&next()?,None,&cancelled).is_err());
        assert!(f.link.undo_paths(&root).is_err());
        f.link.change_paths(&root,&next()?,None,&p)?;
        assert_eq!(fs::read(a)?,b"second");
        let check=|path:&Path,revision:i64|->Result<()> {
            let db=f.link.read()?;
            assert_eq!(db.query_row("SELECT path FROM reading_list_members",[],|r|r.get::<_,String>(0))?,key(path)?);
            assert_eq!(db.query_row("SELECT file_path,revision FROM reading_states WHERE item_id='original'",[],
                |r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?)))?,(key(path)?,revision));
            Ok(())
        };
        check(&b,6)?;
        let (id,rows)=f.link.undo_paths(&root)?;
        let reverse=Plan::new(rows);
        let p=Progress::default();
        assert!(f.link.change_paths(&root,&reverse,Some("stale"),&p).is_err());
        f.link.change_paths(&root,&reverse,Some(&id),&p)?;
        assert!(f.link.undo_paths(&root).is_err());
        check(a,7)?;
        assert_eq!(fs::read(a)?,b"first");
        f.link.change_paths(&root,&next()?,None,&Progress::default())?;
        let (id,rows)=f.link.undo_paths(&root)?;
        fs::write(&b,b"edited")?;
        assert!(f.link.change_paths(&root,&Plan::new(rows),Some(&id),&Progress::default()).is_err());
        assert_eq!(fs::read(&b)?,b"edited");
        assert_eq!(f.link.undo_paths(&root)?.0,id);
        Ok(())
    }

    #[test]
    fn config_files_and_history_restore_together_on_commit_error() -> Result<()> {
        let f=sandbox(None)?;
        let root=temp(&f)?;
        let dir=f.book.parent().unwrap();
        fs::create_dir(dir)?;
        fs::write(&f.book,"unchanged")?;
        let target=dir.with_file_name("changed");
        let plan=Plan::new(vec![movement(dir,&target)?]);
        let file=f.link.0.source.join("config.json");
        let original=fs::read(&file)?;
        f.link.write(|tx| {
            tx.execute_batch("CREATE TABLE required(id INTEGER PRIMARY KEY);
                CREATE TABLE dependent(id INTEGER REFERENCES required(id) DEFERRABLE INITIALLY DEFERRED);
                CREATE TRIGGER fail_commit AFTER UPDATE ON files BEGIN INSERT INTO dependent VALUES(1); END;")?;
            Ok(())
        })?;
        let err=f.link.change_paths(&root,&plan,None,&Progress::default()).err().unwrap();
        assert!(err.to_string().contains("저장에 실패"),"{err:?}");
        assert_eq!(fs::read(&file)?,original);
        assert!(!target.exists());
        assert!(f.book.exists());
        assert!(f.link.undo_paths(&root).is_err());
        assert!(!root.join("changes.pending.json").exists());
        f.link.write(|tx| {
            tx.execute_batch("DROP TRIGGER fail_commit")?;
            Ok(())
        })?;
        let history=Connection::open(root.join("Changes.sqlite"))?;
        history.execute_batch("CREATE TRIGGER fail_save BEFORE INSERT ON operations BEGIN SELECT RAISE(ABORT,'fail'); END;")?;
        assert!(f.link.change_paths(&root,&plan,None,&Progress::default()).is_err());
        assert_eq!(fs::read(&file)?,original);
        assert!(f.book.exists());
        Ok(())
    }

    #[test]
    fn rename_root_and_sidecars_without_touching_peer() -> Result<()> { folder(None) }

    #[test]
    #[ignore="requires an immutable snapshot, all filesystem changes use new synthetic files"]
    fn rename_real_schema_with_new_temporary_files() -> Result<()> {
        let snapshot=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
        folder(Some(&snapshot))
    }

    fn folder(source:Option<&Path>)->Result<()> {
        let f=sandbox(source)?;
        let root=temp(&f)?;
        // Never use paths from the original database as filesystem fixtures.
        let dir=root.parent().unwrap().join("새 자료");
        let other=dir.with_file_name("새 자료2");
        let book=dir.join("테스트.epub");
        let after=dir.with_file_name("옮긴 자료");
        let renamed=after.join("테스트.epub");
        fs::create_dir(&dir)?;
        fs::write(&book,"test")?;
        let source=key(&dir)?;
        let old=key(&book)?;
        let new=key(&renamed)?;
        f.link.patch(|v|{
            v["libraries"]=json!([source,other]);
            v["library_entries"]=json!([{"path":dir,"alias":"name","group":"set"}]);
            v["folder_last_path"]=json!(dir);
            v["favorites"]=json!([dir,{"path":other,"alias":"peer"},
                {"path":dir.join("하위"),"name":"별칭","unchanged":true}]);
            v["folder_favorites"]=json!([{"path":format!(" {} ",dir.display()),"name":"새 자료","unchanged":123},
                {"path":dir,"name":"옮긴 자료","custom":true}]);
            Ok(())
        })?;
        f.link.write(|tx|{
            if !super::super::paths::has(tx,"library_folders","name")? {
                tx.execute_batch("ALTER TABLE library_folders ADD name; ALTER TABLE library_folders ADD library_path;")?;
            }
            tx.execute("INSERT INTO library_folders(folder_path,library_path,name) VALUES(?1,?1,'before')",[&source])?;
            tx.execute("INSERT INTO files(path,title,ext,size,mtime) VALUES(?1,'test','.epub',4,1)",[&old])?;
            tx.execute("INSERT INTO reading_daily_activity(date,path,seconds,reading_epoch_id) VALUES('2026-01-02',?1,17,'unit')",[&old])?;
            Ok(())
        })?;
        let index=f.link.content_path()?;
        fs::create_dir(index.parent().unwrap())?;
        let content=Connection::open(index)?;
        content.execute_batch("CREATE TABLE documents(path TEXT UNIQUE,library_path TEXT)")?;
        content.execute("INSERT INTO documents VALUES(?1,?2)",[&old,&source])?;
        let reader=Connection::open(root.join("Reader.sqlite"))?;
        reader.execute_batch("CREATE TABLE storage(book TEXT PRIMARY KEY,field TEXT)")?;
        reader.execute("INSERT INTO storage VALUES(?1,'highlights')",[old.nfd().collect::<String>()])?;
        let catalog=Connection::open(root.join("Catalog.sqlite"))?;
        catalog.execute_batch("CREATE TABLE catalog_state(revision); INSERT INTO catalog_state VALUES(1);
            CREATE TABLE members(path TEXT PRIMARY KEY)")?;
        catalog.execute("INSERT INTO members VALUES(?1)",[old.nfd().collect::<String>()])?;
        let plan=Plan::new(vec![movement(&dir,&after)?]);
        let map=f.link.change_paths(&root,&plan,None,&Progress::default())?;
        assert!(map.find(&other).is_none());
        assert_eq!(map.find(&book),Some(renamed.clone()));
        assert!(renamed.is_file() && !book.exists());
        let db=f.link.read()?;
        let cfg:Value=serde_json::from_slice(&fs::read(f.link.0.source.join("config.json"))?)?;
        assert_eq!(cfg["favorites"][1]["path"],json!(other));
        assert_eq!(cfg["favorites"][0],key(&after)?);
        assert_eq!(cfg["favorites"][2],json!({"path":key(&after.join("하위"))?,"name":"별칭","unchanged":true}));
        assert_eq!(cfg["folder_favorites"][0],json!({"path":key(&after)?,"name":"옮긴 자료","unchanged":123}));
        assert_eq!(cfg["library_entries"][0]["alias"],"name");
        assert_eq!(cfg["library_entries"][0]["path"],key(&after)?);
        assert_eq!(cfg["folder_last_path"],key(&after)?);
        assert_eq!(file_key(&db,&renamed)?,Some(new.clone()));
        assert_eq!(file_key(&db,&book)?,None);
        assert_eq!(db.query_row("SELECT seconds FROM reading_daily_activity WHERE path=?1",[&new],|r|r.get::<_,f64>(0))?,17.);
        assert_eq!(db.query_row("SELECT name FROM library_folders WHERE library_path=?1",[key(&after)?],|r|r.get::<_,String>(0))?,
            Path::new(&key(&after)?).file_name().unwrap().to_str().unwrap());
        assert_eq!(content.query_row("SELECT path,library_path FROM documents",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?,
            (new.clone(),key(&after)?));
        assert_eq!(reader.query_row("SELECT book FROM storage",[],|r|r.get::<_,String>(0))?,new.nfd().collect::<String>());
        assert_eq!(catalog.query_row("SELECT revision FROM catalog_state",[],|r|r.get::<_,i64>(0))?,2);
        // A label the user set separately must survive undo even if it happens to
        // equal the renamed folder's basename.
        f.link.patch(|v| {
            v["favorites"][0] = json!({"path":key(&after)?,"name":"옮긴 자료"});
            Ok(())
        })?;
        let (id,rows)=f.link.undo_paths(&root)?;
        f.link.change_paths(&root,&Plan::new(rows),Some(&id),&Progress::default())?;
        let restored: Value = serde_json::from_slice(&fs::read(f.link.0.source.join("config.json"))?)?;
        assert_eq!(restored["folder_favorites"][0],json!({"path":source,"name":"새 자료","unchanged":123}));
        assert_eq!(restored["folder_favorites"][1],json!({"path":source,"name":"옮긴 자료","custom":true}));
        assert_eq!(restored["favorites"][0],json!({"path":source,"name":"옮긴 자료"}));
        assert!(book.is_file());
        assert_eq!(file_key(&db,&book)?,Some(old));
        Ok(())
    }
}

mod removal {
    use super::*;
    use crate::{files::removal::{Batch,Action},work::Progress};

    fn profiles()->Result<(Fixture,PathBuf)> {
        let f=sandbox(None)?;
        let root=f.link.0.source.parent().unwrap().join("rust");
        fs::create_dir(f.book.parent().unwrap())?;
        profile::ensure_private(&root)?;
        fs::write(&f.book,"file")?;
        Ok((f,root))
    }

    #[test]
    fn failed_trash_does_not_delete_then_replacement_cannot_be_erased()->Result<()> {
        let (f,root)=profiles()?;
        let p=Progress::default();
        let batch=Batch::prepare(vec![f.book.clone(),f.book.clone()],&p)?;
        assert_eq!(batch.items.len(),1);
        let (retry,done)=f.link.remove_paths(&root,batch,&p,|_|anyhow::bail!("injected"))?;
        assert!(!done.includes(&f.book));
        assert!(retry.action==Action::Permanent);
        assert_eq!(retry.failures.len(),1);
        assert_eq!(fs::read(&f.book)?,b"file");
        fs::write(&f.book,b"changed")?;
        let (result,done)=f.link.remove_paths(&root,retry,&Progress::default(),|_|panic!("no trash on retry"))?;
        assert_eq!(result.errors.len(),1);
        assert!(!done.includes(&f.book));
        assert_eq!(fs::read(&f.book)?,b"changed");
        assert!(file_key(&f.link.read()?,&f.book)?.is_some());
        let p=Progress::default();
        let (retry,_)=f.link.remove_paths(&root,Batch::prepare(vec![f.book.clone()],&p)?,&p,|_|anyhow::bail!("injected"))?;
        let (result,done)=f.link.remove_paths(&root,retry,&Progress::default(),|_|unreachable!())?;
        assert_eq!(result.count,1);
        assert!(done.includes(&f.book));
        assert!(!f.book.exists());
        assert!(file_key(&f.link.read()?,&f.book)?.is_none());
        Ok(())
    }

    #[test]
    fn favorite_root_requires_live_membership_and_never_offers_permanent_deletion() -> Result<()> {
        let (f, root) = profiles()?;
        let folder = f.book.parent().unwrap().to_owned();
        let progress = Progress::default();
        let mut batch = Batch::prepare(vec![folder.clone()], &progress)?;
        f.link.patch(|raw| {
            raw["folder_favorites"] = json!([folder]);
            raw["favorites"] = json!([]);
            Ok(())
        })?;
        batch.items[0].favorite_root = true;
        assert!(f.link.remove_paths(&root, batch.clone(), &progress, |_| panic!("stale favorite")).is_err());
        f.link.patch(|raw| {
            raw["favorites"] = json!([{"path": folder, "name": "별칭"}]);
            Ok(())
        })?;
        let mut unsafe_request = batch.clone();
        unsafe_request.action = Action::Permanent;
        assert!(f.link.remove_paths(&root, unsafe_request, &progress, |_| panic!()).is_err());
        batch.items[0].favorite_root = false;
        assert!(f.link.remove_paths(&root, batch.clone(), &progress, |_| panic!("no confirmation")).is_err());
        batch.items[0].favorite_root = true;
        let (report, removed) = f.link.remove_paths(&root, batch, &progress, |_| anyhow::bail!("offline"))?;
        assert!(report.action == Action::Report && report.items.is_empty());
        assert_eq!((report.count, report.errors.len()), (0, 1));
        assert!(!removed.includes(&f.book));
        assert_eq!(fs::read(&f.book)?, b"file");
        assert!(file_key(&f.link.read()?, &f.book)?.is_some());
        let config: Value = serde_json::from_slice(&fs::read(f.link.0.source.join("config.json"))?)?;
        assert_eq!(config["libraries"], json!([folder]));
        assert_eq!(config["favorites"], json!([{"path": folder, "name": "별칭"}]));
        assert!(f.link.pending_removals(&root)?.is_none());
        Ok(())
    }

    #[test]
    fn recycling_a_favorite_root_prunes_nested_libraries_but_keeps_siblings() -> Result<()> {
        let (f, root) = profiles()?;
        let folder = f.book.parent().unwrap().to_owned();
        let nested = folder.join("하위");
        let sibling = folder.with_file_name("한글 자료2");
        fs::create_dir(&nested)?;
        fs::create_dir(&sibling)?;
        f.link.patch(|raw| {
            raw["libraries"] = json!([folder, nested, sibling]);
            raw["library_entries"] = json!([{"path": folder}, {"path": nested}, {"path": sibling, "alias": "유지"}]);
            raw["favorites"] = json!([{"path": format!(" {} ", folder.display()), "name": "별칭"}, nested, sibling]);
            raw["folder_favorites"] = json!([folder, {"path": sibling, "name": "이전"}]);
            raw["dup_check_folders"] = json!([nested, sibling]);
            Ok(())
        })?;
        f.link.write(|tx| {
            tx.execute_batch("CREATE TABLE library_scan_state(library_path TEXT)")?;
            for entry in [&folder, &nested, &sibling] {
                tx.execute("INSERT INTO library_scan_state VALUES(?1)", [key(entry)?])?;
                tx.execute("INSERT INTO library_folders VALUES(?1)", [key(entry)?])?;
            }
            Ok(())
        })?;
        let progress = Progress::default();
        let mut batch = Batch::prepare(vec![folder.clone(), nested.clone()], &progress)?;
        assert_eq!(batch.items.len(), 1);
        batch.items[0].favorite_root = true;
        let basket = root.join("basket");
        let (report, removed) = f.link.remove_paths(&root, batch, &progress, |item| Ok(fs::rename(&item.path, &basket)?))?;
        assert_eq!(report.errors, Vec::<String>::new());
        assert_eq!(report.count, 1);
        assert!(removed.includes(&f.book) && removed.includes(&nested) && !removed.includes(&sibling));
        assert_eq!(fs::read(basket.join(f.book.file_name().unwrap()))?, b"file");
        assert!(!folder.exists() && sibling.is_dir());
        let config: Value = serde_json::from_slice(&fs::read(f.link.0.source.join("config.json"))?)?;
        for field in ["libraries", "favorites", "dup_check_folders"] {
            assert_eq!(config[field], json!([sibling]));
        }
        assert_eq!(config["folder_favorites"], json!([{"path": sibling, "name": "이전"}]));
        assert_eq!(config["library_entries"], json!([{"path": sibling, "alias": "유지"}]));
        assert_eq!(config["untouched"], json!([1, "example"]));
        let db = f.link.read()?;
        assert!(file_key(&db, &f.book)?.is_none());
        for query in ["SELECT library_path FROM library_scan_state", "SELECT folder_path FROM library_folders"] {
            let paths = db.prepare(query)?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            assert_eq!(paths, vec![key(&sibling)?]);
        }
        Ok(())
    }

    #[test]
    fn partial_success_folder_prefix_membership_and_cancel()->Result<()> {
        let (f,root)=profiles()?;
        let dir=f.book.with_file_name("소설");
        let other=f.book.with_file_name("소설1");
        let copy=dir.join("inside.epub");
        let outside=other.join("outside.epub");
        fs::create_dir(&dir)?;
        fs::create_dir(&other)?;
        fs::write(&copy,b"copy")?;
        fs::write(&outside,b"peer")?;
        f.link.patch(|v|{
            v["favorites"]=json!([dir,{"path":other,"name":"alias"}]);
            v["folder_last_path"]=json!(dir);
            Ok(())
        })?;
        f.link.write(|tx|{
            tx.execute("INSERT INTO files(path,title) VALUES(?1,'one'),(?2,'two')",params![key(&copy)?,key(&outside)?])?;
            tx.execute("INSERT INTO library_folders VALUES(?1),(?2)",params![key(&dir)?,key(&other)?])?;
            for entry in [&dir,&copy,&outside,&f.book] {
                let path=key(entry)?;
                tx.execute("INSERT INTO reading_list_members VALUES('want-to-read',?1,'date',0)",[&path])?;
                tx.execute("INSERT INTO reading_states(item_id,file_path,deleted_at,revision) VALUES(?1,?1,'',1)",[&path])?;
            }
            Ok(())
        })?;
        let p=Progress::default();
        let selection=Batch::prepare(vec![copy.clone(),dir.clone(),f.book.clone(),outside.clone()],&p)?;
        assert_eq!(selection.items.len(),3);
        let (retry,gone)=f.link.remove_paths(&root,selection,&p,|v|{
            if v.path==dir {fs::rename(&v.path,root.join("basket"))?;return Ok(());}
            p.cancel();
            anyhow::bail!("permission")
        })?;
        assert!(retry.action==Action::Permanent);
        assert_eq!((retry.count,retry.items.len(),retry.skipped),(1,1,1));
        assert!(gone.includes(&copy) && !gone.includes(&outside));
        let db=f.link.read()?;
        for p in [&f.book,&outside] {
            assert!(file_key(&db,p)?.is_some() && p.exists());
        }
        assert!(file_key(&db,&copy)?.is_none());
        assert_eq!(db.query_row("SELECT count(*) FROM reading_list_members",[],|r|r.get::<_,usize>(0))?,2);
        assert_eq!(db.query_row("SELECT count(*) FROM reading_states WHERE deleted_at=''",[],|r|r.get::<_,usize>(0))?,2);
        assert_eq!(db.query_row("SELECT folder_path FROM library_folders",[],|r|r.get::<_,String>(0))?,key(&other)?);
        let prefs:Value=serde_json::from_slice(&fs::read(f.link.0.source.join("config.json"))?)?;
        assert_eq!(prefs["favorites"],json!([{"path":other,"name":"alias"}]));
        assert_eq!(prefs["folder_last_path"],"");
        Ok(())
    }

    #[test]
    fn preflight_blocks_invalid_root_and_db_commit_failure_can_reconcile()->Result<()> {
        let (f,root)=profiles()?;
        let p=Progress::default();
        let batch=Batch::prepare(vec![f.book.parent().unwrap().to_owned()],&p)?;
        assert!(f.link.remove_paths(&root,batch,&p,|_|panic!()).is_err());
        f.link.write(|tx|{
            tx.execute_batch("CREATE TRIGGER blocked BEFORE DELETE ON files BEGIN SELECT RAISE(ABORT,'held'); END;")?;
            Ok(())
        })?;
        let files=Batch::prepare(vec![f.book.clone()],&p)?;
        assert!(f.link.remove_paths(&root,files.clone(),&p,|_|panic!("preflight failed")).is_err());
        f.link.write(|tx|{
            tx.execute_batch("DROP TRIGGER blocked;
                CREATE TABLE required(id INTEGER PRIMARY KEY);
                CREATE TABLE dependent(id INTEGER REFERENCES required(id) DEFERRABLE INITIALLY DEFERRED);
                CREATE TRIGGER fail_commit AFTER DELETE ON files BEGIN INSERT INTO dependent VALUES(1); END;")?;
            Ok(())
        })?;
        let (failed,_)=f.link.remove_paths(&root,files,&p,|v|Ok(fs::rename(&v.path,root.join("basket"))?))?;
        assert!(!failed.errors.is_empty());
        assert!(file_key(&f.link.read()?,&f.book)?.is_some());
        let pending=f.link.pending_removals(&root)?.unwrap();
        assert!(pending.action==Action::Reconcile);
        f.link.write(|tx|{tx.execute_batch("DROP TRIGGER fail_commit")?;Ok(())})?;
        let (clean,_)=f.link.remove_paths(&root,pending,&Progress::default(),|_|panic!("no filesystem retry"))?;
        assert!(clean.errors.is_empty());
        assert!(file_key(&f.link.read()?,&f.book)?.is_none());
        assert!(f.link.pending_removals(&root)?.is_none());
        Ok(())
    }
}

#[cfg(any(target_os="macos",windows))]
#[test]
fn library_to_library_move_rebuilds_both_trees_and_restores_folder_membership()->Result<()> {
    use crate::{files::movement::Draft,work::Progress};
    let f=sandbox(None)?;
    let a=f.book.parent().unwrap();
    let source=a.join("시리즈");
    let b=a.with_file_name("다른 서재");
    let target=b.join("시리즈");
    fs::create_dir_all(&source)?;
    fs::create_dir(&b)?;
    let before=source.join(f.book.file_name().unwrap());
    let after=target.join(f.book.file_name().unwrap());
    fs::write(&before,b"real source")?;
    let profile=a.parent().unwrap().join("profile");
    f.link.patch(|config|{
        config["libraries"]=json!([a,b]);
        config["favorites"]=json!([source]);
        Ok(())
    })?;
    f.link.write(|tx|{
        tx.execute_batch("DROP TABLE library_folders;
            CREATE TABLE library_folders(library_path,folder_path,parent_path,name,child_folder_count,
                direct_file_count,recursive_file_count,last_seen_at,PRIMARY KEY(library_path,folder_path));
            CREATE TABLE dup_target_index(full_path TEXT PRIMARY KEY,target_folder TEXT,name TEXT,size INTEGER,mtime REAL);")?;
        tx.execute("INSERT INTO library_folders VALUES(?1,?2,?1,'이전',0,1,1,'now')",params![key(a)?,key(&source)?])?;
        tx.execute("UPDATE files SET path=?1",[key(&before)?])?;
        tx.execute("INSERT INTO reading_list_members VALUES('want-to-read',?1,'date',1)",[key(&source)?])?;
        tx.execute("INSERT INTO dup_target_index VALUES(?1,?2,'book',11,12)",params![key(&before)?,key(a)?])?;
        Ok(())
    })?;
    let p=Progress::default();
    let plan=Draft::build(std::slice::from_ref(&source),Some(b.clone()),false,&p)?.plan(true)?;
    f.link.change_paths(&profile,&plan,None,&p)?;
    let check=|file:&Path,root:&Path,other:&Path|->Result<()> {
        let db=f.link.read()?;
        let folder=file.parent().unwrap();
        assert_eq!(file_key(&db,file)?,Some(key(file)?));
        assert!(file.is_file());
        let values:(String,String,i64)=db.query_row("SELECT library_path,parent_path,direct_file_count
            FROM library_folders WHERE folder_path=?1",[key(folder)?],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        assert_eq!(values,(key(root)?,key(root)?,1));
        assert_eq!(db.query_row("SELECT recursive_file_count FROM library_folders WHERE folder_path=?1",
            [key(other)?],|r|r.get::<_,i64>(0))?,0);
        assert_eq!(db.query_row("SELECT target_folder FROM dup_target_index WHERE full_path=?1",
            [key(file)?],|r|r.get::<_,String>(0))?,key(root)?);
        assert_eq!(db.query_row("SELECT path FROM reading_list_members",[],|r|r.get::<_,String>(0))?,key(folder)?);
        Ok(())
    };
    check(&after,&b,a)?;
    let (id,rows)=f.link.undo_paths(&profile)?;
    f.link.change_paths(&profile,&crate::files::engine::Plan::new(rows),Some(&id),&Progress::default())?;
    check(&before,a,&b)?;
    Ok(())
}

#[test]
fn unrelated_test_libraries_do_not_hold_each_others_settings_lock()->Result<()> {
    let first=sandbox(None)?;
    let second=sandbox(None)?;
    let _guard=first.link.settings()?;
    second.link.patch(|value|{value["other"]=json!(true);Ok(())})?;
    assert!(second.link.settings()?.value["other"]==true);
    Ok(())
}

#[test]
fn portable_epub_and_text_positions_survive_reopen_without_leaking_an_absolute_path() -> Result<()> {
    let Fixture{link,book,_folder}=sandbox(None)?;
    let mut progress=Progress::begin(&link,&book)?.unwrap().0;
    let mut state=json!({"pageCount":12,"pageIndex":1,"scrollPercent":53.125,"nativeAnchor":[2,1234],
        "locator":{"kind":"epub-text","sourceOffset":511,"sectionHref":"OPS/책.xhtml"}});
    progress.save("epub",&state,0.)?;
    let (_,opened)=Progress::begin(&link,&book)?.unwrap();
    assert_eq!(opened["locator"]["sourceOffset"],511);
    assert_eq!(opened["locator"]["sectionHref"],"OPS/책.xhtml");
    assert_eq!(opened["locator"]["normalizedPosition"],0.53125);
    assert_eq!(opened["scrollPercent"],53.125);
    assert_eq!(opened["nativeAnchor"],json!([2,1234]));
    for path in ["../user", "/book.epub", "file:///book.epub", "C:\\book"] {
        state["locator"]["sectionHref"]=json!(path);
        progress.save("epub",&state,0.)?;
        let (_,opened)=Progress::begin(&link,&book)?.unwrap();
        assert_eq!(opened["locator"]["kind"],"normalized");
        assert!(opened["locator"].get("sectionHref").is_none());
    }
    state["locator"]=json!({"kind":"text-offset","sourceOffset":4922});
    progress.save("text",&state,0.)?;
    let (_,opened)=Progress::begin(&link,&book)?.unwrap();
    assert_eq!(opened["locator"]["sourceOffset"],4922);
    assert_eq!(opened["locator"]["kind"],"text-offset");
    Ok(())
}

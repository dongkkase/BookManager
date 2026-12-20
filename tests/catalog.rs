//! Snapshot import and validation must never open a live SQLite connection.
use std::{fs, path::PathBuf, process::{Command, Output}};
use rusqlite::Connection;
use serde_json::{Value, json};

struct Fixture {
    temp: tempfile::TempDir,
    source: PathBuf,
    profile: PathBuf,
    library: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let source = root.join("기존 서재");
        let profile = root.join(if cfg!(windows) { "새 앱 #1 %" } else { "새 앱 #1 % ?" });
        let library = root.join("가나다");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("config.json"), json!({
            "libraries":[library],
            "library_entries":[{"path":library, "alias":"소설", "password":"not-imported"}],
            "api_keys":{"service":"not-imported"},
            "folder_favorites":[library],
            "app_accent":"mint",
            "folder_item_scales":{"thumbnail":88, "unrelated":"not-imported"}
        }).to_string()).unwrap();
        let db = Connection::open(source.join("library.db")).unwrap();
        db.execute_batch("
            CREATE TABLE files(path, title, writer, genre, publisher, ext, size, mtime, page_count,
                rating_override, rating, has_metadata, thumb_path, cover_override_path);
            CREATE TABLE library_folders(folder_path);
            CREATE TABLE reading_states(file_path,status,page_index,page_count,scroll_percent,
                position_seconds,duration_seconds,locator_json,deleted_at,last_read_at);
            CREATE TABLE reading_file_activity(path,added_at,updated_at);
            CREATE TABLE reading_lists(id,name,kind,created_at);
            CREATE TABLE reading_list_members(list_id,path,is_directory,added_at);
            CREATE TABLE reading_daily_activity(date,path,seconds);
            CREATE TABLE reading_completions(date);
            CREATE TABLE reading_monthly_goals(month,books,minutes);").unwrap();
        db.execute("INSERT INTO files(path,ext) VALUES(?1,'.epub')",
            [library.join("a.epub").to_string_lossy()]).unwrap();
        Self { temp, source, profile, library }
    }

    fn run(&self, arg: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bookmanager-native"))
            .arg(arg)
            .env("HOME", self.temp.path()).env("BM_LEGACY_DATA", &self.source)
            .env("BM_NATIVE_PROFILE", &self.profile)
            .output().unwrap()
    }

    fn import(&self) -> Value {
        let run = self.run("--import-library");
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        serde_json::from_slice(&run.stdout).unwrap()
    }

    fn current(&self) -> PathBuf {
        self.profile.join(fs::read_to_string(self.profile.join("current")).unwrap().trim())
    }

    fn sync(&self, expected: &str) -> Value {
        let result = self.run("--sync-library");
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let stats: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(stats["sync"], expected);
        stats
    }
}

#[test]
fn automatic_reuse_tracks_the_wal_preserves_edits_and_recovers_offline() {
    let fx = Fixture::new();
    let db = Connection::open(fx.source.join("library.db")).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;").unwrap();
    assert_eq!(fx.sync("updated")["files"], 1);
    let first = fx.current();
    fx.sync("current");
    assert_eq!(first, fx.current());
    let file = fx.library.join("a.epub");
    let reader = Connection::open(fx.profile.join("Reader.sqlite")).unwrap();
    reader.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field))").unwrap();
    reader.execute("INSERT INTO storage VALUES(?1,'state',?2,1)",
        [file.to_str().unwrap(), r#"{"pageCount":20,"pageIndex":4}"#]).unwrap();
    let main = fs::read(fx.source.join("library.db")).unwrap();
    db.execute("INSERT INTO files(path,ext) VALUES(?1,'.pdf')", [fx.library.join("b.pdf").to_str().unwrap()]).unwrap();
    let wal = fs::read(fx.source.join("library.db-wal")).unwrap();
    let updated = fx.sync("updated");
    assert_eq!(updated["files"], 2);
    assert_eq!(updated["reading"], 1);
    assert_eq!(fs::read(fx.source.join("library.db")).unwrap(), main);
    assert_eq!(fs::read(fx.source.join("library.db-wal")).unwrap(), wal);
    let second = fx.current();
    assert_ne!(first, second);
    let cfg = fx.source.join("config.json");
    let before = fs::read(&cfg).unwrap();
    fs::write(&cfg, b"{").unwrap();
    assert_eq!(fx.sync("deferred")["files"], 2);
    assert_eq!(second, fx.current());
    fs::remove_file(&cfg).unwrap();
    assert_eq!(fx.sync("offline")["files"], 2);
    fs::write(&cfg, before).unwrap();
    fx.sync("current");
    assert_eq!(second, fx.current());
    assert!(first.is_dir());
}

#[test]
fn changed_settings_use_the_safe_subset_and_keep_manual_and_in_use_copies() {
    let fx = Fixture::new();
    fx.import();
    let manual = fx.current();
    let config = fx.source.join("config.json");
    let mut raw: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    raw["folder_goto_history"] = json!([fx.library, fx.library, "not-a-path"]);
    raw["folder_search_history"] = json!(["  사서  ", "사서", "", 5, "저자"]);
    raw["folder_left_panel_width"] = json!(246);
    raw["folder_last_path"] = json!(fx.library);
    raw["folder_column_layout"] = json!([{"key":"name","width":280,"secret":"not-imported"}]);
    fs::write(&config, raw.to_string()).unwrap();
    fx.sync("updated");
    let private = fx.current();
    let prefs = fs::read_to_string(private.join("preferences.json")).unwrap();
    assert!(!prefs.contains("not-imported"));
    let prefs: Value = serde_json::from_str(&prefs).unwrap();
    assert_eq!(prefs["folder_search_history"], json!(["사서","저자"]));
    assert_eq!(prefs["folder_goto_history"], json!([fx.library]));
    assert_eq!(prefs["folder_locations"], json!([fx.library]));
    assert_eq!(prefs["folder_column_layout"][2]["width"], 280);
    let in_use = fs::File::open(private.join(".native-auto")).unwrap();
    in_use.try_lock_shared().unwrap();
    let mut change = |size| {
        raw["folder_left_panel_width"] = json!(size);
        fs::write(&config, raw.to_string()).unwrap();
        fx.sync("updated");
        fx.current()
    };
    let shared = change(275);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(private.join("library.db").metadata().unwrap().ino(),
            shared.join("library.db").metadata().unwrap().ino());
    }
    fs::write(shared.join("unrelated"), b"keep").unwrap();
    let old = change(320);
    change(330);
    assert!(private.join("library.db").is_file());
    assert!(manual.join("library.db").is_file());
    assert!(old.join("preferences.json").is_file());
    drop(in_use);
    change(340);
    assert!(!old.exists() && !private.exists());
    assert_eq!(fs::read(shared.join("unrelated")).unwrap(), b"keep");
    assert!(manual.join("library.db").is_file());
}

#[test]
fn file_check_reads_only_registered_metadata_and_prints_totals_without_names() {
    let fx = Fixture::new();
    fs::create_dir(&fx.library).unwrap();
    let db = Connection::open(fx.source.join("library.db")).unwrap();
    db.execute("UPDATE files SET size=3", []).unwrap();
    let other = fx.library.join("제목 비공개.pdf");
    db.execute("INSERT INTO files(path,ext,size) VALUES(?1,'.pdf',6)", [other.to_string_lossy()]).unwrap();
    drop(db);
    let original = fs::read(fx.source.join("library.db")).unwrap();
    assert_eq!(fx.import()["files"], 2);
    let snapshot = fs::read(fx.current().join("library.db")).unwrap();
    let check = || {
        let output = fx.run("--check-files");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(!text.contains("제목 비공개") && !text.contains("가나다") && !text.contains("a.epub"));
        serde_json::from_str::<Value>(&text).unwrap()["availability"].clone()
    };
    assert_eq!(check()["counts"]["missing"], 2);
    fs::write(fx.library.join("a.epub"), b"abc").unwrap();
    fs::write(&other, b"abcde").unwrap();
    let result = check();
    assert_eq!(result["counts"]["total"], 2);
    assert_eq!(result["formats"]["epub"]["matched"], 1);
    assert_eq!(result["formats"]["pdf"]["changed"], 1);
    assert_eq!(result["counts"]["missing"], 0);
    assert!(result.get("findings").is_none());
    assert_eq!(fs::read(&other).unwrap(), b"abcde");
    assert_eq!(fs::read(fx.source.join("library.db")).unwrap(), original);
    assert_eq!(fs::read(fx.current().join("library.db")).unwrap(), snapshot);
}

#[test]
fn wal_import_is_isolated_and_excludes_credentials() {
    let fx = Fixture::new();
    let db = Connection::open(fx.source.join("library.db")).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    db.execute("INSERT INTO files(path,ext) VALUES(?1,'.pdf')",
        [fx.library.join("두 번째.pdf").to_string_lossy()]).unwrap();
    let original = || ["library.db","library.db-wal","library.db-shm","config.json"].map(|name| {
        let file = fx.source.join(name);
        (fs::read(&file).unwrap(), file.metadata().unwrap().modified().unwrap())
    });
    let before = original();
    assert!(!fx.run("--catalog-check").status.success());
    assert!(!fx.profile.exists());
    let stats = fx.import();
    assert_eq!(stats["files"], 2);
    assert_eq!(stats["indexed"], 2);
    assert_eq!(stats["favorites"], 1);
    let config = fs::read_to_string(fx.current().join("preferences.json")).unwrap();
    assert!(!config.contains("not-imported"));
    assert!(config.contains("소설"));
    let copy = fx.current().join("library.db");
    let first = fs::read(&copy).unwrap();
    assert!(fx.run("--catalog-check").status.success());
    assert_eq!(first, fs::read(&copy).unwrap());
    assert_eq!(original(), before);
    assert!(!fx.current().join("library.db-wal").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(copy.metadata().unwrap().mode() & 0o777, 0o400);
        assert_eq!(fx.current().metadata().unwrap().mode() & 0o777, 0o700);
    }
}

#[test]
fn volume_candidates_use_metadata_and_never_export_titles() {
    let fx = Fixture::new();
    let db = Connection::open(fx.source.join("library.db")).unwrap();
    db.execute("ALTER TABLE files ADD COLUMN series TEXT", []).unwrap();
    for name in ["첫째 01~03권", "둘째 05권", "셋째 06화", "마지막 07화"] {
        db.execute("INSERT INTO files(path,series,ext) VALUES(?1,'분류명','.cbz')",
            [fx.library.join(format!("{name}.cbz")).to_string_lossy()]).unwrap();
    }
    fx.import();
    let result = fx.run("--check-volumes");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let report = String::from_utf8(result.stdout).unwrap();
    assert!(!report.contains("분류명") && !report.contains("첫째"));
    let stats: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(stats["missing_volumes"]["series"], 1);
    assert_eq!(stats["missing_volumes"]["gaps"], 1);
}

#[test]
fn failed_import_keeps_current_and_never_repairs_the_source() {
    let fx = Fixture::new();
    fx.import();
    let original = fx.current();
    let journal = fx.source.join("library.db-journal");
    fs::write(&journal, "pending").unwrap();
    assert!(!fx.run("--import-library").status.success());
    assert_eq!(fs::read_to_string(&journal).unwrap(), "pending");
    fs::remove_file(journal).unwrap();
    let db = Connection::open(fx.source.join("library.db")).unwrap();
    db.execute_batch("DROP TABLE reading_lists;").unwrap();
    assert!(!fx.run("--import-library").status.success());
    assert_eq!(fx.current(), original);
    assert!(fx.run("--catalog-check").status.success());
    assert_eq!(fs::read_dir(&fx.profile).unwrap().flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("snapshot-")).count(), 1);
}

#[test]
fn refresh_keeps_previous_catalog_and_native_reading_data() {
    let fx = Fixture::new();
    fx.import();
    let first = fx.current();
    let db = Connection::open(fx.profile.join("Reader.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));").unwrap();
    db.execute("INSERT INTO storage VALUES(?1,'state',?2,1)",
        [fx.library.join("a.epub").to_str().unwrap(), r#"{"pageCount":20,"pageIndex":4}"#]).unwrap();
    let bytes = fs::read(fx.profile.join("Reader.sqlite")).unwrap();
    let source = Connection::open(fx.source.join("library.db")).unwrap();
    source.execute("INSERT INTO files(path,ext) VALUES(?1,'.cbz')",
        [fx.library.join("2.cbz").to_string_lossy()]).unwrap();
    let stats = fx.import();
    assert_eq!(stats["files"], 2);
    assert_eq!(stats["reading"], 1);
    assert_ne!(first, fx.current());
    assert!(first.join("library.db").is_file());
    assert_eq!(bytes, fs::read(fx.profile.join("Reader.sqlite")).unwrap());
    assert!(!db.table_exists(None, "activity").unwrap());
}

#[test]
fn rejects_overlapping_paths_and_invalid_pointers() {
    let mut fx = Fixture::new();
    let root = fx.profile.clone();
    for path in [fx.source.clone(), fx.source.join("nested")] {
        fx.profile = path;
        assert!(!fx.run("--import-library").status.success());
    }
    assert!(!fx.source.join("nested").exists());
    fx.profile = root;
    fx.import();
    fs::write(fx.profile.join("current"), "snapshot-../wrong").unwrap();
    assert!(!fx.run("--catalog-check").status.success());
}

#[cfg(unix)]
#[test]
fn refuses_linked_inputs() {
    use std::os::unix::fs::symlink;
    let fx = Fixture::new();
    let old = fx.source.join("library.db");
    let replacement = fx.source.join("linked.db");
    fs::rename(&old, &replacement).unwrap();
    symlink(replacement, old).unwrap();
    assert!(!fx.run("--import-library").status.success());
    assert!(!fx.profile.join("current").exists());
}

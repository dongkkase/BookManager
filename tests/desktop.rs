//! Native end-to-end checks. A window server and GPU are required.
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Cursor, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

struct App(Child, mpsc::Receiver<String>);

#[cfg(feature="visual-checks")]
#[path="desktop/archives.rs"]
mod archives;

#[cfg(all(feature="visual-checks",target_os="macos"))]
#[path="desktop/rendering.rs"]
mod rendering;

#[cfg(feature="visual-checks")]
#[path="desktop/position.rs"]
mod position;

#[cfg(feature="visual-checks")]
#[path="desktop/fixed.rs"]
mod fixed;

impl Drop for App {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

impl App {
    fn launch(home: &Path, flags: &[&str]) -> Self {
        Self::launch_configured(home,flags,|_|{})
    }

    fn launch_configured(home:&Path,flags:&[&str],configure:impl FnOnce(&mut Command))->Self {
        let mut command=Command::new(env!("CARGO_BIN_EXE_bookmanager-native"));
        command.env("HOME", home)
            .env("CFFIXED_USER_HOME", home)
            .env("USERPROFILE", home)
            .env("BM_NATIVE_PROFILE", home.join("app"))
            .env_remove("BM_LEGACY_DATA")
            .env_remove("BM_GPUI_PICTURES")
            .env_remove("BM_READER_PICTURES")
            .env("BM_WIDTH", "1440")
            .env("BM_HEIGHT", "960");
        configure(&mut command);
        let mut child=command.args(flags).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() { break; }
            }
        });
        Self(child, receiver)
    }

    fn line(&self) -> String {
        self.line_for("window")
    }

    fn line_for(&self,command:&str)->String {
        self.1.recv_timeout(Duration::from_secs(50))
            .unwrap_or_else(|e|panic!("missing GPUI response to {command:?} ({e:?})"))
    }

    fn operation(&mut self, command: &str) -> Value {
        if !command.is_empty() {
            writeln!(self.0.stdin.as_mut().unwrap(), "{command}").unwrap();
        }
        loop {
            if let Some(data) = self.line_for(command).strip_prefix("BM ") {
                let response: Value = serde_json::from_str(data).unwrap();
                assert!(response["error"] != true && response["stage"] != "failed", "{command} {response}");
                return response;
            }
        }
    }

    fn finished(&mut self) {
        for _ in 0..200 {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success(), "{status}");
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("desktop did not close");
    }
}

#[test]
#[ignore = "requires a desktop session"]
fn dashboard_and_folder_controls() {
    let home = tempfile::tempdir().unwrap();
    for scenario in ["--smoke", "--interaction-check"] {
        let mut app = App::launch(home.path(), &[scenario]);
        let mut count = 0;
        loop {
            let line = app.line();
            if line == "DONE" { break; }
            if line.starts_with("CHECK ") || line.starts_with("BM ") { count += 1; }
        }
        assert_eq!(count, if scenario == "--smoke" { 9 } else { 49 });
        app.finished();
    }
    assert!(!home.path().join("app/workspace.json").exists());
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn startup_keeps_one_window_and_one_loader_and_explains_failure() {
    let home=tempfile::tempdir().unwrap();
    for (case,reduced,failed) in [("--boot-motion",false,false),("--boot-reduced",true,false),("--boot-failure",true,true)] {
        let mut app=App::launch(home.path(),&["--smoke",case]);
        let software=case=="--boot-reduced" || std::env::var_os("BM_QA_CPU").as_deref()==Some(std::ffi::OsStr::new("1"));
        assert_eq!(app.line(),format!("STARTUP loading 2 1 true true 1 1.2 {reduced} {software}"));
        let loaded=app.line();
        let stage=if failed {4}else if reduced {0}else{3};
        assert!(loaded.starts_with(&format!("STARTUP loaded {stage} 1 {failed} true ")),"{loaded}");
        let visible=app.line();
        assert!(visible.starts_with(if failed {"STARTUP visible 4 1 true true "}else{"STARTUP visible 0 1 false true "}),"{visible}");
        app.finished();
    }
    let mut error=App::launch(home.path(),&["--smoke","--boot-window"]);
    assert!(error.line().starts_with("STARTUP Window Could not open the main window."));
    error.finished();
    assert!(!home.path().join("app/workspace.json").exists());
}

fn comic(path: &Path) {
    let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
    for i in 0..12 {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(90, 90 + i * 21, image::Rgba([80, 89, 115, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        writer.start_file(format!("{i}.png"), zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(bytes.get_ref()).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
#[ignore = "requires a desktop session"]
fn reader_turns_scroll_bookmarks_and_reopen() {
    let home = tempfile::tempdir().unwrap();
    let books = home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("coast.pdf");
    let epub = books.join("walk.epub");
    let cbz = books.join("comic.cbz");
    let text = books.join("text.txt");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    fs::write(&text, "아침 바다 풍경을 따라 걷는 길.\n".repeat(800)).unwrap();
    comic(&cbz);
    let manifest = home.path().join("test.json");
    fs::write(&manifest, json!({
        "pdf": pdf, "epub": epub, "samples": { "sample-cbz": cbz, "sample-txt": text }
    }).to_string()).unwrap();
    let mut app = App::launch(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()]);
    assert_eq!(app.operation("")["stage"], "dashboard");
    for command in ["pdf", "epub", "sample-cbz", "sample-txt"] {
        let opened = app.operation(command);
        assert!(opened["pages"].as_u64().unwrap() > 2);
        assert_eq!(opened["page"]["broken"], 0);
        assert_eq!(opened["prefs"]["mode"], "Single");
        assert_eq!(opened["prefs"]["fit"], matches!(command, "pdf" | "sample-cbz"));
        assert_eq!(app.operation("zoom")["prefs"]["zoom"], if command == "sample-cbz" {105} else {110});
        assert_eq!(app.operation("zoom-reset")["prefs"]["zoom"],100);
        if command == "epub" {
            assert_eq!(app.operation("paper-screen")["prefs"]["fit"],true);
            assert_eq!(app.operation("paper-default")["prefs"]["fit"],false);
        }
        app.operation("first");
        let auto=app.operation("auto-mode");
        if command=="sample-cbz" {
            assert_eq!(auto["comic"]["webtoon"],true);
            assert_eq!(auto["scroll"],true);
            assert_eq!(auto["comic"]["width"],800.);
            let manual=app.operation("zoom");
            assert!(manual["comic"]["width"].as_f64().unwrap()>800.);
            app.operation("zoom-reset");
        } else {
            assert_eq!(auto["spread"],true);
        }
        assert_eq!(app.operation("turn-page")["prefs"]["mode"],"Auto");
        assert_eq!(app.operation("single")["prefs"]["effect"],"Slide");
        assert_eq!(app.operation("turn-page")["spread"], true);
        let next = if command == "sample-cbz" { 1 } else { 2 };
        assert_eq!(app.operation("curl-next")["saved"], next);
        if command=="sample-cbz" {
            let right=app.operation("comic-right");
            assert_eq!(right["comic"]["chosen"],2);
            let single=app.operation("comic-isolate");
            assert_eq!(single["comic"]["sheets"],json!([2]));
            assert_eq!(app.operation("previous")["comic"]["sheets"],json!([1]));
            assert_eq!(app.operation("next")["comic"]["sheets"],json!([2]));
            app.operation("direction");
            app.operation("comic-right");
            assert_eq!(app.operation("comic-isolate")["comic"]["sheets"],json!([2,1]));
            assert_eq!(app.operation("comic-left")["comic"]["chosen"],2);
            assert_eq!(app.operation("comic-isolate")["comic"]["single"],1);
            app.operation("direction");
            app.operation("previous");
        }
        assert_eq!(app.operation("curl-previous")["saved"], 0);
        app.operation("reduce");
        assert_eq!(app.operation("curl-next")["movement"]["count"], 0);
        assert_eq!(app.operation("scroll")["scroll"], true);
        app.operation("scroll-thumb");
        app.operation("scroll-by");
        let marked = app.operation("bookmark");
        assert_eq!(marked["marks"], 1);
        assert_eq!(app.operation("close")["active"], false);
        let reopened = app.operation(command);
        assert_eq!(reopened["marks"], 1);
        assert_eq!(reopened["saved"], marked["saved"]);
        assert_eq!(reopened["scroll"], true);
        if command=="sample-cbz" {assert_eq!(reopened["comic"]["single"],1);}
        app.operation("close");
    }
    for stage in ["notes", "notes-table", "notes-tile"] {
        let stats = app.operation(stage);
        assert_eq!(stats["count"], 4);
        assert_eq!(stats["visible"], 4);
    }
    for ix in 0..4 {
        let result = app.operation(&format!("note-open-{ix}"));
        assert_eq!(result["visibleBookmark"], true);
        app.operation("close");
    }
    app.operation("sample-txt");
    app.operation("first");
    assert_eq!(app.operation("text-selection")["selection"],true);
    assert_eq!(app.operation("select-dictionary")["lookupLevel"],2);
    assert_eq!(app.operation("select-naver")["lookupLevel"],3);
    assert_eq!(app.operation("lookup-read")["lookupFailed"],true);
    for level in [2,1] {
        let back=app.operation("lookup-back");
        assert_eq!(back["lookupLevel"],level);
        assert_eq!(back["selection"],true);
        assert_eq!(back["lookupFailed"],false);
    }
    assert_eq!(app.operation("select-translate")["lookupLevel"],2);
    let preview=app.operation("select-google-translate");
    assert_eq!(preview["lookupLevel"],3);
    assert_eq!(preview["lookupReady"],false);
    let translated=app.operation("lookup-read");
    assert_eq!(translated["lookupReady"],true);
    assert_eq!(translated["selection"],true);
    let back=app.operation("lookup-back");
    assert_eq!(back["lookupReady"],false);
    assert_eq!(back["lookupLevel"],2);
    assert_eq!(app.operation("select-deepl")["lookupLevel"],3);
    assert_eq!(app.operation("lookup-back")["lookupLevel"],2);
    assert_eq!(app.operation("lookup-back")["lookupLevel"],1);
    let found=app.operation("select-find");
    assert_eq!(found["panel"],true);
    assert!(found["results"].as_u64().unwrap() > 0);
    app.operation("escape");
    for (op,n) in [("mark-underline",1),("mark-strike",2)] {
        assert_eq!(app.operation("text-selection")["lookup"],true);
        let result=app.operation(op);
        assert_eq!(result["highlights"],n);
        assert_eq!(result["visibleHighlight"],true);
    }
    app.operation("close");
    assert_eq!(app.operation("sample-txt")["highlights"],2);
    app.operation("close");
    assert_eq!(app.operation("missing")["count"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert!(home.path().join("app/Reader.sqlite").is_file());
    assert_eq!(fs::read_dir(books).unwrap().count(), 4);
}

#[test]
#[ignore = "requires a desktop session"]
fn selected_media_and_folder_layers_clear_stale_info_and_cancel_rating() {
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("coast.pdf");
    let epub=books.join("walk.epub");
    let data=include_bytes!("../examples/books/02 바다를 걷는 시간.epub");
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,data).unwrap();
    fs::write(books.join("a-missing.epub"),b"bad image").unwrap();
    fs::write(books.join("third.epub"),data).unwrap();
    fs::write(books.join("fourth.epub"),data).unwrap();
    let manifest=home.path().join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"organize":true}).to_string()).unwrap();
    let mut app=App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    app.operation("");
    assert_eq!(app.operation("organize-info-pdf")["inspector"]["pdf"],true);
    assert_eq!(app.operation("organize-info-epub")["inspector"]["pdf"],false);
    let folder=app.operation("organize-info-folder");
    assert_eq!(folder["layers"],3);
    assert_eq!(folder["inspector"]["folder"],json!([5,0,5,5]));
    app.operation("organize-info-side");
    assert_eq!(app.operation("organize-info-expand")["inspector"]["expanded"],true);
    assert_eq!(app.operation("organize-rating")["rating"],0);
    assert_eq!(app.operation("organize-rating-half")["rating"],7);
    assert!(app.operation("organize-rating-cancel")["rating"].is_null());
    assert_eq!(fs::read(epub).unwrap(),data);
}

#[test]
#[ignore = "requires a desktop session"]
fn daily_changes_are_staged_and_cancelable() {
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("coast.pdf");
    let epub=books.join("walk.epub");
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    fs::write(books.join("다음 이야기 02권.epub"),include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest=home.path().join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"organize":true}).to_string()).unwrap();
    let mut app=App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    let initial=app.operation("");
    assert_eq!(initial["recommendationReady"],true);
    assert_eq!(initial["daily"],json!([2,0,false,false]));
    for (op,index) in [("",0),("-back",0),("-next",1),("-next",1),("-back",0)] {
        let state=app.operation(&format!("organize-cover{op}"));
        assert_eq!(state["poster"],json!([index,2,1]));
        assert_eq!(state["daily"][1],index);
    }
    assert!(app.operation("organize-cover-close")["poster"].is_null());
    app.operation("all");
    assert_eq!(app.operation("organize-cover-shelf")["poster"],json!([0,3,1]));
    let in_shelf=app.operation("organize-cover-next");
    assert_eq!(in_shelf["daily"][1],0);
    assert_eq!(in_shelf["poster"],json!([1,3,1]));
    app.operation("organize-cover-close");
    app.operation("organize-daily");
    let mut run=|op:&str| {
        let state=app.operation(&format!("organize-daily-{op}"));
        assert_eq!(state["recommendationReady"],true,"{op}");
        state["daily"].clone()
    };
    assert_eq!(run("next"),json!([2,1,false,false]));
    assert_eq!(run("stop"),json!([2,1,false,false]));
    assert_eq!(run("settings"),json!([2,1,false,true]));
    run("filter");
    assert_eq!(run("cancel"),json!([2,1,false,false]));
    run("settings");
    run("filter");
    assert_eq!(run("apply"),json!([1,0,true,false]));
    run("settings");
    run("exclude");
    assert_eq!(run("apply"),json!([0,0,true,false]));
    run("settings");
    run("restore");
    assert_eq!(run("apply"),json!([1,0,true,false]));
    run("settings");
    run("reset");
    assert_eq!(run("apply"),json!([2,0,false,false]));
    assert_eq!(run("shuffle"),json!([2,0,false,false]));
    run("reduced");
    assert_eq!(run("shuffle"),json!([2,0,false,false]));
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn annotations_filter_by_book_style_and_color_and_delete_only_on_confirmation() {
    let home = tempfile::tempdir().unwrap();
    let books = home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("coast.pdf");
    let epub = books.join("walk.epub");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest = home.path().join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"organize":true}).to_string()).unwrap();
    let profile = home.path().join("app");
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(),0o700).create(&profile).unwrap();
    #[cfg(not(unix))]
    fs::create_dir(&profile).unwrap();
    let path = profile.join("Reader.sqlite");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));").unwrap();
    let make = |text:&str,color:usize,ink:usize| json!({
        "pageIndex":1,"text":text,"color":color,"markerColor":ink,"loc":null,"start":0,"end":4,
        "createdAt":"2026-06-11T10:04:04.000Z"
    });
    let mut other = make("그림자를 간직한 모래",11,6);
    other["extraField"]=json!({"keep":true});
    let notes = json!([other,make("그림자를 간직한 조약돌 · 주석 확인용",10,6)]);
    db.execute("INSERT INTO storage VALUES(?1,'highlights',?2,1)",
        rusqlite::params![pdf.to_str().unwrap(),notes.to_string()]).unwrap();
    db.execute("INSERT INTO storage VALUES(?1,'highlights',?2,1)",
        rusqlite::params![epub.to_str().unwrap(),json!([make("담장 너머",10,2)]).to_string()]).unwrap();
    let flags=["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()];
    let mut app=App::launch(home.path(),&flags);
    assert_eq!(app.operation("")["count"],2);
    for (op,n) in [("",3),("-query",2),("-style",1),("-books",1),("-choose",1),("-ask",1),("-cancel",1),
        ("-ask",1),("-remove",0),("-reset",2)] {
        let command=format!("organize-notes{op}");
        assert_eq!(app.operation(&command)["visibleNotes"],n,"{command}");
        if op=="-cancel" {
            let saved:String=db.query_row("SELECT json FROM storage WHERE book=?1 AND field='highlights'",[pdf.to_str().unwrap()],|r| r.get(0)).unwrap();
            assert_eq!(saved,notes.to_string());
            assert_eq!(app.operation("pdf")["highlights"],2);
        }
        if op=="-remove" {
            assert_eq!(app.operation("bookmark")["highlights"],1);
            assert_eq!(app.operation("bookmark")["highlights"],1);
            app.operation("close");
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
    let saved:String=db.query_row("SELECT json FROM storage WHERE book=?1 AND field='highlights'",[pdf.to_str().unwrap()],|r|r.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&saved).unwrap(),json!([other]));
    let mut second=App::launch(home.path(),&flags);
    second.operation("");
    assert_eq!(second.operation("organize-notes")["visibleNotes"],2);
    writeln!(second.0.stdin.as_mut().unwrap(),"quit").unwrap();
    second.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn duplicate_dialog_checks_selected_books_and_refreshes_the_live_directory() {
    let home = tempfile::tempdir().unwrap();
    let books = home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("조용한 바다 01권.pdf");
    let epub = books.join("늦은 산책 01권.epub");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest = home.path().join("test.json");
    fs::write(&manifest, json!({ "pdf": pdf, "epub": epub, "organize": true }).to_string()).unwrap();
    let mut app = App::launch(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()]);
    assert_eq!(app.operation("")["count"], 2);
    app.operation("organize-duplicate");
    assert_eq!(app.operation("organize-compare")["duplicates"], json!([1, 0, 2]));
    let candidate = books.join("조용한 바다 01권 (완결).cbz");
    fs::write(&candidate, "metadata only").unwrap();
    assert_eq!(app.operation("organize-compare")["duplicates"], json!([1, 1, 3]));
    assert_eq!(app.operation("organize-check-list")["duplicates"], json!([2, 1, 3]));
    assert_eq!(app.operation("organize-key-escape")["matched"],json!([2,1]));
    assert_eq!(app.operation("organize-dup-auto")["matched"],json!([2,1]));
    assert_eq!(app.operation("organize-dup-off")["matched"],json!([0,0]));
    assert_eq!(app.operation("organize-check-list")["duplicates"], json!([2, 1, 3]));
    assert_eq!(fs::read_to_string(&candidate).unwrap(), "metadata only");
    fs::remove_file(candidate).unwrap();
    assert_eq!(app.operation("organize-compare")["duplicates"], json!([2, 0, 2]));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn file_check_distinguishes_missing_and_changed_and_reuses_the_list() {
    let home = tempfile::tempdir().unwrap();
    let books = home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("첫째.pdf");
    let epub = books.join("둘째.epub");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest = home.path().join("test.json");
    fs::write(&manifest, json!({ "pdf": pdf, "epub": epub, "organize": true }).to_string()).unwrap();
    let mut app = App::launch(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()]);
    assert_eq!(app.operation("")["count"], 2);
    assert!(app.operation("organize-files")["availability"].is_null());
    assert_eq!(app.operation("organize-verify")["availability"]["matched"], 2);
    fs::remove_file(&epub).unwrap();
    fs::write(&pdf, b"changed").unwrap();
    let result = app.operation("organize-verify");
    assert_eq!(result["availability"]["missing"], 1);
    assert_eq!(result["availability"]["changed"], 1);
    assert_eq!(app.operation("organize-browse")["count"], 1);
    assert_eq!(app.operation("organize-files")["availability"]["missing"], 1);
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    assert_eq!(app.operation("organize-verify")["availability"]["missing"], 0);
    assert_eq!(fs::read(&pdf).unwrap(), b"changed");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

fn sample_books(home:&Path)->impl Fn()->App + '_ {
    let books = home.canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("coast.pdf");
    let epub = books.join("walk.epub");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest = home.join("test.json");
    fs::write(&manifest, json!({ "pdf": pdf, "epub": epub, "organize": true }).to_string()).unwrap();
    move || App::launch(home, &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()])
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn ime_input_keeps_commands_and_history_in_the_focused_search_field() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op:&str| app.operation(&format!("organize-ime-{op}"))["ime"].clone();
    let initial = run("begin");
    assert_eq!(initial,json!({
        "field":"composed","focused":true,"menu":true,"marked":true,"applied":false,"selection":0,
    }));
    for op in ["enter","backspace","delete","escape","tab","up","down","left","right","home","end","all",
        "f1","f2","f3","f5","ctrl-l","global","undo","redo"] {
        assert_eq!(run(op),initial,"{op}");
    }
    for (op,text) in [("commit","composed"),("undo","start"),("redo","composed"),
        ("backspace","start"),("undo","composed"),("edit","appended"),("undo","composed"),
        ("left","composed"),("delete","start"),("undo","composed"),("edit","inserted"),("undo","composed"),
        ("all","composed"),("edit","edited"),("ctrl-z","composed"),("ctrl-y","edited"),
        ("reset","empty"),("undo","empty"),("redo","empty")] {
        let mut expected=initial.clone();
        expected["marked"]=json!(false);
        expected["field"]=json!(text);
        assert_eq!(run(op),expected,"{op}");
    }
    assert_eq!(run("begin"),initial);
    assert_eq!(run("cancel")["field"],"start");
    assert_eq!(run("undo")["field"],"start");
    assert_eq!(run("begin"),initial);
    assert_eq!(run("unmark")["marked"],false);
    assert_eq!(run("undo")["field"],"start");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn dropdown_keyboard_traverses_dynamic_rows_scrolls_and_restores_its_trigger() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    app.operation("root");
    let mut run=|op:&str|app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(run("focus-filters")["control"],"filters");
    let group=run("tab");
    assert_eq!(group["control"],"groups");
    assert_eq!(group["keyboard"],true,"{group}");
    assert_eq!(group["hint"],true,"{group}");
    assert_eq!(run("shift-tab")["control"],"filters");
    let open=run("down");
    assert_eq!(open["menu"],"filter","{open}");
    assert_eq!(open["cursor"],0,"{open}");
    let last=open["count"].as_u64().unwrap()-1;
    assert!(last>5);
    assert_eq!(run("up")["cursor"],last);
    assert_eq!(run("down")["cursor"],0);
    assert_eq!(run("end")["cursor"],last);
    assert_eq!(run("home")["cursor"],0);
    for i in 1..=7 {assert_eq!(run("down")["cursor"],i);}
    assert_eq!(run("enter")["menu"],"format");
    let parent=run("escape");
    assert_eq!(parent["menu"],"filter","{parent}");
    assert_eq!(parent["cursor"],7,"{parent}");
    assert_eq!(run("home")["cursor"],0);
    assert_eq!(run("down")["cursor"],1);
    assert_eq!(run("space")["control"],"filters");
    let selected=run("enter");
    assert_eq!(selected["checked"],1,"{selected}");
    assert_eq!(selected["cursor"],1);
    assert_eq!(run("home")["cursor"],0);
    assert_eq!(run("enter")["menu"],"none");
    assert_eq!(run("tab")["control"],"groups");
    let groups=run("up");
    assert_eq!(groups["menu"],"group","{groups}");
    assert_eq!(groups["cursor"],groups["count"].as_u64().unwrap()-1);
    let back=run("tab");
    assert_eq!(back["control"],"groups","{back}");
    assert_eq!(back["menu"],"none");
    assert_eq!(run("tab")["control"],"sort");
    let sort=run("up");
    assert_eq!(sort["cursor"],sort["count"].as_u64().unwrap()-1);
    assert!(sort["scroll"].as_f64().unwrap()>0. && sort["inView"]==true,"{sort}");
    let first=run("home");
    assert!(first["scroll"].as_f64().unwrap()<5. && first["inView"]==true,"{first}");
    assert_eq!(run("escape")["control"],"sort");
    assert_eq!(run("escape")["main"],true);
    assert_eq!(run("target")["count"],4);
    assert_eq!(run("end")["cursor"],3);
    assert_eq!(run("escape")["main"],true);
    assert_eq!(run("book")["selection"],1);
    assert_eq!(run("focus-detail-more")["control"],"detail-more");
    let context=run("down");
    assert_eq!(context["menu"],"detail-actions","{context}");
    assert_eq!(context["cursor"],0);
    for key in ["f1","f2","f3","backspace"] {
        let lock=run(key);
        assert_eq!(lock["menu"],"detail-actions","{lock}");
        assert_eq!(lock["selection"],1);
        assert_eq!(lock["tab"],true);
    }
    assert_eq!(run("shift-tab")["control"],"detail-more");
    assert_eq!(run("up")["menu"],"detail-actions");
    assert_eq!(run("escape")["control"],"detail-more");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn dialog_keyboard_cycles_between_controls_and_fields_and_escapes_one_layer_at_a_time() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    app.operation("root");
    let mut run=|op:&str|app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(run("focus-choose-path")["control"],"choose-path");
    let open=run("enter");
    assert!(open["address"]==true && open["dialog"]==true,"{open}");
    assert_eq!(run("tab")["control"],"submit-path");
    assert_eq!(run("shift-tab")["address"],true);
    assert_eq!(run("shift-tab")["control"],"close");
    let last=run("shift-tab");
    assert!(last["dialog"]==true && last["control"]!="close","{last}");
    assert_eq!(run("tab")["control"],"close");
    assert_eq!(run("escape")["control"],"choose-path");
    assert_eq!(run("focus-view-options")["control"],"view-options");
    let layout=run("enter");
    assert_eq!(layout["control"],"close","{layout}");
    assert_eq!(run("tab")["layout"],true);
    assert_eq!(run("tab")["control"],"toggle-column");
    for _ in 0..3 {assert!(run("shift-tab")["dialog"]==true);}
    assert_eq!(run("shift-tab")["control"],"cancel-layout");
    assert_eq!(run("shift-tab")["control"],"default-fields");
    let final_row=run("shift-tab");
    assert!(final_row["inner"].as_f64().unwrap()>0. && final_row["dialog"]==true,"{final_row}");
    assert_eq!(run("escape")["control"],"view-options");
    assert_eq!(run("enter")["control"],"close");
    assert_eq!(run("shift-tab")["control"],"apply-layout");
    assert_eq!(run("shift-tab")["control"],"cancel-layout");
    assert_eq!(run("enter")["control"],"view-options");
    run("book");
    run("focus-detail-info");
    assert_eq!(run("enter")["menu"],"book");
    for _ in 0..12 {
        let r=run("tab");
        assert!(r["dialog"]==true,"{r}");
        if r["control"]=="info-edit" {break;}
    }
    let book=run("enter");
    assert!(book["menu"]=="edit" && book["field"]==0,"{book}");
    for field in 1..5 {assert_eq!(run("tab")["field"],field);}
    let closed=run("escape");
    assert_eq!(closed["menu"],"book","{closed}");
    assert_eq!(closed["control"],"info-edit");
    assert_eq!(run("escape")["control"],"detail-info");
    let status=run("long-status");
    assert_eq!(status["hint"],false);
    assert_eq!(run("escape")["selection"],1);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn keyboard_respects_catalog_commands_and_preserves_search_drafts() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    fs::create_dir(home.path().join("books/chapter")).unwrap();
    fs::write(home.path().join("books/chapter/more.pdf"),include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    let mut app=launch();
    app.operation("");
    app.operation("root");
    let mut run=|op:&str|app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("book");
    let file=run("enter");
    assert_eq!(file["requested"],true,"{file}");
    assert_eq!(file["main"],true);
    for (op,view) in [("1","Table"),("2","Tile"),("3","Grid")] {
        let changed=run(op);
        assert_eq!(changed["view"],view);
        assert_eq!(changed["selection"],1);
    }
    run("directory");
    assert_eq!(run("enter")["inFolder"],true);
    for source in ["dashboard","notes","authors"] {
        let state=run(source);
        for op in ["1","2","3","ctrl-i","ctrl-a","ctrl-z","shift-r","f1","f2","f3","delete","backspace"] {
            let after=run(op);
            for field in ["tab","menu","selection","view","inFolder"] {
                assert_eq!(after[field],state[field],"{source} {op} {field} {after}");
            }
        }
        let found=run("ctrl-f");
        assert_eq!(found[if source=="notes" {"noteSearch"} else {"search"}],true,"{source} {found}");
        assert_eq!(run("ctrl-l")["address"],true);
        assert_eq!(run("escape")["menu"],"none");
    }
    run("collections");
    assert_eq!(run("ctrl-a")["selection"],1);
    for op in ["f1","f2","f3"] {assert_eq!(run(op)["tab"],true);}
    assert_eq!(run("enter")["inCollection"],true);
    run("notes");
    run("ctrl-f");
    assert_eq!(run("note-mark")["noteEmpty"],true);
    assert_eq!(run("ctrl-l")["noteSearch"],true);
    assert_eq!(run("enter")["recents"],0);
    assert_eq!(run("note-commit")["noteApplied"],true);
    assert_eq!(run("enter")["recents"],1);
    assert_eq!(run("ctrl-f")["menu"],"queries");
    assert_eq!(run("down")["control"],"option");
    assert_eq!(run("escape")["noteSearch"],true);
    run("escape");
    run("all");
    assert_eq!(run("ctrl-f")["menu"],"queries");
    assert_eq!(run("queries")["draft"],true);
    let item=run("down");
    assert_eq!(item["control"],"option","{item}");
    assert_eq!(item["row"],0);
    assert_eq!(run("up")["search"],true);
    for index in 0..20 {
        let selected=run("down");
        assert_eq!(selected["row"],index,"{selected}");
        assert_eq!(selected["inView"],true,"{selected}");
        assert_eq!(selected["draft"],true);
    }
    assert_eq!(run("down")["search"],true);
    run("down");
    let escape=run("escape");
    assert_eq!(escape["draft"],true);
    assert_eq!(escape["menu"],"none");
    assert_eq!(escape["search"],true);
    assert_eq!(run("ctrl-z")["undone"],true);
    assert_eq!(run("down")["row"],0);
    assert_eq!(run("down")["row"],1);
    assert_eq!(run("enter")["applied"],true);
    assert_eq!(run("ctrl-f")["recents"],20);
    run("down");
    assert_eq!(run("tab")["control"],"remove-search");
    assert_eq!(run("enter")["recents"],19);
    run("down");
    assert_eq!(run("shift-tab")["control"],"clear-searches");
    let reset=run("enter");
    assert_eq!(reset["recents"],0);
    assert_eq!(reset["search"],true);
    assert_eq!(reset["applied"],true);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn grouped_rows_resolve_arrows_fold_buttons_and_drag_selection() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    for i in 0..45 {
        fs::write(home.path().join(format!("books/section-{i}.pdf")),include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    }
    let mut app=launch();
    app.operation("");
    app.operation("all");
    let key=|app:&mut App,op:&str|app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key(&mut app,"group-files")["groups"],2);
    let grid=key(&mut app,"3");
    assert!(grid["columns"].as_u64().unwrap()>=2);
    assert_eq!(key(&mut app,"down")["active"],0);
    let selection=key(&mut app,"shift-down");
    assert_eq!(selection["active"],1);
    assert_eq!(selection["anchor"],0);
    assert_eq!(selection["selection"],2);
    assert_eq!(key(&mut app,"shift-up")["selection"],1);
    assert_eq!(key(&mut app,"right")["active"],1);
    let last=key(&mut app,"end");
    assert_eq!(last["active"],46);
    assert_eq!(last["range"][1],47,"{last}");
    assert!(last["bottom"].as_f64().unwrap().abs()<=1.,"{last}");
    assert_eq!(key(&mut app,"down")["active"],46);
    key(&mut app,"home");
    let marked=app.operation("organize-gesture-band");
    assert_eq!(marked["work"]["selected"],1);
    key(&mut app,"1");
    key(&mut app,"home");
    let row=key(&mut app,"down");
    assert_eq!(row["active"],1);
    assert_eq!(key(&mut app,"left")["active"],1);
    assert_eq!(key(&mut app,"right")["active"],1);
    key(&mut app,"home");
    key(&mut app,"escape");
    let fold=app.operation("organize-gesture-fold");
    assert_eq!(fold["count"],46);
    let reopened=app.operation("organize-gesture-fold");
    assert_eq!(reopened["count"],47);
    assert_eq!(key(&mut app,"2")["folded"],0);
    assert_eq!(key(&mut app,"down")["active"],0);
    assert_eq!(key(&mut app,"down")["active"],1);
    let tile=key(&mut app,"end");
    assert_eq!(tile["range"][1],47);
    assert!(tile["bottom"].as_f64().unwrap().abs()<=1.,"{tile}");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn library_limits_keep_all_roots_reachable_and_display_options_survive_reopen() {
    let tmp=tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home=tmp.path().canonicalize().unwrap();
    let _samples=sample_books(&home);
    let mut flags=vec!["--window-check".to_owned(),"--reader-check".to_owned(),home.join("test.json").to_string_lossy().into_owned()];
    for i in 0..21 {
        let path=if i==0 {home.join("books")} else {home.join(format!("library-{i:02}"))};
        if i!=0 {
            fs::create_dir(&path).unwrap();
            fs::write(path.join("page.txt"),"서재").unwrap();
        }
        flags.extend(["--folder".to_owned(),path.to_string_lossy().into_owned()]);
    }
    let launch=||App::launch(&home,&flags.iter().map(String::as_str).collect::<Vec<_>>());
    let mut app=launch();
    app.operation("");
    let key=|app:&mut App,op:&str|app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let panel=key(&mut app,"library-panel");
    assert_eq!(panel["menu"],"library-panel");
    assert_eq!(panel["sidebar"]["libraryRows"],21);
    assert_eq!(panel["sidebar"]["settings"],json!({"count":5,"info":[true,true,true]}));
    assert_eq!(panel["cursor"],0);
    let mut previous=panel["sidebar"]["listViewport"].as_f64().unwrap();
    assert!((195.0..234.0).contains(&previous));
    for n in [8,12,20,0] {
        key(&mut app,"down");
        let changed=key(&mut app,"enter");
        assert_eq!(changed["sidebar"]["settings"]["count"],n);
        let height=changed["sidebar"]["listViewport"].as_f64().unwrap();
        assert!(height>previous,"{changed}");
        previous=height;
    }
    for _ in 0..3 {
        key(&mut app,"down");
        key(&mut app,"space");
    }
    let all=key(&mut app,"escape");
    assert_eq!(all["sidebar"]["listExtent"],0.);
    assert_eq!(all["sidebar"]["settings"],json!({"count":0,"info":[false,false,false]}));
    key(&mut app,"library-panel");
    key(&mut app,"home");
    key(&mut app,"enter");
    key(&mut app,"escape");
    let last=key(&mut app,"library-end")["sidebar"].clone();
    assert!(last["listViewport"].as_f64().unwrap()<195.);
    assert!(last["listY"].as_f64().unwrap()>0.);
    assert_eq!(last["listY"],last["listExtent"]);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
    let mut app=launch();
    app.operation("");
    let restored=key(&mut app,"library-panel");
    assert_eq!(restored["sidebar"]["settings"],json!({"count":5,"info":[false,false,false]}));
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn context_targets_keep_the_clicked_scope_skip_disabled_items_and_send_the_whole_selection() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let folder=home.path().join("books");
    fs::create_dir(folder.join("volumes")).unwrap();
    fs::write(folder.join("volumes/note.txt"),"책").unwrap();
    fs::write(folder.join("text.txt"),"첫 줄\n둘째 줄").unwrap();
    for n in 0..100 {
        fs::copy(folder.join("walk.epub"),folder.join(format!("part-{n}.epub"))).unwrap();
    }
    let mut app=launch();
    app.operation("");
    app.operation("root");
    let mut key=|op:&str|app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("book");
    let outside=key("context-folder");
    assert_eq!(outside["menu"],"folders");
    assert_eq!(outside["selection"],1);
    key("escape");
    let all=key("ctrl-a")["selection"].as_u64().unwrap();
    assert_eq!(all,104);
    assert_eq!(key("context-folder")["selection"],all);
    key("home");
    assert_eq!(key("down")["row"],100003);
    let folders=key("enter");
    assert_eq!(folders["menu"],"send");
    assert_eq!(folders["sidebar"]["actions"],json!(["task-send-0","task-send-1","task-send-2","folder-tool-0","folder-tool-1","folder-tool-2","folder-tool-3"]));
    assert_eq!(key("escape")["menu"],"folders");
    key("escape");
    key("context-pdf");
    let pdf=key("enter");
    assert_eq!(pdf["sidebar"]["actions"],json!(["task-send-0","task-send-1","task-send-2","folder-tool-0","folder-tool-1"]));
    assert!(pdf["inView"]==true);
    assert_eq!(key("escape")["menu"],"context");
    key("escape");
    key("context-txt");
    assert_eq!(key("enter")["sidebar"]["actions"],json!(["task-send-0","task-send-1","task-send-2","folder-tool-0","folder-tool-1","folder-tool-5","folder-tool-6"]));
    key("escape");
    key("escape");
    let context=key("context-epub");
    assert_eq!(context["selection"],all);
    let epub=key("enter");
    assert_eq!(epub["sidebar"]["actions"],json!(["task-send-0","task-send-1","task-send-2","folder-tool-0","folder-tool-1","folder-tool-4","folder-tool-6"]));
    key("end");
    assert_eq!(key("up")["row"],4);
    let sent=app.operation("organize-keys-enter");
    assert_eq!(sent["work"]["tools"]["tool"],"Epub");
    assert_eq!(sent["work"]["tools"]["compact"]["count"],101);
    let back=app.operation("organize-keys-menu-back");
    assert_eq!(back["controls"]["selection"],all);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn tool_cards_follow_keyboard_focus_open_each_destination_and_restore_the_trigger() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    let mut key=|op:&str|app.operation(&format!("organize-keys-{op}"));
    let catalog=key("tool-cards");
    assert_eq!(catalog["controls"]["sidebar"]["cards"],10);
    let card=|v:&Value,index:usize|{
        let c=&v["controls"];
        assert_eq!(c["control"],"tool-entry","{c}");
        assert_eq!(c["row"],index);
        assert_eq!(c["sidebar"]["cardInView"],true,"{c}");
    };
    card(&key("home"),0);
    card(&key("right"),12);
    card(&key("right"),24);
    card(&key("left"),12);
    card(&key("home"),0);
    for (id,tab,tool) in [
        (0,"tools","Cleaner"),(1,"tools","Writer"),(2,"tools","Names"),
        (12,"organizer","Home"),(13,"renamer","Home"),(14,"tools","Cover"),(15,"tools","Epub"),
        (24,"tools","RemoveTags"),(25,"tools","AddTags"),(26,"metadata","Home"),
    ] {
        let state=key(if id%2==0 {"enter"} else {"space"});
        assert_eq!(state["work"]["tab"],tab);
        assert_eq!(state["work"]["tools"]["tool"],tool);
        assert_eq!(state["controls"]["sidebar"]["cards"],0);
        card(&key("tool-cards"),id);
        key("down");
    }
    card(&key("up"),26);
    card(&key("down"),0);
    card(&key("tab"),1);
    card(&key("shift-tab"),0);
    assert_eq!(key("escape")["controls"]["main"],true);
    key("stacked-tools");
    let last=key("end");
    card(&last,26);
    assert!(last["controls"]["sidebar"]["cardScroll"].as_f64().unwrap()>0.);
    card(&key("shift-tab"),25);
    let first=key("home");
    card(&first,0);
    assert!(first["controls"]["sidebar"]["cardScroll"].as_f64().unwrap()<200.);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn disk_tree_expands_one_level_streams_cancels_and_keeps_registered_selection_separate() {
    let temp=tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home=temp.path().canonicalize().unwrap();
    let _samples=sample_books(&home);
    let loose=home.join("loose");
    fs::create_dir(&loose).unwrap();
    fs::create_dir(home.join("empty")).unwrap();
    for i in 0..10 {
        let dir=loose.join(format!("level-{i}"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("child.txt"),"텍본").unwrap();
    }
    for i in 0..104 {fs::write(loose.join(format!("book-{i}.txt")),"테스트").unwrap();}
    let mut app=App::launch(&home,&["--window-check","--folder",home.join("books").to_str().unwrap(),
        "--reader-check",home.join("test.json").to_str().unwrap()]);
    app.operation("");
    let mut key=|op:&str|app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("disk-roots")["sidebar"]["disk"]["roots"],3);
    let opened=key("disk-expand")["sidebar"]["disk"].clone();
    assert_eq!(opened["children"],10);
    assert_eq!(opened["open"],true);
    assert_eq!(opened["visited"],0);
    assert_eq!(key("disk-collapse")["sidebar"]["disk"]["open"],false);
    assert_eq!(key("disk-empty-branch")["sidebar"]["disk"]["emptyRows"],1);
    assert_eq!(key("disk-missing-branch")["sidebar"]["disk"]["retryRows"],1);
    assert_eq!(key("disk-empty")["sidebar"]["disk"]["error"],"none");
    assert_eq!(key("disk-gone")["sidebar"]["disk"]["error"],"missing");
    fs::create_dir(home.join("gone")).unwrap();
    fs::write(home.join("gone/new.txt"),"복원").unwrap();
    let branch=key("disk-missing-branch")["sidebar"]["disk"].clone();
    assert_eq!(branch["retryRows"],0);
    assert_eq!(branch["emptyRows"],2);
    let retried=key("disk-retry")["sidebar"]["disk"].clone();
    assert_eq!(retried["error"],"none");
    assert_eq!(retried["files"],1);
    let stopped=key("disk-cancel")["sidebar"]["disk"].clone();
    assert_eq!(stopped["error"],"stopped");
    let first=key("disk-retry")["sidebar"]["disk"].clone();
    assert_eq!(first["files"],104);
    assert_eq!(first["folders"],10);
    assert_eq!(key("ctrl-a")["selection"],114);
    fs::remove_file(loose.join("book-0.txt")).unwrap();
    fs::write(loose.join("book-1.txt"),"본문을 변경했습니다.").unwrap();
    fs::write(loose.join("new.txt"),"새 책").unwrap();
    let refreshed=key("disk-retry");
    assert_eq!(refreshed["selection"],113);
    assert_eq!(refreshed["sidebar"]["disk"]["files"],104);
    for i in 0..10 {
        let layer=key(&format!("disk-level-{i}"))["sidebar"]["disk"].clone();
        assert_eq!(layer["files"],1);
        assert_eq!(layer["registered"],2);
    }
    let last=key("disk-history")["sidebar"]["disk"].clone();
    assert_eq!(last["visited"],8);
    assert_eq!(last["oldest"],false);
    fs::write(loose.join("after.txt"),"추가").unwrap();
    assert_eq!(key("disk-select")["sidebar"]["disk"]["files"],105);
    let other=key("disk-late");
    assert_eq!(other["selection"],2);
    assert_eq!(other["sidebar"]["disk"]["active"],false);
    assert_eq!(other["sidebar"]["disk"]["files"],2);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn release_list_tracks_focus_card_positions_and_refresh_without_network(){
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    let mut run=|op:&str| app.operation(&format!("organize-work-news-{op}"))["work"]["releases"].clone();
    let seed=run("seed");
    assert_eq!(seed["sections"],json!(["folder","metadata"]));
    assert_eq!(seed["count"],6);
    assert_eq!(seed["unread"],2);
    for op in ["background","hidden"]{
        let hidden=run(op);
        assert_eq!(hidden["read"],0);
        assert_eq!(hidden["unread"],2);
    }
    let active=run("focus");
    assert_eq!(active["read"],6);
    assert_eq!(active["unread"],0);
    assert_eq!(active["fresh"],2);
    let second=run("second");
    assert_eq!(second["active"],1);
    let enlarged=run("image");
    assert_eq!(enlarged["active"],1);
    for field in ["position","limit"] {
        assert!(enlarged[field].as_f64().unwrap()>second[field].as_f64().unwrap());
    }
    let last=run("last");
    assert_eq!(last["active"],5);
    assert!((last["position"].as_f64().unwrap()-last["limit"].as_f64().unwrap()).abs()<2.);
    let top=run("first");
    assert_eq!(top["active"],0);
    assert!(top["position"].as_f64().unwrap()<2.);
    assert_eq!(run("pending")["busy"],true);
    let failed=run("offline");
    assert_eq!(failed["error"],true);
    assert_eq!(failed["cached"],true);
    assert_eq!(failed["busy"],false);
    assert_eq!(failed["count"],6);
    let empty=run("empty");
    assert_eq!(empty["count"],0);
    assert_eq!(empty["cached"],false);
    assert_eq!(empty["error"],false);
    assert_eq!(run("restore")["count"],6);
    let away=app.operation("organize-work-news-goto");
    assert_eq!(away["work"]["tab"],"metadata");
    assert_eq!(away["work"]["releases"]["fresh"],0);
    assert_eq!(app.operation("organize-work-news-focus")["work"]["releases"]["fresh"],0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn updates_default_to_no_reject_a_changed_offer_and_block_unpacked_builds(){
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    let mut run=|op:&str|app.operation(&format!("organize-{op}"))["work"]["releases"]["update"].clone();
    run("work-news-seed");
    run("work-news-focus");
    let dialog=run("work-news-version");
    assert_eq!(dialog["shown"],true);
    assert_eq!(dialog["yes"],false);
    assert_eq!(dialog["selected"],"0.10.0");
    let no=run("enter");
    assert_eq!(no["shown"],false);
    assert_eq!(no["attempted"],0);
    run("work-news-version");
    assert_eq!(run("tab")["yes"],true);
    assert_eq!(run("key-escape")["shown"],false);
    run("work-news-version");
    run("tab");
    run("work-news-empty");
    let invalid=run("enter");
    assert_eq!(invalid["error"],"Stale");
    assert_eq!(invalid["attempted"],0);
    assert_eq!(invalid["yes"],false);
    run("key-escape");
    assert!(run("work-news-version")["selected"].is_null());
    assert_eq!(run("enter")["shown"],false);
    run("work-news-restore");
    run("work-news-version");
    run("tab");
    let blocked=run("enter");
    assert_eq!(blocked["error"],"Development");
    assert_eq!(blocked["attempted"],1);
    assert_eq!(blocked["armed"],false);
    run("key-escape");
    assert_eq!(run("work-news-folder")["shown"],false);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn keyboard_and_help_follow_language_platform_focus_and_destinations(){
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    let mut run=|op:&str|app.operation(&format!("organize-work-guide-{op}"))["work"]["guide"].clone();
    let open=run("open");
    assert_eq!(open["page"],"Keys");
    assert_eq!(open["dialog"],true);
    assert_eq!(open["highlight"],"Search");
    assert_eq!(open["rows"],172);
    run("mac");
    let mac=run("cmd");
    assert!(mac["rows"].as_u64().is_some_and(|n|n>0 && n<172));
    assert_eq!(run("windows")["rows"],0);
    assert_eq!(run("ctrl")["rows"],mac["rows"]);
    assert_eq!(run("reader")["rows"],0);
    assert_eq!(run("empty")["rows"],23);
    assert_eq!(run("editor")["rows"],57);
    assert_eq!(run("missing")["rows"],0);
    assert_eq!(app.operation("organize-key-escape")["work"]["menu"],"None");
    let help=app.operation("organize-work-guide-about");
    assert_eq!(help["work"]["guide"]["expanded"][0],true);
    assert_eq!(app.operation("organize-work-guide-pages")["work"]["guide"]["expanded"][6],true);
    assert_eq!(app.operation("organize-work-guide-example")["work"]["guide"]["expanded"][7],true);
    assert_eq!(app.operation("organize-work-guide-external")["work"]["guide"]["page"],"Support");
    assert_eq!(app.operation("organize-work-guide-rename")["work"]["tab"],"renamer");
    app.operation("organize-work-guide-about");
    let again=app.operation("organize-work-guide-shortcuts");
    assert_eq!(again["work"]["menu"],"Help");
    assert_eq!(again["work"]["guide"]["rows"],172);
    assert_eq!(app.operation("organize-tab")["work"]["guide"]["highlight"],"Platform(true)");
    assert_eq!(app.operation("organize-backtab")["work"]["guide"]["highlight"],"Search");
    app.operation("organize-key-escape");
    app.operation("organize-work-news-seed");
    app.operation("organize-work-news-focus");
    for (op,page) in [("keys","Keys"),("about","Support"),("open","Keys"),("support","Support"),("history","News")]{
        let state=app.operation(&format!("organize-work-guide-{op}"));
        assert_eq!(state["work"]["guide"]["hub"],page);
        assert_eq!(state["work"]["guide"]["dialog"],false);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_drops_reject_unknown_paths_and_stop_behind_open_dialogs(){
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    let before=app.operation("organize-work-books");
    let mix=app.operation("organize-work-drop-mix");
    assert_eq!(mix["work"]["menu"],"DropReport");
    assert_eq!(mix["work"]["dropReport"],json!([1,1,1]));
    let cancel=app.operation("organize-key-escape");
    assert_eq!(cancel["route"],before["route"]);
    assert!(cancel["work"]["dropReport"].is_null());
    assert_eq!(cancel["work"]["selected"],before["work"]["selected"]);
    assert_eq!(app.operation("organize-work-drop-cover")["work"]["menu"],"Cover");
    assert_eq!(app.operation("organize-cover-close")["route"],before["route"]);
    assert!(app.operation("organize-work-drop-rate")["rating"].is_number());
    assert_eq!(app.operation("organize-rating-cancel")["route"],before["route"]);
    let folder=app.operation("organize-work-drop-root");
    assert!(folder["route"].as_str().unwrap().starts_with("Folder("));
    assert_eq!(folder["count"],2);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn rendering_errors_are_isolated_between_windows_and_retry_preserves_the_open_book(){
    let tmp=tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home=tmp.path().canonicalize().unwrap();
    let _samples=sample_books(&home);
    let folder=home.join("books");
    let manifest=home.join("test.json");
    let mut app=App::launch(&home,&["--window-check","--folder",folder.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    app.operation("");
    let listing=app.operation("root");
    app.operation("pdf");
    for (op,main,viewer) in [("fault-main",true,false),("fault-main-retry",false,false),
        ("fault-viewer",false,true),("fault-viewer-retry",false,false)]{
        let state=app.operation(op);
        assert_eq!(state["work"]["recovery"],json!([main,[viewer,0]]),"{op}");
        assert_eq!(state["route"],listing["route"]);
        assert_eq!(state["count"],listing["count"]);
    }
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn appearance_controls_navigate_switch_patterns_and_reopen_in_the_same_profile() {
    let tmp = tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let _samples = sample_books(&home);
    let folder = home.join("books");
    let manifest = home.join("test.json");
    let launch = || App::launch(&home, &["--window-check", "--folder", folder.to_str().unwrap(),
        "--reader-check", manifest.to_str().unwrap()]);
    let mut app = launch();
    app.operation("");
    let mut run = |op: &str| app.operation(&format!("appearance-{op}"))["appearance"].clone();
    let open = run("open");
    assert_eq!(open["focus"], "Accent");
    assert_eq!(open["previews"], 35);
    for (op, accent) in [("key-home", "snow"), ("key-left", "flamingo"), ("key-down", "teal"),
        ("key-end", "flamingo"), ("burst", "violet")] {
        let chosen = run(op);
        assert_eq!(chosen["settings"]["app_accent"], accent);
        assert_eq!(chosen["open"], true);
    }
    run("classic");
    run("world");
    assert_eq!(run("motif")["settings"]["app_background"], "kr-dancheong");
    assert_eq!(run("key-up")["settings"]["app_background"], "fr-jouy");
    assert_eq!(run("drag")["settings"]["app_pattern_scale"], 185);
    run("density");
    assert_eq!(run("key-home")["painted"], false);
    assert_eq!(run("reset-pattern")["painted"], true);
    assert_eq!(run("midnight")["dark"], true);
    let result = run("outside");
    assert_eq!(result["open"], false);
    for format in ["pdf", "epub"] {
        let dark = app.operation(format);
        assert_eq!(dark["chrome"]["dark"], true);
        assert_eq!(dark["chrome"]["accent"], result["accent"]);
        app.operation("appearance-toggle");
        let light = app.operation("first");
        assert_eq!(light["chrome"]["dark"], false);
        assert_eq!(light["chrome"]["paper"], dark["chrome"]["paper"]);
        assert_eq!(light["textStyle"], dark["textStyle"]);
        assert_eq!(light["fonts"]["bundled"], dark["fonts"]["bundled"]);
        for (op, id, smooth, duration) in [
            ("english", 1, "Smooth", "20s per screen"),
            ("japanese", 2, "滑らかな移動", "1画面20秒"),
            ("korean", 0, "부드러운 이동", "화면당 20초"),
        ] {
            app.operation(&format!("appearance-{op}"));
            let localized = app.operation("first");
            assert_eq!(localized["chrome"]["language"], id);
            assert_eq!(localized["chrome"]["scrollOptions"], json!([smooth, duration]));
            assert_eq!(localized["textStyle"], light["textStyle"]);
            assert_eq!(localized["chrome"]["paper"], light["chrome"]["paper"]);
        }
        app.operation("appearance-toggle");
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    let mut reopened = launch();
    reopened.operation("");
    let restored = reopened.operation("appearance-open");
    assert_eq!(restored["appearance"]["settings"], result["settings"]);
    assert_eq!(restored["appearance"]["painted"], true);
    assert_eq!(reopened.operation("appearance-reset")["appearance"]["settings"], open["settings"]);
    assert_eq!(reopened.operation("appearance-key-escape")["appearance"]["open"], false);
    writeln!(reopened.0.stdin.as_mut().unwrap(), "quit").unwrap();
    reopened.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn result_dialog_copies_every_entry_and_rechecks_output_before_switching(){
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    let mut run=|op:&str|app.operation(&format!("organize-work-result-{op}"))["work"]["log"].clone();
    let first=run("large");
    assert_eq!(first["counts"],json!([12000,1,1]));
    assert_eq!(first["focus"],"Close");
    assert_eq!(run("end")["bottom"],true);
    assert_eq!(run("last")["rows"],1);
    assert_eq!(run("copy")["copies"],json!([12008]));
    assert_eq!(run("plain")["lines"],2);
    assert_eq!(run("reason")["lines"],3);
    assert_eq!(run("none")["rows"],0);
    assert_eq!(run("empty")["lines"],12008);
    assert_eq!(run("end")["bottom"],true);
    assert_eq!(app.operation("organize-key-escape")["work"]["menu"],"None");
    assert_eq!(app.operation("organize-work-result-gone")["work"]["log"]["next"],1);
    assert_eq!(app.operation("organize-work-result-next")["work"]["log"]["error"],true);
    assert_eq!(app.operation("organize-key-escape")["work"]["menu"],"None");
    assert!(app.operation("organize-work-result-cancel")["work"]["log"]["next"].is_null());
    assert_eq!(app.operation("organize-enter")["work"]["menu"],"None");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn work_lock_follows_real_phases_restores_focus_and_waits_for_the_worker(){
    let tmp=tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home=tmp.path().canonicalize().unwrap();
    let _samples=sample_books(&home);
    let folder=home.join("books");
    let manifest=home.join("test.json");
    let mut app=App::launch(&home,&["--window-check","--folder",folder.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    app.operation("");
    app.operation("root");
    let mut run=|op:&str|{
        let response=app.operation(&format!("closing-{op}"));
        assert_eq!(response["work"]["menu"],"None","{op}");
        response["work"]["job"].clone()
    };
    run("lock-full");
    run("lock-focus");
    run("start");
    let index=run("lock-index");
    assert_eq!(index["mode"],"Index");
    assert!(index["fraction"].is_null());
    for key in ["f1","f2","f3","lock-blocked"]{
        assert_eq!(run(key)["cancelled"],false);
    }
    let pending=run("lock-metadata");
    assert_eq!(pending["mode"],"Metadata");
    assert_eq!(pending["count"],0);
    assert!(pending["fraction"].as_f64().is_some_and(|n|(n-0.15).abs()<0.001));
    run("lock-card");
    let complete=|check:&dyn Fn(&serde_json::Value)->bool,run:&mut dyn FnMut(&str)->serde_json::Value|{
        let started=std::time::Instant::now();
        loop{
            let state=run("lock-wait");
            if check(&state){break;}
            assert!(started.elapsed().as_secs()<10,"{state}");
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    };
    complete(&|j|j["images"]==5 && j["count"]==5 && j["frames"].as_u64().is_some_and(|f|f>1),&mut run);
    run("lock-broken");
    assert_eq!(run("tab")["focused"],true);
    for key in ["space","escape","enter"]{
        assert_eq!(run(key)["cancelled"],true);
    }
    assert!(run("release").is_null());
    run("lock-restored");
    run("commit");
    assert_eq!(run("enter")["finishing"],true);
    assert_eq!(run("escape")["cancelled"],false);
    run("release");
    run("start");
    run("lock-card");
    complete(&|j|j["images"]==8 && j["mode"]=="Files",&mut run);
    run("release");
    run("lock-reduced");
    run("start");
    run("lock-metadata");
    run("lock-card");
    complete(&|j|j["frames"]==1 && j["count"]==0 && j["reduced"]==true,&mut run);
    run("lock-empty");
    run("release");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn exit_confirmation_stays_open_on_cancel_reentry_and_timeout_then_drains_before_closing(){
    let tmp=tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home=tmp.path().canonicalize().unwrap();
    let _samples=sample_books(&home);
    let folder=home.join("books");
    let manifest=home.join("test.json");
    let mut app=App::launch(&home,&["--window-check","--folder",folder.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    app.operation("");
    app.operation("pdf");
    let mut check=|op:&str,stage:&str|{
        let response=app.operation(&format!("closing-{op}"));
        let p=&response["work"]["closing"];
        assert_eq!(p["stage"],stage,"{op} {p}");
        assert_eq!(p["reader"],true);
        assert_eq!(p["busy"],op!="release");
        p.clone()
    };
    check("start","idle");
    #[cfg(any(target_os="macos",windows))]
    {
        assert_eq!(check("tray","no")["cancelled"],false);
        check("escape","idle");
    }
    let ticket=check("cmd-w","no")["ticket"].clone();
    assert_eq!(check("duplicate","no")["ticket"],ticket);
    assert_eq!(check("enter","idle")["cancelled"],false);
    check("menu","no");
    check("tab","yes");
    assert_eq!(check("escape","idle")["cancelled"],false);
    check("duplicate","no");
    check("left","yes");
    check("enter","waiting");
    assert_eq!(check("duplicate","waiting")["cancelled"],true);
    assert_eq!(check("expire","idle")["cancelled"],true);
    check("release","idle");
    check("commit","idle");
    check("voice","idle");
    check("reader","no");
    check("tab","yes");
    check("enter","waiting");
    assert_eq!(check("duplicate","waiting")["cancelled"],false);
    writeln!(app.0.stdin.as_mut().unwrap(),"closing-exit").unwrap();
    app.finished();
    assert!(home.join("app/Reader.sqlite").is_file());
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn native_browser_navigation_pairs_events_without_skipping_clicks_or_entering_a_modal(){
    let tmp=tempfile::tempdir().unwrap();
    let launch=sample_books(tmp.path());
    let mut app=launch();
    app.operation("");
    let root=app.operation("root")["route"].clone();
    let all=app.operation("all")["route"].clone();
    assert_ne!(root,all);
    for op in ["capture","modal","locked"] {
        assert_eq!(app.operation(&format!("navigation-{op}"))["route"],all);
    }
    assert_eq!(app.operation("navigation-native-pair")["route"],root);
    assert_eq!(app.operation("navigation-held")["route"],root);
    assert_eq!(app.operation("navigation-browser")["route"],all);
    assert_eq!(app.operation("navigation-back")["route"],root);
    assert_eq!(app.operation("navigation-forward")["route"],all);
    assert_eq!(app.operation("navigation-double")["route"],"Dashboard");
    assert_eq!(app.operation("navigation-alt")["route"],root);
    #[cfg(target_os="macos")]
    assert_eq!(app.operation("navigation-bracket")["route"],"Dashboard");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn restored_window_content_sizes_remain_constant_for_shelf_and_document(){
    let tmp=tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home=tmp.path().canonicalize().unwrap();
    let _samples=sample_books(&home);
    let folder=home.join("books");
    let manifest=home.join("test.json");
    for round in 0..3 {
        let mut app=App::launch(&home,&["--window-check","--folder",folder.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
        let main=app.operation("");
        if round==0 {
            app.operation("resize-main");
            assert_eq!(app.operation("home")["viewport"],json!([862.,598.]));
        }else{
            assert_eq!(main["viewport"],json!([862.,598.]));
        }
        let viewer=app.operation("pdf");
        if round==0 {
            app.operation("resize-reader");
            assert_eq!(app.operation("first")["viewport"],json!([831.,545.]));
        }else{
            assert_eq!(viewer["viewport"],json!([831.,545.]));
        }
        app.operation("close");
        writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
        app.finished();
        let saved:Value=serde_json::from_slice(&fs::read(home.join("app/workspace.json")).unwrap()).unwrap();
        assert_eq!(saved["windows"][0]["normal"]["width"],862);
        assert_eq!(saved["windows"][1]["normal"]["height"],545);
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_drafts_and_portraits_are_saved_only_on_confirmation() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    app.operation("organize-edit");
    app.operation("organize-enter");
    app.operation("organize-check");
    app.operation("organize-author-library");
    app.operation("organize-author-auto");
    app.operation("organize-author-enable");
    app.operation("organize-author-cached");
    app.operation("organize-author-auto");
    app.operation("organize-author-disable");
    app.operation("organize-author-cached");
    app.operation("organize-author-edit");
    app.operation("organize-author-find");
    app.operation("organize-author-use");
    assert_eq!(app.operation("organize-author-cancel")["authors"],json!([1,0,0,0]));
    app.operation("organize-author-profile");
    app.operation("organize-author-edit");
    app.operation("organize-author-find");
    app.operation("organize-author-use");
    app.operation("organize-author-photos");
    app.operation("organize-author-drop");
    app.operation("organize-author-upload");
    assert_eq!(app.operation("organize-author-crop")["authors"],json!([1,0,0,0]));
    assert_eq!(app.operation("organize-author-save")["authors"],json!([1,1,1,1]));
    app.operation("organize-author-edit");
    app.operation("organize-author-web");
    app.operation("organize-author-stale");
    app.operation("organize-author-web");
    app.operation("organize-author-replace");
    app.operation("organize-author-cancel");
    app.operation("organize-author-replace");
    app.operation("organize-author-keep");
    assert_eq!(app.operation("organize-author-save")["authors"],json!([1,1,1,1]));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    let mut app = launch();
    app.operation("");
    assert_eq!(app.operation("organize-check")["count"], 1);
    app.operation("organize-author-cached");
    assert_eq!(app.operation("organize-author-reload")["authors"],json!([1,1,1,1]));
    app.operation("organize-author-kept");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn native_collections_persist_across_restarts() {
    let home = tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let books=home.path().canonicalize().unwrap().join("books");
    let pdf=books.join("coast.pdf");
    let epub=books.join("walk.epub");
    let mut app = launch();
    assert_eq!(app.operation("")["stats"][2], 0);
    app.operation("organize-choose");
    app.operation("organize-new");
    assert_eq!(app.operation("organize-enter")["stats"][2], 1);
    assert_eq!(app.operation("organize-wishes")["stats"][3], 2);
    let collection = app.operation("organize-open");
    assert_eq!(collection["count"], 2);
    assert_eq!(collection["covers"], 2);
    app.operation("organize-rename");
    app.operation("organize-enter");
    app.operation("organize-edit");
    app.operation("organize-tab");
    app.operation("organize-author");
    app.operation("organize-backtab");
    app.operation("organize-enter");
    assert_eq!(app.operation("organize-check")["count"], 1);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    let mut app = launch();
    assert_eq!(app.operation("")["stats"][2], 1);
    assert_eq!(app.operation("organize-check")["count"], 1);
    app.operation("organize-reset");
    app.operation("organize-enter");
    app.operation("organize-restored");
    assert_eq!(app.operation("organize-wishes-remove")["count"], 1);
    assert_eq!(app.operation("organize-open")["count"], 2);
    assert_eq!(app.operation("organize-toggle")["count"], 1);
    app.operation("organize-confirm");
    assert_eq!(app.operation("organize-delete")["stats"][2], 0);
    assert_eq!(app.operation("all")["count"], 2);
    let unplugged = home.path().join("unplugged");
    fs::rename(&books, &unplugged).unwrap();
    let offline = app.operation("organize-rescan");
    assert_eq!(offline["offline"], 1);
    assert_eq!(offline["stats"][0], 0);
    fs::rename(&unplugged, &books).unwrap();
    let online = app.operation("organize-rescan");
    assert_eq!(online["offline"], 0);
    assert_eq!(online["stats"][0], 2);
    assert_eq!(online["stats"][3], 1);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert_eq!(fs::read(pdf).unwrap(), include_bytes!("../examples/books/01 Coast.pdf"));
    assert_eq!(fs::read(epub).unwrap(), include_bytes!("../examples/books/02 바다를 걷는 시간.epub"));
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn work_tabs_accept_each_path_once_and_keep_selection_and_edits() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    let books=home.path().join("books");
    let archive=books.join("00 Coast.cbz");
    comic(&archive);
    let before=fs::read(&archive).unwrap();
    let mut app=launch();
    app.operation("");
    app.operation("organize-work-menu");
    app.operation("organize-work-query");
    assert_eq!(app.operation("organize-enter")["work"]["tab"],"metadata");
    app.operation("organize-work-shelf");
    app.operation("organize-work-books");
    assert_eq!(app.operation("organize-key-rename")["rename"][0],2);
    assert_eq!(app.operation("organize-files-batch")["rename"],json!([2,2,0]));
    for _ in 0..2 {assert_eq!(app.operation("organize-files-regex")["rename"],json!([2,2,0]));}
    assert_eq!(app.operation("organize-files-invalid")["rename"],json!([2,0,1]));
    app.operation("organize-key-escape");
    app.operation("organize-work-guard");
    assert_eq!(app.operation("organize-key-f3")["work"]["menu"],"MetadataScope");
    assert_eq!(app.operation("organize-work-just")["work"]["queues"][2],json!([2,2,0,0]));
    app.operation("organize-key-space");
    app.operation("organize-work-replace");
    assert_eq!(app.operation("organize-work-cancel")["work"]["queues"][2],json!([2,1,0,0]));
    app.operation("organize-work-one");
    assert_eq!(app.operation("organize-key-f1")["work"]["queues"][0],json!([1,1,0,0]));
    app.operation("organize-work-shelf");
    assert_eq!(app.operation("organize-key-f1")["work"]["queues"][0],json!([1,1,0,1]));
    app.operation("organize-key-escape");
    app.operation("organize-work-shelf");
    let renamed=app.operation("organize-key-f2");
    assert_eq!(renamed["work"]["queues"][1],json!([1,1,0,0]));
    assert_eq!(renamed["work"]["images"],json!([true,true]));
    app.operation("organize-ren-edit");
    app.operation("organize-enter");
    let marked=app.operation("organize-ren-delete");
    assert_eq!(marked["work"]["pages"][1],1);
    assert_eq!(app.operation("organize-key-space")["work"]["pages"][1],0);
    app.operation("organize-key-escape");
    assert_eq!(app.operation("organize-ren-confirm")["work"]["menu"],"ArchiveConfirm");
    app.operation("organize-key-escape");
    app.operation("organize-work-clear");
    assert_eq!(app.operation("organize-work-cancel")["work"]["queues"][1],json!([1,1,0,0]));
    assert_eq!(app.operation("organize-work-exclude")["work"]["queues"][1][0],0);
    app.operation("organize-work-shelf");
    assert_eq!(app.operation("organize-gesture-hold")["work"]["dragging"],true);
    let cancelled=app.operation("organize-key-escape");
    assert_eq!(cancelled["work"]["dragging"],false);
    assert_eq!(cancelled["work"]["selected"],1);
    let delivered=app.operation("organize-gesture-drop");
    assert_eq!(delivered["work"]["tab"],"renamer");
    assert_eq!(delivered["work"]["queues"][1],json!([1,1,0,0]));
    app.operation("organize-work-shelf");
    app.operation("organize-work-books");
    app.operation("organize-key-f3");
    let added=app.operation("organize-work-parents");
    assert_eq!(added["work"]["queues"][2],json!([3,2,0,0]));
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
    assert_eq!(fs::read(archive).unwrap(),before);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn marquee_includes_unmounted_rows_and_does_not_send_files() {
    let home=tempfile::tempdir().unwrap();
    let launch=sample_books(home.path());
    for i in 0..82 {
        fs::write(home.path().join(format!("books/{i:03}.txt")),"별과 파도").unwrap();
    }
    let mut app=launch();
    app.operation("");
    app.operation("organize-work-table");
    let started=app.operation("organize-gesture-area");
    assert_eq!(started["work"]["dragging"],true);
    thread::sleep(Duration::from_millis(1100));
    let released=app.operation("organize-gesture-release");
    let count=released["work"]["selected"].as_u64().unwrap();
    assert!(count>started["work"]["visible"].as_u64().unwrap()+4);
    assert_eq!(released["work"]["dragging"],false);
    let added=app.operation("organize-gesture-add");
    assert_eq!(added["work"]["selected"],count);
    assert_eq!(added["work"]["tab"],"folder");
    assert_eq!(added["work"]["queues"],json!([[0,0,0,0],[0,0,0,0],[0,0,0,0]]));
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn pdf_auto_pairs_respect_rotation_and_the_preceding_page() {
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("rotated.pdf");
    let epub=books.join("walk.epub");
    let mut sample=lopdf::Document::load_mem(include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    let pages=sample.get_pages();
    assert!(pages.len()>=3);
    for (n,id) in pages {
        let page=sample.get_object_mut(id).unwrap().as_dict_mut().unwrap();
        for field in ["MediaBox","CropBox"] {
            let rect:Vec<lopdf::Object>=vec![0.into(),0.into(),400.into(),680.into()];
            page.set(field,rect);
        }
        page.set("Rotate",if n==2 {90}else{0});
    }
    sample.save(&pdf).unwrap();
    fs::write(&epub,include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest=home.path().join("auto.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub}).to_string()).unwrap();
    let mut app=App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    app.operation("");
    app.operation("pdf");
    assert_eq!(app.operation("auto-mode")["comic"]["sheets"],json!([0]));
    assert_eq!(app.operation("next")["comic"]["sheets"],json!([1]));
    assert_eq!(app.operation("next")["saved"],2);
    assert_eq!(app.operation("previous")["saved"],1);
    assert_eq!(app.operation("previous")["saved"],0);
    assert_eq!(app.operation("spread")["comic"]["sheets"],json!([0,1]));
    #[cfg(feature="visual-checks")]
    {
        assert!(app.operation("find")["results"].as_u64().unwrap()>=7);
        let found=app.operation("hit-rotated");
        assert_eq!(found["hitPage"],1);
        assert_eq!(found["visibleHighlight"],true);
        assert_eq!(app.operation("pdf-select-hit")["selection"],true);
        let marked=app.operation("mark-underline");
        assert_eq!(marked["highlights"],1);
        assert_eq!(marked["visibleHighlight"],true);
        app.operation("close");
        let again=app.operation("pdf");
        assert_eq!(again["highlights"],1);
        assert_eq!(again["visibleHighlight"],true);
    }
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn webtoon_keeps_the_visible_rows_sharp_through_zoom_jump_and_reopen() {
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let comic=books.join("tall.cbz");
    let pdf=books.join("coast.pdf");
    let epub=books.join("walk.epub");
    let mut writer=zip::ZipWriter::new(File::create(&comic).unwrap());
    let mut image=Cursor::new(Vec::new());
    image::RgbaImage::from_fn(384,20_001,|x,y|image::Rgba([x as u8,(y/2048*21) as u8,128,255]))
        .write_to(&mut image,image::ImageFormat::Png).unwrap();
    writer.start_file("1.png",zip::write::SimpleFileOptions::default()).unwrap();
    writer.write_all(image.get_ref()).unwrap();
    writer.finish().unwrap();
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest=home.path().join("tiles.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"samples":{"sample-tall":comic}}).to_string()).unwrap();
    let mut app=App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    app.operation("");
    app.operation("sample-tall");
    app.operation("auto-mode");
    let start=app.operation("status");
    assert_eq!(start["comic"]["bands"][0],0);
    let middle=app.operation("scroll-thumb");
    let bands=middle["comic"]["bands"].as_array().unwrap();
    assert!((1..=8).contains(&bands.len()));
    assert!(bands[0].as_u64().unwrap()>0);
    assert_eq!(middle["page"]["broken"],0);
    assert_eq!(app.operation("bookmark")["marks"],1);
    let enlarged=app.operation("zoom-pointer");
    assert!(enlarged["scrollY"].as_f64().unwrap()>middle["scrollY"].as_f64().unwrap());
    let bottom=app.operation("scroll-end");
    assert_eq!(bottom["comic"]["bands"].as_array().unwrap().last(),Some(&json!(9*2048)));
    assert_eq!(bottom["page"]["broken"],0);
    let previous=app.operation("first-bookmark");
    let ratio=|v:&Value|v["scrollY"].as_f64().unwrap()/v["scrollMax"].as_f64().unwrap();
    assert!((ratio(&previous)-ratio(&middle)).abs()<0.025);
    app.operation("close");
    let resumed=app.operation("sample-tall");
    assert_eq!(resumed["comic"]["webtoon"],true);
    assert!((ratio(&resumed)-ratio(&previous)).abs()<0.025);
    assert_eq!(resumed["page"]["broken"],0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn reader_typefaces_keep_the_bookmark_and_format_preferences() {
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("coast.pdf");
    let epub=books.join("fonts.epub");
    let text=books.join("text.txt");
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../examples/typography/방파제의 작은 기록.epub")).unwrap();
    fs::write(&text,format!("첫번째구절 첫번째구절\n{}마지막구절","아침 바다 풍경을 따라 걷는 길.\n".repeat(240))).unwrap();
    let manifest=home.path().join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"samples":{"sample-txt":text}}).to_string()).unwrap();
    let mut app=App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    app.operation("");
    let opened=app.operation("epub");
    assert!(opened["fonts"]["book"].as_u64().unwrap()>0);
    app.operation("optimized");
    app.operation("next");
    assert_eq!(app.operation("bookmark")["visibleBookmark"],true);
    app.operation("settings");
    let groups=app.operation("fonts");
    assert_eq!(groups["fonts"]["open"],true);
    assert!(groups["fonts"]["system"].as_u64().unwrap()>0);
    assert_eq!(app.operation("font-nanum")["fonts"]["bundled"],1);
    assert_eq!(app.operation("first-bookmark")["visibleBookmark"],true);
    app.operation("fonts");
    assert_eq!(app.operation("font-system")["fonts"]["open"],false);
    app.operation("fonts");
    for op in ["text-scale","text-leading","text-gap","text-spacing","text-right","text-char","text-header","text-footer"] {
        assert_eq!(app.operation(op)["page"]["broken"],0);
    }
    assert_eq!(app.operation("text-vertical")["vertical"],true);
    app.operation("fonts");
    let chosen=app.operation("font-jua");
    assert_eq!(chosen["textStyle"],json!([125,162,12,2,2,true,false,false]));
    assert_eq!(chosen["fonts"]["bundled"],3);
    assert_eq!(chosen["page"]["broken"],0);
    app.operation("close");
    let again=app.operation("epub");
    assert_eq!(again["fonts"]["bundled"],3);
    assert_eq!(again["textStyle"],chosen["textStyle"]);
    assert_eq!(again["vertical"],true);
    assert_eq!(again["saved"],chosen["saved"]);
    assert_eq!(again["marks"],1);
    app.operation("original");
    assert_eq!(app.operation("first-bookmark")["visibleBookmark"],true);
    app.operation("close");
    assert_eq!(app.operation("sample-txt")["fonts"]["bundled"],0);
    app.operation("settings");
    app.operation("fonts");
    assert_eq!(app.operation("font-nanum")["fonts"]["bundled"],1);
    app.operation("close");
    assert_eq!(app.operation("sample-txt")["fonts"]["bundled"],1);
    assert_eq!(app.operation("text-vertical")["vertical"],true);
    assert_eq!(app.operation("text-selection")["selection"],true);
    app.operation("mark-underline");
    assert_eq!(app.operation("text-horizontal")["vertical"],false);
    let reset=app.operation("reader-reset");
    assert_eq!(reset["fonts"]["bundled"],0);
    assert_eq!(reset["textStyle"],json!([100,140,28,0,0,false,true,true]));
    let start=app.operation("first");
    assert_eq!(app.operation("help")["help"],0);
    for tab in 1..5 {
        let guide=app.operation("help-next");
        assert_eq!(guide["help"],tab);
        assert_eq!(guide["saved"],start["saved"]);
    }
    assert_eq!(app.operation("help-page")["saved"],start["saved"]);
    assert_eq!(app.operation("help-back")["help"],3);
    assert_eq!(app.operation("help-close")["help"],Value::Null);
    assert_eq!(app.operation("find-first")["results"],2);
    let second=app.operation("hit-last");
    assert_eq!((second["hitPage"].as_u64(),second["hit"].as_u64()),(Some(0),Some(1)));
    assert_eq!(second["panel"],true);
    assert_eq!(app.operation("find-no")["results"],0);
    assert_eq!(app.operation("find")["results"],200);
    assert_eq!(app.operation("find-while-layout")["results"],1);
    let end=app.operation("hit-first");
    assert_eq!(end["hitPage"].as_u64().unwrap()+1,end["pages"].as_u64().unwrap());
    assert_eq!(end["saved"],end["hitPage"]);
    assert_eq!(app.operation("text-spacing")["results"],1);
    let scroll=app.operation("scroll");
    assert_eq!(scroll["results"],1);
    let first=app.operation("find-first");
    assert_eq!(first["results"],2);
    assert_eq!(app.operation("hit-first")["saved"],0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_tracks_shortcuts_sleep_bookmarks_and_resume_without_device() {
    fn wav(path:&Path,total:u32) {
        let size=total*16000;
        let mut file=File::create(path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(size+36).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0").unwrap();
        file.write_all(&8000u32.to_le_bytes()).unwrap();
        file.write_all(&16000u32.to_le_bytes()).unwrap();
        file.write_all(b"\x02\0\x10\0data").unwrap();
        file.write_all(&size.to_le_bytes()).unwrap();
        file.write_all(&vec![0u8;size as usize]).unwrap();
    }
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("coast.pdf");
    let epub=books.join("walk.epub");
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let audio=books.join("오디오 1.wav");
    wav(&audio,90);
    wav(&books.join("오디오 2.wav"),12);
    wav(&books.join("오디오 11.wav"),30);
    let manifest=home.path().join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"samples":{"sample-wav":audio}}).to_string()).unwrap();
    let launch=||App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    let mut app=launch();
    assert_eq!(app.operation("")["stage"],"dashboard");
    let opened=app.operation("sample-wav");
    assert_eq!(opened["duration"],90.);
    assert_eq!(opened["back"],15);
    assert_eq!(opened["forward"],30);
    let info=app.operation("audio-info");
    assert_eq!(info["tracks"],3);
    assert_eq!(info["codec"],true);
    assert_eq!(info["info"],true);
    assert_eq!(app.operation("audio-key-escape")["sheet"],false);
    assert_eq!(app.operation("audio-key-[")["index"],0);
    assert_eq!(app.operation("audio-settings")["sheet"],true);
    assert_eq!(app.operation("audio-key-right")["position"],0.);
    assert_eq!(app.operation("audio-skip-back-5")["back"],5);
    assert_eq!(app.operation("audio-skip-ahead-60")["forward"],60);
    assert_eq!(app.operation("audio-rate-2")["rate"],1.25);
    assert_eq!(app.operation("audio-continuous")["continuous"],false);
    assert_eq!(app.operation("audio-continuous")["continuous"],true);
    assert!(app.operation("audio-timer-5")["seconds"].as_u64().is_some_and(|n|(298..=300).contains(&n)));
    assert_eq!(app.operation("audio-off")["seconds"],Value::Null);
    app.operation("audio-key-escape");
    assert_eq!(app.operation("audio-key-right")["position"],60.);
    assert_eq!(app.operation("audio-key-left")["position"],55.);
    assert_eq!(app.operation("audio-key-m")["muted"],true);
    assert_eq!(app.operation("audio-key-down")["volume"],95);
    assert_eq!(app.operation("audio-key-m")["muted"],false);
    for (time,count) in [(10000,1),(10500,1),(11000,2),(3000,3)] {
        app.operation(&format!("audio-ms-{time}"));
        assert_eq!(app.operation("audio-key-b")["marks"],count);
    }
    let marks=app.operation("audio-marks");
    assert_eq!(marks["bookmarks"],json!([3.,10.,11.]));
    assert_eq!(app.operation("audio-remove-1")["marks"],2);
    assert_eq!(app.operation("audio-jump-1")["position"],11.);
    app.operation("audio-key-escape");
    assert_eq!(app.operation("audio-key-space")["paused"],false);
    let moved=app.operation("audio-advance-2");
    assert!(moved["position"].as_f64().is_some_and(|n|(13.3..=13.6).contains(&n)),"{moved}");
    let next=app.operation("audio-key-]");
    assert_eq!(next["paused"],true);
    assert_eq!(next["duration"],12.);
    assert_eq!(next["marks"],0);
    assert_eq!(next["forward"],60);
    assert_eq!(app.operation("audio-status")["index"],1);
    app.operation("audio-end");
    app.operation("audio-key-space");
    let end=app.operation("audio-advance-20");
    assert_eq!(end["paused"],true);
    assert_eq!(end["end"],false);
    assert_eq!(app.operation("audio-status")["index"],1);
    app.operation("audio-key-space");
    let continued=app.operation("audio-advance-20");
    assert_eq!(continued["paused"],false);
    assert_eq!(continued["duration"],30.);
    assert_eq!(app.operation("audio-status")["index"],2);
    let last=app.operation("audio-advance-35");
    assert_eq!(last["paused"],true);
    assert_eq!(app.operation("audio-list")["index"],2);
    let resume=app.operation("audio-track-0");
    assert_eq!(resume["position"],moved["position"]);
    assert_eq!(resume["marks"],2);
    assert_eq!(resume["paused"],true);
    assert_eq!(app.operation("audio-mini")["stage"],"audio-mini");
    assert_eq!(app.operation("audio-close")["stage"],"audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
    let mut again=launch();
    again.operation("");
    let reopened=again.operation("sample-wav");
    assert_eq!(reopened["rate"],1.25);
    assert_eq!(reopened["back"],5);
    assert_eq!(reopened["forward"],60);
    assert_eq!(reopened["volume"],95);
    assert_eq!(reopened["marks"],2);
    assert_eq!(reopened["position"],moved["position"]);
    assert_eq!(again.operation("audio-status")["bookmarks"],json!([3.,11.]));
    again.operation("audio-close");
    writeln!(again.0.stdin.as_mut().unwrap(),"quit").unwrap();
    again.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn audiobook_extended_formats_list_seek_and_resume_without_device() {
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("coast.pdf");
    let epub=books.join("walk.epub");
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let mut files=vec![books.join("전화.amr"),books.join("음성.AMR")];
    let mut nb=amr_nb::Encoder::default();
    let mut wb=amr_wb::Encoder::default();
    let narrow=(0..200).map(|_|nb.encode(amr_nb::Mode::from_index(4).unwrap(),&[1;160])).collect::<Vec<_>>();
    let wide=(0..200).map(|_|wb.encode(amr_wb::Mode::from_index(6).unwrap(),&[2;320])).collect::<Vec<_>>();
    fs::write(&files[0],amr_nb::rfc4867::write_storage(&narrow).unwrap()).unwrap();
    fs::write(&files[1],amr_wb::rfc4867::write_storage(&wide).unwrap()).unwrap();
    if let Some(dir)=std::env::var_os("BM_AUDIO_FIXTURES") {
        for name in ["book.aac","book.3gp","book.caf","book.webm","book.opus","mono.ogg","book.oga","vorbis.webm"] {
            fs::copy(Path::new(&dir).join(name),books.join(name)).unwrap();
            files.push(books.join(name));
        }
    }
    let mut samples=json!({});
    for (i,file) in files.iter().enumerate(){samples[format!("sample-{i}")]=json!(file);}
    let manifest=home.path().join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"samples":samples}).to_string()).unwrap();
    for attempt in 0..2 {
        let mut app=App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
        assert_eq!(app.operation("")["stage"],"dashboard");
        for (i,file) in files.iter().enumerate(){
            let opened=app.operation(&format!("sample-{i}"));
            assert!(opened["duration"].as_f64().is_some_and(|d|(3.85..4.15).contains(&d)),"{file:?} {opened}");
            assert_eq!(opened["paused"],true);
            if attempt==0 {
                let info=app.operation("audio-info");
                assert_eq!(info["tracks"],files.len(),"{file:?} {info}");
                assert_eq!(info["codec"],true,"{file:?} {info}");
                app.operation("audio-key-escape");
                assert_eq!(app.operation("audio-ms-1250")["position"],1.25);
            }else{
                assert_eq!(opened["position"],1.25,"{file:?} {opened}");
            }
            assert_eq!(app.operation("audio-close")["stage"],"audio-close");
        }
        writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
        app.finished();
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session and a local socket"]
fn simultaneous_launch_holds_files_until_ready_and_reuses_the_reader() {
    let home=tempfile::tempdir().unwrap();
    let books=home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("one #1.PDF");
    let epub=books.join("2 바다.epub");
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    fs::write(books.join("three.txt"),"독서 기록\n".repeat(30)).unwrap();
    let manifest=home.path().join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub}).to_string()).unwrap();
    let launch=||App::launch(home.path(),&["--folder",books.to_str().unwrap(),
        "--reader-check",manifest.to_str().unwrap(),"--handoff-check","--open",pdf.to_str().unwrap()]);
    let wait=|app:&App,wanted:&str|{
        loop {
            let line=app.line();
            if let Some(tag)=line.strip_prefix("BM_HANDOFF ") {assert_eq!(tag,wanted);return;}
        }
    };
    let forward=|items:&[&str]|{
        let child=Command::new(env!("CARGO_BIN_EXE_bookmanager-native"))
            .current_dir(&books).args(items).env("BM_NATIVE_PROFILE",home.path().join("app"))
            .env("HOME",home.path()).env("CFFIXED_USER_HOME",home.path()).env("USERPROFILE",home.path())
            .env_remove("BM_LEGACY_DATA").env_remove("BM_LEGACY_ANNOTATIONS")
            .stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
        let (_,rx)=mpsc::channel();
        App(child,rx).finished();
    };
    let mut app=launch();
    wait(&app,"listening");
    forward(&["--open","./2 바다.epub","three.txt"]);
    forward(&["--open","../books/2 바다.epub","one #1.PDF"]);
    writeln!(app.0.stdin.as_mut().unwrap(),"begin").unwrap();
    for event in ["pdf opened","epub opened","text opened"] {wait(&app,event);}
    forward(&["three.txt"]);
    wait(&app,"text reused");
    forward(&[]);
    wait(&app,"focus");
    forward(&["--open","./one #1.PDF"]);
    wait(&app,"pdf opened");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
    let mut again=launch();
    wait(&again,"listening");
    writeln!(again.0.stdin.as_mut().unwrap(),"begin").unwrap();
    wait(&again,"pdf opened");
    writeln!(again.0.stdin.as_mut().unwrap(),"quit").unwrap();
    again.finished();
}

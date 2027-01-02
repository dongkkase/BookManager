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
    for (case,language,reduced,failed) in [("--boot-motion",1,false,false),("--boot-reduced",0,true,false),("--boot-failure",2,true,true)] {
        let mut app=App::launch(home.path(),&["--smoke",case]);
        let software=case=="--boot-reduced" || std::env::var_os("BM_QA_CPU").as_deref()==Some(std::ffi::OsStr::new("1"));
        assert_eq!(app.line(),format!("STARTUP loading 2 1 true true {language} 1.2 {reduced} {software}"));
        let frame_visible = match app.line().as_str() {
            "STARTUP frame-visible true" => true,
            "STARTUP frame-visible false" => false,
            line => panic!("unexpected startup visibility report: {line}"),
        };
        let loaded=app.line();
        let stage=if failed {4}else if reduced || !frame_visible {0}else{3};
        assert_eq!(loaded,format!("STARTUP loaded {stage} 1 {failed} true {language} 1.2 {reduced} {software}"));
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
    comic_pages(path, 12);
}

fn comic_pages(path: &Path, count: u32) {
    let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
    for i in 0..count {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(90, 90 + i * 21, image::Rgba([80, 89, 115, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        writer.start_file(format!("{i}.png"), zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(bytes.get_ref()).unwrap();
    }
    writer.finish().unwrap();
}

fn launch_reader_samples(home: &tempfile::TempDir) -> App {
    launch_reader_samples_with(home, "comic.cbz", 12, |_| {})
}

fn launch_reader_samples_with(home: &tempfile::TempDir, name: &str, count: u32, configure: impl FnOnce(&mut Command)) -> App {
    let books = home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("coast.pdf");
    let epub = books.join("walk.epub");
    let cbz = books.join(name);
    let text = books.join("text.txt");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    fs::write(&text, "아침 바다 풍경을 따라 걷는 길.\n".repeat(800)).unwrap();
    comic_pages(&cbz, count);
    let manifest = home.path().join("test.json");
    fs::write(&manifest, json!({
        "pdf": pdf, "epub": epub, "organize": true, "samples": { "sample-cbz": cbz, "sample-txt": text }
    }).to_string()).unwrap();
    App::launch_configured(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()], configure)
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_initial_loading_centers_the_indicator_and_releases_it_after_the_first_paint() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    for kind in ["epub", "sample-txt", "pdf", "sample-cbz"] {
        let opened = app.operation(kind);
        assert_eq!(opened["error"], false, "{kind}");
        assert!(opened["opening"].is_array(), "{kind}");
        assert!(app.operation("status")["opening"].is_null());
    }
    app.operation("full-motion");
    assert_eq!(app.operation("viewer-opening")["opening"], json!([112., 112., 0., 0.]));
    for reduced in [false, true] {
        if reduced { app.operation("reduce"); }
        let opening = &app.operation("viewer-slow-opening")["opening"];
        let height = opening[1].as_f64().unwrap();
        if reduced { assert!((height - 19.5).abs() < 1., "{opening}"); }
        else { assert_eq!(height, 112.); }
        assert!((opening[2].as_f64().unwrap() - 22.).abs() < 1., "{opening}");
        assert!(opening[3].as_f64().unwrap().abs() < 1., "{opening}");
        assert!(app.operation("status")["opening"].is_null());
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_pdf_selection_positions_the_palette_at_the_caret_in_single_and_spread_views() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    app.operation("pdf");
    app.operation("reduce");
    for (drag, x, y, spread) in [
        ("viewer-drag-text", 387., 144., false),
        ("viewer-drag-again", 599., 181., false),
        ("viewer-drag-text", 157., 144., true),
    ] {
        if spread { app.operation("spread"); }
        let selected = app.operation(drag);
        assert_eq!(selected["selectionLength"], 8);
        let first = app.operation("viewer-focus-mark");
        assert_eq!(first["controlIndex"], 0);
        assert!((first["controlX"].as_f64().unwrap() - x).abs() < 3., "{drag} {spread} {}", first["controlX"]);
        assert!((first["controlY"].as_f64().unwrap() - y).abs() < 2., "{drag} {spread} {}", first["controlY"]);
        app.operation("viewer-key-escape");
    }
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_image_fit_keeps_the_visible_part_of_an_enlarged_spread() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "fit.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x720");
    });
    app.operation("");
    for kind in ["pdf", "sample-cbz"] {
        app.operation(kind);
        app.operation("reduce");
        app.operation("spread");
        app.operation("next");
        app.operation(if kind == "pdf" { "viewer-key-0" } else { "viewer-key-7" });
        app.operation("viewer-key-=");
        app.operation("viewer-key-=");
        let enlarged = app.operation("viewer-key-=");
        let origin = |v: &Value, axis: &str| v["page"]["rect"][axis].as_f64().unwrap();
        let x = origin(&enlarged, "x");
        let y = origin(&enlarged, "y");
        assert!(x < 0. && y < 0., "{kind} at ({x}, {y})");
        let wide = app.operation("viewer-key-7");
        assert_eq!((origin(&wide, "x"), origin(&wide, "y")), (x.round(), y.round()));
        let full = app.operation("viewer-key-9");
        assert!(origin(&full, "x") > 0.);
        assert_eq!(origin(&full, "y"), y.round());
        let previous = app.operation("viewer-key-left");
        assert!(origin(&previous, "y") > 0.);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_scroll_selects_preview_options_and_commit_only_on_selection() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "scroll-menu.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "820x560");
    });
    for stage in ["", "pdf", "first", "scroll", "viewer-focus-scroll-field"] {
        app.operation(stage);
    }
    let wheel = app.operation("viewer-key-tab");
    let x = wheel["controlLeft"].as_f64().unwrap().round() as i32;
    let y = wheel["controlY"].as_f64().unwrap().round() as i32;
    let menu = app.operation("viewer-key-down");
    assert_eq!(menu["scrollCursor"], 0);
    let rect = &menu["scrollMenuBounds"];
    assert_eq!(rect[2], 146.);
    assert_eq!(rect[3], 152.);
    assert!(rect[0].as_f64().unwrap() + 146. <= 820.);
    assert!(rect[1].as_f64().unwrap() + 152. <= 560.);
    assert_eq!(app.operation("viewer-key-down")["scrollCursor"], 1);
    assert_eq!(app.operation("viewer-key-left")["scrollCursor"], 1);
    assert_eq!(app.operation("viewer-key-pagedown")["scrollCursor"], 3);
    let cancelled = app.operation("viewer-key-tab");
    assert_eq!(cancelled["scrollMenu"], false);
    assert_eq!(cancelled["scrollWheel"], 0);
    assert_eq!(cancelled["activeControl"], "scroll-number");
    app.operation("viewer-key-shift-tab");
    assert_eq!(app.operation("viewer-key-2")["scrollWheel"], 3);
    assert_eq!(app.operation("viewer-key-f4")["scrollCursor"], 3);
    assert_eq!(app.operation("viewer-key-0")["scrollCursor"], 1);
    assert_eq!(app.operation("viewer-key-alt-up")["scrollWheel"], 3);
    assert_eq!(app.operation(&format!("viewer-pointer-click-{}-{y}", x - 10))["scrollCursor"], 3);
    app.operation("viewer-key-home");
    let selected = app.operation("viewer-key-enter");
    assert_eq!(selected["scrollWheel"], 0);
    assert_eq!(selected["scrollMenu"], false);
    assert_eq!(selected["activeControl"], "scroll-field");
    assert_eq!(app.operation(&format!("viewer-pointer-press-{}-{y}", x + 10))["scrollMenu"], true);
    app.operation(&format!("viewer-pointer-release-{}-{y}", x + 10));
    assert_eq!(app.operation(&format!("viewer-pointer-click-{}-{y}", x + 10))["scrollMenu"], false);
    app.operation("settings");
    app.operation("viewer-focus-scroll-method");
    for id in ["scroll-method", "scroll-field", "scroll-amount-range", "scroll-number", "scroll-field"] {
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], id);
    }
    let speed = app.operation("viewer-key-down");
    assert_eq!(speed["scrollCursor"], 2);
    assert_eq!(speed["scrollMenuBounds"][2], 275.);
    assert_eq!(speed["scrollMenuBounds"][3], 187.);
    assert_eq!(app.operation("viewer-key-end")["scrollCursor"], 4);
    let next = app.operation("viewer-key-tab");
    assert_eq!(next["activeControl"], "settings-auto");
    assert_eq!(next["scrollSeconds"], 20);
    assert_eq!(next["settings"], true);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_scroll_bar_stops_with_escape_and_keeps_the_book_open() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "scroll.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "820x560");
    });
    app.operation("");
    app.operation("appearance-japanese");
    app.operation("sample-cbz");
    assert_eq!(app.operation("scroll")["scroll"], true);
    assert_eq!(app.operation("scroll-options")["scrollMenu"], true);
    assert_eq!(app.operation("viewer-key-escape")["scrollMenu"], false);
    app.operation("viewer-focus-scroll-field");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "scroll-field");
    let amount = app.operation("viewer-key-tab");
    assert_eq!(amount["activeControl"], "scroll-number");
    assert_eq!(amount["scrollSelected"], true);
    assert_eq!(app.operation("viewer-key-down")["scrollSelected"], false);
    assert_eq!(app.operation("viewer-key-escape")["amountEditing"], true);
    let speed = app.operation("viewer-key-tab");
    assert_eq!(speed["activeControl"], "scroll-field");
    assert_eq!(speed["keyboardAmount"], amount["keyboardAmount"].as_u64().unwrap() - 5);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "toolbar-auto");
    assert_eq!(app.operation("viewer-key-enter")["running"], true);
    assert_eq!(app.operation("viewer-key-escape")["running"], true);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "scroll-tray");
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "toolbar-auto");
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "scroll-field");
    app.operation("position-blur");
    let stopped = app.operation("viewer-key-escape");
    assert_eq!(stopped["running"], false);
    assert_eq!(stopped["scroll"], true);
    let field = app.operation("viewer-focus-toolbar-amount");
    let x = field["controlX"].as_f64().unwrap().round() as i32 + 13;
    let y = field["controlY"].as_f64().unwrap().round() as i32;
    app.operation(&format!("viewer-pointer-move-{x}-{}", y + 4));
    let pressed = app.operation(&format!("viewer-pointer-press-{x}-{}", y + 4));
    assert_eq!(pressed["scrollStepping"], false);
    thread::sleep(Duration::from_millis(850));
    let released = app.operation(&format!("viewer-pointer-release-{x}-{}", y + 4));
    assert!(released["scrollStepping"].is_null());
    let draft = released["scrollDraft"].as_u64().unwrap();
    assert!(draft + 5 < released["keyboardAmount"].as_u64().unwrap());
    let clicked = app.operation(&format!("viewer-pointer-click-{x}-{}", y - 4));
    assert_eq!(clicked["scrollDraft"], draft + 5);
    assert_eq!(app.operation("viewer-key-tab")["keyboardAmount"], draft + 5);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_scroll_keeps_the_controls_and_motion_when_toggling_the_toolbar() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    for book in ["sample-cbz", "pdf", "sample-txt", "epub"] {
        app.operation(book);
        app.operation("first");
        app.operation("scroll");
        app.operation("instant");
        let before = app.operation("scroll-key")["scrollY"].as_f64().unwrap();
        assert!(before > 0., "{book}");
        let hidden = app.operation("viewer-key-tab");
        assert_eq!(hidden["toolbar"], false, "{book}");
        if matches!(book, "sample-cbz" | "pdf") {
            assert!((hidden["scrollY"].as_f64().unwrap() - before).abs() < 1., "{book}");
        }
        assert_eq!(app.operation("viewer-focus-toolbar-auto")["activeControl"], "toolbar-auto", "{book}");
        assert_eq!(app.operation("viewer-key-space")["running"], true, "{book}");
        app.operation("position-blur");
        let showing = app.operation("viewer-key-tab");
        assert_eq!(showing["toolbar"], true, "{book}");
        assert_eq!(showing["running"], true, "{book}");
        let hidden_tray = app.operation("toggle-tray");
        assert_eq!(hidden_tray["running"], true, "{book}");
        assert!(hidden_tray["comic"]["tray"].as_array().unwrap().is_empty(), "{book}");
        thread::sleep(Duration::from_millis(180));
        let shown_tray = app.operation("toggle-tray");
        assert_eq!(shown_tray["running"], true, "{book}");
        assert!(shown_tray["scrollY"].as_f64().unwrap() > hidden_tray["scrollY"].as_f64().unwrap(), "{book}");
        assert_eq!(shown_tray["scrollMax"], showing["scrollMax"], "{book}");
        let settings = app.operation("settings");
        assert_eq!(settings["settings"], true);
        assert_eq!(settings["running"], true);
        let closed = app.operation("viewer-key-escape");
        assert_eq!(closed["settings"], false);
        assert_eq!(closed["running"], true);
        assert_eq!(app.operation("viewer-key-escape")["running"], false);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_fit_keys_keep_page_gutters_and_respect_modifier_keys() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    app.operation("sample-cbz");
    assert_eq!(app.operation("viewer-key-ctrl-2")["prefs"]["mode"], "Single");
    assert_eq!(app.operation("viewer-key-alt-s")["panel"], false);
    let original = app.operation("viewer-key-0");
    assert_eq!(original["page"]["rect"]["w"], 90.);
    assert_eq!(original["page"]["rect"]["y"], 12.);
    let capped = app.operation("viewer-key-7");
    assert_eq!(capped["page"]["rect"]["w"], 900.);
    let full = app.operation("viewer-key-9");
    assert_eq!(full["page"]["rect"]["y"], 12.);
    assert_eq!(full["page"]["numberVisible"], false);
    assert_eq!(app.operation("viewer-key-2")["prefs"]["mode"], "Spread");
    app.operation("next");
    let pair = app.operation("viewer-key-7");
    let width = pair["page"]["area"]["w"].as_f64().unwrap();
    assert_eq!(pair["page"]["rect"]["w"], (width - 24.) * 0.5);
    app.operation("close");

    app.operation("pdf");
    let wide = app.operation("viewer-key-7");
    let width = wide["page"]["area"]["w"].as_f64().unwrap();
    assert_eq!(wide["page"]["rect"]["w"], width - 64.);
    assert!(wide["page"]["rect"]["y"].as_f64().unwrap() < 0.);
    let actual = app.operation("viewer-key-0");
    assert_eq!(actual["page"]["rect"]["w"], 540.);
    assert_eq!(actual["page"]["rect"]["h"], 756.);
    let height = app.operation("viewer-key-8");
    assert_eq!(height["page"]["rect"]["y"], 29.);
    assert_eq!(height["page"]["numberVisible"], true);
    app.operation("spread");
    assert_eq!(app.operation("viewer-key-7")["page"]["rect"]["w"], (width - 24.) * 0.5);
    app.operation("scroll");
    let strip = app.operation("viewer-key-7");
    assert_eq!(strip["page"]["rect"]["w"], width - 10. - 64.);
    assert_eq!(strip["page"]["rect"]["y"], 18.);
    assert_eq!(strip["page"]["numberVisible"], false);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn reader_turns_scroll_bookmarks_and_reopen() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    assert_eq!(app.operation("")["stage"], "dashboard");
    for command in ["pdf", "epub", "sample-cbz", "sample-txt"] {
        let opened = app.operation(command);
        assert!(opened["pages"].as_u64().unwrap() > 2);
        assert_eq!(opened["page"]["broken"], 0);
        assert_eq!(opened["prefs"]["mode"], "Single");
        assert_eq!(opened["prefs"]["fit"], matches!(command, "pdf" | "sample-cbz"));
        let image = matches!(command, "pdf" | "sample-cbz");
        let light = app.operation("immersive");
        assert_eq!(light["ambient"]["enabled"], true);
        assert_eq!(light["ambient"]["glows"], usize::from(image));
        assert_eq!(light["page"]["numberVisible"], command == "pdf");
        if image {
            let rect = &light["page"]["rect"];
            let height = light["page"]["area"]["h"].as_f64().unwrap();
            let padding = if command == "pdf" { 80. } else { 24. };
            assert_eq!(rect["h"].as_f64().unwrap(), (height - padding).floor(), "{command} {rect}");
            assert_eq!(rect["y"], if command == "pdf" { 29. } else { 12. });
        }
        assert_eq!(app.operation("solid")["ambient"]["cached"], 0);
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
            // The earlier manual zoom and reset take priority over automatic fitting.
            assert_eq!(auto["comic"]["zoom"], 100.);
            assert_eq!(auto["comic"]["width"], 900.);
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
            #[cfg(feature = "visual-checks")]
            let right = {
                let enlarged = app.operation("left-wheel");
                assert_eq!(enlarged["prefs"]["zoom"], 105);
                assert_eq!(enlarged["saved"], next);
                let restored = app.operation("right-wheel");
                assert_eq!(restored["prefs"]["zoom"], 100);
                assert_eq!(restored["comic"]["chosen"], Value::Null);
                assert_eq!(restored["saved"], next);
                app.operation("right-click")
            };
            #[cfg(not(feature = "visual-checks"))]
            let right = app.operation("comic-right");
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
        let menu = app.operation("bookmark-menu");
        assert_eq!(menu["bookmarkMenu"], true);
        assert_eq!(menu["marks"], 1);
        assert_eq!(app.operation("bookmark")["marks"], 2);
        assert_eq!(app.operation("bookmark-editor")["bookmarkEditor"], true);
        assert_eq!(app.operation("bookmark-delete")["marks"], 1);
        app.operation("escape");
        app.operation("bookmark-menu");
        assert_eq!(app.operation("bookmark-clear")["marks"], 0);
        app.operation("escape");
        assert_eq!(app.operation("bookmark")["marks"], 1);
        assert_eq!(app.operation("close")["active"], false);
        let reopened = app.operation(command);
        assert_eq!(reopened["marks"], 1);
        assert_eq!(reopened["saved"], marked["saved"]);
        assert_eq!(reopened["scroll"], true);
        if command=="sample-cbz" {assert_eq!(reopened["comic"]["single"],1);}
        app.operation("close");
    }
    // Four saved bookmarks are still navigable, but none is a highlighted passage.
    let empty = app.operation("organize-notes");
    assert_eq!(empty["visibleNotes"], 0);
    assert_eq!(empty["annotationCount"], 0);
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
        let back=app.operation(if level == 2 { "lookup-previous" } else { "lookup-back" });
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
    let back=app.operation("lookup-previous");
    assert_eq!(back["lookupReady"],false);
    assert_eq!(back["lookupLevel"],2);
    assert_eq!(app.operation("select-deepl")["lookupLevel"],3);
    assert_eq!(app.operation("lookup-previous")["lookupLevel"],2);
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
    let annotated = app.operation("organize-notes");
    assert_eq!(annotated["visibleNotes"], 2);
    assert_eq!(annotated["annotationCount"], 2);
    assert_eq!(app.operation("missing")["count"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert!(home.path().join("app/Reader.sqlite").is_file());
    assert_eq!(fs::read_dir(home.path().join("books")).unwrap().count(), 4);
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
    let selected = app.operation("organize-info-epub");
    assert_eq!(selected["inspector"]["pdf"], false);
    assert_eq!(selected["inspector"]["identifier"], true);
    let folder=app.operation("organize-info-folder");
    assert_eq!(folder["layers"],3);
    assert_eq!(folder["inspector"]["folder"],json!([5,0,5,5]));
    let side = app.operation("organize-info-side");
    assert_eq!(side["inspector"]["pdf"], true);
    assert!(side["inspector"]["folder"].is_null());
    assert_eq!(app.operation("organize-rating")["rating"],0);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "rating-close");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "rating-value");
    for key in ["home", "end", "3"] {
        assert_eq!(app.operation(&format!("organize-keys-{key}"))["rating"], 0);
    }
    assert_eq!(app.operation("organize-keys-left")["rating"], 10);
    assert_eq!(app.operation("organize-keys-down")["rating"], 1);
    assert_eq!(app.operation("organize-keys-right")["rating"], 2);
    let hover = app.operation("organize-keys-rating-preview-5");
    assert_eq!(hover["rating"], 2);
    assert_eq!(hover["controls"]["ratingHover"], 5);
    assert_eq!(hover["controls"]["keyboardFocus"], true);
    assert_eq!(app.operation("organize-keys-rating-gap-5")["controls"]["ratingHover"], 5);
    assert_eq!(app.operation("organize-keys-bar-leave")["controls"]["ratingHover"], 0);
    assert_eq!(app.operation("organize-keys-up")["rating"], 1);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "rating-save");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "rating-close");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "rating-save");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "rating-value");
    assert_eq!(app.operation("organize-keys-rating-down-5")["rating"], 1);
    let picked = app.operation("organize-keys-rating-up-5");
    assert_eq!(picked["rating"], 5);
    assert_eq!(picked["controls"]["ratingHover"], 0);
    assert_eq!(picked["controls"]["control"], "rating-value");
    assert_eq!(picked["controls"]["keyboardFocus"], false);
    assert_eq!(app.operation("organize-keys-rating-preview-6")["controls"]["ratingHover"], 6);
    assert_eq!(app.operation("organize-keys-rating-preview-5")["controls"]["ratingHover"], 5);
    assert_eq!(app.operation("organize-rating-half")["rating"],7);
    assert!(app.operation("organize-rating-cancel")["rating"].is_null());
    assert_eq!(fs::read(epub).unwrap(),data);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn rating_scrolls_long_titles_without_changing_the_score_on_buttons() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("appearance-english");
    app.operation("organize-keys-scroll-full");
    app.operation("organize-rating-long");
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"));
    let initial = key("scroll-full");
    let controls = &initial["controls"];
    let last = controls["ratingLimit"].as_f64().unwrap();
    let page = controls["ratingPage"].as_f64().unwrap();
    assert!(last > page && page > 400., "{controls}");
    assert_eq!(controls["control"], "rating-value");
    assert_eq!(controls["scroll"], last);
    assert_eq!(key("home")["controls"]["scroll"], 0.);
    let dragged = key("rating-drag");
    assert_eq!(dragged["controls"]["scroll"], last);
    assert_eq!(dragged["rating"], initial["rating"]);
    assert_eq!(key("home")["controls"]["scroll"], 0.);
    let selected = key("down");
    assert_eq!(selected["rating"], 2);
    assert_eq!(selected["controls"]["scroll"], last);
    assert_scroll_frames(&selected, 0., last);
    assert_eq!(key("pageup")["controls"]["scroll"], last - page);
    assert_eq!(key("left")["controls"]["scroll"], last);
    assert_eq!(key("tab")["controls"]["control"], "rating-save");
    assert_eq!(key("pageup")["controls"]["scroll"], last - page);
    assert_eq!(key("up")["controls"]["scroll"], last - page - 40.);
    assert_eq!(key("home")["controls"]["scroll"], 0.);
    assert_eq!(key("down")["controls"]["scroll"], 40.);
    let close = key("tab");
    assert_eq!(close["controls"]["control"], "rating-close");
    assert_eq!(close["controls"]["inView"], true);
    assert_eq!(key("end")["controls"]["scroll"], last);
    assert_eq!(key("up")["controls"]["scroll"], last - 40.);
    assert_eq!(key("pageup")["controls"]["scroll"], last - page - 40.);
    let bottom = key("pagedown");
    assert_eq!(bottom["controls"]["scroll"], last - 40.);
    assert_eq!(bottom["rating"], 1);
    assert!(key("escape")["rating"].is_null());
}

#[test]
#[ignore = "requires a desktop session"]
fn content_index_keyboard_confirms_only_the_second_delete_and_preserves_books() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let text = home.path().join("books/검색.txt");
    let body = "내용 본문 조약돌검사";
    fs::write(&text, body).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let step = |app: &mut App, op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let start = step(&mut app, "bar-search-db");
    assert_eq!(start["contentIndex"]["total"], 0, "{start}");
    assert_eq!(start["control"], "close");
    for (key, id) in [("shift-tab", "index-close"), ("tab", "close")] {
        let focus = step(&mut app, key);
        assert_eq!(focus["control"], id);
        assert_eq!(focus["menu"], "index");
        assert_eq!(focus["selection"], start["selection"]);
    }
    for id in ["copy-index-path", "index-refresh", "update-index"] {
        assert_eq!(step(&mut app, "tab")["control"], id);
    }
    let built = step(&mut app, "enter");
    assert_eq!(built["contentIndex"]["error"], false);
    assert!(built["contentIndex"]["searchable"].as_u64().unwrap() > 0);
    assert_eq!(built["control"], "close");
    for id in ["copy-index-path", "index-refresh", "update-index", "rebuild-index", "clear-index"] {
        assert_eq!(step(&mut app, "tab")["control"], id);
    }
    assert_eq!(step(&mut app, "space")["contentIndex"]["confirm"], true);
    step(&mut app, "escape");
    assert_eq!(app.operation("organize-content")["count"], 1);
    let reopened = step(&mut app, "bar-search-db");
    assert_eq!(reopened["contentIndex"]["confirm"], false);
    assert_eq!(step(&mut app, "shift-tab")["control"], "index-close");
    assert_eq!(step(&mut app, "shift-tab")["control"], "clear-index");
    assert_eq!(step(&mut app, "enter")["contentIndex"]["confirm"], true);
    let cleared = step(&mut app, "enter");
    assert_eq!(cleared["contentIndex"]["total"], 0);
    assert_eq!(cleared["contentIndex"]["error"], false);
    let dismissed = step(&mut app, "escape");
    assert_eq!(dismissed["control"], "search-db");
    assert_eq!(dismissed["searchState"]["indexHint"], true);
    assert_eq!(app.operation("organize-content")["count"], 0);
    assert_eq!(fs::read_to_string(text).unwrap(), body);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn tag_search_stages_filters_and_separates_typing_from_applying() {
    let home = tempfile::tempdir().unwrap();
    let books = home.path().canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("coast.pdf");
    let epub = books.join("walk.epub");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest = home.path().join("test.json");
    fs::write(&manifest, json!({"pdf":pdf,"epub":epub,"organize":true}).to_string()).unwrap();
    let mut app = App::launch(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()]);
    app.operation("");
    let mut check = |op: &str| app.operation(&format!("organize-{op}"))["controls"].clone();
    check("keys-all");
    check("keys-focus-genres");
    assert_eq!(check("keys-enter")["tags"]["input"], true);
    assert_eq!(check("keys-tag-search-empty")["tags"]["values"], 0);
    assert_eq!(check("keys-enter")["menu"], "genres");
    assert_eq!(check("keys-tag-search-pdf")["tags"]["values"], 1);
    let cleared = check("keys-bar-clear-field");
    assert_eq!(cleared["tags"]["input"], true);
    assert_eq!(cleared["tags"]["query"], "");
    assert_eq!(cleared["tags"]["category"], 15);
    assert_eq!(cleared["tags"]["values"], 2);
    assert_eq!(check("keys-tag-search-PDF")["tags"]["values"], 1);
    assert_eq!(check("keys-tab")["control"], "tag-mode");
    check("keys-focus-choose-tag");
    assert_eq!(check("keys-enter")["tags"]["choices"], 1);
    let clear_again = check("keys-bar-clear-field");
    assert_eq!(clear_again["tags"]["input"], true);
    assert_eq!(clear_again["tags"]["choices"], 1);
    assert_eq!(clear_again["tags"]["values"], 2);
    assert_eq!(check("keys-escape")["appliedTags"], 0);
    check("tags");
    check("keys-focus-tag-sort");
    assert_eq!(check("keys-enter")["tags"]["desc"], false);
    check("keys-focus-choose-tag");
    assert_eq!(check("keys-space")["tags"]["choices"], 1);
    check("keys-focus-apply-tags");
    assert_eq!(check("keys-enter")["appliedTags"], 1);
    check("keys-focus-genres");
    assert_eq!(check("keys-enter")["tags"]["total"], 2);
    for trigger in ["keys-focus-clear-picks", "keys-focus-unpick-tag"] {
        check(trigger);
        let reset = check("keys-enter");
        assert_eq!(reset["tags"]["choices"], 0);
        assert_eq!(reset["tags"]["input"], false);
        assert!(reset["control"].is_null());
        assert_eq!(check("keys-tab")["control"], "tag-category");
        let previous = check("keys-shift-tab");
        assert_eq!(previous["control"], "tag-mode");
        assert_eq!(previous["row"], 1);
        let cancelled = check("keys-escape");
        assert_eq!(cancelled["menu"], "none");
        assert_eq!(cancelled["appliedTags"], 1);
        check("keys-focus-genres");
        assert_eq!(check("keys-enter")["tags"]["choices"], 1);
    }
    assert_eq!(check("keys-escape")["menu"], "none");
    app.operation("appearance-english");
    app.operation("organize-tags");
    let english = app.operation("organize-keys-tag-search-Extension");
    assert_eq!(english["controls"]["tags"]["values"], 2);
    app.operation("organize-keys-bar-tag-value-over");
    let hovered = app.operation("organize-keys-bar-tag-value-over");
    assert!(hovered["controls"]["tags"]["valueHover"].as_f64().unwrap() > 0.);
    let closed = app.operation("organize-keys-escape");
    assert_eq!(closed["controls"]["appliedTags"], 1);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn tag_search_expands_in_place_and_keeps_tab_at_the_removed_more_button() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("root");
    app.operation("organize-tags-many");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("focus-tag-more")["tags"]["limit"], 120);
    let end = key("end");
    assert!(end["tags"]["offsets"][1].as_f64().unwrap() > 0.);
    let expanded = key("space");
    assert_eq!(expanded["control"], "tag-more");
    assert_eq!(expanded["tags"]["limit"], 240);
    assert_eq!(expanded["tags"]["offsets"][1], end["tags"]["offsets"][1]);
    assert_eq!(key("tab")["control"], "cancel-tags");
    let again = key("shift-tab");
    assert_eq!(again["control"], "tag-more");
    assert_eq!(again["tags"]["offsets"][1], again["tags"]["extents"][1]);
    assert!(key("space")["control"].is_null());
    assert_eq!(key("shift-tab")["row"], 239);
    assert_eq!(key("tab")["row"], 240);
    assert_eq!(key("space")["tags"]["choices"], 1);
    let bottom = key("end");
    key("focus-tag-category");
    assert_eq!(key("space")["tags"]["offsets"][1], bottom["tags"]["offsets"][1]);
    key("focus-tag-sort");
    let sorted = key("space");
    assert_eq!(sorted["tags"]["offsets"][1], 0.);
    assert_eq!(sorted["tags"]["limit"], 120);
    assert_eq!(sorted["tags"]["choices"], 1);
    key("focus-tag-more");
    key("space");
    key("space");
    assert_eq!(key("tab")["row"], 240);
    assert_eq!(key("escape")["appliedTags"], 0);
}

#[test]
#[ignore = "requires a desktop session"]
fn tag_search_reveals_each_selected_filter_in_both_tab_directions() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |command| {
        command.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for ext in ["txt", "md", "log", "zip", "cbz", "cbr", "rar", "cb7", "7z", "mp3", "aac", "m4b", "m4a", "flac",
        "opus", "oga", "ogg", "wav", "aiff", "caf", "3gp", "webm"] {
        fs::write(home.path().join(format!("books/item.{ext}")), b"tag fixture").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english");
    app.operation("root");
    app.operation("organize-tags");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let initial = key("tag-search-Extension");
    assert!(initial["tags"]["values"].as_u64().unwrap() >= 17, "{initial}");
    key("focus-choose-tag");
    for i in 1..=17 {
        if i > 1 { assert_eq!(key("tab")["control"], "choose-tag"); }
        assert_eq!(key("space")["tags"]["choices"], i);
    }
    key("focus-clear-picks");
    for i in 0..17 {
        let state = key("tab");
        assert_eq!(state["tags"]["pickVisible"], true, "{i} {state}");
        if i == 16 { assert!(state["tags"]["pickScroll"].as_f64().unwrap() > 0.); }
    }
    let top = key("home");
    assert_eq!(top["tags"]["pickScroll"], 0.);
    let down = key("down");
    assert!(down["tags"]["pickScroll"].as_f64().unwrap() > 0.);
    assert_eq!(key("pageup")["tags"]["pickScroll"], 0.);
    assert!(key("pagedown")["tags"]["pickScroll"].as_f64().unwrap() > 0.);
    let bottom = key("end");
    assert_eq!(bottom["row"], top["row"]);
    assert_eq!(bottom["tags"]["pickScroll"], bottom["tags"]["extents"][2]);
    assert_eq!(bottom["tags"]["offsets"][1], top["tags"]["offsets"][1]);
    assert_eq!(bottom["tags"]["choices"], 17);
    for _ in 0..16 { assert_eq!(key("shift-tab")["tags"]["pickVisible"], true); }
    assert_eq!(key("enter")["tags"]["choices"], 16);
    assert_eq!(key("space")["tags"]["choices"], 16);
    assert_eq!(key("shift-tab")["control"], "clear-picks");
    assert_eq!(key("tab")["row"], 0);
    assert_eq!(key("tab")["row"], 1);
    assert_eq!(key("space")["tags"]["choices"], 15);
    assert_eq!(key("tab")["row"], 1);
    assert_eq!(key("shift-tab")["row"], 0);
    for _ in 0..14 { key("tab"); }
    let last = key("enter");
    assert_eq!(last["tags"]["choices"], 14);
    assert!(last["control"].is_null());
    assert_eq!(key("space")["tags"]["choices"], 14);
    let previous = key("shift-tab");
    assert_eq!(previous["control"], "unpick-tag");
    assert_eq!(previous["row"], 13);
    assert_eq!(previous["tags"]["pickVisible"], true);
    let cancelled = key("escape");
    assert_eq!(cancelled["menu"], "none");
    assert_eq!(cancelled["appliedTags"], 0);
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
    for (op,index) in [("",0),("-back",1),("-next",0),("-next",1),("-next",0)] {
        let state=app.operation(&format!("organize-cover{op}"));
        assert_eq!(state["poster"],json!([index,2,1]));
        assert_eq!(state["daily"][1],index);
    }
    assert!(app.operation("organize-cover-close")["poster"].is_null());
    app.operation("all");
    assert_eq!(app.operation("organize-cover-shelf")["poster"],json!([0,3,1]));
    assert_eq!(app.operation("organize-cover-back")["poster"],json!([0,3,1]));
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
            assert_eq!(app.operation("bookmark-editor")["bookmarkEditor"],true);
            assert_eq!(app.operation("bookmark-delete")["highlights"],1);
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
    {
        let mut keys = |key: &str| second.operation(&format!("organize-keys-{key}"))["controls"].clone();
        assert_eq!(keys("focus-note-month")["controlId"], 0);
        let first = keys("enter");
        assert!(first["annotation"]["month"].is_string());
        assert_eq!(keys("shift-tab")["control"], "note-all-months");
        assert_eq!(keys("tab")["controlId"], 0);
        assert_eq!(keys("tab")["controlId"], 1);
        assert_ne!(keys("enter")["annotation"]["month"], first["annotation"]["month"]);
        keys("shift-tab");
        assert_eq!(keys("shift-tab")["control"], "note-all-months");
        let all = keys("enter");
        assert!(all["annotation"]["month"].is_null());
        assert_eq!(all["annotation"]["count"], 2);
        assert_eq!(keys("note-filter-0")["control"], "notes-filter");
        assert_eq!(keys("enter")["control"], "note-style");
        // After deletion only underlines and strikethroughs remain. Skip disabled options.
        assert_eq!(keys("down")["controlId"], 1);
        assert_eq!(keys("escape")["controlId"], 0);
        assert_eq!(keys("tab")["controlId"], 1);
        assert_eq!(keys("down")["control"], "note-ink");
        assert_eq!(keys("down")["controlId"], 2);
        assert_eq!(keys("enter")["annotation"]["count"], 1);
        assert_eq!(keys("tab")["controlId"], 2);
        assert_eq!(keys("enter")["annotation"]["bookInput"], true);
        assert_eq!(keys("down")["control"], "note-book");
        assert_eq!(keys("escape")["controlId"], 2);
        assert_eq!(keys("tab")["control"], "reset-notes");
        assert_eq!(keys("enter")["annotation"]["count"], 2);
        keys("note-filter-3");
        assert_eq!(keys("enter")["controlId"], 0);
        assert_eq!(keys("down")["controlId"], 1);
        assert_eq!(keys("space")["annotation"]["byBook"], true);
        assert_eq!(keys("tab")["control"], "sort-notes");
        assert_eq!(keys("space")["annotation"]["oldest"], true);
        assert_eq!(keys("tab")["control"], "compact-notes");
        assert_eq!(keys("enter")["annotation"]["compact"], true);
        keys("focus-note-trash");
        assert_eq!(keys("enter")["control"], "note-cancel");
        assert_eq!(keys("escape")["control"], "note-trash");
    }
    writeln!(second.0.stdin.as_mut().unwrap(),"quit").unwrap();
    second.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn annotations_book_filter_paging_resets_on_typing_and_keeps_the_selected_book_reachable() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let profile = home.path().join("app");
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&profile).unwrap();
    #[cfg(not(unix))]
    fs::create_dir(&profile).unwrap();
    let db = rusqlite::Connection::open(profile.join("Reader.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));").unwrap();
    let passage = "This is a passage.\n\n두 번째 문장도 펼치고 접을 수 있어야 합니다.";
    let notes = json!([{"pageIndex":1,"text":passage,"color":0,"start":0,"end":passage.encode_utf16().count(),"createdAt":"2026-06-11T10:04:04.000Z"}]);
    for i in 0..32 {
        let book = home.path().canonicalize().unwrap().join(format!("books/quote-{i:02}.txt"));
        fs::write(&book, passage).unwrap();
        db.execute("INSERT INTO storage VALUES(?1,'highlights',?2,1)",
            rusqlite::params![book.to_str().unwrap(), notes.to_string()]).unwrap();
    }
    drop(db);
    let mut app = launch();
    app.operation("");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("notes")["annotation"]["count"], 32);
    key("focus-compact-notes");
    assert_eq!(key("down")["annotation"]["scroll"], 40.);
    assert_eq!(key("up")["annotation"]["scroll"], 0.);
    assert_eq!(key("enter")["annotation"]["compact"], true);
    for name in ["note-title", "note-read", "note-copy", "note-trash", "note-expand"] {
        assert_eq!(key("tab")["control"], name);
    }
    assert_eq!(key("enter")["annotation"]["expanded"], 1);
    assert_eq!(key("space")["annotation"]["expanded"], 0);
    assert_eq!(key("space")["annotation"]["expanded"], 1);
    key("focus-sort-notes");
    let sorted = key("enter");
    assert_eq!(sorted["annotation"]["oldest"], true);
    assert_eq!(sorted["annotation"]["expanded"], 1);
    key("focus-reset-notes");
    assert_eq!(key("enter")["annotation"]["expanded"], 1);
    key("note-filter-3");
    key("enter");
    assert_eq!(key("down")["controlId"], 1);
    let grouped = key("enter");
    assert_eq!(grouped["annotation"]["byBook"], true);
    assert_eq!(grouped["annotation"]["expanded"], 0);
    key("note-filter-2");
    assert_eq!(key("enter")["annotation"]["bookInput"], true);
    assert_eq!(key("shift-tab")["controlId"], 1);
    key("note-filter-2");
    key("enter");
    assert_eq!(key("tab")["control"], "reset-notes");
    assert_eq!(key("note-copy-failed")["annotation"]["error"], "copy");
    assert_eq!(key("note-delete-failed")["annotation"]["error"], "delete");
    key("note-filter-2");
    assert_eq!(key("enter")["annotation"]["bookLimit"], 8);
    key("down");
    assert_eq!(key("end")["control"], "notes-more-books");
    assert_eq!(key("enter")["annotation"]["bookLimit"], 28);
    assert_eq!(key("note-query-quote")["annotation"]["bookLimit"], 8);
    let cleared = key("bar-clear-field");
    assert_eq!(cleared["annotation"]["bookInput"], true);
    assert_eq!(cleared["annotation"]["bookLimit"], 8);
    key("note-query-quote-31");
    assert_eq!(key("enter")["annotation"]["count"], 1);
    key("note-filter-2");
    let active = key("enter");
    assert_eq!(active["annotation"]["bookInput"], true);
    let all = key("down");
    assert_eq!(all["control"], "note-book");
    assert_eq!(key("bar-book-magnifier")["annotation"]["bookInput"], true);
    assert_eq!(key("down")["control"], "note-book");
    let selected = key("down");
    assert_eq!(selected["controlId"], active["annotation"]["book"], "{selected}");
    assert!(selected["annotation"]["error"].is_null());
    assert_eq!(key("escape")["controlId"], 2);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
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
    app.operation("organize-dup-detail");
    app.operation("organize-dup-side");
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
    sample_books_with(home, |_| {})
}

fn sample_books_with<'a>(home: &'a Path, configure: impl Fn(&mut Command) + 'a) -> impl Fn()->App + 'a {
    let books = home.canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf = books.join("coast.pdf");
    let epub = books.join("walk.epub");
    fs::write(&pdf, include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub, include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest = home.join("test.json");
    fs::write(&manifest, json!({ "pdf": pdf, "epub": epub, "organize": true }).to_string()).unwrap();
    move || App::launch_configured(home, &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()], &configure)
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn recommendation_preview_wraps_through_missing_art_and_returns_to_the_active_cover() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let books = home.path().canonicalize().unwrap().join("books");
    let text = books.join("표지 없음.txt");
    fs::write(&text, "본문").unwrap();
    let manifest = home.path().join("test.json");
    let mut config: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    config["recommendations"] = json!([books.join("coast.pdf"), books.join("walk.epub"), text]);
    fs::write(manifest, config.to_string()).unwrap();

    let mut app = launch();
    app.operation("");
    app.operation("organize-recommendations");
    app.operation("organize-daily-jacket-reduced");
    let focused = app.operation("organize-keys-focus-rec-book");
    assert_eq!(focused["controls"]["control"], "rec-book");
    check_cover_origin(&focused);
    assert_eq!(app.operation("organize-enter")["poster"], json!([0, 3, 1]));
    for (key, index, art) in [("left", 2, 0), ("right", 0, 1), ("down", 1, 1), ("up", 0, 1)] {
        let state = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(state["poster"], json!([index, 3, art]));
        assert_eq!(state["daily"][1], index);
    }
    assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], "rec-book");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "prev");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_selection_can_replace_a_range_and_close_only_the_lookup_sheet() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 2, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    let original = app.operation("viewer-drag-text");
    assert_eq!(app.operation("selection-dictionary")["lookupLevel"], 2);
    let preview = app.operation("select-naver");
    assert_eq!(preview["lookupLevel"], 3);
    assert_eq!(preview["selectionLength"], original["selectionLength"]);
    app.operation("viewer-focus-dismiss");
    let previous = app.operation("viewer-key-shift-tab");
    assert_eq!(previous["activeControl"], "selection-action");
    assert_eq!(previous["controlIndex"], 4);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "dismiss");
    let closed = app.operation("viewer-key-enter");
    assert_eq!(closed["lookupLevel"], 1);
    assert!(closed["selectionLayer"].is_number());
    let replacement = app.operation("viewer-drag-again");
    assert_eq!(replacement["selection"], true);
    assert_eq!(replacement["lookupLevel"], 1);
    assert_eq!(replacement["page"]["index"], original["page"]["index"]);
    app.operation("selection-dictionary");
    app.operation("select-naver");
    let escaped = app.operation("viewer-key-escape");
    assert_eq!(escaped["lookupLevel"], 0);
    assert_eq!(escaped["selection"], false);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_selection_tabs_from_the_body_and_resumes_after_a_dismissed_submenu() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 2, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    for kind in ["sample-txt", "pdf", "epub"] {
        app.operation(kind);
        app.operation("reduce");
        if kind == "epub" { app.operation("next"); }
        let selected = app.operation("viewer-drag-text");
        assert_eq!(selected["selection"], true);
        let first = app.operation("viewer-key-tab");
        if kind == "epub" {
            assert_eq!(first["activeControl"], "epub-link");
        } else {
            assert_eq!(first["activeControl"], "page-input", "{kind}");
            assert_eq!(first["selectionLayer"], Value::Null);
        }
        assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "settings");
        assert_eq!(app.operation("viewer-focus-selection-action")["controlIndex"], 0);
        app.operation("viewer-key-tab");
        app.operation("viewer-key-tab");
        assert_eq!(app.operation("viewer-key-enter")["lookupLevel"], 2);
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], "lookup-choice");
        let closed = app.operation("viewer-key-escape");
        assert_eq!(closed["activeControl"], Value::Null);
        assert_eq!(closed["lookupLevel"], 1);
        assert_eq!(app.operation("viewer-key-enter")["lookupLevel"], 1);
        let next = app.operation("viewer-key-tab");
        assert_eq!(next["activeControl"], "selection-action");
        assert_eq!(next["controlIndex"], 3);
        assert_eq!(next["selectionLength"], selected["selectionLength"]);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_selection_context_keeps_the_text_when_changing_menus() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for kind in ["epub", "pdf"] {
        app.operation(kind);
        if kind == "epub" { app.operation("next"); }
        assert_eq!(app.operation("text-selection")["selection"], true);
        let first = app.operation("viewer-focus-mark");
        assert_eq!(first["controlIndex"], 0);
        for index in 1..12 {
            let color = app.operation("viewer-key-tab");
            assert_eq!(color["activeControl"], "mark");
            assert_eq!(color["controlIndex"], index, "{kind}");
        }
        for index in 0..3 {
            let tool = app.operation("viewer-key-tab");
            assert_eq!(tool["activeControl"], "selection-action");
            assert_eq!(tool["controlIndex"], index);
        }
        assert_eq!(app.operation("viewer-key-enter")["lookupLevel"], 2);
        for index in 0..2 {
            let choice = app.operation("viewer-key-tab");
            assert_eq!(choice["activeControl"], "lookup-choice");
            assert_eq!(choice["controlIndex"], index);
        }
        let dictionary = app.operation("viewer-key-tab");
        assert_eq!(dictionary["activeControl"], "selection-action");
        assert_eq!(dictionary["controlIndex"], 3);
        assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "lookup-choice");
        assert_eq!(app.operation("viewer-key-escape")["lookupLevel"], 1);
        assert_eq!(app.operation("selection-dictionary")["lookupLevel"], 2);
        assert_eq!(app.operation("select-naver")["lookupLevel"], 3);
        assert_eq!(app.operation("selection-lookup")["lookupFailed"], true);
        assert_eq!(app.operation("viewer-focus-lookup-go")["controlIndex"], 0);
        assert_eq!(app.operation("viewer-key-enter")["lookupLevel"], 2);
        let anchored = app.operation("selection-right");
        assert_eq!(anchored["lookupLevel"], 1);
        assert_eq!(anchored["selection"], true);
        assert_eq!(app.operation("select-translate")["lookupLevel"], 2);
        assert_eq!(app.operation("select-google-translate")["lookupLevel"], 3);
        app.operation("viewer-focus-lookup-go");
        let primary = app.operation("viewer-key-tab");
        assert_eq!(primary["activeControl"], "lookup-go");
        assert_eq!(primary["controlIndex"], 1);
        let translated = app.operation("viewer-key-enter");
        assert_eq!(translated["lookupReady"], true);
        assert_eq!(translated["selection"], true);
        assert_eq!(app.operation("viewer-focus-lookup-go")["controlIndex"], 0);
        assert_eq!(app.operation("viewer-key-enter")["lookupLevel"], 2);
        assert_eq!(app.operation("lookup-back")["lookupLevel"], 1);
        assert_eq!(app.operation("selection-search")["lookupLevel"], 2);
        assert_eq!(app.operation("lookup-back")["lookupLevel"], 1);
        assert_eq!(app.operation("selection-search")["lookupLevel"], 2);
        let results = app.operation("selection-find");
        assert!(results["results"].as_u64().unwrap() > 0, "{kind} {results}");
        assert_eq!(results["selection"], false);
        app.operation("viewer-key-escape");
        app.operation("text-selection");
        app.operation("viewer-focus-mark");
        assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
        let marked = app.operation("viewer-key-enter");
        assert_eq!(marked["selection"], false);
        assert_eq!(marked["highlights"], 1);
        assert_eq!(marked["sides"]["left"], true);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_highlight_deletion_skips_the_removed_row_without_deleting_its_successor() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 2, |command| {
        command.env("BM_READER_SIZE", "1280x720");
    });
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    for _ in 0..12 {
        app.operation("text-selection");
        app.operation("mark-underline");
    }
    app.operation("viewer-focus-remove");
    app.operation("viewer-key-tab");
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
    let removed = app.operation("viewer-key-enter");
    assert_eq!(removed["activeControl"], Value::Null);
    assert_eq!(removed["highlights"], 11);
    assert_eq!(app.operation("viewer-key-enter")["highlights"], 11);
    let next = app.operation("viewer-key-tab");
    assert_eq!(next["activeControl"], "nav-entry");
    assert_eq!(next["controlIndex"], 1);
    let previous = app.operation("viewer-key-shift-tab");
    assert_eq!(previous["activeControl"], "remove");
    assert_eq!(previous["controlIndex"], 0);
    let bottom = app.operation("viewer-key-end");
    assert_eq!(bottom["sides"]["leftY"], -244.);
    app.operation("viewer-key-enter");
    let tab = app.operation("viewer-key-shift-tab");
    assert_eq!(tab["activeControl"], "nav-tab");
    assert_eq!(tab["controlIndex"], 2);
    for _ in 0..9 { app.operation("viewer-delete-note"); }
    app.operation("viewer-focus-remove");
    assert_eq!(app.operation("viewer-key-enter")["highlights"], 0);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "pin");
    assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 2);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_bookmark_lists_scroll_in_both_directions_and_keep_the_deleted_row_gap() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "820x560");
    });
    app.operation("");
    app.operation("epub");
    app.operation("reduce");
    for _ in 0..12 { app.operation("bookmark"); }
    app.operation("viewer-focus-bookmark");
    app.operation("viewer-key-enter");
    for editor in [false, true] {
        let top = app.operation("status");
        let info = &top["bookmarkScroll"];
        assert!(info["max"].as_f64().unwrap() > 200.);
        assert_eq!(info["offset"], 0.);
        let (x, y) = (&info["x"], &info["y"]);
        app.operation(&format!("viewer-pointer-press-{x}-{y}"));
        let bottom = app.operation("viewer-pointer-drag-380-550");
        assert_eq!(bottom["bookmarkScroll"]["offset"], info["max"]);
        app.operation("viewer-pointer-release-380-550");
        let parked = app.operation("viewer-pointer-drag-380-1");
        assert_eq!(parked["bookmarkScroll"]["offset"], info["max"]);
        if !editor {
            app.operation("viewer-focus-bookmark-menu");
            let still = app.operation("viewer-key-home");
            assert_eq!(still["controlIndex"], 0);
            assert_eq!(still["bookmarkScroll"]["offset"], info["max"]);
            for _ in 0..3 { app.operation("viewer-key-tab"); }
            let end = app.operation("viewer-key-end");
            assert_eq!(end["controlIndex"], 3);
            assert_eq!(end["bookmarkScroll"]["offset"], info["max"]);
            let up = app.operation("viewer-key-up");
            assert_eq!(up["controlIndex"], 3);
            assert_eq!(up["bookmarkScroll"]["offset"].as_f64().unwrap(), info["max"].as_f64().unwrap() - 40.);
            let next = app.operation("viewer-key-tab");
            assert_eq!(next["controlIndex"], 4);
            assert_eq!(next["bookmarkScroll"]["offset"], 0.);
            app.operation("viewer-focus-fullscreen");
            assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 14);
            assert_eq!(app.operation("viewer-key-tab")["activeControl"], "fullscreen");
            app.operation("viewer-focus-bookmark-menu");
            for _ in 0..2 { app.operation("viewer-key-tab"); }
            assert_eq!(app.operation("viewer-key-enter")["bookmarkEditor"], true);
        }
    }
    app.operation("viewer-focus-close-editor");
    for _ in 0..5 { app.operation("viewer-key-tab"); }
    assert_eq!(app.operation("viewer-key-enter")["marks"], 11);
    assert_eq!(app.operation("viewer-key-enter")["marks"], 11);
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 4);
    assert_eq!(app.operation("viewer-key-enter")["marks"], 10);
    assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 3);
    app.operation("viewer-key-escape");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_bookmark_editor_tabs_through_the_original_chapter_without_saving_a_turn() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 2, |command| {
        command.env("BM_READER_SIZE", "1120x720");
    });
    app.operation("");
    app.operation("epub");
    app.operation("reduce");
    app.operation("first");
    app.operation("bookmark");
    app.operation("bookmark-menu");
    app.operation("viewer-focus-bookmark-menu");
    app.operation("viewer-key-tab");
    app.operation("viewer-key-tab");
    assert_eq!(app.operation("viewer-key-enter")["bookmarkEditor"], true);
    for name in ["fullscreen", "help", "settings"] {
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], name);
    }
    let link = app.operation("viewer-key-tab");
    assert_eq!(link["activeControl"], "epub-link");
    assert_eq!(link["page"]["index"], 0);
    assert_eq!(link["page"]["visible"], 1);
    assert_eq!(link["saved"], 0);
    let input = app.operation("viewer-key-tab");
    assert_eq!(input["activeControl"], "page-input");
    assert_eq!(input["page"]["visible"], 1);
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "epub-link");
    let opened = app.operation("viewer-key-enter");
    assert_eq!(opened["bookmarkEditor"], true);
    assert_eq!(opened["saved"], 2);
    assert_eq!(opened["page"]["visible"], 2);
    assert_eq!(app.operation("viewer-key-escape")["bookmarkEditor"], false);
    let back = app.operation("epub-return");
    assert_eq!(back["page"]["index"], 0);
    assert_eq!(back["page"]["visible"], 0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_bookmark_editor_keeps_side_panels_and_dismisses_before_them() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 2, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    for _ in 0..16 { app.operation("bookmark"); }
    app.operation("bookmark-editor");
    app.operation("viewer-focus-remove-bookmark");
    let scrolled = app.operation("viewer-key-end");
    assert!(scrolled["bookmarkScroll"]["offset"].as_f64().unwrap() > 0.);
    let both = app.operation("settings");
    assert_eq!(both["bookmarkEditor"], true);
    assert_eq!(both["settings"], true);
    assert_eq!(both["bookmarkScroll"], scrolled["bookmarkScroll"]);
    app.operation("viewer-focus-dismiss");
    let only = app.operation("viewer-key-enter");
    assert_eq!(only["settings"], false);
    assert_eq!(only["bookmarkEditor"], true);
    assert_eq!(only["bookmarkScroll"], scrolled["bookmarkScroll"]);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "page-input");
    assert_eq!(app.operation("viewer-key-escape")["bookmarkEditor"], true);
    let find = app.operation("viewer-key-ctrl-f");
    assert_eq!(find["activeControl"], "search");
    assert_eq!(find["bookmarkEditor"], true);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "close-panel");
    let nav = app.operation("viewer-key-escape");
    assert_eq!(nav["bookmarkEditor"], false);
    assert_eq!(nav["sides"]["left"], true);
    assert_eq!(app.operation("viewer-key-escape")["panel"], false);
    app.operation("settings");
    app.operation("bookmark-editor");
    app.operation("viewer-focus-close-editor");
    let gear = app.operation("viewer-key-enter");
    assert_eq!(gear["bookmarkEditor"], false);
    assert_eq!(gear["settings"], true);
    assert_eq!(app.operation("viewer-key-escape")["panel"], false);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_bookmark_menu_restores_scroll_and_editor_focus() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    for kind in ["epub", "sample-txt", "sample-cbz"] {
        app.operation(kind);
        app.operation("reduce");
        assert_eq!(app.operation("scroll")["scroll"], true);
        let at = app.operation("scroll-thumb");
        let ratio = |v: &Value| v["scrollY"].as_f64().unwrap() / v["scrollMax"].as_f64().unwrap().max(1.);
        assert!(ratio(&at) > 0., "{kind}");
        assert_eq!(app.operation("viewer-focus-bookmark")["activeControl"], "bookmark");
        assert_eq!(app.operation("viewer-key-enter")["bookmarkMenu"], true);
        let first = app.operation("viewer-key-tab");
        assert_eq!(first["activeControl"], "bookmark-menu");
        assert_eq!(first["controlIndex"], 0);
        assert_eq!(app.operation("viewer-key-enter")["marks"], 1);
        assert!(app.operation("viewer-key-escape")["activeControl"].is_null());
        app.operation("single");
        app.operation("next");
        let restored = app.operation("first-bookmark");
        assert_eq!(restored["scroll"], true, "{kind}");
        assert!((ratio(&restored) - ratio(&at)).abs() < 0.025, "{kind} {} -> {}", ratio(&at), ratio(&restored));
        app.operation("bookmark");
        app.operation("bookmark-menu");
        app.operation("viewer-focus-bookmark-menu");
        assert_eq!(app.operation("viewer-key-end")["controlIndex"], 0);
        for _ in 0..3 { app.operation("viewer-key-tab"); }
        assert_eq!(app.operation("viewer-key-up")["controlIndex"], 3);
        assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 2);
        let editor = app.operation("viewer-key-enter");
        assert_eq!(editor["bookmarkEditor"], true);
        assert!(editor["activeControl"].is_null());
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], "fullscreen");
        assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "bookmark");
        app.operation("viewer-focus-close-editor");
        assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 0);
        assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], "pin");
        let last = app.operation("viewer-key-shift-tab");
        assert_eq!(last["activeControl"], "remove-bookmark");
        assert_eq!(last["controlIndex"], 1);
        let after = app.operation("viewer-key-space");
        assert_eq!(after["marks"], 1);
        assert!(after["activeControl"].is_null());
        assert_eq!(app.operation("viewer-key-enter")["marks"], 1);
        assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 0);
        assert_eq!(app.operation("viewer-key-enter")["marks"], 0);
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], "pin");
        assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "close-editor");
        let closed = app.operation("viewer-key-escape");
        assert_eq!(closed["bookmarkEditor"], false);
        assert!(closed["activeControl"].is_null());
        if kind == "sample-cbz" {
            assert_eq!(app.operation("viewer-key-ctrl-f")["panel"], false);
            assert_eq!(app.operation("viewer-key-l")["panel"], false);
            app.operation("spread");
            app.operation("first");
            app.operation("next");
            let context = app.operation("comic-left");
            assert!(context["comic"]["chosen"].is_number());
            let arrow = app.operation("viewer-key-down");
            assert_eq!(arrow["comic"]["chosen"], context["comic"]["chosen"]);
            assert_eq!(arrow["saved"], context["saved"]);
            assert!(arrow["activeControl"].is_null());
            assert_eq!(app.operation("viewer-key-tab")["activeControl"], "page-input");
            let reset = app.operation("viewer-key-escape");
            assert_eq!(reset["comic"]["chosen"], context["comic"]["chosen"]);
            for target in ["page-input", "scrubber", "collapse"] {
                assert_eq!(app.operation("viewer-key-tab")["activeControl"], target);
            }
            app.operation("viewer-right-click-last");
            assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "settings");
            let cancelled = app.operation("viewer-key-escape");
            assert_eq!(cancelled["activeControl"], "settings");
            assert_eq!(cancelled["comic"]["chosen"], Value::Null);
            assert_eq!(cancelled["comic"]["single"], 0);
            let first = app.operation("viewer-right-click-first");
            let other = app.operation("viewer-right-click-last");
            assert_eq!(first["comic"]["chosen"], context["comic"]["chosen"]);
            assert_eq!(other["comic"]["chosen"], context["saved"].as_u64().unwrap() + 1);
            let hover = app.operation("viewer-comic-hover");
            assert_eq!(hover["comic"]["chosen"], other["comic"]["chosen"]);
            let isolated = app.operation("viewer-comic-choose");
            assert_eq!(isolated["comic"]["single"], 1);
            assert_eq!(isolated["saved"], other["comic"]["chosen"]);
            app.operation("viewer-right-click-first");
            assert_eq!(app.operation("viewer-comic-choose")["comic"]["single"], 0);
            app.operation("comic-left");
            assert_eq!(app.operation("viewer-focus-tray-last")["activeControl"], "tray-last");
            assert_eq!(app.operation("viewer-key-tab")["activeControl"], "comic-single");
            let split = app.operation("viewer-key-enter");
            assert_eq!(split["comic"]["chosen"], Value::Null);
            assert_eq!(split["comic"]["single"], 1);
        }
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_navigation_keeps_focus_through_offscreen_chapters_and_tab_changes() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("epub");
    app.operation("reduce");
    app.operation("viewer-toc");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "pin");
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "pin");
    app.operation("viewer-chapters");
    assert_eq!(app.operation("viewer-focus-nav-entry")["controlIndex"], 0);
    let end = app.operation("viewer-key-end");
    assert_eq!(end["activeControl"], "nav-entry");
    assert_eq!(end["controlIndex"], 0);
    assert!(end["panelY"].as_f64().unwrap() < -60_000.);
    let up = app.operation("viewer-key-pageup");
    assert_eq!(up["controlIndex"], 0);
    assert!(up["panelY"].as_f64().unwrap() > end["panelY"].as_f64().unwrap());
    let second = app.operation("viewer-key-tab");
    assert_eq!(second["activeControl"], "nav-entry");
    assert_eq!(second["controlIndex"], 1);
    assert_eq!(second["panelY"], 0.);
    let down = app.operation("viewer-key-down");
    assert_eq!(down["controlIndex"], 1);
    assert_eq!(down["panelY"], -40.);
    assert_eq!(app.operation("viewer-key-up")["panelY"], 0.);
    assert_eq!(app.operation("viewer-key-pagedown")["controlIndex"], 1);
    let first = app.operation("viewer-key-home");
    assert_eq!(first["controlIndex"], 1);
    assert_eq!(first["panelY"], 0.);
    assert_eq!(app.operation("viewer-key-end")["controlIndex"], 1);
    let back = app.operation("viewer-key-shift-tab");
    assert_eq!(back["controlIndex"], 0);
    assert_eq!(back["panelY"], 0.);
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "nav-tab");
    assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 1);
    assert_eq!(app.operation("viewer-key-enter")["activeControl"], "nav-tab");
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 2);
    assert_eq!(app.operation("viewer-key-space")["activeControl"], "nav-tab");
    assert_eq!(app.operation("viewer-focus-nav-tab")["controlIndex"], 0);
    assert_eq!(app.operation("viewer-key-enter")["activeControl"], "nav-tab");
    assert_eq!(app.operation("viewer-key-ctrl-f")["activeControl"], "search");
    let query = app.operation("viewer-query");
    assert!(query["results"].as_u64().unwrap() > 1);
    assert_eq!(query["emptySearch"], false);
    let cleared = app.operation("viewer-clear-search");
    assert_eq!(cleared["emptySearch"], true);
    assert_eq!(cleared["activeControl"], "search");
    assert_eq!(cleared["results"], query["results"]);
    assert_eq!(app.operation("viewer-key-enter")["results"], 0);
    app.operation("viewer-query");
    app.operation("viewer-focus-nav-entry");
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
    let chosen = app.operation("viewer-key-enter");
    assert_eq!(chosen["hit"], 1);
    assert!(chosen["paintedMarks"].as_u64().unwrap() > 0);
    assert_eq!(app.operation("viewer-query")["paintedMarks"], 0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_search_preserves_the_list_position_until_shorter_content_clamps_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |cmd| {
        cmd.env("BM_READER_SIZE", "1280x720");
    });
    app.operation("");
    app.operation("epub");
    app.operation("reduce");
    app.operation("viewer-key-ctrl-f");
    let results = app.operation("viewer-query");
    assert!(results["results"].as_u64().unwrap() > 20);
    for (x, caret) in [(112, 0), (288, 1)] {
        let edge = app.operation(&format!("viewer-pointer-click-{x}-136"));
        assert_eq!(edge["activeControl"], "search");
        assert_eq!(edge["searchSelection"], json!([caret, caret]));
        assert_eq!(edge["results"], results["results"]);
    }
    assert_eq!(app.operation("viewer-key-shift-up")["searchSelection"], json!([1, 0]));
    assert_eq!(app.operation("viewer-key-shift-down")["searchSelection"], json!([1, 1]));
    app.operation("viewer-focus-nav-entry");
    let end = app.operation("viewer-key-end");
    assert!(end["panelY"].as_f64().unwrap() < -100.);
    app.operation("viewer-key-escape");
    assert_eq!(app.operation("viewer-key-ctrl-f")["panelY"], end["panelY"]);
    app.operation("viewer-query-padded");
    let same = app.operation("viewer-key-enter");
    assert_eq!(same["panelY"], end["panelY"]);
    assert_eq!(same["results"], results["results"]);
    assert_eq!(same["activeControl"], "search");
    assert_eq!(app.operation("viewer-chapters")["panelY"], end["panelY"]);
    app.operation("viewer-key-ctrl-f");
    app.operation("viewer-query-other");
    let changed = app.operation("viewer-key-enter");
    assert!(changed["results"].as_u64().unwrap() > results["results"].as_u64().unwrap());
    assert_eq!(changed["panelY"], end["panelY"]);
    app.operation("viewer-focus-nav-entry");
    app.operation("viewer-key-end");
    let next = app.operation("viewer-key-tab");
    assert_eq!(next["controlIndex"], 1);
    assert_eq!(next["panelY"], 0.);
    app.operation("viewer-key-end");
    app.operation("viewer-key-ctrl-f");
    app.operation("viewer-query-blank");
    let blank = app.operation("viewer-key-enter");
    assert_eq!(blank["emptySearch"], true);
    assert_eq!(blank["panelY"], 0.);
    assert_eq!(blank["results"], 0);
    assert_eq!(blank["navigationFrames"], 0);
    app.operation("full-motion");
    app.operation("viewer-focus-nav-tab");
    let contents = app.operation("viewer-key-enter");
    assert_eq!(contents["contents"], true);
    assert!(contents["navigationFrames"].as_u64().unwrap() > 0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_sides_keep_independent_offsets_and_allow_selection_without_turning() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    let opened = app.operation("viewer-chapters");
    app.operation("viewer-focus-nav-entry");
    let left = app.operation("viewer-key-end");
    assert!(left["sides"]["leftY"].as_f64().unwrap() < -60_000.);
    app.operation("viewer-focus-settings");
    let both = app.operation("viewer-key-enter");
    assert_eq!(both["sides"]["inset"], json!([340., 340.]));
    assert_eq!(both["page"]["rect"], opened["page"]["rect"]);
    let bottom = app.operation("viewer-key-end");
    assert!(bottom["sides"]["rightY"].as_f64().unwrap() < -100.);
    assert_eq!(bottom["sides"]["leftY"], left["sides"]["leftY"]);
    let selected = app.operation("viewer-drag-text");
    assert_eq!(selected["selection"], true);
    assert_eq!(selected["selectionLength"], "아직 가게들이 문".chars().count());
    assert_eq!(selected["sides"], bottom["sides"]);
    assert!(selected["selectionLayer"].is_number());
    let submenu = app.operation("selection-search");
    assert_eq!(submenu["lookupLevel"], 2);
    assert_eq!(submenu["selectionLayer"], selected["selectionLayer"]);
    assert_eq!(app.operation("viewer-key-escape")["lookupLevel"], 1);
    let returned = app.operation("viewer-key-escape");
    assert_eq!(returned["selection"], false);
    assert_eq!(returned["sides"], bottom["sides"]);
    assert!(returned["selectionLayer"].is_null());
    assert_eq!(app.operation("viewer-drag-again")["selectionLayer"], selected["selectionLayer"]);
    app.operation("viewer-key-escape");
    app.operation("viewer-focus-close-panel");
    let right = app.operation("viewer-key-enter");
    assert_eq!(right["sides"]["inset"], json!([0., 340.]));
    assert_eq!(right["sides"]["rightY"], bottom["sides"]["rightY"]);
    app.operation("viewer-toc");
    app.operation("viewer-focus-dismiss");
    let nav = app.operation("viewer-key-space");
    assert_eq!(nav["sides"]["inset"], json!([340., 0.]));
    app.operation("settings");
    let closed = app.operation("viewer-key-escape");
    assert_eq!(closed["sides"]["inset"], json!([0., 0.]));
    assert_eq!(closed["saved"], opened["saved"]);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_scroll_distinguishes_a_repeated_toolbar_choice_from_the_settings_radio() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    for op in ["", "sample-cbz", "first", "reduce", "scroll"] { app.operation(op); }
    assert_eq!(app.operation("auto-scroll")["running"], true);
    app.operation("viewer-focus-read_mode_scroll");
    assert_eq!(app.operation("viewer-key-enter")["running"], true);
    app.operation("settings");
    app.operation("viewer-focus-direction");
    app.operation("viewer-key-tab");
    let changed = app.operation("viewer-key-enter");
    assert_eq!(changed["running"], true);
    assert_eq!(changed["comic"]["position"]["rtl"], true);
    app.operation("viewer-focus-setting-mode");
    for index in 1..=3 {
        assert_eq!(app.operation("viewer-key-tab")["controlIndex"], index);
    }
    let stopped = app.operation("viewer-key-enter");
    assert_eq!(stopped["running"], false);
    assert_eq!(stopped["scroll"], true);
    assert_eq!(stopped["settings"], true);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_scroll_aligns_the_chosen_thumbnail_and_respects_a_second_click() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    for (book, y, label, top) in [("epub", 821., 0, 0.), ("pdf", 779., 1, 10.)] {
        for op in [book, "first", "reduce", "scroll"] { app.operation(op); }
        for index in [label, 1] {
            let at = app.operation("viewer-pointer-click-230-839");
            assert_eq!(at["scrollY"], y, "{book}");
            assert_eq!(at["page"]["index"], index, "{book}");
        }
        assert_eq!(app.operation("viewer-pointer-click-152-839")["scrollY"], top, "{book}");
        assert_eq!(app.operation("viewer-key-home")["scrollY"], 0.);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_scroll_labels_use_the_section_edges_without_moving_bookmarks_or_resume() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    for (book, boundary) in [("epub", 824), ("pdf", 568)] {
        for op in [book, "first", "reduce", "scroll"] { app.operation(op); }
        let before = app.operation(&format!("viewer-scroll-to-{}", boundary - 1));
        assert_eq!(before["page"]["index"], 0, "{book}");
        let after = app.operation(&format!("viewer-scroll-to-{boundary}"));
        assert_eq!(after["page"]["index"], 1, "{book}");
        assert_eq!(after["scrollY"], boundary as f64, "{book}");
        let (target, label) = if book == "epub" { (boundary - 1, 0) } else { (boundary, 1) };
        app.operation(&format!("viewer-scroll-to-{target}"));
        app.operation("bookmark");
        app.operation("viewer-key-end");
        for op in ["first-bookmark", book] {
            let at = app.operation(op);
            assert!((at["scrollY"].as_f64().unwrap() - target as f64).abs() < 0.01, "{book} {op}");
            assert_eq!(at["page"]["index"], label, "{book} {op}");
            app.operation("close");
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_pdf_scroll_uses_the_viewport_and_recovers_a_partially_visible_page() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |c| {
        c.env("BM_WIDTH", "1280").env("BM_HEIGHT", "900");
    });
    let mut app = launch();
    for op in ["", "pdf", "first", "reduce", "scroll"] { app.operation(op); }
    let down = app.operation("viewer-key-down");
    assert_eq!(down["scrollMax"], 4637.);
    assert_eq!(down["scrollY"], 721.);
    assert_eq!(down["page"]["index"], 1);
    assert_eq!(down["comic"]["sheets"], json!([0, 1]));
    app.operation("bookmark");
    assert_eq!(app.operation("viewer-key-down")["page"]["index"], 2);
    let at = app.operation("first-bookmark");
    assert!((at["scrollY"].as_f64().unwrap() - 721.).abs() < 0.01);
    assert_eq!(at["page"]["index"], 1);
    app.operation("close");
    let reopened = app.operation("pdf");
    assert!((reopened["scrollY"].as_f64().unwrap() - 721.).abs() < 0.01);
    app.operation("viewer-key-home");
    app.operation("toggle-tray");
    for (next, previous) in [("shift-down", "shift-up"), ("shift-pagedown", "shift-pageup")] {
        assert_eq!(app.operation(&format!("viewer-key-{next}"))["scrollY"], down["scrollY"]);
        assert_eq!(app.operation(&format!("viewer-key-{previous}"))["scrollY"], 0.);
    }
    let hidden = app.operation("viewer-key-down");
    assert_eq!(hidden["scrollY"], down["scrollY"]);
    assert_eq!(hidden["scrollMax"], down["scrollMax"]);
    let end = app.operation("viewer-key-end");
    assert_eq!(end["scrollY"], end["scrollMax"]);
    let tray = app.operation("toggle-tray");
    assert_eq!(tray["scrollY"], end["scrollY"]);
    let immersive = app.operation("immersive");
    assert_eq!(immersive["scrollMax"], end["scrollMax"]);
    assert_eq!(immersive["scrollY"], end["scrollY"]);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_middle_click_toggles_once_on_release_and_skips_epub_controls() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |c| {
        c.env("BM_WIDTH", "1280").env("BM_HEIGHT", "900");
    });
    let mut app = launch();
    for op in ["", "epub", "first", "reduce", "optimized", "next"] { app.operation(op); }
    for (op, count) in [
        ("press-link", 0), ("release-link", 0),
        ("press-picture", 0), ("release-picture", 0),
        ("press-body", 0), ("release-link", 0), ("release-body", 0),
        ("press-link", 0), ("release-body", 0),
        ("press-body", 0), ("release-body", 1), ("release-body", 0),
    ] {
        let report = app.operation(&format!("viewer-middle-{op}"));
        assert_eq!(report["fullscreenRequests"], count, "{op}");
        assert_eq!(report["page"]["index"], 1, "{op}");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn epub_audio_picker_keyboard_and_volume_stay_in_the_audio_panel() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let mut zip = zip::ZipWriter::new(File::create(books.join("walk.epub")).unwrap());
    let mut add = |name: &str, bytes: &[u8]| {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    };
    add("META-INF/container.xml", br#"<container><rootfile full-path="book.opf"/></container>"#);
    add("book.opf", br#"<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="a"/></spine></package>"#);
    add("a.xhtml", br#"<body><h2>Reader</h2>
        <audio controls="controls" loop="loop" title="First" src="silent.wav"></audio>
        <audio controls="controls" loop="loop" title="Second" src="silent.wav"></audio>
        <audio controls="controls" loop="loop" title="Third" src="silent.wav"></audio>
        <p style="break-before:page">Next</p></body>"#);
    add("silent.wav", &fs::read(books.join("오디오 1.wav")).unwrap());
    zip.finish().unwrap();
    let mut app = App::launch_configured(home.path(), &["--folder", books.to_str().unwrap(),
        "--reader-check", manifest.to_str().unwrap()], |cmd| { cmd.env("BM_READER_SIZE", "820x560"); });
    for op in ["", "epub", "first", "single"] { app.operation(op); }
    let lamp = app.operation("viewer-focus-epub-audio");
    assert_eq!(lamp["sound"]["count"], 3);
    assert_eq!(lamp["activeControl"], "epub-audio");
    assert_eq!(lamp["controlX"], 783.);
    assert_eq!(lamp["controlY"], 374.);
    let opened = app.operation("viewer-key-enter");
    assert_eq!(opened["sound"]["menu"], true);
    assert_eq!(opened["activeControl"], "epub-audio");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "audio-close");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "cue-play");
    let stopped = app.operation("viewer-key-space");
    assert_eq!(stopped["sound"]["manual"], true);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "cue-pick");
    let open = app.operation("viewer-key-enter");
    assert_eq!(open["sound"]["cursor"], 0);
    assert_eq!(open["trackBounds"][2], 262.);
    assert_eq!(open["trackBounds"][3], 117.);
    assert_eq!(app.operation("viewer-key-enter")["sound"]["manual"], true);
    app.operation("viewer-key-down");
    assert_eq!(app.operation("viewer-key-end")["sound"]["cursor"], 2);
    let cancel = app.operation("viewer-key-escape");
    assert_eq!(cancel["sound"]["menu"], true);
    assert_eq!(cancel["sound"]["index"], 0);
    assert_eq!(app.operation("viewer-key-t")["sound"]["index"], 2);
    assert_eq!(app.operation("viewer-key-up")["sound"]["cursor"], 2);
    assert_eq!(app.operation("viewer-key-home")["sound"]["cursor"], 0);
    let check = app.operation("viewer-key-tab");
    assert_eq!(check["activeControl"], "cue-auto");
    assert_eq!(check["sound"]["index"], 2);
    assert_eq!(app.operation("viewer-key-enter")["sound"]["opts"]["autoplay"], true);
    assert_eq!(app.operation("viewer-key-space")["sound"]["opts"]["autoplay"], false);
    let check_x = check["controlX"].as_f64().unwrap().round() as u32;
    let check_y = check["controlY"].as_f64().unwrap().round() as u32;
    let label = app.operation(&format!("viewer-pointer-click-{}-{check_y}", check_x + 25));
    assert_eq!(label["sound"]["opts"]["autoplay"], true);
    let checkbox = app.operation(&format!("viewer-pointer-click-{check_x}-{check_y}"));
    assert_eq!(checkbox["sound"]["opts"]["autoplay"], false);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "cue-mute");
    assert_eq!(app.operation("viewer-key-space")["sound"]["opts"]["muted"], true);
    let slider = app.operation("viewer-key-tab");
    assert_eq!(slider["activeControl"], "cue-volume");
    let x = slider["controlX"].as_f64().unwrap().round() as u32;
    let y = slider["controlY"].as_f64().unwrap().round() as u32;
    let mut volume = |key: &str| {
        let report = app.operation(key);
        assert_eq!(report["activeControl"], "cue-volume");
        assert_eq!(report["sound"]["opts"]["muted"], false);
        assert_eq!(report["page"]["index"], lamp["page"]["index"]);
        (report["sound"]["opts"]["volume"].as_f64().unwrap() * 100.).round() as u32
    };
    assert_eq!(volume("viewer-key-end"), 100);
    assert_eq!(volume("viewer-key-down"), 99);
    assert_eq!(volume("viewer-key-pagedown"), 89);
    assert_eq!(volume("viewer-key-home"), 0);
    assert_eq!(volume(&format!("viewer-pointer-click-{x}-{y}")), 50);
    assert_eq!(app.operation("viewer-key-escape")["sound"]["menu"], false);
    let opened = app.operation("viewer-pointer-click-783-374");
    assert_eq!(opened["sound"]["menu"], true);
    let tray = app.operation("viewer-pointer-click-787-539");
    assert_eq!(tray["sound"]["menu"], false);
    let bottom = app.operation("viewer-focus-epub-audio");
    assert_eq!(bottom["controlY"], 524.);
    assert_eq!(app.operation("viewer-pointer-click-783-524")["sound"]["menu"], true);
    let picker = app.operation("viewer-focus-cue-pick");
    let field = (picker["controlX"].as_f64().unwrap().round() as u32, picker["controlY"].as_f64().unwrap().round() as u32);
    let choice = app.operation(&format!("viewer-pointer-click-{}-{}", field.0, field.1));
    assert_eq!(choice["sound"]["cursor"], 2);
    let y = choice["trackBounds"][1].as_f64().unwrap().round() as u32 + 58;
    let second = app.operation(&format!("viewer-pointer-click-{}-{y}", field.0));
    assert_eq!(second["sound"]["index"], 1);
    assert_eq!(second["sound"]["menu"], false);
    assert_eq!(app.operation("viewer-pointer-click-783-524")["sound"]["menu"], true);
    assert_eq!(app.operation("viewer-pointer-click-783-524")["sound"]["menu"], false);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn epub_external_confirmation_defaults_to_cancel_and_restores_the_selected_link() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |c| {
        c.env("BM_WIDTH", "1280").env("BM_HEIGHT", "900");
    });
    let path = home.path().join("books/walk.epub");
    let mut book = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, body) in [
        ("mimetype", "application/epub+zip"),
        ("META-INF/container.xml", r#"<container><rootfile full-path="book.opf"/></container>"#),
        ("book.opf", r#"<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#),
        ("a.xhtml", r#"<body><p><a href="https://example.org/one">참고 링크</a></p><p><a href="https://example.org/two">다음 링크</a></p></body>"#),
    ] {
        book.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        book.write_all(body.as_bytes()).unwrap();
    }
    book.finish().unwrap();
    let mut app = launch();
    for op in ["", "epub", "first", "reduce", "optimized", "viewer-toc", "viewer-focus-settings"] {
        app.operation(op);
    }
    let mut key = |op: &str| app.operation(&format!("viewer-key-{op}"));
    assert_eq!(key("tab")["activeControl"], "epub-site");
    assert_eq!(key("enter")["activeControl"], "site-cancel");
    let cancelled = key("enter");
    assert_eq!(cancelled["activeControl"], "epub-site");
    assert_eq!(cancelled["controlIndex"], 0);
    assert_eq!(key("tab")["controlIndex"], 1);
    assert_eq!(key("enter")["activeControl"], "site-cancel");
    assert_eq!(key("shift-tab")["activeControl"], "site-open");
    let dismissed = key("escape");
    assert_eq!(dismissed["activeControl"], "epub-site");
    assert_eq!(dismissed["controlIndex"], 1);
    assert_eq!(dismissed["page"]["index"], 0);
    assert_eq!(key("tab")["activeControl"], "page-input");
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn epub_links_follow_toolbar_and_illustrations_in_tab_order() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |c| {
        c.env("BM_WIDTH", "1280").env("BM_HEIGHT", "900");
    });
    let mut app = launch();
    for op in ["", "epub", "first", "reduce", "optimized", "next", "viewer-toc"] { app.operation(op); }
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "pin");
    app.operation("viewer-focus-settings");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "epub-illustration");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "epub-link");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "page-input");
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "epub-link");
    let linked = app.operation("viewer-key-enter");
    assert_eq!(linked["page"]["index"], 2);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "epub-illustration");
    let back = app.operation("epub-return");
    assert_eq!(back["page"]["index"], 1);
    assert_eq!(app.operation("epub-tap-link")["page"]["index"], linked["page"]["index"]);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_picture_preview_keeps_intrinsic_size_and_returns_to_the_same_illustration() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |c| {
        c.env("BM_WIDTH", "1280").env("BM_HEIGHT", "900");
    });
    let mut app = launch();
    for op in ["", "epub", "first", "reduce", "optimized", "next"] { app.operation(op); }
    let focused = app.operation("viewer-focus-epub-illustration");
    assert_eq!(focused["activeControl"], "epub-illustration");
    let photo = app.operation("viewer-key-enter");
    assert_eq!(photo["picture"]["w"], 720.);
    assert_eq!(photo["picture"]["h"], 190.);
    assert_eq!(photo["activeControl"], "epub-illustration");
    for (key, target) in [("tab", "epub-link"), ("tab", "page-input"), ("shift-tab", "epub-link"),
        ("shift-tab", "epub-illustration")] {
        let result = app.operation(&format!("viewer-key-{key}"));
        assert_eq!(result["activeControl"], target);
        assert_eq!(result["picture"], photo["picture"]);
        assert_eq!(result["page"], focused["page"]);
    }
    app.operation("viewer-focus-epub-photo-close");
    let closed = app.operation("viewer-key-space");
    assert!(closed["picture"].is_null());
    assert_eq!(closed["activeControl"], "epub-illustration");
    assert_eq!(closed["controlIndex"], focused["controlIndex"]);
    assert_eq!(closed["page"], focused["page"]);
    assert_eq!(app.operation("viewer-key-space")["picture"], photo["picture"]);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "epub-link");
    let exit = app.operation("viewer-key-escape");
    assert_eq!(exit["closed"], true);
    assert_eq!(exit["page"], focused["page"]["index"]);
    let reopened = app.operation("epub");
    assert_eq!(reopened["page"]["index"], focused["page"]["index"]);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_controls_keep_focus_and_do_not_turn_the_page_behind_the_panel() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("epub");
    app.operation("reduce");
    assert_eq!(app.operation("viewer-key-ctrl-f")["activeControl"], "search");
    for id in ["close-panel", "nav-tab", "nav-tab", "nav-tab", "pin"] {
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], id);
    }
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "nav-tab");
    app.operation("find");
    let again = app.operation("viewer-key-ctrl-f");
    assert_eq!(again["searchSelected"], true);
    assert_eq!(again["activeControl"], "search");
    app.operation("viewer-key-escape");
    app.operation("viewer-focus-settings");
    let open = app.operation("viewer-key-space");
    assert_eq!(open["settings"], true);
    for op in ["viewer-key-right", "viewer-key-end", "viewer-key-2"] {
        let after = app.operation(op);
        assert_eq!(after["saved"], open["saved"]);
        assert_eq!(after["prefs"]["mode"], open["prefs"]["mode"]);
    }
    app.operation("viewer-focus-dismiss");
    for id in ["setting-mode", "setting-mode", "setting-mode", "setting-mode", "paper-select"] {
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], id);
    }
    assert_eq!(app.operation("viewer-key-enter")["paperOpen"], true);
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 0);
    let second = app.operation("viewer-key-tab");
    assert_eq!(second["activeControl"], "paper");
    assert_eq!(second["controlIndex"], 1);
    let scrolled = app.operation("viewer-key-down");
    assert_eq!(scrolled["controlIndex"], 1);
    assert_eq!(scrolled["dropdownY"], -40.);
    assert_eq!(scrolled["panelY"], second["panelY"]);
    assert_eq!(app.operation("viewer-key-up")["dropdownY"], 0.);
    let picked = app.operation("viewer-key-enter");
    assert_eq!(picked["paper"], 1);
    assert_eq!(picked["paperOpen"], false);
    assert_eq!(picked["activeControl"], "paper-select");
    app.operation("paper-default");
    app.operation("viewer-focus-type-range");
    let range = app.operation("viewer-key-tab");
    assert_eq!(range["activeControl"], "type-range");
    assert!(range["panelY"].as_f64().unwrap() < 0.);
    assert!(range["controlY"].as_f64().unwrap() < range["viewport"][1].as_f64().unwrap());
    app.operation("viewer-focus-dismiss");
    assert_eq!(app.operation("viewer-key-enter")["settings"], false);
    assert_eq!(app.operation("viewer-key-tab")["toolbar"], false);
    assert_eq!(app.operation("viewer-key-tab")["toolbar"], true);
    app.operation("close");
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_zoom_tracks_outside_the_popup_and_uses_a_full_page_step_for_comics() {
    for (kind, size, start, end, dragged, step) in [
        ("sample-txt", "1280x900", "638-63", "663-193", 180, 10),
        ("sample-cbz", "820x560", "239-106", "263-236", 175, 5),
    ] {
        let home = tempfile::tempdir().unwrap();
        let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |cmd| {
            cmd.env("BM_READER_SIZE", size);
        });
        app.operation("");
        if kind == "sample-cbz" { app.operation("appearance-english"); }
        app.operation(kind);
        app.operation("reduce");
        app.operation("zoom-menu");
        let held = app.operation(&format!("viewer-pointer-press-{start}"));
        assert_eq!(held["activeControl"], "zoom-range", "{kind}");
        assert_eq!(held["prefs"]["zoom"], 100, "{kind}");
        for action in ["drag", "release"] {
            let change = app.operation(&format!("viewer-pointer-{action}-{end}"));
            assert_eq!(change["prefs"]["zoom"], dragged, "{kind} {action}");
        }
        assert_eq!(app.operation("viewer-key-right")["prefs"]["zoom"], dragged + step);
        assert_eq!(app.operation("viewer-key-pageup")["prefs"]["zoom"], dragged + step + 50);
        assert_eq!(app.operation("viewer-key-pagedown")["prefs"]["zoom"], dragged + step);
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], "reset-zoom");
        assert_eq!(app.operation("viewer-key-enter")["prefs"]["zoom"], 100);
        app.operation("viewer-key-escape");
        app.operation("close");
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_spreads_keep_the_selected_leaf_in_the_position_bar_and_single_page_mode() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    let check = |view: Value, start: usize, selected: usize| {
        assert_eq!(view["saved"], start, "{}", view["stage"]);
        assert_eq!(view["comic"]["position"]["typed"], selected, "{}", view["stage"]);
        assert_eq!(view["comic"]["position"]["draft"], selected, "{}", view["stage"]);
    };
    app.operation("");
    app.operation("sample-cbz");
    app.operation("spread");
    for effect in ["turn-none", "turn-fade", "turn-slide", "turn-page"] {
        app.operation(effect);
        app.operation("first");
        check(app.operation("viewer-key-right"), 1, 1);
        check(app.operation("next"), 3, 3);
        check(app.operation("viewer-key-left"), 1, 2);
        check(app.operation("single"), 2, 2);
        check(app.operation("spread"), 1, 2);
    }
    app.operation("first");
    app.operation("position-g");
    app.operation("position-input");
    check(app.operation("position-enter"), 1, 2);
    check(app.operation("single"), 2, 2);
    app.operation("close");
    app.operation("pdf");
    app.operation("spread");
    app.operation("viewer-focus-scrubber");
    check(app.operation("viewer-key-right"), 0, 1);
    check(app.operation("viewer-key-right"), 2, 2);
    check(app.operation("viewer-key-left"), 0, 1);
    check(app.operation("single"), 1, 1);
    app.operation("auto-mode");
    app.operation("next");
    check(app.operation("previous"), 0, 1);
    app.operation("spread");
    app.operation("next");
    check(app.operation("previous"), 0, 0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_immersive_light_follows_pdf_wrappers_and_both_halves_of_a_wide_comic() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "spread.cbz", 3, |command| {
        command.env("BM_READER_SIZE", "1280x900");
        let mut writer = zip::ZipWriter::new(File::create(home.path().join("books/spread.cbz")).unwrap());
        for (i, (width, height)) in [(1600, 800), (840, 1170), (840, 1218), (1511, 831)].into_iter().enumerate() {
            let image = image::RgbaImage::from_fn(width, height, |x, _| {
                image::Rgba(if x < width / 2 { [225, 10, 25, 255] } else { [25, 44, 225, 255] })
            });
            let mut bytes = Cursor::new(Vec::new());
            image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            writer.start_file(format!("{i}.png"), zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(bytes.get_ref()).unwrap();
        }
        writer.finish().unwrap();
    });
    let widths = |v: &Value| v["ambient"]["frames"].as_array().unwrap().iter()
        .map(|frame| frame["w"].as_f64().unwrap()).collect::<Vec<_>>();
    app.operation("");
    app.operation("pdf");
    assert_eq!(widths(&app.operation("immersive")), [412.]);
    assert_eq!(widths(&app.operation("scroll"))[0], 549.);
    assert_eq!(widths(&app.operation("viewer-key-7"))[0], 1206.);
    assert_eq!(widths(&app.operation("zoom"))[0], 1246.);
    assert_eq!(app.operation("solid")["ambient"]["cached"], 0);
    app.operation("close");
    app.operation("sample-cbz");
    app.operation("immersive");
    let wide = app.operation("turn-page");
    assert_eq!(widths(&wide), [1252.]);
    assert_eq!(wide["ambient"]["frames"][0]["h"], 628.);
    let turning = app.operation("hold-lower");
    assert_eq!(turning["held"], true);
    assert_eq!(turning["turnCoverage"], json!([true, true, true, true]));
    assert_eq!(turning["turnClip"], json!([1252., 663.]));
    assert_eq!(app.operation("undo-drag")["saved"], 0);
    let pair = app.operation("curl-next");
    assert_eq!(widths(&pair), [478., 460.]);
    assert_eq!(pair["page"]["rect"]["h"], 663.);
    let wide_mode = app.operation("viewer-key-7");
    assert_eq!(widths(&wide_mode), [626., 626.]);
    assert_eq!(wide_mode["page"]["rect"]["h"], 663.);
    assert_eq!(app.operation("hold-lower")["turnCoverage"], json!([true, true, true, true]));
    app.operation("undo-drag");
    assert_eq!(app.operation("drag-cancel")["saved"], 1);
    assert_eq!(app.operation("curl-previous")["saved"], 0);
    assert_eq!(app.operation("direction")["comic"]["sheets"], json!([0]));
    assert_eq!(app.operation("curl-next")["comic"]["sheets"], json!([2, 1]));
    let zoomed = app.operation("zoom");
    let fitted = app.operation("viewer-key-9");
    for axis in ["x", "y"] {
        let before = zoomed["ambient"]["frames"][1][axis].as_f64().unwrap();
        let after = fitted["ambient"]["frames"][1][axis].as_f64().unwrap();
        assert!((before - after).abs() <= 0.51, "{axis} {before} -> {after}");
    }
    assert_eq!(app.operation("solid")["ambient"]["cached"], 0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_settings_cycle_background_colors_and_skip_hidden_swatches() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    app.operation("settings");
    app.operation("viewer-focus-background-kind");
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
    let colors = [0x111111, 0x050505, 0xf7f7f7, 0x2b2b2b, 0x101927, 0x101d17, 0x241116, 0xd8c3a0];
    for (i, color) in colors.into_iter().enumerate() {
        let tab = app.operation("viewer-key-tab");
        assert_eq!(tab["activeControl"], "background");
        assert_eq!(tab["controlIndex"], i);
        let chosen = app.operation(if i % 2 == 0 { "viewer-key-enter" } else { "viewer-key-space" });
        assert_eq!(chosen["ambient"]["color"], color);
        assert_eq!(chosen["controlIndex"], i);
    }
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "turn");
    let last = app.operation("viewer-key-shift-tab");
    assert_eq!(last["controlIndex"], 7);
    assert_eq!(last["settingFrames"], 0);
    app.operation("full-motion");
    app.operation("viewer-focus-background-kind");
    app.operation("viewer-key-tab");
    let enabled = app.operation("viewer-key-enter");
    assert_eq!(enabled["ambient"]["enabled"], true);
    assert!(enabled["settingFrames"].as_u64().unwrap() > 0);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "turn");
    app.operation("reduce");
    app.operation("viewer-key-escape");
    assert_eq!(app.operation("viewer-key-right")["ambient"]["enabled"], true);
    app.operation("settings");
    app.operation("viewer-focus-background-kind");
    let restored = app.operation("viewer-key-space");
    assert_eq!(restored["ambient"]["enabled"], false);
    assert_eq!(restored["ambient"]["color"], 0xd8c3a0);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_settings_pdf_normalizes_theme_colors_without_resetting_the_viewport() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    for format in ["pdf", "sample-cbz"] {
        app.operation(format);
        app.operation("reduce");
        let top = app.operation("viewer-key-7");
        let reading = app.operation("scroll-by");
        let rect = &reading["page"]["rect"];
        assert_ne!(rect["y"], top["page"]["rect"]["y"], "{format}");
        app.operation("settings");
        app.operation("viewer-focus-background");
        app.operation("viewer-key-tab");
        app.operation("viewer-key-tab");
        let white = app.operation("viewer-key-enter");
        assert_eq!(white["ambient"]["color"], 0xf7f7f7);
        assert_eq!(&white["page"]["rect"], rect);
        if format == "pdf" {
            app.operation("immersive");
            app.operation("viewer-focus-theme");
            let themes = [(0x111111, None), (0x050505, Some(2)), (0x111111, None),
                (0xd8c3a0, Some(4)), (0xf7f7f7, Some(5)), (0x111111, None)];
            for (i, (color, selected)) in themes.into_iter().enumerate() {
                if i > 0 { app.operation("viewer-key-tab"); }
                let view = app.operation(if i % 2 == 0 { "viewer-key-enter" } else { "viewer-key-space" });
                assert_eq!(view["activeControl"], "theme");
                assert_eq!(view["controlIndex"], i + 1);
                assert_eq!(view["ambient"]["enabled"], false);
                assert_eq!(view["ambient"]["color"], color);
                assert_eq!(view["ambient"]["selectedTheme"], json!(selected));
                assert_eq!(&view["page"]["rect"], rect);
            }
        }
        assert_eq!(&app.operation("viewer-key-escape")["page"]["rect"], rect);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_settings_scale_tracks_outside_the_slider_and_keeps_keyboard_focus() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    app.operation("settings");
    app.operation("viewer-show-scale");
    let edge = app.operation("viewer-pointer-click-1073-475");
    assert_eq!(edge["activeControl"], "type-range");
    assert_eq!(edge["textStyle"][0], 100);
    app.operation("viewer-pointer-press-1073-475");
    app.operation("viewer-pointer-drag-1105-475");
    app.operation("viewer-pointer-drag-1149-475");
    let moved = app.operation("viewer-setting-preview");
    assert_eq!(moved["textStyle"][0], 155);
    assert!(moved["pages"].as_u64().unwrap() > edge["pages"].as_u64().unwrap());
    app.operation("viewer-pointer-drag-1167-605");
    assert_eq!(app.operation("viewer-setting-preview")["textStyle"][0], 165);
    assert_eq!(app.operation("viewer-pointer-release-1167-605")["textStyle"][0], 165);
    assert_eq!(app.operation("viewer-key-left")["textStyle"][0], 160);
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
    assert_eq!(app.operation("viewer-key-up")["textStyle"][1], 141);
    app.operation("viewer-key-escape");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_settings_keep_offscreen_font_and_paper_focus_through_page_keys() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |command| {
        command.env("BM_READER_SIZE", "1280x900");
    });
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    app.operation("settings");
    for (control, item, start) in [("paper-select", "paper", 0), ("font-select", "typeface", 1)] {
        if item == "typeface" { app.operation("viewer-show-font"); }
        app.operation(&format!("viewer-focus-{control}"));
        app.operation("viewer-key-enter");
        let first = app.operation("viewer-key-tab");
        assert_eq!(first["activeControl"], item);
        assert_eq!(first["controlIndex"], start);
        assert_eq!(app.operation("viewer-key-tab")["controlIndex"], start + 1);
        let end = app.operation("viewer-key-end");
        assert_eq!(end["activeControl"], item);
        assert_eq!(end["controlIndex"], start + 1);
        assert!(end["dropdownY"].as_f64().unwrap() < 0.);
        let third = app.operation("viewer-key-tab");
        assert_eq!(third["controlIndex"], start + 2);
        assert!(third["controlY"].as_f64().unwrap() > 0.);
        if item == "paper" { assert_eq!(third["dropdownY"], 0.); }
        app.operation("viewer-key-home");
        assert_eq!(app.operation("viewer-key-tab")["controlIndex"], start + 3);
        assert_eq!(app.operation("viewer-key-pagedown")["activeControl"], item);
        assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], start + 2);
        app.operation("viewer-key-pageup");
        app.operation("viewer-key-tab");
        let changed = app.operation("viewer-key-enter");
        assert_eq!(changed["activeControl"], control);
        if item == "paper" {
            assert_eq!(changed["paper"], 3);
            assert_eq!(changed["paperOpen"], false);
        } else {
            assert_eq!(changed["fonts"]["bundled"], 3);
            assert_eq!(changed["fonts"]["open"], true);
            assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
            assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], control);
        }
    }
    app.operation("viewer-key-escape");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_settings_center_offscreen_controls_and_do_not_follow_toolbar_focus() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    app.operation("sample-txt");
    app.operation("reduce");
    app.operation("reader-compact");
    app.operation("settings");
    app.operation("viewer-focus-font-select");
    let range = app.operation("viewer-key-tab");
    assert_eq!(range["activeControl"], "type-range");
    let middle = (range["viewport"][1].as_f64().unwrap() + range["toolbarHeight"].as_f64().unwrap()) / 2.;
    assert!((range["controlY"].as_f64().unwrap() - middle).abs() < 2.);
    let next = app.operation("viewer-key-tab");
    assert_eq!(next["panelY"], range["panelY"]);
    app.operation("viewer-focus-help");
    let settings = app.operation("viewer-key-tab");
    assert_eq!(settings["activeControl"], "settings");
    assert_eq!(settings["panelY"], next["panelY"]);
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "settings");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_voice_notices_focus_the_main_preferences_and_keep_the_open_draft() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("epub");
    let initial = app.operation("reduce");
    app.operation("viewer-focus-speech");
    app.operation("viewer-key-enter");
    app.operation("viewer-focus-tts-voices");
    let open = |app: &mut App, back: usize| {
        assert_eq!(app.operation("viewer-key-enter")["activeControl"], "voice-select");
        for _ in 0..back {
            assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "voice-manage");
        }
        let returned = app.operation("viewer-key-enter");
        assert_eq!(returned["activeControl"], "tts-voices");
        assert_eq!(returned["speech"]["list"], false);
        assert_eq!(returned["page"], initial["page"]);
        app.operation("organize-keys-bar-leave")["work"]["prefs"].clone()
    };
    let model = open(&mut app, 1);
    assert_eq!(model["open"], true);
    assert_eq!(model["page"], 5);
    assert_eq!(app.operation("organize-keys-down")["work"]["prefs"]["page"], 6);
    app.operation("organize-keys-tab");
    app.operation("organize-keys-tab");
    let draft = app.operation("organize-keys-space");
    assert_eq!(draft["work"]["prefs"]["dirty"], true);
    for steps in [2, 3] {
        let api = open(&mut app, steps);
        assert_eq!(api["open"], true);
        assert_eq!(api["page"], 5);
        assert_eq!(api["dirty"], true);
        assert_eq!(api["reports"], draft["work"]["prefs"]["reports"]);
    }
    assert_eq!(app.operation("organize-keys-escape")["work"]["prefs"]["open"], false);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_voice_list_tabs_back_to_the_trigger_and_scrolls_without_changing_the_voice() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    app.operation("epub");
    app.operation("reduce");
    app.operation("viewer-focus-speech");
    app.operation("viewer-key-enter");
    app.operation("speech-fixture");
    app.operation("viewer-focus-tts-voices");
    let menu = app.operation("viewer-key-enter");
    assert_eq!(menu["activeControl"], "voice-select");
    assert_eq!(menu["controlIndex"], 0);
    app.operation("viewer-key-tab");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "tts-auto");
    for (name, index) in [("voice-preview", 0), ("voice-select", 0), ("voice-preview", 1), ("voice-select", 1)] {
        let back = app.operation("viewer-key-shift-tab");
        assert_eq!(back["activeControl"], name);
        assert_eq!(back["controlIndex"], index);
    }
    let start = menu["panelY"].as_f64().unwrap();
    let up = app.operation("viewer-key-up");
    assert!((up["panelY"].as_f64().unwrap() - start - 40.).abs() < 1.);
    let top = app.operation("viewer-key-home");
    assert_eq!(top["panelY"], 0.);
    assert_eq!(top["controlIndex"], 1);
    assert_eq!(top["page"], menu["page"]);
    assert_eq!(app.operation("viewer-key-enter")["activeControl"], "tts-voices");
    let again = app.operation("viewer-key-enter");
    assert_eq!(again["controlIndex"], 1);
    assert!(again["panelY"].as_f64().unwrap() < 0.);
    app.operation("viewer-focus-voice-manage");
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "tts-voices");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "voice-manage");
    assert_eq!(app.operation("viewer-key-end")["activeControl"], "voice-manage");
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "tts-voices");
    app.operation("viewer-key-escape");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_help_topics_share_the_scroll_position_until_the_dialog_reopens() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 12, |c| {
        c.env("BM_READER_SIZE", "820x560");
    });
    app.operation("");
    app.operation("pdf");
    app.operation("reduce");
    app.operation("help");
    app.operation("viewer-focus-help-tab");
    app.operation("viewer-key-tab");
    assert_eq!(app.operation("viewer-key-enter")["help"], 1);
    let end = app.operation("viewer-key-end");
    let bottom = &end["helpScroll"]["offset"];
    assert!(bottom.as_f64().unwrap() > 1000.);
    assert_eq!(bottom, &end["helpScroll"]["max"]);
    assert_eq!(app.operation("viewer-key-enter")["helpScroll"]["offset"], *bottom);
    let settings = app.operation("viewer-key-right");
    assert_eq!(settings["help"], 2);
    assert_eq!(settings["helpScroll"]["offset"], settings["helpScroll"]["max"]);
    let shorter = settings["helpScroll"]["offset"].as_f64().unwrap();
    assert!(shorter > 0. && shorter < bottom.as_f64().unwrap());
    assert_eq!(app.operation("viewer-key-left")["helpScroll"]["offset"], shorter);
    let top = app.operation("viewer-key-home");
    assert_eq!(top["helpScroll"]["offset"], 0.);
    app.operation("viewer-key-down");
    let middle = app.operation("viewer-key-down");
    assert!(middle["helpScroll"]["offset"].as_f64().unwrap() > 0.);
    assert_eq!(app.operation("viewer-key-right")["helpScroll"]["offset"], middle["helpScroll"]["offset"]);
    app.operation("viewer-key-escape");
    let reopened = app.operation("help");
    assert_eq!(reopened["help"], 0);
    assert_eq!(reopened["helpScroll"]["offset"], 0.);
    assert_eq!(reopened["page"], end["page"]);
    app.operation("help-close");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_help_and_speech_menus_keep_a_keyboard_path_and_leave_the_book_in_place() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("epub");
    let initial = app.operation("reduce");
    for name in ["settings", "find", "help"] {
        assert_eq!(app.operation(&format!("viewer-focus-{name}"))["activeControl"], name);
        let opened = app.operation("viewer-key-space");
        match name {
            "settings" => assert_eq!(opened["settings"], true),
            "help" => assert_eq!(opened["help"], 0),
            _ => assert_eq!(opened["panel"], true),
        }
        let closed = app.operation("viewer-key-escape");
        assert_eq!(closed["activeControl"], name);
        assert_eq!(closed["page"], initial["page"]);
    }
    app.operation("viewer-key-enter");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "dismiss");
    for index in 0..5 {
        let tab = app.operation("viewer-key-tab");
        assert_eq!(tab["activeControl"], "help-tab");
        assert_eq!(tab["controlIndex"], index);
        assert_eq!(tab["help"], 0);
    }
    assert_eq!(app.operation("viewer-key-enter")["help"], 4);
    assert_eq!(app.operation("viewer-key-left")["help"], 3);
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "help");
    app.operation("viewer-focus-speech");
    app.operation("viewer-key-enter");
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "pin");
    let pinned = app.operation("viewer-key-escape");
    assert_eq!(pinned["activeControl"], "pin");
    assert_eq!(pinned["speech"]["open"], false);
    app.operation("viewer-focus-speech");
    app.operation("viewer-key-enter");
    for name in ["tts-play", "tts-next", "tts-rate", "tts-voices", "tts-auto", "tts-close",
        "epub-link", "page-input", "scrubber", "collapse", "tray"] {
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], name);
    }
    let first = app.operation("viewer-key-escape");
    assert_eq!(first["speech"]["open"], false);
    assert_eq!(first["activeControl"], "tray");
    assert_eq!(first["controlIndex"], 0);
    let second = app.operation("viewer-key-tab");
    assert_eq!(second["activeControl"], "tray");
    assert_eq!(second["controlIndex"], 1);
    assert_eq!(second["page"], initial["page"]);
    app.operation("viewer-focus-speech");
    let speech = app.operation("viewer-key-enter");
    assert_eq!(speech["speech"]["open"], true);
    for key in ["viewer-key-right", "viewer-key-end", "viewer-key-ctrl-f"] {
        let protected = app.operation(key);
        assert_eq!(protected["page"], speech["page"]);
        assert_eq!(protected["panel"], false);
    }
    for name in ["tts-play", "tts-next", "tts-rate"] {
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], name);
    }
    assert_eq!(app.operation("viewer-key-enter")["speech"]["speed"], true);
    let slider = app.operation("viewer-key-tab");
    assert_eq!(slider["activeControl"], "tts-rate-range");
    let x = slider["controlX"].as_f64().unwrap().round() as i32;
    let top = slider["controlY"].as_f64().unwrap().round() as i32 - 56;
    for (action, dx, offset, rate) in [("press", 0, 75, 1.), ("drag", 0, 52, 1.3),
        ("drag", -115, 33, 1.7), ("release", -115, 33, 1.7)] {
        let held = app.operation(&format!("viewer-pointer-{action}-{}-{}", x + dx, top + offset));
        assert_eq!(held["speech"]["rate"], rate, "{action} y={offset}");
    }
    for (offset, rate) in [(0, 2.), (31, 1.7), (62, 1.1), (87, 0.7), (92, 0.7), (108, 0.5)] {
        let click = app.operation(&format!("viewer-pointer-click-{x}-{}", top + offset));
        assert_eq!(click["speech"]["rate"], rate, "click y={offset}");
        assert_eq!(click["activeControl"], "tts-rate-range");
    }
    for (key, rate) in [("pageup", 0.7), ("pagedown", 0.6), ("end", 2.), ("pagedown", 1.9),
        ("home", 0.5), ("pageup", 0.7), ("pageup", 0.9), ("left", 1.), ("right", 0.9)] {
        let change = app.operation(&format!("viewer-key-{key}"));
        assert_eq!(change["speech"]["rate"], rate, "{key}");
        assert_eq!(change["page"], speech["page"]);
    }
    assert_eq!(app.operation("viewer-key-escape")["speech"]["open"], false);
    app.operation("viewer-focus-speech");
    app.operation("viewer-key-enter");
    app.operation("viewer-focus-tts-rate");
    app.operation("viewer-key-enter");
    app.operation("viewer-key-tab");
    assert_eq!(app.operation("viewer-key-left")["speech"]["rate"], 1.);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "tts-voices");
    app.operation("speech-fixture");
    assert_eq!(app.operation("viewer-key-enter")["speech"]["list"], true);
    let preview = app.operation("viewer-key-tab");
    assert_eq!(preview["activeControl"], "voice-preview");
    assert_eq!(preview["controlIndex"], 0);
    assert!(preview["panelY"].as_f64().unwrap() < 0.);
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "tts-voices");
    app.operation("viewer-key-enter");
    app.operation("viewer-key-tab");
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "tts-auto");
    assert_eq!(app.operation("viewer-key-escape")["speech"]["open"], false);
    app.operation("viewer-focus-speech");
    app.operation("viewer-key-enter");
    app.operation("speech-style");
    app.operation("viewer-focus-tts-styles");
    app.operation("viewer-key-enter");
    app.operation("viewer-focus-role-field");
    assert_eq!(app.operation("viewer-key-down")["speech"]["menu"], serde_json::json!([0, 0]));
    assert_eq!(app.operation("viewer-key-end")["speech"]["menu"], serde_json::json!([0, 6]));
    assert_eq!(app.operation("viewer-key-right")["speech"]["menu"], serde_json::json!([0, 6]));
    let cancel = app.operation("viewer-key-escape");
    assert_eq!(cancel["activeControl"], "role-field");
    assert_eq!(cancel["speech"]["preset"], 0);
    assert!(cancel["speech"]["menu"].is_null());
    app.operation("viewer-key-enter");
    assert_eq!(app.operation("viewer-key-down")["speech"]["menu"], serde_json::json!([0, 1]));
    assert_eq!(app.operation("viewer-key-enter")["speech"]["preset"], 1);
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
    app.operation("viewer-key-up");
    assert_eq!(app.operation("viewer-key-pagedown")["speech"]["menu"], serde_json::json!([1, 8]));
    assert_eq!(app.operation("viewer-key-end")["speech"]["menu"], serde_json::json!([1, 10]));
    assert_eq!(app.operation("viewer-key-pageup")["speech"]["menu"], serde_json::json!([1, 2]));
    let next = app.operation("viewer-key-tab");
    assert!(next["speech"]["menu"].is_null());
    assert_eq!(next["speech"]["voice0"], 0);
    assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 1);
    app.operation("viewer-key-space");
    assert_eq!(app.operation("viewer-key-a")["speech"]["menu"], serde_json::json!([1, 1]));
    app.operation("viewer-key-escape");
    app.operation("viewer-key-f4");
    assert_eq!(app.operation("viewer-key-l")["speech"]["menu"], serde_json::json!([1, 7]));
    assert_eq!(app.operation("viewer-key-space")["speech"]["voice0"], 7);
    assert_eq!(app.operation("viewer-key-f4")["speech"]["menu"], serde_json::json!([1, 7]));
    assert!(app.operation("viewer-key-alt-up")["speech"]["menu"].is_null());
    app.operation("viewer-focus-role-adv");
    assert_eq!(app.operation("viewer-key-enter")["speech"]["advanced"][0], true);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "role-range");
    let speed = app.operation("viewer-key-right");
    assert!((speed["speech"]["speed0"].as_f64().unwrap() - 0.95).abs() < 0.001);
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
    let pause = app.operation("viewer-key-left");
    assert!((pause["speech"]["pause0"].as_f64().unwrap() - 0.44).abs() < 0.001);
    app.operation("viewer-focus-role-on");
    assert_eq!(app.operation("viewer-key-space")["speech"]["dialogue"], false);
    let radio = app.operation("viewer-focus-effects");
    assert_eq!(radio["controlIndex"], 1);
    assert_eq!(app.operation("viewer-key-right")["speech"]["effects"], "skip");
    assert_eq!(app.operation("viewer-key-down")["speech"]["effects"], "original");
    assert_eq!(app.operation("viewer-key-up")["speech"]["effects"], "skip");
    let steps = app.operation("viewer-key-tab");
    assert_eq!(steps["activeControl"], "role-range");
    assert_eq!(steps["controlIndex"], 8);
    assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], 2);
    assert_eq!(app.operation("viewer-key-left")["speech"]["effects"], "shorten");
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 6);
    assert_eq!(app.operation("viewer-key-pagedown")["speech"]["ranges"][6], 12);
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 7);
    assert_eq!(app.operation("viewer-key-pageup")["speech"]["ranges"][7], 6);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "fx-soften");
    assert_eq!(app.operation("viewer-key-space")["speech"]["soften"], false);
    app.operation("viewer-focus-role-field");
    let manual = app.operation("viewer-key-enter");
    assert_eq!(manual["speech"]["preset"], 7);
    assert_eq!(manual["speech"]["menu"], serde_json::json!([0, 0]));
    app.operation("viewer-key-end");
    assert_eq!(app.operation("viewer-key-down")["speech"]["menu"], serde_json::json!([0, 6]));
    assert_eq!(app.operation("viewer-key-escape")["speech"]["preset"], 7);
    app.operation("viewer-focus-role-import");
    assert_eq!(app.operation("speech-import-invalid")["speech"]["importError"], true);
    let import = app.operation("speech-import-style");
    assert_eq!(import["speech"]["importError"], false);
    assert_eq!(import["speech"]["voice0"], 11);
    assert_eq!(import["speech"]["custom"], true);
    app.operation("viewer-focus-role-field");
    app.operation("viewer-key-tab");
    assert_eq!(app.operation("viewer-key-enter")["speech"]["menu"], serde_json::json!([1, 11]));
    assert_eq!(app.operation("viewer-key-enter")["speech"]["custom"], true);
    let failed = app.operation("speech-import-large");
    assert_eq!(failed["speech"]["importError"], true);
    assert_eq!(failed["speech"]["custom"], true);
    app.operation("viewer-focus-role-clear");
    let removed = app.operation("viewer-key-enter");
    assert_eq!(removed["speech"]["voice0"], 7);
    assert_eq!(removed["speech"]["custom"], false);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "role-import");
    app.operation("viewer-focus-style-reset");
    let reset = app.operation("viewer-key-enter");
    assert_eq!(reset["speech"]["preset"], 0);
    assert_eq!(reset["speech"]["dialogue"], true);
    assert_eq!(reset["speech"]["importError"], false);
    assert_eq!(reset["speech"]["advanced"][0], true);
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "tts-styles");
    assert_eq!(app.operation("viewer-key-enter")["speech"]["advanced"][0], false);
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "tts-styles");
    app.operation("viewer-focus-tts-close");
    let close = app.operation("viewer-key-enter");
    assert_eq!(close["speech"]["open"], false);
    assert_eq!(close["saved"], initial["saved"]);
    app.operation("close");
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_pointer_navigation_returns_focus_to_the_page_without_losing_thumbnail_keys() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples_with(&home, "comic.cbz", 40, |c| {
        c.env("BM_READER_SIZE", "1280x900").env("BM_WIDTH", "1280").env("BM_HEIGHT", "900");
    });
    for op in ["", "sample-cbz", "reduce", "first"] { app.operation(op); }
    for (x, y, page) in [(390, 795, 3), (1207, 803, 4), (1246, 879, 4), (1246, 879, 4)] {
        let clicked = app.operation(&format!("viewer-pointer-click-{x}-{y}"));
        assert_eq!(clicked["page"]["index"], page);
        assert!(clicked["activeControl"].is_null());
        assert_eq!(app.operation("viewer-key-space")["page"]["index"], page);
        assert_eq!(app.operation("viewer-key-tab")["toolbar"], false);
        assert_eq!(app.operation("viewer-key-tab")["toolbar"], true);
    }
    let focused = app.operation("viewer-focus-tray");
    assert_eq!(focused["controlIndex"], 0);
    let scrolled = app.operation("viewer-key-right");
    assert_eq!(scrolled["controlIndex"], 0);
    assert_eq!(scrolled["comic"]["position"]["offset"], 40.);
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 1);
    assert_eq!(app.operation("viewer-key-enter")["page"]["index"], 1);
    app.operation("close");
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reader_toolbar_navigation_zoom_and_scroll_settings_follow_legacy_controls() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let reader = app.operation("epub");
    assert_eq!(reader["toolbar"], true);
    let contents = app.operation("navigation");
    assert_eq!(contents["contents"], true);
    assert_eq!(contents["navigationAuthor"], true);
    assert_eq!(app.operation("navigation")["panel"], false);
    app.operation("search");
    assert_eq!(app.operation("navigation")["panel"], false);
    let again = app.operation("navigation");
    assert_eq!(again["panel"], true);
    assert_eq!(again["contents"], false);
    assert_eq!(again["navigationArt"], true);
    app.operation("escape");
    assert_eq!(app.operation("toggle-toolbar")["toolbarHeight"], 0.);
    assert_eq!(app.operation("hover-toolbar")["peek"], true);
    assert_eq!(app.operation("toggle-toolbar")["toolbar"], true);
    assert_eq!(app.operation("left-wheel")["prefs"]["zoom"], 110);
    assert_eq!(app.operation("right-wheel")["prefs"]["zoom"], 100);
    app.operation("viewer-focus-zoom-menu");
    assert_eq!(app.operation("viewer-key-enter")["zoomMenu"], true);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "zoom-range");
    assert_eq!(app.operation("viewer-key-right")["prefs"]["zoom"], 110);
    assert_eq!(app.operation("viewer-key-tab")["activeControl"], "reset-zoom");
    assert_eq!(app.operation("viewer-key-enter")["prefs"]["zoom"], 100);
    assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "zoom-range");
    assert_eq!(app.operation("viewer-key-escape")["activeControl"], "zoom-menu");
    assert_eq!(app.operation("zoom-menu")["zoomMenu"], true);
    assert_eq!(app.operation("zoom-mid")["prefs"]["zoom"], 260);
    assert_eq!(app.operation("zoom-reset")["prefs"]["zoom"], 100);
    app.operation("escape");
    app.operation("scroll");
    assert_eq!(app.operation("scroll-amount")["amountEditing"], true);
    assert_eq!(app.operation("position-enter")["keyboardAmount"], 70);
    assert_eq!(app.operation("settings")["settings"], true);
    app.operation("viewer-focus-scroll-method");
    for id in ["scroll-method", "scroll-field", "scroll-amount-range"] {
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], id);
    }
    assert_eq!(app.operation("viewer-key-right")["keyboardAmount"], 75);
    let number = app.operation("viewer-key-tab");
    assert_eq!(number["activeControl"], "scroll-number");
    assert_eq!(number["scrollSelected"], true);
    app.operation("viewer-key-down");
    let speed = app.operation("viewer-key-tab");
    assert_eq!(speed["activeControl"], "scroll-field");
    assert_eq!(speed["keyboardAmount"], 70);
    assert_eq!(app.operation("scroll-options")["scrollMenu"], true);
    let closed = app.operation("position-cancel");
    assert_eq!(closed["scrollMenu"], false);
    assert_eq!(closed["settings"], true);
    app.operation("scroll-edit");
    assert_eq!(app.operation("viewer-key-up")["scrollDraft"], 85);
    app.operation("scroll-edit");
    assert_eq!(app.operation("viewer-key-down")["scrollDraft"], 80);
    app.operation("scroll-edit");
    let confirmed = app.operation("viewer-key-escape");
    assert_eq!(confirmed["settings"], false);
    assert_eq!(confirmed["amountEditing"], false);
    assert_eq!(confirmed["keyboardAmount"], 85);
    app.operation("close");
    assert_eq!(app.operation("epub")["keyboardAmount"], 85);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn input_word_and_line_keys_keep_the_anchor_and_never_navigate_the_shelf() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    app.operation("root");
    let mut check = |op: &str, anchor: usize, caret: usize| {
        let state = app.operation(&format!("organize-ime-{op}"));
        assert_eq!(state["ime"], json!([anchor, caret]), "{op}");
    };
    for (op, anchor, caret) in [
        ("words", 12, 12), ("up", 0, 0), ("shift-down", 0, 12), ("shift-up", 0, 0),
        ("down", 12, 12), ("ctrl-left", 11, 11), ("ctrl-shift-left", 11, 8),
        ("ctrl-shift-left", 11, 4), ("ctrl-shift-right", 11, 8), ("ctrl-shift-right", 11, 11),
        ("ctrl-shift-right", 11, 12),
    ] { check(op, anchor, caret); }
    if cfg!(target_os = "macos") {
        check("shift-home", 0, 12);
        check("shift-end", 0, 12);
    } else {
        check("shift-home", 11, 0);
        check("shift-end", 11, 12);
    }
    for (op, anchor, caret) in [
        ("home", 0, 0), ("ctrl-right", 4, 4), ("shift-right", 4, 5), ("shift-end", 4, 12),
        ("ctrl-home", 0, 0), ("ctrl-shift-end", 0, 12), ("end", 12, 12),
        ("ctrl-shift-home", 12, 0), ("ctrl-right", 4, 4), ("ctrl-end", 12, 12),
    ] { check(op, anchor, caret); }
    if cfg!(target_os = "macos") {
        for (op, anchor, caret) in [
            ("cmd-left", 0, 0), ("alt-right", 2, 2), ("alt-shift-right", 2, 7),
            ("alt-shift-left", 2, 4), ("alt-shift-left", 2, 2), ("alt-shift-left", 2, 0),
            ("alt-shift-right", 2, 2), ("cmd-shift-left", 2, 0),
            ("cmd-shift-right", 2, 12), ("cmd-right", 12, 12), ("alt-left", 11, 11),
            ("shift-home", 11, 0), ("shift-end", 12, 0), ("shift-right", 12, 1),
            ("home", 0, 0), ("right", 1, 1), ("alt-shift-left", 1, 0),
            ("alt-shift-right", 1, 1), ("alt-shift-right", 1, 2),
        ] { check(op, anchor, caret); }
    }
    for (op, anchor, caret) in [
        ("filename", 12, 12), ("double", 4, 5), ("word-delete", 4, 4), ("undo", 4, 5),
        ("decimal", 7, 11), ("drag-back", 5, 0), ("drag-forward", 4, 11),
        ("padding", 4, 5), ("padding-drag", 4, 11),
        ("drag-before", 5, 0), ("drag-after", 4, 12), ("triple", 0, 12),
        ("home", 0, 0), ("ctrl-right", 2, 2), ("ctrl-right", 3, 3), ("ctrl-right", 4, 4),
        ("ctrl-right", 5, 5), ("ctrl-right", 7, 7), ("word-backspace", 5, 5), ("undo", 7, 7),
        ("word-delete", 7, 7), ("undo", 7, 7), ("ctrl-shift-right", 7, 11),
        ("lines", 17, 17), ("home", 16, 16), ("left", 15, 15), ("shift-home", 15, 4),
        ("home", 4, 4), ("ctrl-right", 11, 11), ("shift-end", 11, 15),
        ("ctrl-shift-home", 11, 0), ("ctrl-shift-end", 11, 17),
        ("ctrl-home", 0, 0), ("ctrl-down", 4, 4), ("ctrl-shift-down", 4, 16),
        ("ctrl-shift-up", 4, 4), ("ctrl-end", 17, 17),
    ] { check(op, anchor, caret); }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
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
        "f1","f2","f3","f5","ctrl-l","global","undo","redo","ctrl-left","ctrl-shift-right","shift-home","ctrl-shift-end",
        "word-backspace","word-delete"] {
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
fn media_buttons_keep_the_trigger_and_search_the_clicked_author() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"))["controls"].clone();
    key("book");
    key("right");
    assert_eq!(key("bar-detail-open-over")["details"]["openHover"], 1.0);
    let over = key("bar-detail-more-over");
    assert_eq!(over["details"]["moreHover"], 1.0, "{over}");
    assert_eq!(key("bar-detail-more")["menu"], "detail-actions");
    assert_eq!(key("bar-detail-more")["menu"], "none");
    let menu = key("bar-detail-more");
    assert_eq!(menu["menu"], "detail-actions");
    assert_eq!(menu["row"], 1);
    assert_eq!(key("down")["row"], 10);
    assert_eq!(key("end")["cursor"], menu["count"].as_u64().unwrap() - 1);
    assert_eq!(key("down")["cursor"], 0);
    assert_eq!(key("escape")["control"], "detail-more");
    assert_eq!(key("bar-toggle-side")["details"]["side"], true);
    key("focus-detail-pic");
    for name in ["detail-byline", "detail-writer", "detail-rating", "detail-open", "detail-more"] {
        assert_eq!(key("tab")["control"], name);
    }
    for name in ["detail-open", "detail-rating", "detail-writer", "detail-byline"] {
        assert_eq!(key("shift-tab")["control"], name);
    }
    let authors = key("enter");
    assert_eq!(authors["details"]["authors"], true, "{authors}");
    assert_eq!(authors["details"]["query"], "북매니저");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_detail_fits_the_measured_content_until_the_divider_is_dragged() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1920").env("BM_HEIGHT", "1137");
    });
    let series = home.path().join("books/series");
    fs::create_dir(&series).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("directory");
    let fitted = key("resize-over")["details"].clone();
    assert_eq!(fitted["height"], 178., "{fitted}");
    assert_eq!(fitted["maxScroll"], 0.);
    let empty = key("escape");
    assert_eq!(empty["selection"], 0);
    // A file without a page count adds a notice after the folder inspection finishes.
    fs::write(series.join("one.txt"), "첫 번째 책").unwrap();
    key("directory");
    let expanded = key("resize-over")["details"].clone();
    assert_eq!(expanded["height"], 184., "{expanded}");
    assert!(expanded["maxScroll"].as_f64().unwrap() > 0., "{expanded}");
    key("resize-move");
    let dragged = key("resize-end")["details"].clone();
    assert_eq!(dragged["height"], 217., "{dragged}");
    key("escape");
    assert_eq!(key("directory")["details"]["height"], dragged["height"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn partial_rating_button_scrolls_only_to_the_nearest_detail_edge() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("book");
    // Widening the sidebar wraps the language label and clips the next button.
    key("resize-sidebar-move");
    key("resize-sidebar-end");
    assert_eq!(key("focus-detail-more")["details"]["scroll"], 0.);
    let rating = (0..5).map(|_| key("tab")).find(|c| c["control"] == "detail-rating").unwrap();
    let details = &rating["details"];
    assert_eq!(details["visible"], true, "{details}");
    let movement = details["scroll"].as_f64().unwrap();
    assert!(movement > 0. && movement < 24., "{details}");
    key("bar-detail-rating-over");
    let dialog = key("bar-detail-rating");
    assert_eq!(dialog["control"], "rating-value");
    assert_eq!(dialog["keyboardFocus"], true);
    assert_eq!(key("escape")["control"], "detail-rating");
    key("shift-tab");
    assert_eq!(key("bar-detail-rating")["keyboardFocus"], false);
    assert_eq!(key("escape")["control"], "detail-rating");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn media_tab_reveals_links_and_page_keys_scroll_without_changing_selection() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"))["controls"].clone();
    key("detail-small");
    key("book");
    let chosen = key("right")["active"].clone();
    assert_eq!(key("focus-detail-pic")["control"], "detail-pic");
    assert_eq!(key("tab")["control"], "detail-open");
    let more = key("tab");
    assert_eq!(more["control"], "detail-more");
    assert_eq!(more["hint"], false);
    assert_eq!(key("home")["details"]["scroll"], 0.);
    assert_eq!(key("enter")["menu"], "detail-actions");
    assert_eq!(key("detail-wheel-top")["menu"], "detail-actions");
    let scrolled = key("detail-wheel");
    assert_eq!(scrolled["menu"], "none", "{scrolled}");
    assert!(scrolled["details"]["scroll"].as_f64().unwrap() > 0.);
    assert_eq!(scrolled["active"], chosen);
    key("focus-detail-more");
    for name in ["detail-byline", "detail-writer", "detail-rating"] {
        let state = key("tab");
        assert_eq!(state["control"], name, "{state}");
        assert_eq!(state["hint"], false);
        assert_eq!(state["details"]["visible"], true, "{state}");
    }
    let top = key("home");
    assert_eq!(top["active"], chosen);
    assert_eq!(top["details"]["scroll"], 0.0);
    assert_eq!(key("down")["details"]["scroll"], 40.0);
    let bottom = key("end");
    assert_eq!(bottom["details"]["scroll"], bottom["details"]["maxScroll"]);
    let prev = key("pageup");
    assert!(prev["details"]["scroll"].as_f64().unwrap() < bottom["details"]["scroll"].as_f64().unwrap());
    assert_eq!(prev["active"], chosen);
    assert_eq!(key("shift-tab")["control"], "detail-writer");
    assert_eq!(key("escape")["selection"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn media_selection_routes_two_files_to_metadata() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-book");
    let pair = app.operation("organize-keys-shift-right");
    assert_eq!(pair["controls"]["selection"], 2);
    assert_eq!(pair["controls"]["details"]["batch"], json!([0, 1, 2, 3, 4, 5]));
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for operation in ["move", "metadata"] {
        key(&format!("bar-batch-{operation}-over"));
        key(&format!("bar-batch-{operation}-down"));
        let released = key("bar-batch-release");
        assert_eq!(released["selection"], 2);
        assert_eq!(released["menu"], "none");
    }
    assert_eq!(key("focus-batch-first")["controlId"], 0);
    for id in 1..=5 {
        let next = key("tab");
        assert_eq!(next["control"], "batch");
        assert_eq!(next["controlId"], id);
        assert_eq!(next["hint"], false);
    }
    assert_eq!(key("tab")["control"], "build-version");
    assert_eq!(key("shift-tab")["controlId"], 5);
    let work = app.operation("organize-keys-bar-batch-metadata");
    assert_eq!(work["work"]["menu"], "None");
    assert_eq!(work["work"]["tab"], "metadata", "{}", work["work"]);
    assert_eq!(work["work"]["queues"][2][0], 2);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_search_remains_available_without_a_target_book() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-work-meta"] { app.operation(step); }
    for shortcut in ["secondary-f", "secondary-s", "secondary-shift-s"] {
        let empty = app.operation(&format!("organize-keys-{shortcut}"));
        assert_eq!(empty["work"]["menu"], "None");
        assert_eq!(empty["work"]["metadata"]["rows"], 0);
        assert_eq!(empty["work"]["metadata"]["queryFocused"], false);
    }
    for step in ["organize-work-shelf", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata", "organize-meta-group"] {
        app.operation(step);
    }
    let grouped = app.operation("organize-keys-secondary-f");
    assert_eq!(grouped["work"]["metadata"]["queryFocused"], true);
    assert_eq!(grouped["work"]["metadata"]["rows"], 1);
    assert_eq!(grouped["work"]["metadata"]["current"], json!(null));
    app.operation("organize-keys-escape");
    let results = app.operation("organize-meta-api-results");
    assert_eq!(results["work"]["menu"], "MetaSearch");
    assert_eq!(results["work"]["metadata"]["results"], 14);
    assert_eq!(app.operation("organize-keys-down")["work"]["metadata"]["search"]["index"], 1);
    assert_eq!(app.operation("organize-keys-c")["work"]["menu"], "MetaSearch");
    let closed = app.operation("organize-keys-escape");
    assert_eq!(closed["work"]["menu"], "None");
    assert_eq!(closed["work"]["metadata"]["batch"], json!(null));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_number_buttons_and_copy_keep_keyboard_focus() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    comic(&home.path().join("books/00 시리즈 01권.cbz"));
    let mut app = launch();
    for step in ["", "organize-work-one", "organize-keys-f3", "organize-keys-bar-meta-count"] { app.operation(step); }
    let filter = app.operation("organize-keys-shift-tab");
    assert_eq!(filter["work"]["metadata"]["option"], "series_group");
    assert_eq!(filter["work"]["metadata"]["optionFocus"], true);
    assert_eq!(app.operation("organize-keys-tab")["work"]["metadata"]["afterOptions"], true);
    let previous = app.operation("organize-keys-shift-tab");
    assert_eq!(previous["controls"]["control"], "meta-copy");
    assert_eq!(previous["controls"]["controlId"], 5);
    assert_eq!(app.operation("organize-keys-tab")["work"]["metadata"]["optionFocus"], true);
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["controlId"], 5);
    app.operation("organize-keys-tab");
    app.operation("organize-keys-escape");
    let direct = app.operation("organize-keys-tab");
    assert_eq!(direct["work"]["metadata"]["editing"], "volume_count");
    assert_eq!(direct["work"]["metadata"]["afterOptions"], false);
    let input = app.operation("organize-meta-number");
    assert_eq!(input["work"]["metadata"]["volumeCount"], json!(["00027", ""]));
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"));
    let minus = key("tab");
    assert_eq!(minus["work"]["metadata"]["volumeCount"], json!(["27", ""]));
    assert_eq!(minus["controls"]["control"], "meta-number");
    assert_eq!(key("enter")["work"]["metadata"]["volumeCount"], json!(["26", ""]));
    assert_eq!(key("tab")["controls"]["controlId"], 13);
    assert_eq!(key("space")["work"]["metadata"]["volumeCount"], json!(["27", ""]));
    assert_eq!(key("tab")["controls"]["controlId"], 6);
    assert_eq!(key("tab")["controls"]["controlId"], 7);
    let copied = key("space");
    assert_eq!(copied["controls"]["control"], "meta-copy");
    assert_eq!(copied["work"]["metadata"]["volumeCount"], json!(["27", "27"]));
    let bulk = key("tab");
    assert_eq!(bulk["work"]["metadata"]["editing"], "volume_count");
    assert_eq!(bulk["work"]["metadata"]["bulk"], true);
    assert_eq!(key("bar-meta-count-plus")["controls"]["controlId"], 13);
    assert_eq!(key("bar-meta-count-copy")["controls"]["controlId"], 7);
    assert_eq!(key("tab")["work"]["metadata"]["bulk"], true);
    assert_eq!(key("bar-meta-original")["controls"]["controlId"], 2);
    assert_eq!(key("tab")["controls"]["controlId"], 3);
    assert_eq!(key("space")["controls"]["controlId"], 3);
    assert_eq!(key("tab")["controls"]["controlId"], 4);
    assert_eq!(key("c")["controls"]["controlId"], 4);
    assert_eq!(key("tab")["controls"]["control"], "meta-empty");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_format_picker_tracks_its_field_and_keeps_search_focus_while_choosing() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| { cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720"); });
    let book = home.path().join("books/00 시리즈 01권.cbz");
    comic_pages(&book, 1);
    let mut archive = zip::ZipWriter::new_append(File::options().read(true).write(true).open(&book).unwrap()).unwrap();
    archive.start_file("ComicInfo.xml", zip::write::SimpleFileOptions::default()).unwrap();
    archive.write_all(b"<ComicInfo><Format>Manga</Format></ComicInfo>").unwrap();
    archive.finish().unwrap();
    let original = fs::read(&book).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("organize-work-one");
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"));
    for step in ["scroll-full", "f3", "bar-meta-publish", "bar-meta-comic-publisher"] { key(step); }
    for _ in 0..15 { key("tab"); }
    let opened = key("tab");
    let list = &opened["work"]["metadata"];
    assert_eq!(list["option"], "format", "{list}");
    assert_eq!(list["optionInput"], "Manga");
    assert_eq!(list["optionListOffset"], 10.);
    key("ctrl-a");
    let empty = key("backspace");
    assert_eq!(empty["work"]["metadata"]["optionCount"], 18);
    assert_eq!(empty["work"]["metadata"]["optionCursor"], 0);
    for i in 1..=13 {
        let down = key("down");
        let current = &down["work"]["metadata"];
        assert_eq!(current["optionCursor"], i);
        assert_eq!(current["optionFocus"], true);
        assert_eq!(current["optionTop"], 0.);
        assert_eq!(current["editorTop"], list["editorTop"]);
    }
    let value = key("enter");
    assert_eq!(value["work"]["metadata"]["optionInput"], "그래픽 노블");
    assert_eq!(key("tab")["controls"]["control"], "meta-copy");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert_eq!(fs::read(book).unwrap(), original);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_tree_navigation_and_editor_tabs_follow_the_visible_controls() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right"] { app.operation(step); }
    let mut key = |name: &str| if name.starts_with("meta-") {
        app.operation(&format!("organize-{name}"))
    } else {
        app.operation(&format!("organize-keys-{name}"))
    };
    let opened = key("bar-batch-metadata");
    assert_eq!(opened["work"]["metadata"]["series"], 1);
    let other = if cfg!(target_os = "macos") { "ctrl" } else { "cmd" };
    for modifier in [other, "ctrl-cmd"] {
        let ignored = key(&format!("{modifier}-f"));
        assert_eq!(ignored["work"]["metadata"]["queryFocused"], false);
        assert_eq!(key(&format!("{modifier}-s"))["work"]["menu"], "None");
    }
    key("focus-meta-select-all");
    for (name, hint) in [
        ("work-btn", false), ("work-btn", true),
        ("work-add-file", false), ("work-add-dir", false),
    ] {
        let state = key("shift-tab");
        assert_eq!(state["controls"]["control"], name);
        assert_eq!(state["controls"]["hint"], hint, "{name}");
    }
    key("focus-meta-select-all");
    assert_eq!(key("tab")["controls"]["control"], "meta-fold-all");
    assert_eq!(key("tab")["controls"]["control"], "meta-summary-cover");
    let panel = key("tab");
    assert_eq!(panel["work"]["metadata"]["treePanel"], true);
    assert_eq!(panel["work"]["metadata"]["current"], 0);
    assert_eq!(key("shift-tab")["controls"]["control"], "meta-summary-cover");
    assert_eq!(key("shift-tab")["controls"]["control"], "meta-fold-all");
    assert_eq!(key("shift-tab")["controls"]["control"], "meta-select-all");
    assert_eq!(key("tab")["controls"]["control"], "meta-fold-all");
    assert_eq!(key("tab")["controls"]["control"], "meta-summary-cover");
    assert_eq!(key("tab")["work"]["metadata"]["treePanel"], true);
    for i in 0..3 {
        let tab = key("tab");
        assert_eq!(tab["work"]["metadata"]["treeFocused"], true);
        assert_eq!(tab["work"]["metadata"]["treeCursor"], i);
        assert_eq!(tab["work"]["metadata"]["current"], 0);
    }
    assert_eq!(key("space")["work"]["metadata"]["checked"], 1);
    assert_eq!(key("space")["work"]["metadata"]["checked"], 2);
    assert_eq!(key(&format!("{other}-shift-s"))["work"]["menu"], "None");
    assert_eq!(key("tab")["controls"]["control"], "meta-sources");
    assert_eq!(key("tab")["work"]["metadata"]["querySelected"], true);
    assert_eq!(key("left")["work"]["metadata"]["querySelected"], false);
    assert_eq!(key("secondary-f")["work"]["metadata"]["querySelected"], false);
    assert_eq!(key("escape")["work"]["metadata"]["queryFocused"], true);
    assert_eq!(key("tab")["controls"]["control"], "meta-settings");
    assert_eq!(key("shift-tab")["work"]["metadata"]["queryFocused"], true);
    assert_eq!(key("shift-tab")["controls"]["control"], "meta-sources");
    assert_eq!(key("shift-tab")["work"]["metadata"]["treeCursor"], 2);
    assert_eq!(key("bar-meta-task")["work"]["metadata"]["treePanel"], true);
    assert_eq!(key("space")["work"]["metadata"]["checked"], 2);
    assert_eq!(key("tab")["work"]["metadata"]["treeCursor"], 0);
    assert_eq!(key("shift-tab")["work"]["metadata"]["treePanel"], true);
    assert_eq!(key("down")["work"]["metadata"]["current"], 1);
    assert_eq!(key("left")["work"]["metadata"]["rows"], 1);
    assert_eq!(key("secondary-f")["work"]["metadata"]["queryFocused"], true);
    assert_eq!(key("secondary-s")["work"]["menu"], "None");
    key("escape");
    key("focus-meta-select-all");
    key("tab");
    assert_eq!(key("right")["work"]["metadata"]["rows"], 3);
    assert_eq!(key("down")["work"]["metadata"]["current"], 0);
    assert_eq!(key("right")["work"]["metadata"]["current"], 0);
    let section = key("bar-meta-tag-tab");
    assert_eq!(section["work"]["metadata"]["section"], 1);
    let next = key("bar-meta-next");
    assert_eq!(next["work"]["metadata"]["current"], 1);
    // Tags is the second PDF tab and the third EPUB tab. The form stays
    // at its previous offset even though the cover takes up more space.
    assert_eq!(next["work"]["metadata"]["section"], 2);
    assert_eq!(next["work"]["metadata"]["scroll"], section["work"]["metadata"]["scroll"]);
    assert_eq!(key("up")["work"]["metadata"]["current"], 1);
    let tab = key("tab");
    assert_eq!(tab["work"]["metadata"]["treeFocused"], true);
    assert_eq!(tab["work"]["metadata"]["treeCursor"], 2);
    assert_eq!(key("bar-meta-prev")["work"]["metadata"]["current"], 0);
    let back = key("shift-tab");
    assert_eq!(back["work"]["metadata"]["treeFocused"], true);
    assert_eq!(back["work"]["metadata"]["treeCursor"], 0);
    key("bar-meta-first");
    assert_eq!(key("backspace")["work"]["metadata"]["rows"], 3);
    let start = key("bar-meta-title-first");
    assert_eq!(start["work"]["metadata"]["fieldCursor"], 0);
    assert_eq!(key("escape")["work"]["metadata"]["fieldCursor"], 0);
    let title = key("end");
    assert_eq!(title["work"]["metadata"]["fieldFocused"], true);
    assert!(title["work"]["metadata"]["fieldCursor"].as_u64().unwrap() > 0);
    let changed = key("backspace");
    let value = &changed["work"]["metadata"]["search"]["title"];
    assert_ne!(value, &title["work"]["metadata"]["search"]["title"]);
    for name in ["escape", "enter"] {
        let kept = key(name);
        assert_eq!(kept["work"]["metadata"]["fieldFocused"], true);
        assert_eq!(&kept["work"]["metadata"]["search"]["title"], value);
        assert_eq!(kept["work"]["metadata"]["fieldCursor"], changed["work"]["metadata"]["fieldCursor"]);
    }
    let empty = key("shift-tab");
    assert_eq!(empty["controls"]["control"], "meta-empty");
    let initial = empty["work"]["metadata"]["applyEmpty"].as_bool().unwrap();
    assert_eq!(key("enter")["work"]["metadata"]["applyEmpty"], initial);
    assert_eq!(key("space")["work"]["metadata"]["applyEmpty"], !initial);
    assert_eq!(key("space")["work"]["metadata"]["applyEmpty"], initial);
    assert_eq!(key("tab")["work"]["metadata"]["fieldSelected"], true);
    for id in 0..2 {
        let tab = key("tab");
        assert_eq!(tab["controls"]["control"], "meta-copy");
        assert_eq!(tab["controls"]["controlId"], id);
    }
    let bulk = key("tab");
    assert_eq!(bulk["work"]["metadata"]["editing"], "title");
    assert_eq!(bulk["work"]["metadata"]["bulk"], true);
    assert_eq!(key("tab")["work"]["metadata"]["editing"], "writer");
    assert_eq!(key("shift-tab")["work"]["metadata"]["bulk"], true);
    key("escape");
    assert_eq!(key("bar-meta-summary")["work"]["metadata"]["editing"], "summary");
    let long = key("meta-long");
    let height = &long["work"]["metadata"]["summaryHeight"];
    assert!(height[0].as_f64().unwrap() > 260.);
    assert_eq!(height[1].as_f64().unwrap(), 80.);
    assert_eq!(key("tab")["work"]["metadata"]["summaryHeight"], *height);
    assert_eq!(key("shift-tab")["work"]["metadata"]["editing"], "summary");
    assert_eq!(key("meta-short")["work"]["metadata"]["summaryHeight"][0].as_f64().unwrap(), 80.);
    key("escape");
    assert_eq!(key("bar-meta-rights")["work"]["metadata"]["rightsHeight"], json!([86., 86.]));
    let grown = key("rights-taller");
    assert_eq!(grown["work"]["metadata"]["rightsHeight"], json!([151., 86.]));
    assert_eq!(grown["work"]["metadata"]["editing"], serde_json::Value::Null);
    assert_eq!(key("bar-meta-rights-field")["work"]["metadata"]["editing"], "rights");
    let typed = key("meta-long");
    let small = key("rights-shorter");
    assert_eq!(small["work"]["metadata"]["rightsHeight"], json!([28., 86.]));
    assert_eq!(small["work"]["metadata"]["fieldFocused"], true);
    assert_eq!(small["work"]["metadata"]["fieldCursor"], typed["work"]["metadata"]["fieldCursor"]);
    assert_eq!(key("tab")["controls"]["control"], "meta-copy");
    key("bar-meta-first");
    assert_eq!(key("bar-meta-rights")["work"]["metadata"]["rightsHeight"], json!([28., 86.]));
    let section = key("bar-meta-tag-tab");
    assert_eq!(section["work"]["metadata"]["section"], 1);
    assert!(section["work"]["metadata"]["scroll"].as_f64().unwrap() > 0.);
    assert_eq!(key("bar-meta-tag")["work"]["metadata"]["tags"], json!([1, 0]));
    assert_eq!(key("bar-meta-toggle")["work"]["metadata"]["checked"], 0);
    assert_eq!(key("bar-meta-toggle")["work"]["metadata"]["checked"], 2);
    key("bar-meta-toggle");
    assert_eq!(key("tab")["controls"]["control"], "meta-fold-all");
    assert_eq!(key("tab")["controls"]["control"], "meta-summary-cover");
    for _ in 0..4 { key("tab"); }
    assert_eq!(key("space")["work"]["metadata"]["checked"], 1);
    assert_eq!(key("bar-work-remove")["work"]["metadata"]["current"], 0);
    let clear = key("tab");
    assert_eq!(clear["controls"]["control"], "work-btn");
    assert_eq!(clear["controls"]["controlId"], 2);
    assert_eq!(key("shift-tab")["controls"]["control"], "work-add-file");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_long_tag_lists_keep_the_draft_and_reach_each_remove_button() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(step);
    }
    let mut step = |key:&str| {
        let op = if key.starts_with("meta-") { format!("organize-{key}") } else { format!("organize-keys-{key}") };
        let state = app.operation(&op);
        (state["controls"]["control"].clone(), state["work"]["metadata"].clone())
    };
    let initial = step("focus-meta-last-choice").1["tags"].clone();
    assert_eq!(step("enter").1["tags"], initial);
    assert_ne!(step("space").1["tags"], initial);
    assert_eq!(step("space").1["tags"], initial);
    assert_eq!(step("tab").1["editing"], "genre");
    step("meta-type-tags");
    assert_eq!(step("enter").1["tags"], json!([2,0]));
    assert_eq!(step("shift-tab").0, "meta-chip");
    assert_eq!(step("shift-tab").0, "meta-chip");
    assert_eq!(step("enter").1["tags"], json!([1,0]));
    assert_eq!(step("enter").1["tags"], json!([1,0]));
    assert_eq!(step("tab").0, "meta-chip");
    assert_eq!(step("space").1["tags"], json!([0,0]));
    assert_eq!(step("shift-tab").0, "meta-choice");
    assert_eq!(step("tab").1["editing"], "genre");
    step("meta-many-tags");
    let tags = step("enter").1;
    assert_eq!(tags["tags"], json!([103,0]));
    assert_eq!(tags["fieldVisible"], true);
    assert_eq!(step("shift-tab").0, "meta-chip");
    assert_eq!(step("tab").1["fieldFocused"], true);
    step("meta-type-tags");
    assert_eq!(step("bar-meta-chip-last-over").1["tags"], json!([103,0]));
    let remove = step("bar-meta-chip-last").1;
    assert_eq!(remove["tags"], json!([102,0]));
    assert_eq!(remove["fieldFocused"], true);
    assert_eq!(step("enter").1["tags"], json!([104,0]));
    assert_eq!(step("tab").0, "meta-copy");
    assert_eq!(step("tab").0, "meta-copy");
    assert_eq!(step("tab").1["bulk"], true);
    assert_eq!(step("tab").0, "meta-all");
    let applied = app.operation("organize-keys-enter");
    assert_eq!(applied["controls"]["control"], "meta-all");
    assert_eq!(applied["controls"]["noticeVisible"], false);
    assert_eq!(applied["work"]["metadata"]["tags"], json!([104,0]));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn character_index_arrows_only_move_focus_and_activation_preserves_the_jump_field() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    for ch in 'a'..='n' {
        fs::write(home.path().join(format!("books/{ch}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"))["controls"].clone();
    key("book");
    let start = key("bar-first-item");
    let count = start["shelfStatus"]["letters"].as_u64().unwrap();
    assert!(count >= 14);
    key("focus-toggle-side");
    assert_eq!(key("shift-tab")["shelfStatus"]["letter"], 0);
    assert_eq!(key("down")["shelfStatus"]["letter"], 1);
    let end = key("end");
    assert_eq!(end["shelfStatus"]["letter"], count - 1);
    assert_eq!(end["shelfStatus"]["target"], start["shelfStatus"]["target"]);
    let moved = key("space");
    assert_eq!(moved["shelfStatus"]["target"], end["shelfStatus"]["letterTarget"]);
    assert_eq!(moved["shelfStatus"]["jump"], "1");
    assert_eq!(moved["selection"], 1);
    assert_eq!(key("tab")["control"], "toggle-side");
    assert_eq!(key("shift-tab")["shelfStatus"]["letter"], count - 1);
    key("home");
    let first = key("enter");
    assert_eq!(first["shelfStatus"]["target"], first["shelfStatus"]["letterTarget"]);
    let dragged = key("letter-drag");
    assert_eq!(dragged["shelfStatus"]["letter"], count - 1);
    assert_eq!(dragged["shelfStatus"]["target"], end["shelfStatus"]["letterTarget"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn shelf_tools_keep_the_selected_book_while_resizing_and_jumping_by_keyboard() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"))["controls"].clone();
    let original = key("book");
    let released = key("scale-release");
    assert_eq!(released["shelfStatus"]["scale"], 150.);
    assert!(released["shelfStatus"]["cover"].as_f64().unwrap() > original["shelfStatus"]["cover"].as_f64().unwrap());
    let before = key("bar-item-scale");
    assert_eq!(before["control"], "item-scale");
    let start = before["shelfStatus"]["scale"].as_f64().unwrap();
    assert!((start - 80.).abs() <= 1.);
    let retained = key("escape");
    assert_eq!(retained["selection"], 1);
    assert_eq!(retained["control"], "item-scale");
    assert_eq!(key("up")["shelfStatus"]["scale"].as_f64(), Some(start + 1.));
    assert_eq!(key("pageup")["shelfStatus"]["scale"].as_f64(), Some(start + 15.));
    assert_eq!(key("home")["shelfStatus"]["scale"], 10.);
    assert_eq!(key("end")["shelfStatus"]["scale"], 150.);
    let first = key("tab");
    assert_eq!(first["control"], "first-item");
    assert_eq!(first["hint"], false);
    assert_eq!(key("tab")["shelfStatus"]["jumpFocused"], true);
    assert_eq!(key("up")["shelfStatus"]["jump"], "1");
    assert_eq!(key("up")["shelfStatus"]["jump"], "2");
    let moved = key("enter");
    assert_eq!(moved["shelfStatus"]["target"], 1);
    assert_eq!(moved["shelfStatus"]["jumpFocused"], true);
    assert_eq!(moved["selection"], 1);
    assert_eq!(key("tab")["control"], "last-item");
    assert_eq!(key("space")["control"], "last-item");
    assert_eq!(key("shift-tab")["shelfStatus"]["jumpSelected"], true);
    assert_eq!(key("jump-text-0")["shelfStatus"]["jump"], "0");
    assert_eq!(key("jump-text-x")["shelfStatus"]["jump"], "0");
    assert_eq!(key("enter")["shelfStatus"]["target"], 1);
    assert_eq!(key("shift-tab")["control"], "first-item");
    assert_eq!(key("space")["shelfStatus"]["target"], 0);
    assert_eq!(key("focus-last-item")["hint"], false);
    assert_eq!(key("tab")["control"], "detail-handle");
    assert_eq!(key("shift-tab")["control"], "last-item");
    assert_eq!(key("focus-select-all")["hint"], false);
    assert_eq!(key("bar-select-all")["selection"], 0);
    let selected = key("bar-select-all");
    assert_eq!(selected["selection"], 2);
    assert_eq!(selected["control"], "select-all");
    assert_eq!(key("tab")["control"], "item-scale");
    key("focus-toggle-side");
    assert_eq!(key("shift-tab")["shelfStatus"]["letter"], 0);
    assert_eq!(key("escape")["selection"], 2);
    assert_eq!(key("tab")["control"], "toggle-side");
    let cleared = key("escape");
    assert_eq!(cleared["selection"], 0);
    assert_eq!(cleared["control"], "toggle-side");
    assert_eq!(key("tab")["control"], "select-all");
    assert_eq!(key("bar-toggle-side")["details"]["side"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn sidebar_preserves_focus_across_navigation_and_illuminates_the_whole_library_row() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let over = key("bar-sidebar-menu-over");
    assert_eq!(over["sidebar"]["rootHover"], 1.);
    assert_eq!(key("bar-leave")["sidebar"]["rootHover"], 0.);
    assert_eq!(over["sidebar"]["menuInset"], 2.);
    let marker = key("bar-sidebar-marker");
    assert_eq!(marker["control"], "root");
    assert_eq!(marker["inDashboard"], false);
    assert_eq!(key("bar-sidebar-root")["control"], "root");
    for view in ["1", "2", "3"] {
        let changed = key(view);
        assert_eq!(changed["control"], "root");
        assert_eq!(changed["shelfStatus"]["focusVisible"], false);
    }
    assert_eq!(key("bar-leave")["sidebar"]["rootHover"], 1.);
    assert_eq!(key("tab")["control"], "root-menu");
    assert_eq!(key("enter")["menu"], "root");
    let menu = key("bar-leave")["context"].clone();
    let coordinate = |key: &str, i: usize| menu[key][i].as_f64().unwrap();
    let y = (coordinate("anchor", 1) + coordinate("anchor", 3))
        .min(menu["height"].as_f64().unwrap() - coordinate("parent", 3) - 8.);
    assert_eq!(coordinate("parent", 0), coordinate("anchor", 0) + coordinate("anchor", 2));
    assert!((coordinate("parent", 1) - y).abs() <= 1., "{menu}");
    assert_eq!(key("escape")["control"], "root-menu");
    assert_eq!(key("shift-tab")["control"], "root");
    assert_eq!(key("enter")["control"], "root");
    assert_eq!(key("bar-sidebar-home")["control"], "shortcut");
    assert_eq!(key("bar-leave")["sidebar"]["rootHover"], 0.);
    assert_eq!(key("shift-tab")["control"], "section-more");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn sidebar_context_keeps_keyboard_focus_on_the_library_or_tree_row() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let dir = home.path().join("books").join("child");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("title.txt"), "sample").unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("bar-root-context")["control"], "root");
    assert_eq!(key("down")["control"], "root");
    let more = key("tab");
    assert_eq!(more["menu"], "root");
    assert_eq!(more["control"], "root-menu");
    assert_eq!(key("shift-tab")["control"], "root");
    assert_eq!(key("escape")["control"], "root");
    assert_eq!(key("bar-sidebar-menu")["control"], "root-menu");
    assert_eq!(key("down")["control"], "root-menu");
    assert_eq!(key("escape")["control"], "root-menu");
    key("bar-root-context");
    let hovered = key("bar-context-add-over");
    assert_eq!(hovered["menu"], "root-lists");
    assert_eq!(hovered["control"], "root");
    let clicked = key("bar-context-add");
    assert_eq!(clicked["menu"], "root");
    assert_eq!(clicked["control"], "option");
    assert_eq!(key("down")["cursor"], clicked["cursor"]);
    assert_eq!(key("enter")["menu"], "root-lists");
    assert_eq!(key("enter")["menu"], "root");
    assert_eq!(key("tab")["menu"], "root-tools");
    assert_eq!(key("shift-tab")["menu"], "root-lists");
    assert_eq!(key("escape")["menu"], "none");
    assert_eq!(key("tab")["control"], "build-version");
    key("bar-root-context");
    key("bar-context-add-over");
    key("bar-context-add");
    assert_eq!(key("tab")["menu"], "root-tools");
    let mut forward = key("tab");
    for _ in 0..16 {
        if forward["control"] == "brand-home" { break; }
        forward = key("tab");
    }
    assert_eq!(forward["control"], "brand-home");
    assert_eq!(key("tab")["control"], "panel");
    assert_eq!(key("shift-tab")["control"], "brand-home");
    let last = key("shift-tab");
    assert_eq!(last["menu"], "root-tools");
    assert_eq!(last["cursor"], 2);
    key("escape");
    let root = key("bar-tree-context");
    assert_eq!(root["menu"], "root");
    assert_eq!(root["sidebar"]["treeIndex"], 0);
    assert_eq!(key("down")["sidebar"]["treeIndex"], 1);
    let manage = key("tab");
    assert_eq!(manage["menu"], "root");
    assert_eq!(manage["control"], "manage");
    assert_eq!(key("shift-tab")["sidebar"]["treeIndex"], 1);
    assert_eq!(key("escape")["sidebar"]["treeIndex"], 1);
    let child = key("bar-tree-child-context");
    assert_eq!(child["menu"], "folder-context");
    assert_eq!(child["sidebar"]["treeIndex"], 1);
    assert_eq!(key("right")["sidebar"]["treeIndex"], 1);
    assert_eq!(key("left")["sidebar"]["treeIndex"], 1);
    // The first expansion discovered an empty directory. The expander
    // disappears on collapse, so the next Left moves to the parent.
    assert_eq!(key("right")["sidebar"]["treeIndex"], 1);
    assert_eq!(key("left")["sidebar"]["treeIndex"], 0);
    assert_eq!(key("down")["sidebar"]["treeIndex"], 1);
    assert_eq!(key("up")["sidebar"]["treeIndex"], 0);
    assert_eq!(key("escape")["sidebar"]["treeIndex"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn sidebar_resizes_from_the_shelf_side_and_restores_its_width_after_closing() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let before = key("resize-sidebar-over");
    assert_eq!(before["sidebar"]["edge"], 1.);
    let start = before["sidebar"]["width"].as_f64().unwrap();
    let moving = key("resize-sidebar-move");
    assert_eq!(moving["sidebar"]["pending"], start + 133.);
    assert_eq!(before["details"]["shelf"], moving["details"]["shelf"]);
    assert_eq!(moving["sidebar"]["width"], start);
    let after = key("resize-sidebar-end");
    assert!(after["sidebar"]["pending"].is_null());
    assert_eq!(after["sidebar"]["width"], start + 133.);
    assert_eq!(key("bar-panel")["sidebar"]["width"], 0.);
    let restored = key("bar-panel");
    assert_eq!(restored["sidebar"]["width"], start + 133.);
    assert_eq!(restored["details"]["shelf"], after["details"]["shelf"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn detail_divider_keeps_the_shelf_still_until_release_and_toggles_with_the_keyboard() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"))["controls"].clone();
    for axis in [1, 0] {
        if axis == 0 {
            key("focus-more");
            key("enter");
            key("down");
            key("down");
            assert_eq!(key("enter")["details"]["side"], true);
        }
        assert_eq!(key("focus-detail-handle")["control"], "detail-handle");
        let closed = key("space");
        assert_eq!(closed["details"]["open"], false);
        assert_eq!(closed["control"], "detail-handle");
        assert_eq!(key("enter")["details"]["open"], true);
        let before = key("resize-over")["details"]["shelf"].clone();
        let dragging = key("resize-move")["details"].clone();
        assert!(dragging["pending"].is_number(), "{dragging}");
        assert_eq!(dragging["shelf"], before);
        let after = key("resize-end")["details"].clone();
        assert!(after["pending"].is_null());
        let delta = before[axis].as_f64().unwrap() - after["shelf"][axis].as_f64().unwrap();
        assert!((delta - 33.).abs() < 1., "before {before} after {after}");
        let closed = key("bar-detail-edge");
        assert_eq!(closed["details"]["open"], false);
        assert!(closed["details"]["pending"].is_null());
        assert_eq!(closed["control"], "detail-handle");
        key("bar-leave");
        assert_eq!(key("space")["details"]["open"], true);
        assert_eq!(key("bar-detail-edge")["details"]["open"], false);
        assert_eq!(key("bar-detail-edge")["details"]["open"], true);
        let hidden = key("bar-detail-toggle");
        assert_eq!(hidden["control"], "detail");
        assert_eq!(hidden["details"]["open"], false);
        assert_eq!(key("space")["details"]["open"], true);
    }
    key("bar-detail-edge");
    let bottom = key("bar-toggle-side");
    assert_eq!(bottom["control"], "toggle-side");
    assert_eq!(bottom["details"]["open"], true);
    assert_eq!(bottom["details"]["side"], false);
    assert_eq!(key("enter")["details"]["side"], true);
    assert_eq!(key("tab")["control"], "select-all");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn detail_panel_hides_actions_when_closed_and_keeps_them_pinned_on_the_right() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"))["controls"].clone();
    assert!(key("book")["details"]["actionY"].is_number());
    key("focus-detail");
    let closed = key("enter");
    assert_eq!(closed["details"]["open"], false);
    assert!(closed["details"]["actionY"].is_null());
    key("focus-detail");
    assert_eq!(key("enter")["details"]["open"], true);
    key("focus-more");
    assert_eq!(key("enter")["menu"], "more");
    key("down");
    key("down");
    let right = key("enter");
    assert_eq!(right["details"]["side"], true, "{right}");
    let y = right["details"]["actionY"].as_f64().unwrap();
    assert!(y > 300.);
    assert_eq!(key("detail-bottom")["details"]["actionY"].as_f64(), Some(y));
    key("focus-detail-more");
    assert_eq!(key("enter")["menu"], "detail-actions");
    assert_eq!(key("escape")["control"], "detail-more");
    key("focus-side-actions");
    assert_eq!(key("enter")["menu"], "context");
    let next = key("tab");
    assert_eq!(next["menu"], "context");
    assert_eq!(next["control"], "side-clear");
    assert_eq!(key("shift-tab")["control"], "side-actions");
    let closed = key("escape");
    assert_eq!(closed["control"], "side-actions");
    assert_eq!(closed["hint"], false);
    assert_eq!(key("tab")["control"], "side-clear");
    assert_eq!(key("space")["selection"], 0);
    assert_eq!(key("tab")["control"], "build-version");
    assert_eq!(key("shift-tab")["control"], "detail-handle");
    key("book");
    assert_eq!(key("bar-detail-clear")["selection"], 0);
    assert_eq!(key("shift-tab")["control"], "detail-handle");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn grid_hover_lifts_only_when_motion_is_enabled() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    for (view, lift) in [(3, -2.), (2, 0.), (1, 0.)] {
        app.operation(&format!("organize-keys-{view}"));
        let before = app.operation("organize-keys-down");
        assert_eq!(before["controls"]["shelfStatus"]["focusVisible"], true);
        let hover = app.operation("organize-keys-cover-hover");
        assert_eq!(hover["controls"]["shelfStatus"]["focusVisible"], true);
        assert_eq!(hover["controls"]["coverHover"], json!([lift, 1.0]), "{view}: {hover}");
        let moved = app.operation("organize-keys-right");
        assert_eq!(moved["controls"]["coverHover"], json!([lift, 1.0]));
        let reduced = app.operation("organize-keys-cover-reduced");
        assert_eq!(reduced["controls"]["coverHover"], json!([0.0, 1.0]));
        let leave = app.operation("organize-keys-cover-leave");
        assert!(leave["controls"]["coverHover"].is_null());
        assert_eq!(leave["controls"]["shelfStatus"]["focusVisible"], true);
        app.operation("organize-keys-escape");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn only_star_and_mug_animate_on_hover_and_reduced_motion_stops_the_burst() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for (op, expected) in [
        ("star", json!([0, true])), ("reduced", json!([0, false])),
        ("mug", json!([1, true])), ("ios", json!([2, false])), ("leave", json!([null, false])),
    ] {
        let result = app.operation(&format!("organize-keys-support-{op}"));
        assert_eq!(result["controls"]["supportHover"], expected, "{op}");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn minimum_window_keeps_all_seven_workspace_icons_and_organizer_controls_in_view() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    comic(&home.path().join("books/00 모험 02권.cbz"));
    let mut app = launch();
    app.operation("");
    let check = |state: Value, organizer: bool| {
        let controls = &state["controls"];
        let verify = |bounds: &Value| {
            let mut buttons = bounds.as_array().unwrap().iter().collect::<Vec<_>>();
            buttons.sort_by(|a, b| a[1].as_f64().unwrap().total_cmp(&b[1].as_f64().unwrap()));
            let mut right = 0.;
            for button in buttons {
                let left = button[1].as_f64().unwrap();
                let end = button[2].as_f64().unwrap();
                assert!(left >= right - 0.5 && end <= 1280. && end - left >= 15., "{bounds}");
                right = end;
            }
        };
        verify(&controls["barBounds"]);
        let tabs = controls["barBounds"].as_array().unwrap().iter().filter(|b| b[0] == "tabs").collect::<Vec<_>>();
        let icons = state["work"]["tabIcons"].as_array().unwrap();
        assert_eq!((tabs.len(), icons.len()), (7, 7));
        for (tab, icon) in tabs.iter().zip(icons) {
            let left = icon[0].as_f64().unwrap();
            let right = icon[1].as_f64().unwrap();
            assert!(left >= tab[1].as_f64().unwrap() && right <= tab[2].as_f64().unwrap(), "{tab} {icon}");
            assert!((right - left - 15.).abs() < 1. && icon[2].as_f64() == Some(15.), "{icon}");
        }
        if organizer {
            let buttons = &controls["pathBounds"];
            assert_eq!(buttons.as_array().unwrap().len(), 7, "{buttons}");
            verify(buttons);
            assert_eq!(buttons[1][0], "org-open");
            let row = &state["work"]["organizerFocus"]["firstRow"];
            let frame = &row["frame"];
            assert!(frame[0].as_f64().unwrap() < buttons[0][1].as_f64().unwrap(), "{frame} {buttons}");
            assert!(buttons[1][2].as_f64().unwrap() < frame[1].as_f64().unwrap(), "{frame} {buttons}");
            assert!(frame[1].as_f64().unwrap() < buttons[2][1].as_f64().unwrap(), "{frame} {buttons}");
            assert!((row["tail"].as_f64().unwrap() - 10.).abs() < 1., "{row}");
        }
    };
    for organizer in [false, true] {
        if organizer {
            app.operation("organize-work-one");
            app.operation("organize-keys-f1");
        }
        for language in ["korean", "english-default", "english", "japanese", "korean"] {
            app.operation(&format!("appearance-{language}"));
            let state = app.operation("organize-keys-bar-leave");
            if language == "korean" { assert_eq!(state["controls"]["barTip"], "압축 파일 구조 정리(평탄화)"); }
            check(state, organizer);
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn workspace_bar_hints_hover_and_mouse_navigation() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-bar-tab");
    let selected = app.operation("organize-keys-down");
    assert_eq!(selected["controls"]["barHover"], 1.0);
    let mut run = |target: &str| app.operation(&format!("organize-keys-bar-{target}"))["controls"].clone();
    for target in ["tab", "tab-reduced"] {
        let tab = run(target);
        assert_eq!(tab["barTip"], "압축 파일 구조 정리(평탄화)");
        assert_eq!(tab["barHover"], 1.0);
        assert_eq!(run("leave")["barHover"], 0.0);
    }
    assert_eq!(run("tab-click")["tab"], false);
    assert_eq!(run("home")["inDashboard"], true);
    assert_eq!(run("panel")["sidebarOpen"], false);
    assert_eq!(run("panel")["sidebarOpen"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn file_drop_preview_follows_the_header_and_protects_the_archive_run_bar() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("root");
    let preview = app.operation("organize-gesture-hover-file");
    assert_eq!(preview["work"]["dropOverlay"][2], "viewer");
    assert!(app.operation("organize-gesture-hover-exit")["work"]["dropOverlay"].is_null());
    let before = app.operation("organize-keys-bar-tab-click");
    assert_eq!(before["work"]["tab"], "organizer");
    let mut last_top = 90.;
    for language in ["korean", "english"] {
        app.operation(&format!("appearance-{language}"));
        let first = app.operation("organize-gesture-hover-replace");
        let bounds = &first["work"]["dropOverlay"];
        assert_eq!(bounds[2], "replace");
        let top = bounds[0].as_f64().unwrap();
        assert!(top > last_top, "{bounds}");
        last_top = top;
        let bottom = top + bounds[1].as_f64().unwrap();
        assert!((430.0..650.0).contains(&bottom), "{bounds}");
        assert_eq!(app.operation("organize-gesture-hover-append")["work"]["dropOverlay"][2], "append");
        let after = app.operation("organize-gesture-hover-exit");
        assert!(after["work"]["dropOverlay"].is_null());
        assert_eq!(before["work"]["queues"], after["work"]["queues"]);
        assert_eq!(before["work"]["delivery"], after["work"]["delivery"]);
    }
    app.operation("appearance-korean");
    app.operation("organize-keys-tool-cards");
    app.operation("organize-keys-bar-tool-cover");
    let blocked = app.operation("organize-gesture-hover-image");
    assert!(blocked["work"]["dropOverlay"].is_null());
    app.operation("organize-gesture-hover-exit");
    let book = app.operation("organize-gesture-add-book");
    assert_eq!(book["work"]["tools"]["count"], 1);
    for (kind, mode) in [("image", "image"), ("mixed", "append"), ("replace", "replace")] {
        let over = app.operation(&format!("organize-gesture-hover-{kind}"));
        assert_eq!(over["work"]["dropOverlay"][2], mode);
        let exit = app.operation("organize-gesture-hover-exit");
        assert_eq!(exit["work"]["tools"]["count"], 1);
    }
    app.operation("organize-keys-tool-cards");
    app.operation("organize-keys-bar-tool-txt");
    let text = app.operation("organize-gesture-hover-file");
    assert_eq!(text["work"]["dropOverlay"][2], "text");
    assert_eq!(text["work"]["dropOverlay"][0], preview["work"]["dropOverlay"][0]);
    app.operation("organize-gesture-hover-exit");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn file_drop_replacement_reloads_matching_paths_in_every_queue() {
    fn drop_files(app: &mut App, tool: &str, mode: &str, names: &str) -> Value {
        let over = app.operation(&format!("organize-gesture-queue-{mode}-{names}"));
        assert_eq!(over["work"]["dropOverlay"][2], mode, "{tool} {names}");
        let count = over["work"]["delivery"][0].as_u64().unwrap();
        let sent = app.operation(&format!("organize-gesture-queue-{mode}-submit"));
        assert_eq!(sent["work"]["delivery"][0], count + 1, "{tool} {mode} {names}");
        assert!(sent["work"]["dropOverlay"].is_null());
        if tool == "meta" {
            assert_eq!(sent["work"]["menu"], "MetadataScope");
            return app.operation("organize-work-just");
        }
        sent
    }

    fn counts(report: &Value, tool: &str) -> Value {
        let work = &report["work"];
        let tools = &work["tools"];
        let q = match tool {
            "org" => &work["queues"][0],
            "ren" => &work["queues"][1],
            "meta" => &work["queues"][2],
            "cover" => return json!([tools["count"], tools["checked"]]),
            "epub" => return json!([tools["compact"]["count"], tools["compact"]["checked"]]),
            "add" | "remove" => return json!([tools["tags"]["provided"], tools["tags"]["checked"]]),
            "names" => return tools["optimizer"]["scanned"].clone(),
            _ => unreachable!(),
        };
        json!([q[0], q[1]])
    }

    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in ["art/01.png", "art/02.png"] {
        archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(include_bytes!("../assets/app.png")).unwrap();
    }
    let comic = archive.finish().unwrap().into_inner();
    for tool in ["org", "ren", "meta", "cover", "epub", "add", "remove", "names"] {
        // Tag tools exclude hidden and symlinked ancestors, including .tmp and macOS /var.
        let home = tempfile::Builder::new().prefix("bm-drop-").tempdir().unwrap();
        let root = home.path().canonicalize().unwrap();
        let dir = root.join("app/drop");
        fs::create_dir_all(&dir).unwrap();
        let (ext, data) = if tool == "epub" {
            ("epub", include_bytes!("../examples/books/02 바다를 걷는 시간.epub").as_slice())
        } else { ("cbz", comic.as_slice()) };
        let (a, b, c) = (format!("A.{ext}"), format!("B.{ext}"), format!("C.{ext}"));
        for name in [&a, &b, &c] { fs::write(dir.join(name), data).unwrap(); }
        let mut app = sample_books_with(&root, |cmd| {
            cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
        })();
        app.operation("");
        app.operation("root");
        app.operation("organize-keys-tool-cards");
        app.operation(&format!("organize-keys-bar-tool-{tool}"));
        let check = |v: Value, n: u64, checked: u64| {
            let expected = if tool == "names" { json!(n) } else { json!([n, checked]) };
            assert_eq!(counts(&v, tool), expected, "{tool} {}", v["work"]["menu"]);
        };
        check(drop_files(&mut app, tool, "append", &format!("{a}+{b}")), 2, 2);
        let toggle = if tool == "meta" { "organize-keys-bar-meta-toggle" } else { "organize-keys-bar-work-check" };
        if matches!(tool, "org" | "ren" | "meta" | "cover" | "epub") {
            check(app.operation(toggle), 2, 0);
            if tool == "meta" {
                app.operation(&format!("organize-gesture-queue-replace-{b}"));
                app.operation("organize-gesture-queue-replace-submit");
                check(app.operation("organize-work-cancel"), 2, 0);
            } else {
                check(drop_files(&mut app, tool, "append", &b), 2, 0);
            }
        }
        if tool == "cover" {
            // Exit and re-enter over an occluding table cell before another frame.
            app.operation("organize-gesture-queue-replace-A.cbz+B.cbz");
            check(drop_files(&mut app, tool, "replace", "reenter-B.cbz"), 1, 1);
        } else {
            check(drop_files(&mut app, tool, "replace", &b), 1, 1);
        }
        if matches!(tool, "org" | "ren" | "meta" | "cover" | "epub") {
            check(app.operation(toggle), 1, 0);
            check(drop_files(&mut app, tool, "replace", &b), 1, 1);
        }
        check(drop_files(&mut app, tool, "replace", &format!("{b}+{c}")), 2, 2);
        check(drop_files(&mut app, tool, "replace", &format!("{c}+{c}")), 1, 1);
        if tool == "org" {
            fs::write(dir.join("bad.zip"), b"invalid").unwrap();
            check(drop_files(&mut app, tool, "replace", "bad.zip"), 1, 1);
        }
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn workspace_tab_order_and_language_menu_return_to_their_buttons() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let initial = run("bar-tab-click");
    let tab = initial["barFocus"].as_u64().expect("active workspace tab");
    let next = run("tab");
    assert_eq!(next["barFocus"], tab + 1);
    assert_eq!(next["control"], "tabs");
    assert_eq!(next["hint"], true);
    assert_eq!(run("shift-tab")["barFocus"], tab);
    let menu = run("bar-lang");
    assert_eq!(menu["menu"], "language");
    assert_eq!(menu["cursor"], 0);
    assert_eq!(run("up")["cursor"], 2);
    assert_eq!(run("left")["cursor"], 2);
    assert_eq!(run("down")["cursor"], 0);
    assert_eq!(run("end")["cursor"], 2);
    assert_eq!(run("home")["cursor"], 0);
    let trigger = run("escape");
    assert_eq!(trigger["control"], "toolbar");
    assert_eq!(run("up")["cursor"], 2);
    let index = trigger["barFocus"].as_u64().unwrap();
    assert_eq!(run("tab")["barFocus"], index + 1);
    assert_eq!(run("shift-tab")["barFocus"], index);
    assert_eq!(run("down")["cursor"], 0);
    assert_eq!(run("shift-tab")["barFocus"], index - 1);
    assert_eq!(run("tab")["barFocus"], index);
    assert_eq!(run("up")["cursor"], 2);
    assert_eq!(run("escape")["barFocus"], index);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
fn assert_scroll_frames(state: &Value, from: f64, to: f64) {
    let frames = state.get("work").unwrap_or(state)["scrollFrames"].as_array().unwrap().iter()
        .map(|n| n.as_f64().unwrap()).collect::<Vec<_>>();
    assert!(frames.iter().any(|&y| y > from.min(to) && y < from.max(to)), "{from} -> {to}: {frames:?}");
    assert!(frames.windows(2).all(|p| (p[1] - p[0]) * (to - from) >= 0.), "{frames:?}");
    assert!((frames.last().unwrap() - to).abs() < 0.5, "{to}: {frames:?}");
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn workspace_commands_keep_search_focus_and_return_to_the_toolbar() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"));
    run("scroll-full");
    assert_eq!(run("menu-shortcut")["controls"]["menu"], "commands");
    assert_eq!(run("down")["work"]["commandIndex"], 1);
    let again = run("menu-shortcut");
    assert_eq!(again["controls"]["menu"], "commands");
    assert_eq!(again["work"]["commandIndex"], 1);
    let last = run("end");
    assert_eq!(last["work"]["commandIndex"], 33);
    let bottom = last["work"]["commandY"].as_f64().unwrap();
    assert_scroll_frames(&last, 0., bottom);
    let first = run("down");
    assert_eq!(first["work"]["commandIndex"], 0);
    let top = first["work"]["commandY"].as_f64().unwrap();
    assert!(top <= 2.);
    assert_scroll_frames(&first, bottom, top);
    run("scroll-reduced");
    let dragged = run("thumb-commands");
    assert!(dragged["work"]["commandY"].as_f64().unwrap() >= bottom);
    assert_eq!(dragged["work"]["commandIndex"], 0);
    run("home");
    let jump = run("end");
    assert_eq!(jump["work"]["commandY"], last["work"]["commandY"]);
    assert!(jump["work"]["scrollFrames"].as_array().unwrap().is_empty());
    run("home");
    run("scroll-full");
    let close = run("tab");
    assert_eq!(close["controls"]["control"], "command-close");
    assert_eq!(close["controls"]["hint"], false);
    run("tab");
    assert_eq!(run("up")["work"]["commandIndex"], 33);
    assert_eq!(run("escape")["controls"]["control"], "menu");
    assert_eq!(run("bar-commands")["controls"]["menu"], "commands");
    let over = run("bar-menu-fourth-over");
    assert_eq!(over["controls"]["commandHover"], json!([0., 1.]));
    assert_eq!(over["work"]["commandIndex"], 0);
    assert_eq!(run("down")["work"]["commandIndex"], 1);
    assert_eq!(run("bar-menu-dismiss")["controls"]["control"], "menu");
    run("menu-shortcut");
    assert_eq!(run("bar-menu-close")["controls"]["control"], "menu");
    run("menu-shortcut");
    let clicked = run("bar-menu-fourth");
    assert_eq!(clicked["work"]["tab"], "metadata");
    assert_eq!(clicked["controls"]["control"], "menu");
    assert_eq!(clicked["controls"]["hint"], false);
    let next = run("tab");
    assert_eq!(next["controls"]["control"], "toolbar");
    assert_eq!(next["controls"]["barFocus"].as_u64().unwrap(), clicked["controls"]["barFocus"].as_u64().unwrap() + 1);
    run("menu-shortcut");
    let folder = run("enter");
    assert_eq!(folder["work"]["tab"], "folder");
    assert_eq!(folder["controls"]["control"], "menu");
    assert_eq!(folder["controls"]["hint"], true);
    assert_eq!(run("tab")["controls"]["control"], "toolbar");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn replacing_the_command_menu_with_a_dialog_returns_tab_to_the_window_edge() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"));
    run("scroll-reduced");
    for (start, up, dialog, direction, target) in [
        ("bar-commands", 2, "Help", "shift-tab", "support"),
        ("menu-shortcut", 10, "Preferences", "tab", "brand-home"),
    ] {
        run(start);
        run("end");
        for _ in 0..up { run("up"); }
        assert_eq!(run("enter")["work"]["menu"], dialog);
        let closed = run("escape");
        assert_eq!(closed["work"]["menu"], "None");
        assert!(closed["controls"]["control"].is_null());
        assert_eq!(run(direction)["controls"]["control"], target);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn workspace_menu_uses_navigation_keys_for_results_and_edits_an_unmatched_query() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    app.operation("organize-work-menu");
    let mut check = |op: &str, row: usize, range: [usize; 2]| {
        let state = app.operation(&format!("organize-{op}"));
        let work = &state["work"];
        assert_eq!(work["commandIndex"], row, "{op}");
        assert_eq!(work["commandSelection"], json!(range), "{op}");
    };
    check("work-query", 0, [5, 5]);
    check("keys-left", 0, [4, 4]);
    check("keys-shift-end", 1, [4, 4]);
    check("keys-shift-home", 0, [4, 4]);
    check("keys-shift-up", 1, [4, 4]);
    check("keys-shift-down", 0, [4, 4]);
    check("work-no-command", 0, [17, 17]);
    check("keys-home", 0, [0, 0]);
    check("keys-shift-end", 0, [0, 17]);
    check("keys-up", 0, [0, 0]);
    check("keys-down", 0, [17, 17]);
    check("keys-shift-up", 0, [17, 0]);
    app.operation("organize-keys-escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn workspace_logo_returns_to_dashboard_from_a_folder_and_another_tab() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for start in ["root", "organize-work-org"] {
        app.operation(start);
        let logo = app.operation("organize-keys-focus-brand-home");
        assert_eq!(logo["controls"]["control"], "brand-home");
        assert_eq!(logo["controls"]["inDashboard"], false);
        let home = app.operation("organize-keys-enter");
        assert_eq!(home["controls"]["menu"], "none");
        assert_eq!(home["controls"]["inDashboard"], true);
        assert_eq!(home["controls"]["control"], "brand-home");
        assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "panel");
        app.operation(start);
        let clicked = app.operation("organize-keys-bar-home");
        assert_eq!(clicked["controls"]["menu"], "none");
        assert_eq!(clicked["controls"]["inDashboard"], true);
        assert_eq!(clicked["controls"]["control"], "brand-home");
        assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "support");
        assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "brand-home");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn sidebar_display_menus_open_at_the_clicked_section_and_close_with_escape() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for (trigger, menu) in [("sidebar-links", "links-panel"), ("sidebar-libraries", "library-panel")] {
        let state = app.operation(&format!("organize-keys-{trigger}"));
        let controls = &state["controls"];
        assert_eq!(controls["menu"], menu, "{controls}");
        assert_eq!(controls["sidebar"]["anchored"], true, "{controls}");
        let next = app.operation("organize-keys-escape");
        assert_eq!(next["controls"]["menu"], "none");
        assert_eq!(next["controls"]["control"], "section-more", "{next}");
        for (key, expected) in [("tab", "brand-home"), ("shift-tab", "support")] {
            app.operation(&format!("organize-keys-{trigger}"));
            let moved = app.operation(&format!("organize-keys-{key}"));
            assert_eq!(moved["controls"]["menu"], "none");
            assert_eq!(moved["controls"]["control"], expected, "{moved}");
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn sidebar_display_menu_drag_and_keys_move_the_same_rows_and_keep_focus() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut run = |key: &str| app.operation(&format!("organize-keys-{key}"))["controls"].clone();
    let opened = run("sidebar-links");
    assert_eq!(opened["sidebar"]["linkFocusVisible"], false);
    let initial = opened["sidebar"]["links"].clone();
    assert_eq!(initial, json!([0,1,2,3,4,5,6,7,8]));
    for op in ["drag-link-outside", "drag-link-hint"] {
        let state = run(op);
        assert_eq!(state["menu"], "links-panel");
        assert_eq!(state["sidebar"]["links"], initial);
    }
    let held = run("drag-link-hold");
    assert_eq!(held["sidebar"]["dropRow"], 3);
    assert_eq!(held["sidebar"]["links"], initial);
    let cancelled = run("escape");
    assert_eq!(cancelled["menu"], "links-panel");
    assert!(cancelled["sidebar"]["dropRow"].is_null());
    assert_eq!(cancelled["sidebar"]["links"], initial);
    let dragged = run("drag-link-row");
    assert_eq!(dragged["sidebar"]["links"], json!([1,2,3,0,4,5,6,7,8]));
    assert_eq!(dragged["sidebar"]["linkCursor"], 3);
    assert_eq!(run("home")["sidebar"]["grip"], false);
    assert_eq!(run("down")["sidebar"]["linkCursor"], 1);
    assert_eq!(run("left")["sidebar"]["grip"], true);
    let hovered = run("bar-link-grip-over");
    assert_eq!(hovered["sidebar"]["linkFocusVisible"], true);
    assert_eq!(hovered["sidebar"]["linkCursor"], 1);
    assert_eq!(run("bar-leave")["sidebar"]["linkFocusVisible"], true);
    assert_eq!(run("down")["sidebar"]["links"], json!([1,3,2,0,4,5,6,7,8]));
    assert_eq!(run("right")["sidebar"]["grip"], false);
    assert_eq!(run("space")["sidebar"]["visibleLinks"], json!([1,3,0,4,5,6,7,8]));
    assert_eq!(run("end")["sidebar"]["linkCursor"], 8);
    assert_eq!(run("escape")["control"], "section-more");
    assert_eq!(run("sidebar-libraries")["cursor"], 0);
    run("down");
    let counted = run("enter");
    assert_eq!(counted["sidebar"]["settings"]["count"], 8);
    assert_eq!(counted["control"], "section-more");
    assert_eq!(run("sidebar-libraries")["cursor"], 1);
    run("end");
    let date = run("space");
    assert_eq!(date["menu"], "library-panel");
    assert_eq!(date["sidebar"]["settings"]["info"], json!([true,true,false]));
    assert_eq!(run("escape")["control"], "section-more");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn dashboard_keeps_its_place_through_work_tabs_but_restarts_the_shelves_after_a_library_visit() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    for i in 0..10 {
        fs::write(home.path().join(format!("books/part-{i}.txt")), "본문").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-{op}"))["controls"].clone();
    run("keys-journey-sample");
    run("keys-scroll-full");
    run("keys-focus-play");
    assert_eq!(run("keys-enter")["journey"]["autoplay"], false);
    assert_eq!(run("keys-right")["journey"]["pick"], 1);
    run("keys-focus-continue-info");
    assert_eq!(run("keys-left")["journey"]["index"], 1);
    run("keys-scroll-reduced");
    run("keys-focus-shelf-move");
    let moved = run("keys-enter");
    let shelves = &moved["journey"]["shelves"];
    assert!(shelves[0].as_u64().unwrap() > 0);
    let end = run("keys-end");
    let y = &end["journal"]["scroll"];
    assert!(y.as_f64().unwrap() > 0.);
    for op in ["keys-bar-home", "work-org", "keys-bar-home"] {
        let state = run(op);
        if op == "work-org" { continue; }
        assert_eq!(state["journal"]["scroll"], *y);
        assert_eq!(state["journey"]["shelves"], *shelves);
        assert_eq!(state["journey"]["index"], 1);
        assert_eq!(state["journey"]["pick"], 1);
        assert_eq!(state["journey"]["autoplay"], false);
    }
    run("keys-focus-reading");
    run("keys-enter");
    let back = run("keys-bar-home");
    assert_eq!(back["journal"]["scroll"], 0.);
    assert_eq!(back["journey"]["shelves"], json!([0, 0]));
    assert_eq!(back["journey"]["index"], 0);
    assert_eq!(back["journey"]["pick"], 1);
    assert_eq!(back["journey"]["autoplay"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn dashboard_journey_selects_the_chosen_recent_book_and_opens_the_detail_panel() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let dashboard = run("journey-sample");
    assert_eq!(dashboard["details"]["open"], false);
    assert_eq!(dashboard["journey"]["statLinks"], 3);
    assert_eq!(run("focus-reading")["control"], "reading");
    assert_eq!(run("shift-tab")["control"], "open-library");
    assert_eq!(run("shift-tab")["control"], "open-folder");
    for name in ["open-library", "reading", "resume", "continue-info"] {
        let state = run("tab");
        assert_eq!(state["control"], name);
        assert_eq!(state["keyboard"], true);
        assert_eq!(state["journey"]["visible"], true);
    }
    assert_eq!(run("tab")["control"], "prev");
    let previous = run("enter");
    assert_eq!(previous["control"], "prev");
    assert_eq!(previous["journey"]["index"], 1);
    assert_eq!(run("right")["journey"]["index"], 0);
    assert_eq!(run("focus-shuffle")["control"], "shuffle");
    assert_eq!(run("tab")["control"], "read-rec");
    let next = run("tab");
    let arrow = if next["control"] == "rec-book" { run("tab") } else { next };
    assert_eq!(arrow["control"], "prev");
    let pick = run("enter");
    assert_eq!(pick["control"], "prev");
    assert_eq!(pick["journey"]["pick"], 1);
    assert_eq!(pick["journey"]["index"], 0);
    assert_eq!(run("shift-right")["journey"]["pick"], 1);
    assert_eq!(run("right")["journey"]["pick"], 0);
    assert_eq!(run("tab")["control"], "page-dot");
    assert_eq!(run("focus-shelf-link")["control"], "shelf-link");
    let book = run("tab");
    assert_eq!(book["control"], "shelf", "{book}");
    assert_eq!(book["hint"], false);
    assert_eq!(book["journey"]["visible"], true, "{book}");
    assert_eq!(run("shift-tab")["control"], "shelf-link");
    run("focus-today");
    let next = run("tab");
    assert_eq!(next["control"], "prev-month", "{next}");
    assert_eq!(next["journey"]["visible"], true);
    run("escape");
    run("home");
    assert_eq!(run("focus-continue-info")["control"], "continue-info");
    for (key, index) in [("shift-right", 0), ("left", 1), ("right", 0), ("right", 1)] {
        let view = run(key);
        assert_eq!(view["journey"]["index"], index, "{view}");
    }
    let detail = run("enter");
    assert_eq!(detail["journey"]["recent"], true, "{detail}");
    assert_eq!(detail["journey"]["selected"], 1);
    assert_eq!(detail["details"]["open"], true);
    assert_eq!(detail["selection"], 1);
    assert_eq!(detail["menu"], "none");
    assert_eq!(run("dashboard")["journey"]["index"], 0);
    run("focus-reading");
    assert_eq!(run("enter")["journey"]["recent"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_groups_open_with_one_click_and_keep_the_folder_layout() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(run("1")["view"], "Table");
    let view = run("author-sample");
    assert_eq!(view["groups"], 5);
    assert_eq!(view["sidebar"]["browse"]["shelfView"], "Grid");
    assert_eq!(view["sidebar"]["browse"]["matches"], 8);
    let detail = run("author-click");
    assert_eq!(detail["sidebar"]["browse"]["authorDetail"], true, "{detail}");
    assert_eq!(detail["sidebar"]["browse"]["matches"], 1);
    assert_eq!(run("bar-writer-list")["control"], "author-list");
    assert_eq!(run("tab")["authorFocus"], "author-book");
    let hover = run("bar-leave");
    assert_eq!(hover["authorFocus"], "author-book");
    assert_eq!(hover["authorFocusVisible"], true);
    assert_eq!(run("bar-writer-grid")["control"], "author-grid");
    assert_eq!(run("tab")["control"], "author-list");
    assert_eq!(run("enter")["sidebar"]["browse"]["shelfView"], "Tile");
    run("focus-author-sort");
    assert_eq!(run("enter")["count"], 2);
    run("end");
    assert_eq!(run("enter")["sidebar"]["browse"]["byAdded"], true);
    assert_eq!(run("author-query")["sidebar"]["browse"]["matches"], 0);
    let clear = run("escape");
    assert_eq!(clear["sidebar"]["browse"]["matches"], 1);
    assert_eq!(clear["authorFocus"], "author-search");
    assert_eq!(run("escape")["authorFocus"], "author-search");
    assert_eq!(run("tab")["control"], "author-sort");
    assert_eq!(run("escape")["control"], "author-sort");
    run("focus-author-grid");
    assert_eq!(run("enter")["sidebar"]["browse"]["shelfView"], "Grid");
    assert_eq!(run("book")["sidebar"]["browse"]["hasDetails"], true);
    assert_eq!(run("escape")["sidebar"]["browse"]["hasDetails"], true);
    assert_eq!(run("escape")["sidebar"]["browse"]["authorDetail"], true);
    let back = run("bar-nav-back");
    assert_eq!(back["groups"], 5);
    assert_eq!(back["active"], 0);
    assert_eq!(back["view"], "Table");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_directory_thumb_scrolls_the_names_without_moving_the_selected_book() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("root");
    app.operation("appearance-english");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("author-sample");
    run("author-click");
    let before = run("book");
    assert_eq!(before["authorScroll"][0], 0.);
    assert!(before["authorScroll"][1].as_f64().unwrap() > 0.);
    let after = run("author-drag");
    assert_eq!(after["authorScroll"][0], before["authorScroll"][1]);
    assert_eq!(after["active"], before["active"]);
    assert_eq!(after["range"], before["range"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_tab_order_includes_the_profile_search_books_and_directory_without_opening_a_book() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("author-sample");
    run("author-click");
    for expected in ["edit-author", "author-search", "author-sort", "author-grid", "author-list", "author-book"] {
        let step = run("tab");
        assert_eq!(step["control"].as_str().or(step["authorFocus"].as_str()), Some(expected), "{step}");
    }
    assert_eq!(run("tab")["control"], "toggle-side");
    assert_eq!(run("shift-tab")["authorFocus"], "author-book");
    for key in ["enter", "space"] {
        let selected = run(key);
        assert_eq!(selected["authorFocus"], "author-book");
        assert_eq!(selected["sidebar"]["browse"]["hasDetails"], true);
    }
    run("escape");
    assert_eq!(run("bar-book-magnifier")["authorFocus"], "author-search");
    assert_eq!(run("tab")["control"], "author-sort");
    run("focus-author-list");
    run("enter");
    assert_eq!(run("tab")["authorFocus"], "author-book");
    for _ in 0..6 { run("shift-tab"); }
    let last = run("shift-tab");
    assert_eq!(last["authorFocus"], "directory-author", "{last}");
    assert_eq!(last["authorIndex"], 7);
    for key in ["up", "left", "home", "pagedown", "end"] {
        let scrolled = run(key);
        assert_eq!(scrolled["authorIndex"], 7);
        assert_eq!(scrolled["authorShelfScroll"], last["authorShelfScroll"]);
    }
    assert_eq!(run("shift-tab")["authorIndex"], 6);
    assert_eq!(run("bar-leave")["authorFocusVisible"], true);
    assert_eq!(run("escape")["authorFocus"], "directory-author");
    assert_eq!(run("enter")["sidebar"]["browse"]["authorDetail"], true);
    assert_eq!(run("tab")["control"], "edit-author");
    assert_eq!(run("escape")["control"], "edit-author");
    let restored = run("bar-nav-back");
    assert_eq!(restored["authorFocus"], "author-card");
    assert_eq!(run("escape")["authorFocus"], "author-card");
    assert_eq!(restored["authorIndex"], 6);
    assert_eq!(run("tab")["authorIndex"], 7);
    assert_eq!(run("bar-leave")["authorFocusVisible"], true);
    assert_eq!(run("space")["sidebar"]["browse"]["authorDetail"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_history_goes_back_to_the_directory_after_switching_profiles() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    app.operation("root");
    let key = |app: &mut App, op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for back in ["navigation-back", "navigation-alt-back", "organize-keys-bar-nav-back"] {
        key(&mut app, "author-sample");
        key(&mut app, "author-click");
        let portrait = key(&mut app, "shift-tab");
        assert_eq!(portrait["control"], "author-avatar");
        assert_eq!(portrait["authorPhotoOpacity"], 1.0);
        let directory = key(&mut app, "shift-tab");
        assert_eq!(directory["authorIndex"], 7);
        assert_eq!(directory["authorPhotoOpacity"], 0.0);
        assert_eq!(key(&mut app, "enter")["sidebar"]["browse"]["authorDetail"], true);
        assert_eq!(app.operation(back)["route"], "Authors", "{back}");
        let previous = key(&mut app, "shift-tab");
        assert_eq!(previous["authorFocus"], "author-card", "{back}");
        assert_eq!(previous["authorIndex"], 6, "{back}");
        assert_eq!(app.operation("navigation-forward")["route"], "Authors");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_more_is_reachable_after_each_page_and_resets_when_search_changes() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for i in 0..399 {
        fs::write(home.path().join(format!("books/아주 길게 적은 제목이 두 줄로 이어지는 책 {i}.txt")), "책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("author-sample");
    assert_eq!(run("author-click")["authorRemaining"], 101);
    let down = run("down");
    assert_eq!(down["authorShelfScroll"][0], 40.);
    assert_eq!(down["sidebar"]["browse"]["hasDetails"], false);
    assert_eq!(run("end")["bottom"], 0.);
    let edit = run("tab");
    assert_eq!(edit["control"], "edit-author");
    assert_eq!(edit["authorShelfScroll"][0], 0.);
    assert_eq!(run("down")["authorShelfScroll"][0], 40.);
    assert_eq!(run("home")["authorShelfScroll"][0], 0.);
    assert_eq!(run("tab")["authorFocus"], "author-search");
    assert_eq!(run("down")["authorShelfScroll"][0], 0.);
    let page = run("pagedown")["authorShelfScroll"][0].as_f64().unwrap();
    assert!(page > 40.);
    assert_eq!(run("end")["authorShelfScroll"][0], page);
    assert_eq!(run("pageup")["authorShelfScroll"][0], 0.);
    assert_eq!(run("tab")["control"], "author-sort");
    assert_eq!(run("tab")["control"], "author-grid");
    assert_eq!(run("tab")["control"], "author-list");
    assert_eq!(run("pagedown")["authorShelfScroll"][0], page);
    assert_eq!(run("end")["bottom"], 0.);
    assert_eq!(run("home")["authorShelfScroll"][0], 0.);
    assert_eq!(run("tab")["authorFocus"], "author-book");
    for (last, left) in [(99, 1), (199, 0)] {
        let first = last - 99;
        let end = run("end");
        assert_eq!(end["authorIndex"], first);
        assert_eq!(end["bottom"], 0.);
        assert_eq!(run("home")["authorShelfScroll"][0], 0.);
        let down = run("down");
        assert_eq!(down["authorIndex"], first);
        assert_eq!(down["authorShelfScroll"][0], 40.);
        assert_eq!(run("right")["authorIndex"], first);
        assert_eq!(run("pagedown")["authorIndex"], first);
        for index in first + 1..=last {
            assert_eq!(run("tab")["authorIndex"], index);
        }
        let more = run("tab");
        assert_eq!(more["control"], "author-more", "{more}");
        let expanded = run("enter");
        assert_eq!(expanded["authorRemaining"], left, "{expanded}");
        assert_eq!(expanded["authorIndex"], last + 1);
    }
    assert_eq!(run("tab")["control"], "toggle-side");
    assert_eq!(run("author-query")["authorRemaining"], 0);
    assert_eq!(run("bar-clear-field")["authorRemaining"], 101);
    assert_eq!(run("author-query")["authorRemaining"], 0);
    assert_eq!(run("escape")["authorRemaining"], 101);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn recent_select_returns_to_its_button_on_resize_and_outside_scroll() {
    let tmp = tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let mut app = sample_books_with(&home, |cmd| {
        cmd.arg("--window-check");
        for i in 1..9 {
            let folder = home.join(format!("library-{i}"));
            fs::create_dir(&folder).unwrap();
            cmd.arg("--folder").arg(folder);
        }
    })();
    app.operation("");
    let key = |app: &mut App, op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key(&mut app, "added");
    key(&mut app, "focus-recent-filter");
    assert_eq!(key(&mut app, "down")["menu"], "recent-filter");
    assert_eq!(key(&mut app, "library-wheel-top")["menu"], "recent-filter");
    let moved = key(&mut app, "library-wheel");
    assert!(moved["sidebar"]["listY"].as_f64().unwrap() > 0.);
    assert_eq!(moved["menu"], "none");
    assert_eq!(moved["control"], "recent-filter");
    assert_eq!(key(&mut app, "tab")["row"], 1);
    assert_eq!(key(&mut app, "down")["menu"], "recent-filter");
    app.operation("resize-main-height");
    let resized = key(&mut app, "bar-leave");
    assert_eq!(resized["menu"], "none");
    assert_eq!(resized["control"], "recent-filter");
    assert_eq!(resized["row"], 1);
    assert_eq!(key(&mut app, "tab")["row"], 2);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn recent_filters_keep_their_order_and_shelf_coordinates_at_minimum_size() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    assert_eq!(app.operation("")["viewport"], json!([1280., 720.]));
    for language in ["english", "japanese", "korean"] {
        app.operation(&format!("appearance-{language}"));
        let controls = &app.operation("organize-keys-updated")["controls"];
        let status = &controls["shelfStatus"];
        for i in 0..2 {
            let drawn = status["drawn"][i].as_f64().unwrap();
            let measured = status["measured"][i].as_f64().unwrap();
            assert!((drawn - measured).abs() <= 1., "{language} {status}");
        }
        let bounds = controls["browseBounds"].as_array().unwrap();
        let reset = bounds.iter().find(|r| r[0] == "clear-list").unwrap();
        let views = bounds.iter().find(|r| r[0] == "view").unwrap();
        let stacked = views[2].as_f64().unwrap() - reset[2].as_f64().unwrap() > 10.;
        assert_eq!(stacked, language != "korean", "{language} {bounds:?}");
        assert!(bounds.iter().all(|r| r[1].as_f64().unwrap() + r[3].as_f64().unwrap() <= 1280.));
        app.operation("organize-keys-focus-recent-filter");
        for _ in 0..5 {
            assert!(app.operation("organize-keys-down")["controls"]["count"].as_u64().unwrap() > 0);
            assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], "recent-filter");
            app.operation("organize-keys-tab");
        }
        assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "recent-filter");
        let reading = app.operation("organize-keys-recent");
        let fields = reading["controls"]["browseBounds"].as_array().unwrap();
        let top = |key: &str| fields.iter().find(|r| r[0] == key).unwrap()[2].as_f64().unwrap();
        assert!((top("clear-list") - top("view")).abs() <= 4., "{language} {fields:?}");
    }

    // With the inspector on the right, the carets remain visible. At 155%
    // the result count occupies a row between the filters and view controls.
    assert_eq!(app.operation("organize-local-read")["finished"], 2);
    app.operation("root");
    for key in ["focus-more", "enter", "down", "down"] {
        app.operation(&format!("organize-keys-{key}"));
    }
    assert_eq!(app.operation("organize-keys-enter")["controls"]["details"]["side"], true);
    app.operation("appearance-english");
    let reading = app.operation("organize-keys-recent");
    let controls = &reading["controls"];
    let fields = controls["browseBounds"].as_array().unwrap();
    let find = |name: &str| fields.iter().find(|r| r[0] == name).unwrap();
    let period = find("recent-filter");
    assert!(period[3].as_f64().unwrap() >= 80., "{fields:?}");
    let distance = find("view")[2].as_f64().unwrap() - period[2].as_f64().unwrap();
    assert!(distance >= 75., "{fields:?}");
    let status = &controls["shelfStatus"];
    for i in 0..2 {
        let drawn = status["drawn"][i].as_f64().unwrap();
        assert!((drawn - status["measured"][i].as_f64().unwrap()).abs() <= 1., "{status}");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reading_list_toolbars_and_filters_stay_specific_to_each_list() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for list in ["favorites", "empty-collections", "wishlist", "authors", "recent", "added", "updated"] {
        let view = run(list);
        let b = &view["sidebar"]["browse"];
        let tools = b["tools"].as_array().unwrap();
        for tool in ["search-scope", "genres", "search-db", "fav"] {
            assert!(!tools.contains(&json!(tool)), "{list} {tools:?}");
        }
        for tool in ["filters", "groups", "sort", "view-options", "more"] {
            assert_eq!(tools.contains(&json!(tool)), matches!(list, "favorites" | "empty-collections"), "{list} {tools:?}");
        }
        let recent = matches!(list, "recent" | "added" | "updated");
        assert_eq!(tools.iter().filter(|id| *id == "recent-filter").count(), if recent { 5 } else { 0 });
        assert_eq!(tools.contains(&json!("view")), list != "authors");
        assert_eq!(tools.contains(&json!("new-list")), list == "empty-collections");
        assert_eq!(tools.contains(&json!("detail")), matches!(list, "added" | "updated"));
        if recent {
            assert_eq!(b["period"], if list == "recent" { 0 } else { 14 });
            assert_eq!(b["desc"], true);
            assert_eq!(b["sort"], "activity");
        }
    }
    run("added");
    run("focus-recent-filter");
    assert_eq!(run("down")["count"], 4);
    assert_eq!(run("down")["cursor"], 1);
    let over = run("bar-three-days-over");
    assert_eq!(over["cursor"], 1);
    assert_eq!(over["periodHighlights"], json!([1., 1.]));
    assert_eq!(run("bar-leave")["periodHighlights"], json!([1., 0.]));
    assert_eq!(run("end")["cursor"], 3);
    assert_eq!(run("enter")["sidebar"]["browse"]["period"], 1);
    assert_eq!(run("bar-period")["cursor"], 3);
    assert_eq!(run("escape")["control"], "recent-filter");
    assert_eq!(run("up")["cursor"], 3);
    assert_eq!(run("home")["cursor"], 0);
    assert_eq!(run("escape")["control"], "recent-filter");
    assert_eq!(run("tab")["control"], "recent-filter");
    assert_eq!(run("down")["count"], 3);
    run("down");
    assert_eq!(run("enter")["sidebar"]["browse"]["selected"], json!(["EPUB"]));
    run("tab");
    assert_eq!(run("down")["count"], 4);
    run("down");
    assert_eq!(run("enter")["sidebar"]["browse"]["filter"], "미독");
    run("tab");
    assert_eq!(run("down")["count"], 8);
    run("down");
    let by_name = run("enter");
    assert_eq!(by_name["sidebar"]["browse"]["desc"], false);
    assert_eq!(by_name["sidebar"]["browse"]["sort"], "name");
    run("tab");
    run("down");
    assert_eq!(run("enter")["sidebar"]["browse"]["desc"], true);
    assert_eq!(run("ctrl-f")["search"], true);
    run("no-matches");
    assert_eq!(run("enter")["searchState"]["reset"], true);
    assert_eq!(run("updated")["sidebar"]["browse"]["selected"], json!([]));
    let returned = run("added");
    assert_eq!(returned["sidebar"]["browse"]["period"], 1);
    assert_eq!(returned["sidebar"]["browse"]["selected"], json!(["EPUB"]));
    assert_eq!(returned["sidebar"]["browse"]["filter"], "미독");
    assert_eq!(returned["sidebar"]["browse"]["sort"], "name");
    assert_eq!(returned["sidebar"]["browse"]["desc"], true);
    assert_eq!(returned["details"]["query"], "");
    run("focus-clear-list");
    let reset = run("enter");
    assert_eq!(reset["control"], "clear-list");
    let b = &reset["sidebar"]["browse"];
    assert_eq!(b["period"], 14);
    assert_eq!(b["selected"], json!([]));
    assert_eq!(b["sort"], "activity");
    assert_eq!(b["matches"], 2);
    assert_eq!(run("ctrl-a")["selection"], 2);
    run("updated");
    assert_eq!(run("added")["selection"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn move_preview_scrolls_without_changing_the_target_or_moving_files() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let books = home.path().join("books");
    for i in 0..28 {
        fs::write(books.join(format!("part{i}.txt")), "preview").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    assert_eq!(key("ctrl-a")["controls"]["selection"], 30);
    let start = key("bar-batch-move");
    assert_eq!(start["moves"], json!([30, 0, 0]));
    assert_eq!(start["controls"]["control"], "move-destination");
    let tab = key("tab");
    assert_eq!(tab["controls"]["control"], "move-parent");
    let label = key("bar-destination-label");
    assert_eq!(label["controls"]["control"], "move-destination");
    let dismissed = key("escape");
    assert_eq!(dismissed["controls"]["menu"], "move");
    assert_eq!(dismissed["moves"], start["moves"]);
    assert_eq!(key("tab")["controls"]["control"], "move-parent");
    assert_eq!(key("enter")["moves"], start["moves"]);
    assert_eq!(key("tab")["controls"]["control"], "move-preview");
    let down = key("down");
    assert_eq!(down["controls"]["moveScroll"][0], 40.);
    assert_eq!(key("up")["controls"]["moveScroll"][0], 0.);
    let page = key("pagedown");
    let scroll = &page["controls"]["moveScroll"];
    assert!(scroll[0].as_f64().unwrap() > 0. && scroll[0].as_f64() < scroll[1].as_f64(), "{scroll}");
    let end = key("end");
    assert_eq!(end["controls"]["moveScroll"][0], end["controls"]["moveScroll"][1]);
    assert_eq!(end["moves"], start["moves"]);
    assert_eq!(key("home")["controls"]["moveScroll"][0], 0.);
    assert_eq!(key("space")["controls"]["moveScroll"], *scroll);
    assert_eq!(key("shift-space")["controls"]["moveScroll"][0], 0.);
    let dragged = key("move-preview-drag");
    assert_eq!(dragged["controls"]["moveScroll"], end["controls"]["moveScroll"]);
    assert_eq!(dragged["moves"], start["moves"]);
    assert_eq!(key("shift-tab")["controls"]["control"], "move-parent");
    assert_eq!(key("space")["moves"], json!([0, 0, 30]));
    assert_eq!(key("space")["moves"], start["moves"]);
    assert_eq!(key("escape")["controls"]["selection"], 30);
    assert_eq!(fs::read_dir(&books).unwrap().count(), 30);
    assert!(!books.join("books").exists());
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn mixed_disk_selection_trashes_the_selection_but_renames_only_the_clicked_file() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let root = home.path().join("books");
    fs::create_dir(root.join("Incoming")).unwrap();
    fs::write(root.join("Incoming/keep.txt"), "keep").unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    assert_eq!(key("bar-select-all")["controls"]["selection"], 3);
    for target in ["context-epub", "context-folder"] {
        key(target);
        assert_eq!(key("bar-context-trash")["deletion"], json!([3, 0, 0, 0]));
        assert_eq!(key("escape")["controls"]["selection"], 3);
    }
    key("context-epub");
    let rename = key("bar-context-name");
    assert_eq!(rename["rename"], json!([1, 0, 0]));
    assert_eq!(rename["controls"]["rename"]["value"], "walk.epub");
    assert_eq!(rename["controls"]["rename"]["patterns"], false);
    assert_eq!(key("escape")["controls"]["selection"], 3);
    for name in ["coast.pdf", "walk.epub", "Incoming/keep.txt"] {
        assert!(root.join(name).is_file());
    }
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn rename_shortcut_separates_an_empty_selection_from_the_focused_folder_tree() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let empty = key("shift-r");
    assert_eq!(empty["selection"], 0);
    assert_eq!(empty["menu"], "none");
    let tree = key("tree-root-focus");
    assert!(tree["sidebar"]["treeIndex"].is_number());
    let rename = key("shift-r");
    assert_eq!(rename["rename"]["patterns"], false);
    assert_eq!(rename["rename"]["returnToTree"], true);
    assert_eq!(key("tab")["control"], "entry-cancel");
    assert_eq!(key("tab")["control"], "entry-confirm");
    assert_eq!(key("tab")["control"], "close");
    assert_eq!(key("tab")["rename"]["input"], 1);
    assert_eq!(key("shift-tab")["control"], "close");
    assert_eq!(key("shift-tab")["control"], "entry-confirm");
    let closed = key("escape");
    assert_eq!(closed["menu"], "none");
    assert_eq!(closed["sidebar"]["treeIndex"], tree["sidebar"]["treeIndex"], "after Esc on {:?}", closed["control"]);
    assert_eq!(key("shift-r")["rename"]["all"], true);
    assert_eq!(key("escape")["sidebar"]["treeIndex"], tree["sidebar"]["treeIndex"]);
    key("shift-r");
    let unchanged = app.operation("organize-enter");
    assert_eq!(unchanged["rename"], json!([0, 0, 0]));
    assert_eq!(unchanged["notice"], "폴더 이름을 변경할 수 없습니다:\n동일한 이름의 파일이 이미 존재합니다.");
    assert_eq!(app.operation("organize-keys-bar-leave")["controls"]["sidebar"]["treeIndex"], tree["sidebar"]["treeIndex"]);
    assert!(home.path().join("books").join("walk.epub").is_file());
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn rename_preview_is_one_tab_stop_and_scrolls_without_changing_the_rule() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let books = home.path().join("books");
    for i in 0..28 {
        fs::write(books.join(format!("part{i}.txt")), "preview").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    assert_eq!(app.operation("organize-keys-ctrl-a")["controls"]["selection"], 30);
    let start = app.operation("organize-key-rename");
    assert_eq!(start["rename"][0], 30);
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    for name in ["name-case", "name-regex", "name-parent", "name-pad", "name-sequence", "name-preview"] {
        assert_eq!(key("tab")["controls"]["control"], name);
    }
    assert_eq!(key("down")["controls"]["rename"]["scroll"][0], 40.);
    assert_eq!(key("up")["controls"]["rename"]["scroll"][0], 0.);
    let page = key("space");
    let scroll = &page["controls"]["rename"]["scroll"];
    assert!(scroll[0].as_f64().unwrap() > 0. && scroll[0].as_f64() < scroll[1].as_f64(), "{scroll}");
    assert_eq!(key("shift-space")["controls"]["rename"]["scroll"][0], 0.);
    let end = key("end");
    assert_eq!(end["controls"]["rename"]["scroll"][0], scroll[1]);
    assert_eq!(end["rename"], start["rename"]);
    assert_eq!(key("home")["controls"]["rename"]["scroll"][0], 0.);
    assert_eq!(key("tab")["controls"]["control"], "name-cancel");
    assert_eq!(key("shift-tab")["controls"]["control"], "name-preview");
    let vertical = key("name-scroll-down")["controls"]["rename"]["scroll"].clone();
    assert_eq!(vertical[0], vertical[1]);
    assert_eq!(key("name-narrow")["controls"]["rename"]["widths"][0], 60.);
    let fit = key("name-fit");
    let auto = fit["controls"]["rename"]["widths"][0].as_f64().unwrap();
    assert!(auto > 60. && auto <= 720.);
    let wide = key("name-widen");
    assert!(wide["controls"]["rename"]["widths"][0].as_f64().unwrap() > 720.);
    assert!(wide["controls"]["rename"]["horizontal"][1].as_f64().unwrap() > 0.);
    let horizontal = key("name-scroll-right")["controls"]["rename"]["horizontal"].clone();
    assert_eq!(horizontal[0], horizontal[1]);
    assert_eq!(wide["rename"], start["rename"]);
    assert_eq!(key("escape")["controls"]["selection"], 30);
    assert_eq!(fs::read_dir(&books).unwrap().count(), 30);
    for i in 0..28 {
        assert_eq!(fs::read_to_string(books.join(format!("part{i}.txt"))).unwrap(), "preview");
    }
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn rename_regex_toggles_preserve_the_untouched_pattern_and_selection() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-ctrl-a");
    app.operation("organize-key-rename");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let original = key("shift-tab")["rename"]["value"].clone();
    assert!(original.as_str().unwrap().contains('%'));
    assert_eq!(key("tab")["rename"]["value"], original);
    assert_eq!(key("tab")["control"], "name-case");
    assert_eq!(key("tab")["control"], "name-regex");
    assert_eq!(key("space")["rename"]["regex"], true);
    key("shift-tab");
    let replacement = key("shift-tab");
    assert_eq!(replacement["rename"]["input"], 1);
    assert!(replacement["rename"]["value"].as_str().unwrap().contains(r"\1"));
    assert_eq!(key("backspace")["rename"]["value"], "");
    key("tab");
    key("tab");
    assert_eq!(key("space")["rename"]["regex"], false);
    key("shift-tab");
    assert_eq!(key("shift-tab")["rename"]["value"], "");
    assert_eq!(key("shift-tab")["rename"]["value"], original);
    assert_eq!(key("escape")["selection"], 2);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn rename_numbers_select_on_tab_step_by_mouse_and_keep_the_preview_defaults_when_cleared() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-ctrl-a");
    app.operation("organize-key-rename");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let original = key("bar-old-label");
    assert_eq!(original["rename"]["input"], 0);
    assert_eq!(original["rename"]["selected"], false);
    assert_eq!(key("bar-new-label")["rename"]["input"], 1);
    assert_eq!(key("shift-tab")["rename"]["selected"], true);
    assert_eq!(key("tab")["rename"]["selected"], true);
    for name in ["name-case", "name-regex", "name-parent", "name-pad"] {
        assert_eq!(key("tab")["control"], name);
    }
    key("space");
    let pad = key("tab");
    assert_eq!(pad["rename"]["input"], 3);
    assert_eq!(pad["rename"]["selected"], true);
    assert_eq!(key("backspace")["rename"]["digits"], 1);
    assert_eq!(key("down")["rename"]["value"], "0");
    assert_eq!(key("up")["rename"]["value"], "1");
    assert_eq!(key("tab")["control"], "name-sequence");
    key("space");
    let start = key("tab");
    assert_eq!(start["rename"]["input"], 2);
    assert_eq!(start["rename"]["selected"], true);
    assert_eq!(key("backspace")["rename"]["start"], 0);
    let pressed = key("name-step-press");
    assert_eq!(pressed["rename"]["steppingUp"], true, "{pressed}");
    assert_eq!(pressed["rename"]["start"], 1);
    thread::sleep(Duration::from_millis(670));
    let back = key("name-step-back");
    assert_eq!(back["rename"]["steppingUp"], false);
    let high = back["rename"]["start"].as_u64().unwrap();
    assert!(high > 1, "{back}");
    thread::sleep(Duration::from_millis(150));
    let stop = key("name-step-release");
    assert!(stop["rename"]["steppingUp"].is_null());
    assert!(stop["rename"]["start"].as_u64().unwrap() < high);
    let width = key("tab");
    assert_eq!(width["rename"]["selected"], true);
    assert_eq!(width["rename"]["input"], 4);
    let cleared = key("backspace");
    assert_eq!(cleared["rename"]["value"], "0");
    assert_eq!(cleared["rename"]["width"], 3);
    assert_eq!(key("shift-tab")["rename"]["selected"], true);
    assert_eq!(key("bar-width-label")["rename"]["input"], 4);
    assert_eq!(key("bar-start-label")["rename"]["input"], 2);
    let position = key("bar-position-label");
    assert_eq!(position["control"], "name-position");
    assert_eq!(position["rename"]["place"], true);
    assert_eq!(key("escape")["control"], "name-position");
    assert_eq!(key("escape")["selection"], 2);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn rename_and_move_use_the_folder_dialog_keyboard_order_for_one_file() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english");
    app.operation("organize-files-single");
    assert_eq!(app.operation("organize-key-rename")["rename"], json!([1, 0, 0]));
    let key = |app: &mut App, op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let state = key(&mut app,"tab");
    assert_eq!(state["control"], "name-case");
    assert_eq!(state["rename"]["patterns"], true);
    assert_eq!(state["rename"]["all"], true);
    assert_eq!(key(&mut app,"shift-tab")["rename"]["input"], 1);
    key(&mut app,"tab");
    assert_eq!(key(&mut app,"tab")["control"], "name-regex");
    assert_eq!(key(&mut app,"enter")["rename"]["regex"], false);
    assert_eq!(key(&mut app,"space")["rename"]["regex"], true);
    assert_eq!(key(&mut app,"tab")["control"], "name-parent");
    assert_eq!(key(&mut app,"space")["rename"]["parent"], true);
    assert_eq!(key(&mut app,"space")["rename"]["parent"], false);
    assert_eq!(key(&mut app,"tab")["control"], "name-pad");
    assert_eq!(key(&mut app,"tab")["control"], "name-sequence");
    assert_eq!(key(&mut app,"enter")["rename"]["sequence"], false);
    assert_eq!(key(&mut app,"space")["rename"]["sequence"], true);
    assert_eq!(key(&mut app,"tab")["rename"]["input"], 2);
    assert_eq!(key(&mut app,"up")["rename"]["start"], 2);
    let digits = key(&mut app, "tab");
    assert_eq!(digits["rename"]["input"], 4);
    assert_eq!(digits["inView"], true);
    let position = key(&mut app, "tab");
    assert_eq!(position["control"], "name-position");
    assert_eq!(position["inView"], true, "{}", position["rename"]["body"]);
    assert!(position["scroll"].as_f64().unwrap() > 0.);
    assert_eq!(key(&mut app,"down")["rename"]["place"], true);
    assert_eq!(key(&mut app,"end")["rename"]["place"], false);
    let dismissed = key(&mut app, "tab");
    assert_eq!(dismissed["control"], "name-preview");
    assert_eq!(dismissed["rename"]["before"], true);
    assert!(dismissed["rename"]["place"].is_null());
    assert_eq!(key(&mut app, "shift-tab")["control"], "name-position");
    assert_eq!(key(&mut app,"enter")["rename"]["place"], true);
    assert_eq!(key(&mut app,"down")["rename"]["place"], false);
    assert_eq!(key(&mut app,"enter")["rename"]["before"], false);
    assert_eq!(key(&mut app,"tab")["control"], "name-preview");
    assert_eq!(key(&mut app,"shift-tab")["control"], "name-position");
    assert_eq!(key(&mut app,"escape")["menu"], "none");
    app.operation("organize-files-move");
    assert_eq!(key(&mut app,"tab")["control"], "move-parent");
    key(&mut app, "space");
    let empty = key(&mut app, "tab");
    assert_eq!(empty["control"], "move-preview");
    assert!(empty["moveScroll"][1].as_f64().unwrap() > 0., "{empty}");
    assert_eq!(key(&mut app, "end")["moveScroll"][0], empty["moveScroll"][1]);
    assert_eq!(key(&mut app, "home")["moveScroll"][0], 0.);
    assert_eq!(key(&mut app, "shift-tab")["control"], "move-parent");
    key(&mut app, "space");
    assert_eq!(key(&mut app,"shift-tab")["control"], "move-destination");
    key(&mut app,"down");
    assert_eq!(key(&mut app,"escape")["menu"], "move");
    key(&mut app,"enter");
    assert_eq!(key(&mut app,"escape")["menu"], "move");
    assert_eq!(key(&mut app,"escape")["menu"], "none");
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn layout_column_drag_keeps_clicks_keyboard_focus_and_cancel_separate() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("focus-view-options");
    run("enter");
    let before = run("enter")["sidebar"]["editor"]["orderKeys"].clone();
    let clicked = run("column-drag-layout-click");
    assert_eq!(clicked["control"], "column-move");
    assert_eq!(clicked["sidebar"]["editor"]["orderKeys"], before);
    assert_eq!(run("down")["sidebar"]["editor"]["first"], before[1]);
    assert_eq!(run("up")["sidebar"]["editor"]["orderKeys"], before);
    let drag = run("column-drag-layout-hold");
    assert_eq!(drag["sidebar"]["editor"]["dragging"], true);
    assert_eq!(drag["sidebar"]["editor"]["orderKeys"], before);
    assert_eq!(run("escape")["menu"], "columns");
    assert_eq!(run("column-drag-release")["sidebar"]["editor"]["orderKeys"], before);
    assert_eq!(run("column-drag-layout-outside")["sidebar"]["editor"]["orderKeys"], before);
    run("column-drag-layout-hold");
    let moved = run("column-drag-release");
    assert_eq!(moved["sidebar"]["editor"]["orderKeys"][2], before[0]);
    assert_eq!(run("column-drag-layout-back")["sidebar"]["editor"]["orderKeys"], before);
    run("column-drag-layout-edge");
    let scrolling = run("down");
    assert!(scrolling["sidebar"]["editor"]["scroll"].as_f64().unwrap() > 0.);
    let cancelled = run("escape");
    assert_eq!(cancelled["sidebar"]["editor"]["dragging"], false);
    assert_eq!(run("column-drag-release")["sidebar"]["editor"]["orderKeys"], before);
    assert_eq!(run("escape")["control"], "view-options");
    run("enter");
    assert_eq!(run("enter")["menu"], "columns");
    run("column-drag-layout-hold");
    run("column-drag-release");
    assert_eq!(run("bar-menu-dismiss")["control"], "view-options");
    run("enter");
    assert_eq!(run("enter")["sidebar"]["editor"]["orderKeys"], before);
    run("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn layout_tab_centers_a_hidden_control_but_arrows_follow_the_moved_column() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    })();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("scroll-full");
    key("focus-view-options");
    key("enter");
    let original = key("enter")["sidebar"]["editor"]["orderKeys"].clone();
    for control in ["layout-target", "layout-group", "layout-sort", "layout-order", "column-move"] {
        assert_eq!(key("tab")["control"], control);
    }
    let scroll = |state: &Value| state["inner"].as_f64().unwrap();
    for _ in 0..20 { key("tab"); }
    let partial = key("tab");
    assert_eq!(partial["control"], "toggle-column");
    assert!(scroll(&partial) < 5., "{partial}");
    let centered = app.operation("organize-keys-tab");
    assert_eq!(centered["controls"]["control"], "column-move");
    let mut previous = scroll(&centered["controls"]);
    assert!((previous - 231.).abs() <= 2., "{previous}");
    assert_scroll_frames(&centered, scroll(&partial), previous);
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for _ in 0..9 {
        let moved = key("down");
        assert_eq!(moved["control"], "column-move");
        let next = scroll(&moved);
        assert!((0.0..=39.0).contains(&(next - previous)), "{previous} {moved}");
        previous = next;
    }
    assert!(previous > 350.);
    assert_eq!(key("escape")["control"], "view-options");
    key("enter");
    assert_eq!(key("enter")["sidebar"]["editor"]["orderKeys"], original);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn layout_allows_an_empty_table_and_restores_rows_when_a_column_is_enabled() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let table = key("bar-view-table");
    let count = &table["sidebar"]["browse"]["matches"];
    assert!(count.as_u64().unwrap() > 0);
    for hide in [true, false] {
        key("bar-layouts");
        let edit = key("enter");
        let editor = &edit["sidebar"]["editor"];
        let columns = editor["orderKeys"].as_array().unwrap().len();
        let hidden = editor["hidden"].as_u64().unwrap() as usize;
        if !hide { assert_eq!(hidden, columns); }
        for _ in 0..4 { key("tab"); }
        let changes = if hide { columns - hidden } else { 1 };
        for _ in 0..changes {
            assert_eq!(key("tab")["control"], "column-move");
            assert_eq!(key("tab")["control"], "toggle-column");
            key("space");
        }
        for _ in changes..columns { key("tab"); key("tab"); }
        assert_eq!(key("tab")["control"], "cancel-layout");
        assert_eq!(key("tab")["control"], "add-preset");
        assert_eq!(key("tab")["control"], "apply-layout");
        key("enter");
        let closed = key("escape");
        assert_eq!(&closed["sidebar"]["browse"]["matches"], count);
        assert_eq!(closed["range"] == json!([0, 0]), hide, "{closed}");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn layout_selects_anchor_at_the_value_keep_checkmarks_and_cancel_on_tab() {
    for large in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let mut app = sample_books_with(home.path(), |cmd| {
            cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
        })();
        app.operation("");
        if large { app.operation("appearance-english"); }
        app.operation("root");
        let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
        key("focus-view-options");
        key("enter");
        assert_eq!(key("enter")["menu"], "columns");
        let groups = key("layout-pick-group-label");
        assert_eq!(groups["control"], "layout-group");
        assert_eq!(groups["checked"], 0);
        assert_eq!(groups["count"], 9);
        let bounds = &groups["layoutBounds"];
        let left = bounds[0].as_f64().unwrap();
        if large {
            assert!(left > 380. && left < 423., "{bounds}");
        } else {
            assert!((left - 366.).abs() < 4., "{bounds}");
            assert!((bounds[2].as_f64().unwrap() - 160.).abs() < 4., "{bounds}");
            assert_eq!(bounds[3], 327.);
        }
        let preview = key("pagedown");
        assert_eq!(preview["cursor"], 8);
        assert_eq!(preview["checked"], 0);
        let next = key("tab");
        assert_eq!(next["control"], "layout-sort");
        assert_eq!(next["sidebar"]["editor"]["group"], "none");
        assert_eq!(key("layout-pick-sort")["count"], 21);
        assert_eq!(key("layout-pick-sort")["menu"], "columns");
        key("f4");
        let last = key("end");
        assert_eq!(last["cursor"], 20);
        assert_eq!(last["layoutBounds"][3], 420.);
        assert!(last["layoutBounds"][4].as_f64().unwrap() > 250.);
        assert_eq!(key("layout-pick-last")["sidebar"]["editor"]["sort"], "format");
        assert_eq!(key("alt-down")["cursor"], 20);
        key("home");
        assert_eq!(key("alt-up")["sidebar"]["editor"]["sort"], "format");
        if large {
            assert_eq!(key("s")["sidebar"]["editor"]["sort"], "size");
            assert_eq!(key("s")["sidebar"]["editor"]["sort"], "series");
        }
        key("escape");
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn layout_editor_keeps_named_changes_separate_and_supports_the_keyboard() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("focus-view-options");
    assert_eq!(run("enter")["menu"], "layouts");
    assert_eq!(run("end")["control"], "save-layout");
    assert_eq!(run("enter")["layout"], true);
    let empty = run("enter");
    assert_eq!(empty["menu"], "none");
    assert_eq!(empty["sidebar"]["browse"]["layouts"], 0);
    run("focus-view-options");
    run("enter");
    run("end");
    assert_eq!(run("enter")["layout"], true);
    run("preset-name");
    assert_eq!(run("enter")["sidebar"]["browse"]["layouts"], 1);
    run("focus-view-options");
    run("enter");
    run("down");
    assert_eq!(run("enter")["layout"], true);
    run("preset-name");
    assert_eq!(run("enter")["menu"], "replace-layout");
    assert_eq!(run("escape")["control"], "view-options");
    run("enter");
    assert_eq!(run("enter")["menu"], "columns");
    assert_eq!(run("shift-tab")["control"], "add-preset");
    assert_eq!(run("enter")["layout"], true);
    let blank = run("enter");
    assert_eq!(blank["layout"], true);
    assert_eq!(blank["sidebar"]["layoutError"], "저장할 레이아웃 이름을 입력하세요:");
    assert!(run("preset-name")["sidebar"]["layoutError"].is_null());
    let duplicate = run("enter");
    assert_eq!(duplicate["layout"], true);
    assert_eq!(duplicate["sidebar"]["layoutError"], "같은 이름의 레이아웃이 있습니다. 다른 이름을 입력하세요.");
    let cancel = run("tab");
    assert_eq!(cancel["control"], "entry-cancel");
    assert_eq!(cancel["sidebar"]["layoutError"], duplicate["sidebar"]["layoutError"]);
    let back = run("escape");
    assert_eq!(back["control"], "add-preset");
    assert!(back["sidebar"]["layoutError"].is_null());
    assert_eq!(back["sidebar"]["browse"]["layouts"], 1);
    assert_eq!(run("escape")["control"], "view-options");
    run("enter");
    run("end");
    let edit = run("up");
    assert_eq!(edit["control"], "edit-preset");
    assert_eq!(edit["hint"], false);
    let editor = run("enter");
    assert_eq!(editor["menu"], "columns");
    assert_eq!(editor["hint"], false);
    assert_eq!(run("tab")["control"], "layout-target");
    assert_eq!(run("tab")["control"], "layout-group");
    let groups = run("enter");
    assert_eq!(groups["menu"], "layout-choice");
    assert_eq!(groups["count"], 9);
    run("down");
    run("down");
    let selected = run("enter");
    assert_eq!(selected["control"], "layout-group", "{selected}");
    assert_eq!(selected["sidebar"]["editor"]["group"], "ext");
    assert_eq!(selected["sidebar"]["browse"]["group"], "none");
    assert_eq!(run("tab")["control"], "layout-sort");
    assert_eq!(run("enter")["count"], 21);
    assert_eq!(run("escape")["control"], "layout-sort");
    run("tab");
    let grip = run("tab");
    assert_eq!(grip["control"], "column-move");
    assert_eq!(grip["hint"], false);
    assert_eq!(run("down")["sidebar"]["editor"]["first"], "viewer_bookmark_status");
    let moved = run("tab");
    assert_eq!(moved["control"], "toggle-column");
    let hidden = moved["sidebar"]["editor"]["hidden"].as_u64().unwrap();
    assert_eq!(run("space")["sidebar"]["editor"]["hidden"], hidden + 1);
    for _ in 0..10 {
        if run("shift-tab")["control"] == "apply-layout" { break; }
    }
    let saved = run("enter");
    assert_eq!(saved["menu"], "columns");
    assert_eq!(saved["sidebar"]["browse"]["group"], "none");
    run("escape");
    run("focus-view-options");
    run("enter");
    run("down");
    assert_eq!(run("down")["control"], "apply-preset");
    assert_eq!(run("enter")["sidebar"]["browse"]["group"], "ext");
    for confirm in [false, true] {
        run("focus-view-options");
        run("enter");
        assert_eq!(run("end")["control"], "remove-preset");
        let prompt = run("enter");
        assert_eq!(prompt["menu"], "remove-layout");
        assert_eq!(prompt["control"], "cancel-layout");
        if confirm {
            assert_eq!(run("tab")["control"], "confirm-layout");
            assert_eq!(run("enter")["sidebar"]["browse"]["layouts"], 0);
        } else {
            assert_eq!(run("escape")["sidebar"]["browse"]["layouts"], 1);
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_gap_notices_exclude_children_cancel_on_leave_and_skip_quick_revisits() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let books = home.path().join("books");
    fs::create_dir(books.join("nested")).unwrap();
    for name in ["나무 01권", "나무 04권", "nested/나무 02권", "nested/나무 03권",
        "nested/바다 01권", "nested/바다 03권", "nested/하늘 01권", "nested/하늘 03권"] {
        fs::write(books.join(format!("{name}.txt")), "책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("home");
    let notice = |app: &mut App| {
        thread::sleep(Duration::from_millis(1350));
        let state = app.operation("organize-gap-notice");
        assert!(state["libraryCheck"].is_null(), "{state}");
        state["notice"].clone()
    };
    assert_eq!(notice(&mut app), Value::Null);
    app.operation("root");
    assert_eq!(notice(&mut app), "현재 폴더에 누락된 권/화가 있는 시리즈가 1건 있습니다.");
    app.operation("home");
    app.operation("root");
    assert_eq!(notice(&mut app), Value::Null);
    let global = app.operation("organize-gap-recheck");
    let gaps = global["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 2, "{global}");
    assert!(gaps.iter().all(|g| g[0] != "나무" && g[1] == json!([2])));
    let manual = app.operation("organize-gap-notice");
    assert_eq!(manual["libraryCheck"], 2);
    assert!(manual["notice"].is_null(), "{manual}");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_gap_sidebar_follows_unregistered_directories_and_keeps_their_search_scope() {
    let temp = tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let _books = sample_books(&home);
    fs::create_dir(home.join("loose")).unwrap();
    fs::create_dir(home.join("empty")).unwrap();
    fs::create_dir(home.join("loose/child")).unwrap();
    for file in ["나무 01권", "나무 03권", "child/나무 02권"] {
        fs::write(home.join(format!("loose/{file}.txt")), "책").unwrap();
    }
    let mut app = App::launch(&home, &["--window-check", "--folder", home.join("books").to_str().unwrap(),
        "--reader-check", home.join("test.json").to_str().unwrap()]);
    app.operation("");
    app.operation("organize-keys-disk-standalone");
    let initial = app.operation("organize-gap-notice");
    assert_eq!(initial["stats"][0], 0);
    assert!(initial["libraryCheck"].is_null());
    thread::sleep(Duration::from_millis(2800));
    assert_eq!(app.operation("organize-gap-notice")["libraryCheck"], 1);
    let manual = app.operation("organize-gap-recheck");
    assert_eq!(manual["gaps"], json!([["나무", [2]]]));
    app.operation("organize-key-escape");
    app.operation("organize-keys-disk-empty");
    assert!(app.operation("organize-gap-notice")["libraryCheck"].is_null());
    assert_eq!(app.operation("organize-gap-recheck")["gaps"], json!([]));
    assert_eq!(app.operation("organize-gap-notice")["notice"], "누락된 권수가 없습니다.");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_gap_check_leaves_the_selected_folder_open_and_lists_missing_volumes() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    for series in ["가을", "검은 숲", "겨울", "기억", "다음 도서", "바다", "봄날", "여름", "자작나무", "초여름", "카드", "해피", "Zed"] {
        for n in [1, 3, 4, 6, 22] {
            fs::write(home.path().join(format!("books/{series} {n:02}권.txt")), "우리 서재").unwrap();
        }
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("focus-more");
    assert_eq!(run("down")["menu"], "more");
    run("end");
    run("enter");
    let results = run("tab");
    assert_eq!(results["menu"], "missing");
    assert_eq!(results["inFolder"], true);
    let actions = results["sidebar"]["actions"].as_array().unwrap();
    for action in ["gap-expand-", "gap-folder-"] {
        assert!(actions.iter().any(|id| id.as_str().unwrap().starts_with(action)), "{results}");
    }
    assert_eq!(results["control"], "gap-expand");
    assert_eq!(run("down")["scroll"], 40.);
    let page = run("pagedown");
    assert_eq!(page["control"], "gap-expand");
    let end = run("end")["scroll"].as_f64().unwrap();
    assert_eq!(page["scroll"], end.min(388.));
    assert_eq!(run("up")["scroll"], end - 40.);
    assert!(run("pageup")["scroll"].as_f64().unwrap() < end - 40.);
    assert_eq!(run("home")["scroll"], 0.);
    assert_eq!(run("space")["control"], "gap-expand");
    let close = run("tab");
    assert_eq!(close["control"], "close");
    assert_eq!(close["hint"], false);
    assert_eq!(run("tab")["control"], "gap-expand");
    assert_eq!(run("enter")["control"], "gap-expand");
    assert_eq!(run("tab")["control"], "close");
    assert_eq!(run("end")["scroll"], 0.);
    assert_eq!(run("tab")["control"], "gap-expand");
    let last = run("shift-tab");
    assert_eq!(last["control"], "gap-folder");
    let last_id = actions.iter().rev().find_map(|id| id.as_str()?.strip_prefix("gap-folder-")).unwrap();
    assert_eq!(last["controlId"], last_id.parse::<u64>().unwrap());
    assert_eq!(run("up")["scroll"], end - 40.);
    assert_eq!(run("end")["scroll"], end);
    assert_eq!(last["inView"], true);
    assert!(last["scroll"].as_f64().unwrap() > 0.);
    assert_eq!(run("tab")["control"], "close");
    let first = run("tab");
    assert_eq!(first["control"], "gap-expand");
    assert_eq!(first["inView"], true);
    assert!(first["scroll"].as_f64().unwrap() < 1.);
    assert_eq!(run("escape")["inFolder"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn more_actions_return_to_the_trigger_and_duplicate_check_clears_selection() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for index in [2, 3, 4, 3, 4] {
        key("focus-more");
        for _ in 0..=index { key("down"); }
        let state = key("space");
        assert_eq!(state["menu"], "none");
        assert_eq!(state["control"], "more");
        if index == 3 { assert!(state["active"].is_number()); }
        if index == 4 { assert!(state["active"].is_null()); }
        assert_eq!(key("tab")["control"], "detail");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn dropdown_mouse_can_change_menus_toggle_and_reset_without_losing_the_trigger() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |target: &str| app.operation(&format!("organize-keys-bar-{target}"))["controls"].clone();
    assert_eq!(run("filters-over")["browseHover"], 1.0);
    assert_eq!(run("filters")["menu"], "filter");
    let chosen = run("toggle-format");
    assert_eq!(chosen["keyboard"], false);
    assert_eq!(chosen["menu"], "filter");
    assert_eq!(chosen["sidebar"]["browse"]["selected"], json!(["EPUB"]));
    let reset = run("filter-reset");
    assert_eq!(reset["menu"], "none");
    assert_eq!(reset["control"], "filters");
    assert_eq!(reset["sidebar"]["browse"]["selected"], json!([]));
    assert_eq!(run("filters")["menu"], "filter");
    assert_eq!(run("group")["menu"], "group");
    assert_eq!(run("sort")["menu"], "sort");
    assert_eq!(run("sort")["menu"], "none");
    assert_eq!(run("leave")["browseHover"], 0.0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn large_toolbar_menus_keep_their_triggers_visible_and_scroll_with_keyboard_focus() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let books = home.path().join("books");
    for ch in "0가나다라마바사아자차카타파하あかさたなはまやらわABCDEFGHIJKLMNOPQRSTUVWXYZАБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧ".chars() {
        fs::write(books.join(format!("{ch} book.txt")), "Text").unwrap();
    }
    let mut app = launch();
    assert_eq!(app.operation("")["viewport"], json!([1280., 720.]));
    app.operation("root");
    let more = app.operation("organize-keys-bar-more")["controls"]["dropdown"].clone();
    let right = more["left"].as_f64().unwrap() + more["width"].as_f64().unwrap() + 1.;
    assert!(right <= 1272., "{more}");
    app.operation("organize-keys-escape");
    for (language, prefix) in [("korean", "0ㄱ"), ("japanese", "0A")] {
        app.operation(&format!("appearance-{language}"));
        let labels = app.operation("organize-keys-bar-initial")["controls"]["initialLabels"].clone();
        assert!(labels.as_str().unwrap().starts_with(prefix), "{language} {labels}");
        app.operation("organize-keys-escape");
    }
    app.operation("appearance-english");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for trigger in ["initial", "filters", "group", "sort", "layouts", "more", "scope", "target"] {
        let menu = run(&format!("bar-{trigger}"));
        let list = &menu["dropdown"];
        assert!(list.is_object(), "{trigger} {menu}");
        let width = list["width"].as_f64().unwrap() + 2.;
        let expected = list["triggerLeft"].as_f64().unwrap().min(1272. - width);
        assert!((list["left"].as_f64().unwrap() - 1. - expected).abs() <= 1., "{trigger} {list}");
        assert!(list["top"].as_f64().unwrap() > list["triggerBottom"].as_f64().unwrap(), "{trigger} {list}");
        assert!(list["bottom"].as_f64().unwrap() <= 712., "{trigger} {list}");
        if trigger == "initial" {
            let labels = menu["initialLabels"].as_str().unwrap();
            assert!(labels.starts_with("0A") && labels.find('А') < labels.find('ㄱ'), "{labels}");
            assert!(list["extent"].as_f64().unwrap() > 0., "{list}");
            let end = run("end");
            assert_eq!(end["cursor"], menu["count"].as_u64().unwrap() - 1);
            assert_eq!(end["inView"], true, "{end}");
            assert!(end["scroll"].as_f64().unwrap() > 0.);
            assert_eq!(run("home")["inView"], true);
        } else if trigger == "more" {
            let export = run("down");
            assert_eq!(export["controlId"], 1, "{export}");
            assert_eq!(export["hint"], true);
        }
        let restored = run("escape");
        assert_eq!(restored["menu"], "none");
        if trigger == "initial" { assert_eq!(restored["control"], "initial"); }
    }
    assert!(run("bar-sidebar-notes")["annotation"].is_object());
    // At 155% the English “Group annotations” title exceeds the 172px minimum.
    for (index, width) in [(0, 196.), (1, 196.), (2, 310.), (3, 192.)] {
        run(&format!("note-filter-{index}"));
        let state = run("enter");
        let list = &state["dropdown"];
        assert_eq!(list["width"].as_f64().unwrap() + 2., width, "{index} {list}");
        assert!(list["bottom"].as_f64().unwrap() < list["triggerTop"].as_f64().unwrap()
            || list["top"].as_f64().unwrap() > list["triggerBottom"].as_f64().unwrap(), "{index} {list}");
        assert_eq!(run("escape")["controlId"], index);
    }
    assert_eq!(run("ctrl-f")["noteSearch"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert_eq!(group["hint"], false, "{group}");
    let sort = run("tab");
    assert_eq!(sort["control"], "sort");
    assert_eq!(sort["hint"], true);
    let dismissed = run("left");
    assert_eq!(dismissed["control"], "sort");
    assert_eq!(dismissed["hint"], false);
    assert_eq!(run("shift-tab")["control"], "groups");
    let filters = run("shift-tab");
    assert_eq!(filters["control"], "filters");
    assert_eq!(filters["hint"], false);
    let open=run("down");
    assert_eq!(open["menu"],"filter","{open}");
    assert_eq!(open["cursor"],0,"{open}");
    let last=open["count"].as_u64().unwrap()-1;
    assert!(last>5);
    assert_eq!(run("up")["cursor"],last);
    assert_eq!(run("down")["cursor"],0);
    assert_eq!(run("end")["cursor"],last);
    assert_eq!(run("home")["cursor"],0);
    assert_eq!(open["sidebar"]["browse"]["formats"], json!([["EPUB",1], ["PDF",1]]));
    assert_eq!(open["sidebar"]["browse"]["sort"], "name");
    assert_eq!(run("right")["cursor"], 0);
    let format = run("down");
    assert_eq!(format["cursor"], 1);
    assert_eq!(format["hint"], false);
    let filtered = run("space");
    assert_eq!(filtered["menu"], "filter");
    assert_eq!(filtered["sidebar"]["browse"]["selected"], json!(["EPUB"]));
    assert_eq!(filtered["sidebar"]["browse"]["matches"], 1);
    assert_eq!(run("down")["cursor"], 2);
    let both = run("enter");
    assert_eq!(both["sidebar"]["browse"]["matches"], 2);
    assert_eq!(both["sidebar"]["browse"]["selected"], json!(["EPUB", "PDF"]));
    for i in 3..=4 { assert_eq!(run("down")["cursor"], i); }
    assert_eq!(run("space")["sidebar"]["browse"]["filter"], "미독");
    assert_eq!(run("end")["control"], "filter-results");
    assert_eq!(run("up")["control"], "filter-reset");
    assert_eq!(run("enter")["control"], "filters");
    let restored = run("enter");
    assert_eq!(restored["sidebar"]["browse"]["selected"], json!([]));
    assert_eq!(restored["sidebar"]["browse"]["filter"], "필터");
    assert_eq!(run("escape")["control"], "filters");
    assert_eq!(run("tab")["control"],"groups");
    let groups=run("up");
    assert_eq!(groups["menu"],"group","{groups}");
    assert_eq!(groups["cursor"],groups["count"].as_u64().unwrap()-1);
    let back=run("tab");
    assert_eq!(back["control"],"sort","{back}");
    assert_eq!(back["menu"],"none");
    assert_eq!(run("up")["menu"],"sort");
    assert_eq!(run("shift-tab")["control"],"groups");
    assert_eq!(run("bar-filters")["menu"],"filter");
    assert_eq!(run("bar-group")["menu"],"group");
    assert_eq!(run("bar-sort")["menu"],"sort");
    assert_eq!(run("escape")["control"],"sort");
    let sort=run("up");
    assert_eq!(sort["cursor"],sort["count"].as_u64().unwrap()-1);
    assert_eq!(sort["count"], 8);
    assert_eq!(sort["control"], "toggle-sort");
    assert_eq!(sort["inView"], true, "{sort}");
    let first=run("home");
    assert!(first["scroll"].as_f64().unwrap()<5. && first["inView"]==true,"{first}");
    assert_eq!(run("escape")["control"],"sort");
    assert_eq!(run("escape")["control"],"sort");
    assert_eq!(run("tab")["control"], "initial");
    assert_eq!(run("shift-tab")["control"], "sort");
    assert_eq!(run("target")["count"],3);
    assert_eq!(run("end")["cursor"],2);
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
    assert_eq!(run("shift-tab")["control"],"detail-open");
    assert_eq!(run("tab")["control"],"detail-more");
    assert_eq!(run("up")["menu"],"detail-actions");
    assert_eq!(run("escape")["control"],"detail-more");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_address_reopens_at_the_top_and_keeps_the_last_folder_on_reading_lists() {
    let tmp = tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let launch = sample_books_with(&home, |cmd| { cmd.arg("--window-check"); });
    let books = home.join("books");
    let history = (1..=15).map(|i| books.join(format!("경로 {i}"))).collect::<Vec<_>>();
    fs::create_dir_all(home.join("app")).unwrap();
    fs::write(home.join("app/workspace.json"), json!({"path_history":history}).to_string()).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-scroll-full");
    app.operation("organize-keys-bar-leave");
    let open = app.operation("organize-keys-ctrl-l")["controls"].clone();
    assert_eq!(open["pathText"], json!(books));
    let last = app.operation("organize-keys-up");
    assert_eq!(last["controls"]["pathIndex"], 14);
    assert_scroll_frames(&last, 0., last["controls"]["pathScroll"].as_f64().unwrap());
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("escape")["pathHistory"], false);
    assert_eq!(key("tab")["control"], "fav");
    let back = key("shift-tab");
    assert_eq!(back["pathSelected"], true);
    assert_eq!(back["pathScroll"], 0.);
    assert!(back["pathIndex"].is_null());
    let dragged = key("path-drag");
    // The thumb also exposes the 8px after the final row.
    assert_eq!(dragged["pathScroll"], last["controls"]["pathScroll"].as_f64().unwrap() + 8.);
    assert_eq!(dragged["pathText"], back["pathText"]);
    key("escape");
    key("tab");
    assert_eq!(key("shift-tab")["pathScroll"], 0.);
    assert_eq!(key("bar-path-second")["pathIndex"], 1);
    assert_eq!(key("down")["pathIndex"], 2);
    let moved = key("bar-path-second-move");
    assert_eq!(moved["pathIndex"], 2);
    assert_eq!(moved["pathText"], open["pathText"]);
    assert_eq!(key("bar-path-fourth")["pathIndex"], 3);
    assert_eq!(key("bar-path-second")["pathIndex"], 1);
    assert_eq!(key("up")["pathIndex"], 0);
    let wrapped = key("up");
    assert_eq!(wrapped["pathScroll"], last["controls"]["pathScroll"]);
    assert_eq!(wrapped["pathIndex"], 9);
    assert!(key("bar-leave")["pathIndex"].is_null());
    key("escape");
    key("tab");
    key("favorites");
    assert_eq!(key("ctrl-l")["pathText"], "즐겨찾기");
    key("tab");
    key("recent");
    let recent = key("ctrl-l");
    assert_eq!(recent["pathText"], open["pathText"]);
    assert_eq!(recent["pathSelected"], true);
    assert_eq!(key("draft-path")["pathText"], "직접 입력");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert!(open["address"] == true && open["dialog"] == false && open["pathHistory"] == true, "{open}");
    let escaped = run("escape");
    assert!(escaped["address"] == true && escaped["pathHistory"] == false, "{escaped}");
    assert_eq!(run("draft-path")["pathText"], "직접 입력");
    assert_eq!(run("down")["pathHistory"], true);
    assert_eq!(run("tab")["control"], "rescan");
    let returned = run("shift-tab");
    assert_eq!(returned["address"], true);
    assert_eq!(returned["pathText"], "직접 입력");
    assert_eq!(returned["pathSelected"], true);
    assert_eq!(run("tab")["control"], "rescan");
    assert_eq!(run("ctrl-l")["pathText"], open["pathText"]);
    assert_eq!(run("tab")["control"], "fav");
    assert_eq!(run("tab")["control"], "rescan");
    assert_eq!(run("focus-view-options")["control"],"view-options");
    assert_eq!(run("enter")["menu"], "layouts");
    let layout=run("enter");
    assert_eq!(layout["control"],"close","{layout}");
    for field in ["layout-target", "layout-group", "layout-sort", "layout-order", "column-move", "toggle-column"] {
        assert_eq!(run("tab")["control"], field);
    }
    for _ in 0..6 { assert_eq!(run("shift-tab")["dialog"], true); }
    assert_eq!(run("shift-tab")["control"], "add-preset");
    assert_eq!(run("shift-tab")["control"], "cancel-layout");
    let final_row=run("shift-tab");
    assert!(final_row["inner"].as_f64().unwrap()>0. && final_row["dialog"]==true,"{final_row}");
    assert_eq!(run("escape")["control"],"view-options");
    assert_eq!(run("enter")["menu"], "layouts");
    assert_eq!(run("enter")["control"],"close");
    assert_eq!(run("shift-tab")["control"],"add-preset");
    assert_eq!(run("shift-tab")["control"],"cancel-layout");
    assert_eq!(run("enter")["control"],"view-options");
    run("book");
    let title = run("detail-title-drag");
    assert_eq!(title["menu"], "none");
    assert!(title["details"]["selectedChars"].as_u64().unwrap() > 0, "{title}");
    assert_eq!(run("book-dialog")["menu"], "book");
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
    assert_eq!(run("escape")["menu"], "none");
    assert_eq!(run("focus-detail-more")["control"], "detail-more");
    let status=run("long-status");
    assert_eq!(status["hint"],false);
    assert_eq!(run("escape")["selection"],1);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn empty_folder_returns_to_its_item_with_the_button_or_keyboard() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    fs::create_dir(home.path().join("books/00 Empty")).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"))["controls"].clone();
    for (view, action) in [("1", "bar-empty-parent"), ("2", "enter"), ("3", "space")] {
        key(view);
        assert_eq!(key("up")["active"], 0);
        let empty = key("enter");
        assert_eq!(empty["inFolder"], true);
        assert!(empty["active"].is_null());
        for idle in ["backspace", "delete"] {
            let stayed = key(idle);
            assert!(stayed["active"].is_null());
            assert_eq!(stayed["sidebar"]["browse"]["matches"], 0);
        }
        if action != "bar-empty-parent" {
            assert_eq!(key("focus-empty-parent")["control"], "empty-parent");
        }
        let back = key(action);
        assert_eq!(back["active"], 0, "{view} {action}");
        assert_eq!(back["anchor"], 0);
    }
    for op in ["bar-nav-up", "alt-up"] {
        let parent = key(op);
        assert_eq!(parent["sidebar"]["disk"]["active"], true, "{op}");
        assert_eq!(parent["sidebar"]["disk"]["registered"], 2);
        assert!(parent["active"].is_number());
        let root = key("enter");
        assert_eq!(root["sidebar"]["disk"]["active"], false);
        assert_eq!(root["sidebar"]["browse"]["matches"], 3);
        assert_eq!(root["sidebar"]["libraryRows"], 1);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn search_failure_keeps_retry_in_tab_order_and_recovers_with_the_original_query() {
    let home = tempfile::tempdir().unwrap();
    let index = home.path().join("app/content_index/content.db");
    std::fs::create_dir_all(index.parent().unwrap()).unwrap();
    std::fs::write(&index, b"invalid test index").unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].take();
    key("bar-target");
    key("down");
    assert_eq!(key("enter")["searchState"]["target"], "content");
    key("ctrl-f");
    key("no-matches");
    let failed = key("enter");
    assert_eq!(failed["searchState"]["warning"], "Could not search the library.");
    assert_eq!(failed["searchState"]["noticeHeight"], 47.);
    for control in ["search-clear", "search-history", "search-db", "genres", "retry-search"] {
        assert_eq!(key("tab")["control"], control);
    }
    assert_eq!(key("tab")["main"], true);
    assert_eq!(key("tab")["control"], "reset-search");
    assert_eq!(key("shift-tab")["main"], true);
    assert_eq!(key("shift-tab")["control"], "retry-search");
    assert_eq!(key("space")["searchState"]["warning"], failed["searchState"]["warning"]);
    assert_eq!(key("shift-tab")["control"], "genres");
    assert_eq!(key("tab")["control"], "retry-search");
    key("enter");
    assert_eq!(key("tab")["control"], "retry-search");
    assert_eq!(std::fs::read(&index).unwrap(), b"invalid test index");
    std::fs::remove_file(index).unwrap();
    let retried = key("enter");
    assert_eq!(retried["searchState"]["noticeHeight"], 0.);
    assert_eq!(retried["searchState"]["indexHint"], true);
    assert_eq!(retried["details"]["query"], failed["details"]["query"]);
    assert_eq!(key("tab")["main"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn empty_search_restores_the_table_and_keeps_reading_list_empty_states_distinct() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"))["controls"].clone();
    assert_eq!(key("1")["searchState"]["columns"], true);
    for list in [false, true] {
        if list {
            assert_eq!(key("favorites")["searchState"]["reset"], false);
        }
        assert_eq!(key("ctrl-f")["search"], true);
        key("no-matches");
        let empty = key("enter");
        assert_eq!(empty["searchState"]["reset"], true, "{empty}");
        assert_eq!(empty["searchState"]["columns"], false);
        let restored = key("bar-reset-search");
        assert_eq!(restored["searchState"]["reset"], false);
        assert_eq!(restored["details"]["query"], "");
        if !list { assert_eq!(restored["searchState"]["columns"], true); }
    }
    app.operation("appearance-japanese");
    app.operation("root");
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"))["controls"].clone();
    assert_eq!(key("1")["searchState"]["columns"], true);
    assert_eq!(key("ctrl-f")["search"], true);
    key("no-matches-long");
    let empty = key("enter");
    assert_eq!(empty["searchState"]["reset"], true, "{empty}");
    let over = key("bar-reset-search-over");
    assert_eq!(over["details"]["query"], "NoMatchingItem-47".repeat(9));
    assert_eq!(over["searchState"]["columns"], false);
    let restored = key("bar-reset-search");
    assert_eq!(restored["searchState"]["columns"], true, "{restored}");
    assert_eq!(restored["details"]["query"], "");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn dashboard_and_notes_show_their_location_over_the_current_page() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for (page, title) in [("dashboard", "대시보드"), ("notes", "주석")] {
        key(page);
        let open = key("ctrl-l");
        assert_eq!(open["pathText"], title);
        assert_eq!(open["pathSelected"], true);
        assert_eq!(open["pathHistory"], false);
        assert_eq!(key("draft-path")["pathText"], title);
        assert_eq!(key("enter")["menu"], "address");
        assert_eq!(key("tab")["control"], "rescan");
        assert_eq!(key("shift-tab")["address"], true);
        assert_eq!(key("escape")["menu"], "none");
        key("ctrl-l");
        key("tab");
        assert_eq!(key("tab")["menu"], "none");
    }
    key("dashboard");
    key("focus-open-folder");
    assert_eq!(key("enter")["pathText"], "대시보드");
    assert_eq!(key("escape")["menu"], "none");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert_eq!(run("space")["revealedFolder"], false);
    let folder = run("enter");
    assert_eq!(folder["revealedFolder"], true);
    assert_eq!(folder["selection"], 0);
    assert_eq!(folder["main"], true);
    run("book");
    let file=run("enter");
    assert_eq!(file["requested"],true,"{file}");
    assert_eq!(file["main"],true);
    for (op,view) in [("1","Table"),("2","Tile"),("3","Grid")] {
        let changed=run(op);
        assert_eq!(changed["view"],view);
        assert_eq!(changed["selection"],1);
        for key in ["space", "shift-space"] {
            let stayed = run(key);
            assert_eq!(stayed["active"], changed["active"]);
            assert_eq!(stayed["main"], true);
            assert_eq!(stayed["requested"], false);
        }
        for key in ["ctrl-enter", "alt-enter", "shift-enter"] {
            assert_eq!(run(key)["requested"], true, "{view} {key}");
        }
    }
    let selected = run("directory");
    assert_eq!(run("space")["active"], selected["active"]);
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
        let dismissed = run("escape");
        if source == "dashboard" || source == "authors" {
            assert_eq!(dismissed["pathHistory"], false);
            assert_eq!(dismissed["address"], true);
            assert_eq!(run("tab")["address"], false);
        } else {
            assert_eq!(dismissed["menu"], "none");
        }
    }
    run("collections");
    assert_eq!(run("ctrl-a")["selection"],1);
    for op in ["f1","f2","f3"] {assert_eq!(run(op)["tab"],true);}
    assert_eq!(run("enter")["inCollection"],true);
    let address = run("ctrl-l");
    assert_eq!(address["pathSelected"], true);
    assert!(address["pathText"].as_str().unwrap().starts_with("컬렉션 / "));
    for op in ["draft-path", "backspace", "up", "down", "enter", "escape"] {
        let stayed = run(op);
        assert_eq!(stayed["pathText"], address["pathText"], "{op} {stayed}");
        assert_eq!(stayed["pathHistory"], false);
        assert_eq!(stayed["inCollection"], true);
    }
    assert_eq!(run("tab")["control"], "rescan");
    assert_eq!(run("shift-tab")["pathText"], address["pathText"]);
    run("tab");
    run("favorites");
    assert_eq!(run("bar-path")["pathText"], "즐겨찾기");
    run("tab");
    run("recent");
    assert_eq!(run("ctrl-l")["pathHistory"], true);
    assert_eq!(run("draft-path")["pathText"], "직접 입력");
    run("tab");
    run("notes");
    run("ctrl-f");
    assert_eq!(run("note-mark")["noteEmpty"],true);
    assert_eq!(run("ctrl-l")["noteSearch"],true);
    assert_eq!(run("enter")["recents"],0);
    assert_eq!(run("note-commit")["noteApplied"],true);
    assert_eq!(run("up")["querySelected"], false);
    assert_eq!(run("shift-down")["querySelected"], true);
    assert_eq!(run("shift-up")["querySelected"], false);
    assert_eq!(run("enter")["recents"],1);
    assert_eq!(run("ctrl-f")["menu"],"queries");
    assert_eq!(run("down")["control"],"option");
    assert_eq!(run("escape")["noteSearch"],true);
    let note = run("escape");
    assert_eq!(note["noteSearch"], true);
    assert_eq!(note["noteApplied"], true);
    assert_eq!(run("tab")["control"], "clear-note-query");
    assert_eq!(run("shift-tab")["querySelected"], true);
    let submitted = run("enter");
    assert_eq!(submitted["querySelected"], true);
    assert_eq!(submitted["noteApplied"], true);
    run("all");
    assert_eq!(run("ctrl-f")["menu"],"queries");
    assert_eq!(run("queries")["draft"],true);
    assert_eq!(run("tab")["control"], "search-clear");
    assert_eq!(run("tab")["control"], "search-history");
    let header = run("tab");
    assert_eq!(header["menu"], "queries");
    assert_eq!(header["control"], "clear-searches");
    assert_eq!(run("shift-tab")["control"], "search-history");
    assert_eq!(run("shift-tab")["control"], "search-clear");
    let via_tab = run("shift-tab");
    assert_eq!(via_tab["search"], true);
    assert_eq!(via_tab["querySelected"], true);
    assert_eq!(run("up")["querySelected"], false);
    let item=run("shift-down");
    assert_eq!(item["control"],"option","{item}");
    assert_eq!(item["row"],0);
    let bottom = run("end");
    assert_eq!(bottom["row"], 0);
    assert_eq!(bottom["draft"], true);
    assert!(!bottom["inView"].as_bool().unwrap());
    assert!(bottom["scroll"].as_f64().unwrap() > 300.);
    let remove = run("tab");
    assert_eq!(remove["control"], "remove-search");
    assert_eq!(remove["scroll"], 0.);
    let next = run("ctrl-down");
    assert_eq!(next["control"], "option");
    assert_eq!(next["row"], 1);
    assert_eq!(run("alt-up")["row"], 0);
    assert_eq!(run("tab")["control"], "remove-search");
    assert_eq!(run("shift-tab")["row"], 0);
    let page = run("pagedown");
    assert_eq!(page["row"], 0);
    assert_eq!(page["scroll"], 280.);
    assert_eq!(run("pageup")["scroll"], 0.);
    run("end");
    assert_eq!(run("home")["scroll"], 0.);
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
    let again = run("escape");
    assert_eq!(again["draft"], true);
    assert_eq!(again["search"], true);
    assert_eq!(run("tab")["control"], "search-clear");
    assert_eq!(run("tab")["control"], "search-history");
    let first = run("down");
    assert_eq!(first["menu"], "queries");
    assert_eq!(first["row"], 0);
    assert_eq!(run("escape")["draft"], true);
    assert_eq!(run("ctrl-z")["undone"],true);
    assert_eq!(run("down")["row"],0);
    assert_eq!(run("down")["row"],1);
    let applied = run("enter");
    assert_eq!(applied["applied"], true);
    assert_eq!(applied["querySelected"], false);
    assert_eq!(run("tab")["control"], "search-clear");
    assert_eq!(run("shift-tab")["querySelected"], true);
    assert_eq!(run("escape")["querySelected"], true);
    assert_eq!(run("enter")["querySelected"], true);
    let from_icon = run("bar-search-history");
    assert_eq!(from_icon["menu"], "queries");
    assert_eq!(from_icon["control"], "search-history");
    let dragged = run("queries-drag");
    assert_eq!(dragged["queryScroll"][0], dragged["queryScroll"][1]);
    assert!(dragged["queryScroll"][0].as_f64().unwrap() > 0.);
    assert_eq!(dragged["recents"], 20);
    assert_eq!(run("down")["control"], "option");
    assert_eq!(run("tab")["control"], "remove-search");
    assert_eq!(run("up")["search"], true);
    assert_eq!(run("escape")["menu"], "none");
    assert_eq!(run("ctrl-f")["recents"],20);
    run("down");
    assert_eq!(run("tab")["control"],"remove-search");
    let removed = run("enter");
    assert_eq!(removed["recents"], 19);
    assert_eq!(removed["control"], "option");
    assert_eq!(removed["row"], 0);
    assert_eq!(run("bar-forget-down")["row"], 0);
    let after_delete = run("bar-forget-up");
    assert_eq!(after_delete["row"], 2);
    assert_eq!(after_delete["recents"], 18);
    assert_eq!(run("bar-forget-all-down")["row"], 2);
    assert_eq!(run("bar-forget-all-away")["recents"], 18);
    assert_eq!(run("up")["row"], 1);
    assert_eq!(run("up")["row"], 0);
    assert_eq!(run("shift-tab")["control"],"clear-searches");
    let reset=run("enter");
    assert_eq!(reset["recents"],0);
    assert_eq!(reset["search"],true);
    assert_eq!(reset["applied"],true);
    let target = run("bar-target");
    assert_eq!(target["menu"], "target");
    assert_eq!(target["controlId"], 0);
    assert_eq!(run("down")["controlId"], 1);
    let changed = run("enter");
    assert_eq!(changed["control"], "search-scope");
    assert_eq!(changed["controlId"], 1);
    assert_eq!(changed["searchState"]["active"], false);
    assert_eq!(changed["searchState"]["target"], "content");
    let searched = run("bar-search-go");
    assert_eq!(searched["applied"], true);
    assert_eq!(searched["searchState"]["indexHint"], true);
    let index = run("bar-search-db");
    assert_eq!(index["menu"], "index");
    assert_eq!(index["searchState"]["indexHint"], true);
    assert_eq!(run("escape")["menu"], "none");
    let scope = run("bar-scope");
    assert_eq!(scope["menu"], "scope");
    assert_eq!(scope["searchState"]["indexHint"], true);
    assert_eq!(scope["controlId"], 1);
    assert_eq!(run("up")["controlId"], 0);
    let local = run("enter");
    assert_eq!(local["control"], "search-scope");
    assert_eq!(local["controlId"], 0);
    assert_eq!(local["searchState"]["here"], true);
    assert_eq!(local["searchState"]["active"], false);
    assert_eq!(local["searchState"]["indexHint"], false);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_tab_order_visits_visible_tools_then_search_then_the_shelf() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"))["controls"].clone();
    assert_eq!(key("ctrl-l")["address"], true);
    for id in ["fav", "rescan", "filters", "groups", "sort"] {
        let step = key("tab");
        assert_eq!(step["control"], id);
        assert_eq!(step["hint"], id == "sort", "{id}");
    }
    for _ in 0..20 {
        if key("tab")["control"] == "detail" { break; }
    }
    assert_eq!(key("tab")["control"], "search-scope");
    assert_eq!(key("shift-tab")["control"], "detail");
    for _ in 0..4 {
        if key("tab")["control"] == "search-go" { break; }
    }
    let search = key("tab");
    assert_eq!(search["search"], true);
    assert_eq!(search["menu"], "queries");
    let history = key("tab");
    assert_eq!(history["control"], "search-history");
    assert_eq!(history["menu"], "queries");
    let index = key("tab");
    assert_eq!(index["control"], "search-db");
    assert_eq!(index["menu"], "none");
    assert_eq!(index["hint"], false);
    assert_eq!(key("tab")["control"], "genres");
    let shelf = key("tab");
    assert_eq!(shelf["shelfStatus"]["focusVisible"], true);
    assert_eq!(key("shift-tab")["control"], "genres");
    assert_eq!(key("tab")["main"], true);
    assert_eq!(key("down")["active"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn grouped_headings_tab_back_to_a_scrolled_out_toggle_in_grid_and_table() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    for i in 1..=8 {
        fs::write(home.path().join(format!("books/story-{i}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("appearance-japanese");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("group-files")["groups"], 3);
    for (view, steps) in [("3", 1), ("bar-view-table", 2)] {
        key(view);
        key("section-first");
        let mut last = Value::Null;
        for _ in 0..steps {
            last = key("tab");
            assert_eq!(last["control"], "section-toggle");
        }
        assert!(last["shelfStatus"]["offset"].as_f64().unwrap() > 100., "{last}");
        for _ in 0..steps {
            last = key("shift-tab");
            assert_eq!(last["control"], "section-toggle");
        }
        assert_eq!(last["shelfStatus"]["offset"].as_f64(), Some(0.));
        assert_eq!(key("enter")["folded"], 1);
        assert_eq!(key("space")["folded"], 0);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    let visible_rows = key(&mut app, "csv-table")["csv"].clone();
    assert_eq!(visible_rows.as_str().unwrap().lines().count(), 48);
    assert_eq!(key(&mut app, "bar-section-first")["folded"], 1);
    assert_eq!(key(&mut app, "csv-table")["csv"], visible_rows);
    assert_eq!(key(&mut app, "bar-leave")["control"], "section-toggle");
    assert_eq!(key(&mut app, "space")["folded"], 0);
    assert_eq!(key(&mut app,"section-first")["control"], "section-toggle");
    let closed = key(&mut app,"space");
    assert_eq!(closed["folded"], 1);
    assert_eq!(closed["control"], "section-toggle");
    assert_eq!(key(&mut app,"enter")["folded"], 0);
    key(&mut app,"escape");
    let table = key(&mut app, "1");
    let status = &table["shelfStatus"];
    assert_eq!(status["firstRow"], status["step"]);
    let grid=key(&mut app,"3");
    assert_eq!(grid["shelfStatus"]["firstRow"], 54.);
    assert!(grid["columns"].as_u64().unwrap()>=2);
    assert_eq!(key(&mut app,"down")["active"],0);
    let selection=key(&mut app,"shift-down");
    assert_eq!(selection["active"],1);
    assert_eq!(selection["anchor"],0);
    assert_eq!(selection["selection"],2);
    assert_eq!(key(&mut app,"shift-up")["selection"],1);
    assert_eq!(key(&mut app,"right")["active"],1);
    assert_eq!(key(&mut app,"end")["active"],1);
    assert_eq!(key(&mut app,"ctrl-a")["active"],46);
    let last = key(&mut app, "bar-last-item");
    assert_eq!(last["active"],46);
    assert_eq!(last["range"][1],47,"{last}");
    assert!(last["bottom"].as_f64().unwrap().abs()<=1.,"{last}");
    assert_eq!(key(&mut app, "escape")["control"], "last-item");
    assert_eq!(key(&mut app, "down")["selection"], 0);
    assert_eq!(key(&mut app, "shift-tab")["shelfStatus"]["jumpFocused"], true);
    assert_eq!(key(&mut app, "escape")["main"], true);
    let first = key(&mut app, "down");
    assert_eq!(first["active"],0);
    assert_eq!(first["range"][0],0,"{first}");
    let marked=app.operation("organize-gesture-band");
    assert_eq!(marked["work"]["selected"],1);
    key(&mut app,"1");
    key(&mut app,"up");
    let row=key(&mut app,"down");
    assert_eq!(row["active"],1);
    assert_eq!(key(&mut app,"left")["active"],1);
    assert_eq!(key(&mut app,"right")["active"],1);
    key(&mut app,"up");
    key(&mut app,"escape");
    let fold=app.operation("organize-gesture-fold");
    assert_eq!(fold["count"],46);
    let reopened=app.operation("organize-gesture-fold");
    assert_eq!(reopened["count"],47);
    let tiles = key(&mut app, "2");
    assert_eq!(tiles["folded"], 0);
    assert_eq!(tiles["view"], "Tile");
    assert_eq!(tiles["main"], true);
    assert_eq!(key(&mut app,"down")["active"],0);
    assert_eq!(key(&mut app,"down")["active"],1);
    let tile = key(&mut app, "bar-last-item");
    assert_eq!(tile["active"], 1);
    assert_eq!(tile["range"][1],47);
    assert!(tile["bottom"].as_f64().unwrap().abs()<=1.,"{tile}");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_tree_reveals_history_smoothly_and_keeps_the_manual_position_for_the_same_path() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    for i in 0..220 {
        let dir = home.path().join("books").join(format!("Child {i:03}"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("sample.txt"), "sample").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    let y = |v: &Value| v["controls"]["sidebar"]["treeY"].as_f64().unwrap();
    key("scroll-full");
    let root = key("tree-root-focus");
    let height = root["controls"]["sidebar"]["treeHeight"].as_f64().unwrap();
    let page = (height * 0.875).max(height - 40.).floor();
    let next = key("pagedown");
    assert_eq!(y(&next), page);
    assert_eq!(next["controls"]["sidebar"]["treeIndex"], 0);
    assert_eq!(next["controls"]["sidebar"]["treeSelected"], 0);
    assert_eq!(next["controls"]["scroll"], root["controls"]["scroll"]);
    assert_scroll_frames(&next, 0., page);
    assert_eq!(y(&key("pagedown")), page * 2.);
    assert_eq!(y(&key("pageup")), page);
    assert_eq!(y(&key("pageup")), 0.);
    let end = key("end");
    let bottom = y(&end);
    assert!(bottom > 5000.);
    assert_eq!(end["controls"]["sidebar"]["treeSelected"], 0);
    assert_scroll_frames(&end, 0., bottom);
    let same = key("bar-sidebar-root");
    assert_eq!(y(&same), bottom);
    key("tree-root-focus");
    key("end");
    let last = key("enter");
    assert_eq!(last["controls"]["sidebar"]["treeSelected"], 220);
    let first = key("alt-left");
    assert_eq!(first["controls"]["sidebar"]["treeSelected"], 0);
    assert_eq!(y(&first), 0.);
    assert_scroll_frames(&first, bottom, 0.);
    let again = key("alt-right");
    assert_eq!(y(&again), bottom);
    assert_scroll_frames(&again, 0., bottom);
    key("scroll-reduced");
    let first = key("alt-left");
    assert_eq!(y(&first), 0.);
    assert_eq!(first["work"]["scrollFrames"], json!([]));
    key("alt-right");
    app.operation("appearance-english");
    let enlarged = app.operation("organize-keys-bar-leave");
    assert!(y(&enlarged) > bottom);
    assert_eq!(enlarged["controls"]["sidebar"]["treeY"], enlarged["controls"]["sidebar"]["treeLimit"]);
    app.operation("appearance-korean");
    assert_eq!(y(&app.operation("organize-keys-bar-leave")), bottom);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn folder_tree_reserves_its_gutter_and_releases_the_widest_row_on_collapse() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let parent = home.path().join("books");
    for i in 0..24 {
        let name = if i == 23 { "ZZ a very long directory name for the folder tree".to_owned() } else { format!("Child {i}") };
        let dir = parent.join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("sample.txt"), "sample").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"]["sidebar"].clone();
    let initial = run("tree-root-focus");
    let end = run("end");
    assert_eq!(end["treeIndex"], 24);
    assert_eq!(end["showingFocus"], true);
    assert!(end["treeExtent"].as_f64().unwrap() > 0., "{end}");
    let first = run("home");
    assert_eq!(first["treeExtent"], end["treeExtent"]);
    let folded = run("left");
    assert_eq!(folded["treeExtent"], 0.);
    assert_eq!(folded["treeViewport"], initial["treeViewport"]);
    assert_eq!(folded["treeViewport"], end["treeViewport"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn sidebar_follows_both_scroll_regions_at_the_minimum_size_with_large_text() {
    let tmp = tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let _samples = sample_books(&home);
    let mut flags = vec!["--reader-check".to_owned(), home.join("test.json").to_string_lossy().into_owned()];
    for name in ["books", "fiction", "poetry", "drama", "art", "travel", "history"] {
        let path = home.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("title.txt"), "Sample").unwrap();
        flags.extend(["--folder".to_owned(), path.to_string_lossy().into_owned()]);
    }
    let mut app = App::launch_configured(&home, &flags.iter().map(String::as_str).collect::<Vec<_>>(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    assert_eq!(app.operation("")["viewport"], json!([1280., 720.]));
    app.operation("root");
    app.operation("appearance-english");
    let status = app.operation("organize-keys-bar-leave")["controls"]["shelfStatus"].clone();
    for i in 0..2 {
        let drawn = status["drawn"][i].as_f64().unwrap();
        let measured = status["measured"][i].as_f64().unwrap();
        assert!((drawn - measured).abs() <= 1., "{status}");
    }
    app.operation("organize-keys-bar-sidebar-home");
    let scrolled = app.operation("organize-keys-sidebar-wheel");
    let sidebar = &scrolled["controls"]["sidebar"];
    assert!(sidebar["outerY"].as_f64().unwrap() > 0.);
    assert_eq!(sidebar["listY"], 0.);
    let first = app.operation("organize-keys-bar-sidebar-root");
    assert_eq!(first["controls"]["inFolder"], true);
    assert_eq!(first["controls"]["sidebar"]["showingFocus"], true);
    let top = app.operation("organize-keys-sidebar-wheel-top");
    assert_eq!(top["controls"]["sidebar"]["outerY"], 0.);
    app.operation("organize-keys-bar-sidebar-home");
    let mut roots = 0;
    for _ in 0..32 {
        let step = app.operation("organize-keys-tab");
        let controls = &step["controls"];
        let sidebar = &controls["sidebar"];
        assert_eq!(sidebar["showingFocus"], true, "{controls}");
        if controls["control"] == "root" {
            roots += 1;
            if roots == 7 {
                assert!(sidebar["listY"].as_f64().unwrap() > 0.);
                assert_eq!(sidebar["listY"], sidebar["listExtent"]);
                break;
            }
        }
    }
    assert_eq!(roots, 7);
    let back = app.operation("organize-keys-shift-tab");
    assert_eq!(back["controls"]["control"], "root-menu");
    assert_eq!(back["controls"]["sidebar"]["showingFocus"], true);
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let root = key("tab");
    assert_eq!(root["control"], "root");
    assert_eq!(root["hint"], false);
    let extent = root["sidebar"]["listExtent"].as_f64().unwrap();
    assert_eq!(key("home")["sidebar"]["listY"], 0.);
    let at_top = key("pageup");
    assert_eq!(at_top["sidebar"]["outerY"], 0.);
    assert_eq!(at_top["sidebar"]["listY"], 0.);
    let at_bottom = key("end");
    assert_eq!(at_bottom["sidebar"]["listY"], extent);
    assert_eq!(at_bottom["sidebar"]["outerY"], 0.);
    let outer = key("pagedown");
    assert_eq!(outer["sidebar"]["listY"], extent);
    assert!(outer["sidebar"]["outerY"].as_f64().unwrap() > 0.);
    assert_eq!(key("home")["sidebar"]["listY"], 0.);
    let down = key("down");
    assert_eq!(down["control"], "root");
    assert_eq!(down["sidebar"]["listY"], extent.min(40.));
    assert_eq!(key("up")["sidebar"]["listY"], 0.);
    assert_eq!(key("end")["sidebar"]["listY"], extent);
    assert_eq!(key("tab")["control"], "root-menu");
    let menu = key("enter");
    assert_eq!(menu["menu"], "root");
    let start = key("home");
    assert_eq!(start["sidebar"]["listY"], 0.);
    assert_eq!(start["context"]["parent"], menu["context"]["parent"]);
    assert_eq!(key("end")["context"]["parent"], menu["context"]["parent"]);
    assert_eq!(key("escape")["control"], "root-menu");
    for name in ["section", "folders-tools", "folders-tools", "folders-tools", "folders-tools", "folders-tools"] {
        let control = key("tab");
        assert_eq!(control["control"], name, "{control}");
        assert_eq!(control["sidebar"]["showingFocus"], true, "{control}");
    }
    // Opening the first library above also expanded its empty folder.
    // The status row is painted at index 1 but must never receive focus.
    assert_eq!(root["sidebar"]["disk"]["emptyRows"], 1);
    for (op, index) in [("tab", 0), ("down", 2), ("end", 7), ("up", 6), ("home", 0), ("left", 0), ("down", 1), ("up", 0)] {
        let control = key(op);
        assert_eq!(control["sidebar"]["treeIndex"], index, "{op} {control}");
        assert_eq!(control["sidebar"]["showingFocus"], true, "{op} {control}");
        assert_eq!(control["inDashboard"], true);
    }
    assert_eq!(key("tab")["control"], "manage");
    assert_eq!(key("tab")["control"], "help");
    assert_eq!(key("shift-tab")["control"], "manage");
    assert_eq!(key("shift-tab")["sidebar"]["treeIndex"], 0);
    assert_eq!(key("shift-tab")["control"], "folders-tools");
    assert_eq!(key("tab")["sidebar"]["treeIndex"], 0);
    assert_eq!(key("enter")["inFolder"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert_eq!(panel["sidebar"]["fullRows"], 5);
    assert_eq!(panel["sidebar"]["menuInset"], 12.);
    for (i, n) in [8,12,20,0].into_iter().enumerate() {
        key(&mut app,"down");
        let changed=key(&mut app,"enter");
        assert_eq!(changed["sidebar"]["settings"]["count"],n);
        assert_eq!(changed["menu"], "none");
        assert_eq!(key(&mut app,"library-panel")["cursor"], i + 1);
        assert_eq!(changed["sidebar"]["fullRows"], if n == 0 { 21 } else { n });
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
    assert_eq!(key(&mut app,"enter")["menu"], "none");
    assert_eq!(key(&mut app,"sidebar-libraries")["menu"], "library-panel");
    assert_eq!(key(&mut app, "library-wheel-top")["menu"], "library-panel");
    let scrolled = key(&mut app, "library-wheel");
    assert!(scrolled["sidebar"]["listY"].as_f64().unwrap() > 0., "{}", scrolled["sidebar"]);
    assert_eq!(scrolled["menu"], "none");
    let last = key(&mut app, "library-end")["sidebar"].clone();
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
fn cover_preview_refits_ambient_light_after_a_window_resize() {
    let tmp = tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let launch = sample_books_with(&home, |cmd| { cmd.arg("--window-check"); });
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-book");
    app.operation("organize-keys-focus-detail-pic");
    assert_eq!(app.operation("organize-keys-enter")["poster"], json!([0, 2, 1]));
    for (resize, expected) in [("resize-main-width", 618.), ("resize-main-height", 584.)] {
        app.operation(resize);
        let view = app.operation("organize-keys-tab");
        assert_eq!(view["poster"], json!([0, 2, 1]));
        assert_eq!(view["controls"]["coverAmbientHeight"].as_f64(), Some(expected), "{resize}");
    }
    assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], "detail-pic");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cover_preview_distinguishes_the_image_and_arrows_from_the_backdrop() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    key("book");
    key("focus-detail-pic");
    assert_eq!(key("enter")["poster"], json!([0, 2, 1]));
    assert_eq!(key("bar-preview-image")["poster"], json!([0, 2, 1]));
    assert_eq!(key("bar-preview-first-prev")["poster"], json!([0, 2, 1]));
    assert_eq!(key("bar-preview-next")["poster"], json!([1, 2, 1]));
    let closed = key("bar-preview-backdrop");
    assert!(closed["poster"].is_null());
    assert_eq!(closed["controls"]["control"], "detail-pic");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
fn check_cover_origin(view: &serde_json::Value) -> serde_json::Value {
    let controls = &view["controls"];
    let trigger = &controls["coverButton"];
    assert!(trigger[2].as_f64().unwrap() > 0. && trigger[3].as_f64().unwrap() > 0.);
    assert_eq!(controls["coverOrigin"], *trigger);
    trigger.clone()
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cover_preview_tracks_the_visible_thumbnail_in_both_detail_layouts() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    let check = |view: &serde_json::Value, side: bool| {
        assert_eq!(view["controls"]["details"]["side"], side);
        check_cover_origin(view)
    };
    key("book");
    for side in [false, true] {
        if side {
            for op in ["focus-more", "enter", "down", "down", "enter"] { key(op); }
        }
        let trigger = check(&key("focus-detail-pic"), side);
        let opened = key("enter");
        assert_eq!(opened["poster"], json!([0, 2, 1]));
        assert_eq!(check(&opened, side), trigger);
        assert_eq!(check(&key("escape"), side), trigger);
    }
    let scrolled = key("detail-bottom");
    assert!(scrolled["controls"]["details"]["scroll"].as_f64().unwrap() > 0.);
    let before = check(&scrolled, true);
    key("focus-detail-pic");
    assert_eq!(check(&key("enter"), true), before);
    let next = key("right");
    assert_eq!(next["poster"], json!([1, 2, 1]));
    let destination = check(&next, true);
    assert_ne!(destination, before);
    assert_eq!(check(&key("escape"), true), destination);

    // A second thumbnail may be present behind the book information dialog.
    assert_eq!(key("book-dialog")["controls"]["menu"], "book");
    let book = key("tab");
    assert_eq!(book["controls"]["control"], "info-cover");
    let thumbnail = check_cover_origin(&book);
    assert_ne!(thumbnail, destination);
    let zoomed = key("enter");
    assert_eq!(zoomed["poster"], json!([0, 1, 1]));
    assert_eq!(check_cover_origin(&zoomed), thumbnail);
    let returned = key("escape");
    assert_eq!(returned["controls"]["control"], "info-cover");
    assert_eq!(check_cover_origin(&returned), thumbnail);
    assert_eq!(key("tab")["controls"]["control"], "info-read");
    assert_eq!(check(&key("escape"), true), destination);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cover_preview_returns_to_the_magnifier_and_retains_the_focus_ring_on_hover() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    key("book");
    assert_eq!(key("focus-detail-pic")["controls"]["control"], "detail-pic");
    let open = key("enter");
    assert_eq!(open["poster"], json!([0, 2, 1]));
    assert_eq!(open["controls"]["coverFocus"], 0);
    let next = key("tab");
    assert_eq!(next["controls"]["coverFocus"], 2);
    assert_eq!(next["controls"]["hint"], true);
    let hover = key("bar-preview-next-over");
    assert_eq!(hover["controls"]["coverFocus"], 2);
    assert_eq!(hover["controls"]["keyboardFocus"], true);
    let end = key("space");
    assert_eq!(end["poster"], json!([1, 2, 1]));
    assert_eq!(end["controls"]["coverFocus"], 0);
    let close = key("escape");
    assert_eq!(close["controls"]["control"], "detail-pic");
    assert_eq!(close["controls"]["active"], 1);

    key("book");
    assert_eq!(key("ctrl-a")["controls"]["selection"], 2);
    assert_eq!(key("focus-detail-pic")["controls"]["control"], "detail-pic");
    assert_eq!(key("enter")["poster"], json!([1, 2, 1]));
    assert_eq!(key("escape")["controls"]["selection"], 2);
    assert_eq!(key("space")["poster"], json!([1, 2, 1]));
    assert_eq!(key("left")["poster"], json!([0, 2, 1]));
    let close = key("escape");
    assert_eq!(close["controls"]["control"], "detail-pic");
    assert_eq!(close["controls"]["selection"], 1);
    assert_eq!(close["controls"]["active"], 0);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cover_navigation_keeps_folder_and_missing_art_in_the_shelf_order() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let folder = home.path().join("books");
    fs::create_dir(folder.join("series")).unwrap();
    fs::write(folder.join("series/short.txt"), "짧은 이야기").unwrap();
    fs::write(folder.join("z-no-cover.txt"), "표지 없는 책").unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let open = app.operation("organize-cover-shelf");
    assert_eq!(open["poster"], json!([1, 4, 1]));
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"));
    let folder = key("left");
    assert_eq!(folder["poster"], json!([0, 4, 0]));
    assert_eq!(folder["controls"]["active"], 0);
    assert!(key("shift-tab")["controls"]["coverFocus"].is_null());
    assert_eq!(key("enter")["poster"], folder["poster"]);
    assert_eq!(key("space")["poster"], folder["poster"]);
    assert_eq!(key("shift-tab")["controls"]["coverFocus"], 2);
    assert_eq!(key("enter")["poster"], json!([1, 4, 1]));
    assert_eq!(key("shift-tab")["controls"]["coverFocus"], 1);
    assert_eq!(key("space")["poster"], json!([0, 4, 0]));
    key("down");
    key("right");
    let missing = key("right");
    assert_eq!(missing["poster"], json!([3, 4, 0]));
    assert_eq!(key("tab")["controls"]["coverFocus"], 1);
    assert!(key("tab")["controls"]["coverFocus"].is_null());
    assert_eq!(key("tab")["controls"]["coverFocus"], 0);
    let closed = key("enter");
    assert!(closed["poster"].is_null());
    assert_eq!(closed["controls"]["active"], 3);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cover_navigation_scrolls_only_as_far_as_the_next_hidden_row() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for i in 0..72 {
        fs::write(home.path().join(format!("books/z-{i:02}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-scroll-full");
    let table = app.operation("organize-keys-1");
    let open = app.operation("organize-cover-shelf");
    let status = &table["controls"]["shelfStatus"];
    let step = status["step"].as_f64().unwrap();
    let height = status["drawn"][1].as_f64().unwrap();
    let first = status["firstRow"].as_f64().unwrap();
    let offset = |state: &Value| state["controls"]["shelfStatus"]["offset"].as_f64().unwrap();
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    assert_eq!(open["poster"][0], 0);
    assert_eq!(offset(&table), 0.);
    let mut previous = 0.;
    for i in 1..=(height / step).ceil() as usize {
        let next = key("right");
        assert_eq!(next["poster"][0], i);
        let expected = (first + (i + 1) as f64 * step - height).max(0.);
        assert!((offset(&next) - expected).abs() < 1., "row {i}: {} vs {expected}", offset(&next));
        if previous > 0. {
            assert_scroll_frames(&next, previous, offset(&next));
        }
        previous = offset(&next);
    }
    assert!(previous >= step);
    assert_eq!(offset(&key("left")), previous);
    assert_eq!(offset(&key("escape")), previous);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn right_click_keeps_the_shelf_tab_order_through_context_submenus() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let opened = key("cover-context");
    assert_eq!(opened["menu"], "context");
    assert_eq!(opened["active"], 0);
    assert_eq!(opened["main"], true);
    for op in ["down", "end"] {
        let state = key(op);
        assert_eq!(state["main"], true);
        assert_eq!(state["active"], 0);
        assert!(state["row"].is_null());
    }
    assert_eq!(key("tab")["shelfStatus"]["letter"], 0);
    let branch = key("bar-context-add-over");
    assert_eq!(branch["menu"], "add");
    assert_eq!(branch["shelfStatus"]["letter"], 0);
    assert_eq!(key("bar-context-child")["menu"], "add");
    assert_eq!(key("bar-leave")["menu"], "context");
    assert_eq!(key("tab")["control"], "toggle-side");
    let tools = key("bar-context-tools-over");
    assert_eq!(tools["menu"], "send");
    assert_eq!(tools["control"], "toggle-side");
    assert_eq!(tools["hint"], true);
    let closed = key("escape");
    assert_eq!(closed["menu"], "none");
    assert_eq!(closed["control"], "toggle-side");
    assert_eq!(closed["selection"], 1);
    assert_eq!(key("shift-tab")["shelfStatus"]["letter"], 0);
    assert_eq!(key("shift-tab")["main"], true);

    assert_eq!(key("cover-context-next")["active"], 1);
    let next = key("cover-context");
    assert_eq!(next["menu"], "context");
    assert_eq!(next["active"], 0);
    key("escape");
    key("cover-context-next");
    let selected = key("cover-select");
    assert_eq!(selected["menu"], "none");
    assert_eq!(selected["active"], 0);
    let all = key("ctrl-a");
    assert_eq!(all["active"], 1);
    let first = key("cover-context");
    assert_eq!(first["active"], 1);
    assert_eq!(first["selection"], 2);
    assert_eq!(first["menu"], "context");
    assert_eq!(key("tab")["shelfStatus"]["letter"], 0);
    assert_eq!(key("down")["shelfStatus"]["letter"], 1);
    assert_eq!(key("escape")["menu"], "context");
    assert_eq!(key("home")["shelfStatus"]["letter"], 0);
    assert_eq!(key("tab")["control"], "toggle-side");
    assert_eq!(key("tab")["control"], "select-all");
    let scale = key("tab")["shelfStatus"]["scale"].as_f64().unwrap();
    assert_eq!(key("right")["shelfStatus"]["scale"], scale + 1.);
    assert_eq!(key("left")["shelfStatus"]["scale"], scale);
    let select = key("shift-tab");
    assert_eq!(select["active"], 1);
    assert_eq!(select["control"], "select-all");
    let cleared = key("space");
    assert_eq!(cleared["menu"], "none");
    assert_eq!(cleared["selection"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert_eq!(outside["menu"],"folder-context");
    assert_eq!(outside["selection"],1);
    let frame = &outside["context"]["parent"];
    // With the short organizer label, the Korean folder menu is about 197px
    // wide including shortcut columns. The longer tooltip must not size it.
    assert!((190.0..=202.0).contains(&frame[2].as_f64().unwrap()), "{frame}");
    assert_eq!(key("bar-context-add-over")["menu"], "add");
    key("bar-context-child");
    let dismissed = key("escape");
    assert_eq!(dismissed["menu"], "none");
    assert_eq!(dismissed["selection"], 1);
    key("bar-leave");
    key("context-folder");
    assert_eq!(key("bar-context-add-over")["menu"], "add");
    assert_eq!(key("end")["row"], 1);
    assert_eq!(key("enter")["menu"], "picker");
    let closed = key("escape");
    assert_eq!(closed["menu"], "none");
    assert_eq!(closed["selection"], 1);
    key("bar-leave");
    key("context-folder");
    let expanded = key("bar-context-add-over");
    assert_eq!(expanded["menu"], "add");
    assert_eq!(&expanded["context"]["parent"], frame);
    let child = &expanded["context"]["items"];
    assert!(child[2].as_f64().unwrap() < 170.);
    assert!(child[0].as_f64().unwrap() + child[2].as_f64().unwrap() < frame[0].as_f64().unwrap());
    assert_eq!(&key("bar-context-child")["context"]["parent"], frame);
    assert_eq!(key("bar-context-add")["menu"], "folder-context");
    assert_eq!(key("bar-context-add-over")["menu"], "folder-context");
    key("bar-leave");
    assert_eq!(key("bar-context-add-over")["menu"], "add");
    let tools = key("bar-context-tools-over");
    assert_eq!(tools["menu"], "send");
    assert_eq!(&tools["context"]["parent"], frame);
    let parent = key("left");
    assert_eq!(&parent["context"]["parent"], frame);
    let explorer = parent["sidebar"]["actions"].as_array().unwrap().iter().position(|v| v == "option-2").unwrap();
    key("home");
    for _ in 0..explorer { key("down"); }
    assert_eq!(key("enter")["openedFolder"], true);
    let all=key("ctrl-a")["selection"].as_u64().unwrap();
    assert_eq!(all,104);
    for (kind, tools) in [
        ("folder", vec![0, 1, 2, 3]), ("pdf", vec![0, 1]),
        ("txt", vec![0, 1, 5]), ("epub", vec![0, 1, 4]),
    ] {
        let context = key(&format!("context-{kind}"));
        let parent = if kind == "folder" { "folder-context" } else { "context" };
        assert_eq!(context["menu"], parent);
        assert_eq!(context["selection"], all);
        let actions = context["sidebar"]["actions"].as_array().unwrap();
        assert_eq!(actions[0], "option-8");
        let index = actions.iter().position(|id| id == "option-100003").unwrap();
        assert_eq!(&actions[index - 3..index], &["task-send-0", "task-send-1", "task-send-2"]);
        key("home");
        for _ in 0..index { key("down"); }
        let nested = key(if kind == "folder" { "enter" } else { "right" });
        assert_eq!(nested["menu"], "send");
        assert_eq!(nested["sidebar"]["actions"], json!(tools.iter().map(|i| format!("folder-tool-{i}")).collect::<Vec<_>>()));
        assert_eq!(nested["inView"], true);
        if kind != "epub" {
            assert_eq!(key(if kind == "folder" { "escape" } else { "left" })["menu"], parent);
            key("escape");
        }
    }
    assert_eq!(key("end")["row"], 4);
    let sent=app.operation("organize-keys-enter");
    assert_eq!(sent["work"]["tools"]["tool"],"Epub");
    assert_eq!(sent["work"]["tools"]["compact"]["count"],101);
    app.operation("organize-keys-scroll-full");
    let search = app.operation("organize-keys-secondary-f");
    assert_eq!(search["work"]["tools"]["compact"]["bookQueryFocus"], true);
    app.operation("organize-keys-down");
    let last = app.operation("organize-keys-end");
    let queue = &last["work"]["tools"]["compact"];
    assert_eq!(queue["selected"], 100, "{queue}");
    let max = queue["queueUnit"].as_f64().unwrap() * 101. - queue["queueHeight"].as_f64().unwrap();
    assert!((queue["queueOffset"].as_f64().unwrap() - max).abs() < 1., "{queue}");
    assert_scroll_frames(&last, 0., max);
    let first = app.operation("organize-keys-home");
    assert_eq!(first["work"]["tools"]["compact"]["selected"], 0);
    assert_scroll_frames(&first, max, 0.);
    let back=app.operation("organize-keys-menu-back");
    assert_eq!(back["controls"]["selection"],all);
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn bulk_selection_preserves_the_anchor_and_reveals_only_nearby_items() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for i in 0..8 {
        fs::write(home.path().join(format!("books/{i}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("1");
    assert_eq!(key("home")["selection"], 0);
    assert_eq!(key("down")["active"], 0);
    assert_eq!(key("down")["active"], 1);
    assert_eq!(key("end")["active"], 1);
    let all = key("ctrl-a");
    assert_eq!(all["selection"], 10);
    assert_eq!(all["active"], 9);
    assert_eq!(all["anchor"], 1);
    assert!(all["bottom"].as_f64().unwrap().abs() <= 1., "{all}");
    let range = key("shift-up");
    assert_eq!(range["active"], 8);
    assert_eq!(range["selection"], 8);
    let inverse = key("ctrl-i");
    assert_eq!(inverse["selection"], 2);
    assert_eq!(inverse["active"], 9);
    assert_eq!(inverse["anchor"], 1);
    key("escape");
    let tiles = key("2");
    let status = &tiles["shelfStatus"];
    let third_row_bottom = status["firstRow"].as_f64().unwrap() + 3. * status["step"].as_f64().unwrap() - 12.;
    let edge = status["offset"].as_f64().unwrap() + status["measured"][1].as_f64().unwrap();
    assert!((third_row_bottom - edge).abs() <= 1., "{tiles}");
    assert_eq!(key("home")["shelfStatus"]["offset"], status["offset"]);
    assert_eq!(key("escape")["selection"], 0);
    // The first file visible in the previous table is now in the third
    // tile row. Explicitly return to the start to test a distant selection.
    assert_eq!(key("bar-first-item")["range"][0], 0);
    let distant = key("bar-select-all");
    assert_eq!(distant["selection"], 10, "{distant}");
    assert_eq!(distant["active"], 9);
    assert_eq!(distant["range"][0], 0);
    assert_eq!(key("bar-select-all")["selection"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn shelf_jump_buttons_numbers_and_bulk_selection_scroll_to_the_file_box() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for ch in 'a'..='h' {
        fs::write(home.path().join(format!("books/{ch}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    let offset = |state: &Value| state["controls"]["shelfStatus"]["offset"].as_f64().unwrap();
    key("scroll-full");
    let table = key("1");
    let row = table["controls"]["shelfStatus"]["step"].as_f64().unwrap();
    key("down");
    let inverse = key("ctrl-i");
    let bottom = offset(&inverse);
    assert!(bottom > 2. * row);
    assert_scroll_frames(&inverse, 0., bottom);
    assert_eq!(inverse["controls"]["active"], 9);
    let first = key("bar-first-item");
    assert_eq!(first["controls"]["control"], "first-item");
    assert_scroll_frames(&first, bottom, 0.);
    assert_eq!(key("tab")["controls"]["shelfStatus"]["jumpSelected"], true);
    key("jump-text-3");
    let third = key("enter");
    assert_eq!(offset(&third), 2. * row);
    assert_scroll_frames(&third, 0., 2. * row);
    assert_eq!(third["controls"]["shelfStatus"]["jumpFocused"], true);
    assert_eq!(third["controls"]["selection"], 9);
    let last = key("bar-last-item");
    assert_eq!(last["controls"]["control"], "last-item");
    assert_scroll_frames(&last, 2. * row, bottom);
    key("focus-toggle-side");
    key("shift-tab");
    key("home");
    let initial = key("enter");
    assert_eq!(initial["controls"]["shelfStatus"]["jump"], "10");
    assert_scroll_frames(&initial, bottom, offset(&initial));
    key("end");
    let final_letter = key("space");
    assert_scroll_frames(&final_letter, offset(&initial), bottom);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn shelf_zoom_and_detail_reflow_keep_the_first_visible_book_and_its_inset() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for i in 0..93 {
        fs::write(home.path().join(format!("books/산책 {i:03}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let step = |state: &Value| state["shelfStatus"]["step"].as_f64().unwrap();
    let top = |state: &Value| state["shelfStatus"]["offset"].as_f64().unwrap();
    let cols = |state: &Value| state["columns"].as_u64().unwrap();
    if key("3")["details"]["side"] == false { key("bar-toggle-side"); }
    key("scroll-reduced");
    key("bar-first-item");
    key("tab");
    key("jump-text-68");
    let grid = key("enter");
    let row = 67 / cols(&grid);
    assert_eq!(top(&grid), 18. + row as f64 * step(&grid));
    let closed = key("bar-detail-edge");
    assert!(cols(&closed) > cols(&grid));
    let first = row * cols(&grid) / cols(&closed);
    assert_eq!(top(&closed), 18. + first as f64 * step(&closed));
    let opened = key("space");
    let next = first * cols(&closed) / cols(&opened);
    assert_eq!(top(&opened), 18. + next as f64 * step(&opened));
    assert_eq!(opened["shelfStatus"]["jump"], "68");
    assert_eq!(opened["selection"], 0);

    key("1");
    key("bar-first-item");
    key("tab");
    key("jump-text-68");
    let table = key("enter");
    assert_eq!(top(&table), 67. * step(&table));
    key("shift-tab");
    assert_eq!(key("shift-tab")["control"], "item-scale");
    assert_eq!(top(&key("end")), top(&table));
    let small = key("home");
    assert!(top(&small) < top(&table));
    assert!(small["bottom"].as_f64().unwrap().abs() < 1.);
    assert_eq!(top(&key("end")), top(&table));

    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("3");
    assert_eq!(key("down")["active"], 0);
    for _ in 0..3 { key("right"); }
    for _ in 0..12 { key("down"); }
    for op in ["bar-detail-edge", "space", "enter", "space", "bar-toggle-side", "space"] {
        let state = key(op);
        let ix = state["active"].as_u64().unwrap();
        assert_eq!(ix, 3 + 12 * cols(&grid));
        let card_top = 18. + (ix / cols(&state)) as f64 * step(&state);
        let height = state["shelfStatus"]["measured"][1].as_f64().unwrap();
        assert!(card_top >= top(&state), "{op}: {state}");
        assert!(card_top + step(&state) - 20. <= top(&state) + height, "{op}: {state}");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn table_end_and_wrapped_character_index_stay_clear_of_the_scrollbars() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for ch in ('a'..='z').chain(['1']) {
        fs::write(home.path().join(format!("books/{ch}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("1");
    assert_eq!(key("end")["selection"], 0);
    assert_eq!(key("ctrl-a")["active"], 28);
    let end = key("bar-last-item");
    assert_eq!(end["active"], 28);
    assert!(end["bottom"].as_f64().unwrap().abs() <= 1., "{end}");
    let status = &end["shelfStatus"];
    for i in 0..2 {
        let drawn = status["drawn"][i].as_f64().unwrap();
        let measured = status["measured"][i].as_f64().unwrap();
        assert!((drawn - measured).abs() <= 1., "{status}");
    }
    key("focus-toggle-side");
    let first = key("shift-tab");
    let bar = &first["shelfStatus"];
    assert_eq!(bar["letter"], 0, "{bar}");
    let count = bar["letters"].as_u64().unwrap();
    assert_eq!(count, 27);
    let total = bar["lettersMax"].as_f64().unwrap() + bar["lettersHeight"].as_f64().unwrap();
    assert_eq!(total, 27. * 21. + 17.);
    let height = bar["lettersHeight"].as_f64().unwrap();
    let limit = bar["lettersMax"].as_f64().unwrap();
    let page = (height * 0.875).max(height - 40.).floor();
    assert_eq!(key("shift-pagedown")["shelfStatus"]["lettersOffset"], 0.);
    let paged = key("pagedown");
    assert_eq!(paged["shelfStatus"]["lettersOffset"], page.min(limit));
    assert_eq!(paged["shelfStatus"]["letter"], 0);
    assert_eq!(paged["shelfStatus"]["offset"], bar["offset"]);
    assert_eq!(paged["shelfStatus"]["target"], bar["target"]);
    assert_eq!(key("pageup")["shelfStatus"]["lettersOffset"], 0.);
    let last = key("end");
    let bar = &last["shelfStatus"];
    assert_eq!(bar["lettersOffset"], bar["lettersMax"]);
    assert_eq!(bar["letter"], count - 1);
    let back = key("pageup");
    assert_eq!(back["shelfStatus"]["letter"], count - 1);
    assert_eq!(back["shelfStatus"]["lettersOffset"], (limit - page).max(0.));
    assert_eq!(key("down")["shelfStatus"]["lettersOffset"], limit);
    assert_eq!(key("home")["shelfStatus"]["lettersOffset"].as_f64(), Some(0.));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn tile_text_zoom_preserves_columns_and_the_shift_selection_range() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for ch in 'a'..='k' {
        fs::write(home.path().join(format!("books/{ch}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let before = app.operation("organize-keys-2");
    assert_eq!(before["controls"]["columns"], 2);
    app.operation("appearance-english");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("home")["selection"], 0);
    let first = key("down");
    assert_eq!(first["columns"], 2, "{first}");
    assert_eq!(first["active"], 0);
    let next = key("shift-down");
    assert_eq!(next["active"], 2);
    assert_eq!(next["selection"], 3);
    assert_eq!(key("shift-up")["selection"], 1);
    assert_eq!(key("right")["active"], 1);
    for idle in ["end", "home", "pagedown", "pageup"] {
        let item = key(idle);
        assert_eq!(item["active"], 1, "{idle}");
        assert_eq!(item["selection"], 1);
    }
    assert_eq!(key("ctrl-a")["active"], 12);
    assert_eq!(key("up")["active"], 10);
    assert_eq!(key("escape")["selection"], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn table_drag_uses_the_hovered_heading_in_both_directions_and_keeps_selection() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let initial = key("1");
    let order = &initial["table"]["order"];
    assert_eq!(key("down")["selection"], 1);
    assert_eq!(key("column-drag-outside")["table"]["order"], *order);
    let held = key("column-drag-right");
    assert_eq!(held["table"]["source"], 3, "{held}");
    assert_eq!(held["table"]["target"], 5);
    assert_eq!(held["table"]["order"], *order);
    let cancelled = key("escape");
    assert!(cancelled["table"]["source"].is_null());
    assert_eq!(cancelled["selection"], 1);
    assert_eq!(key("column-drag-release")["table"]["order"], *order);
    key("column-drag-right");
    let moved = key("column-drag-release");
    assert_eq!(moved["table"]["order"][5], 3);
    assert_eq!(moved["table"]["order"][4], 5);
    assert_eq!(key("column-drag-left")["table"]["order"], *order);
    let width = initial["table"]["widths"][3].as_u64().unwrap();
    let resize = key("column-drag-resize");
    assert_eq!(resize["table"]["resizing"], true, "{resize}");
    assert_eq!(resize["table"]["widths"][3], width + 35);
    assert_eq!(key("escape")["table"]["widths"][3], width);
    key("column-drag-release");
    assert_eq!(key("column-drag-finish")["table"]["widths"][3], width + 35);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn reordering_and_grouping_keep_the_same_files_anchor_and_scroll_position() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    for n in 0..36 {
        fs::write(home.path().join(format!("books/book-{n:05}.txt")), "가".repeat(36 - n)).unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| {
        let state = app.operation(&format!("organize-keys-{op}"));
        state["controls"].clone()
    };
    for op in ["1", "down", "shift-down", "focus-column-sort", "tab", "tab", "down", "right"] {
        key(op);
    }
    for (op, desc, active, anchor) in [
        ("space", false, 34, 35), ("space", true, 3, 2), ("shift-space", false, 34, 35),
    ] {
        let c = key(op);
        assert_eq!(c["sidebar"]["browse"]["sort"], "size");
        assert_eq!(c["sidebar"]["browse"]["desc"], desc);
        assert_eq!(c["selection"], 2);
        assert_eq!(c["active"], active, "{op} {desc}");
        assert_eq!(c["anchor"], anchor);
        assert_eq!(c["shelfStatus"]["offset"], 40.);
        assert_eq!(c["column"]["offset"], 40.);
    }
    for op in ["focus-view-options", "enter", "enter"] { key(op); }
    for _ in 0..5 { key("tab"); }
    assert_eq!(key("tab")["control"], "toggle-column");
    key("space");
    for _ in 0..6 { key("shift-tab"); }
    assert_eq!(key("shift-tab")["control"], "apply-layout");
    key("enter");
    key("escape");
    let edited = key("focus-column-sort");
    assert_eq!(edited["column"]["offset"], 40.);
    assert_eq!(edited["shelfStatus"]["offset"], 40.);
    assert_eq!(edited["active"], 34);
    assert_eq!(edited["anchor"], 35);
    let grouped = key("group-files");
    assert_eq!(grouped["groups"], 3);
    assert_eq!(grouped["selection"], 2);
    assert_eq!(grouped["shelfStatus"]["offset"], 40.);
    key("section-first");
    for (op, offset) in [("down", 80.), ("up", 40.), ("pagedown", 304.), ("home", 0.)] {
        let c = key(op);
        assert_eq!(c["control"], "section-toggle", "{op}");
        assert_eq!(c["selection"], 2);
        assert_eq!(c["active"], grouped["active"]);
        assert_eq!(c["anchor"], grouped["anchor"]);
        assert_eq!(c["shelfStatus"]["offset"], offset);
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn table_header_scrolls_both_axes_without_changing_the_selected_book() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    for n in 1..=36 {
        fs::write(home.path().join(format!("books/산책 {n}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    for op in ["", "root", "organize-keys-1", "organize-keys-down", "organize-keys-focus-column-sort", "organize-keys-tab"] {
        app.operation(op);
    }
    let mut press = |key: &str| {
        let state = app.operation(&format!("organize-keys-{key}"));
        let c = &state["controls"];
        assert_eq!(c["column"]["index"], 5, "{key}");
        assert_eq!(c["active"], 0, "{key}");
        assert_eq!(c["selection"], 1, "{key}");
        assert_eq!(c["sidebar"]["browse"]["sort"], "name", "{key}");
        state
    };
    let first = press("tab");
    let bottom = first["controls"]["bottom"].as_f64().unwrap();
    assert!(bottom > 528.);
    let down = press("down");
    assert_eq!(down["controls"]["shelfStatus"]["offset"], 40.);
    assert_scroll_frames(&down, 0., 40.);
    assert_eq!(press("shift-down")["controls"]["shelfStatus"]["offset"], 40.);
    assert_eq!(press("up")["controls"]["shelfStatus"]["offset"], 0.);
    assert_eq!(press("right")["controls"]["column"]["offset"], 40.);
    assert_eq!(press("pagedown")["controls"]["shelfStatus"]["offset"], 264.);
    assert_eq!(press("pageup")["controls"]["shelfStatus"]["offset"], 0.);
    #[cfg(target_os = "macos")]
    {
        assert_eq!(press("alt-down")["controls"]["shelfStatus"]["offset"], 264.);
        assert_eq!(press("alt-up")["controls"]["shelfStatus"]["offset"], 0.);
    }
    for (end, home) in [("end", "home"), ("ctrl-end", "ctrl-home")] {
        let last = press(end);
        assert_eq!(last["controls"]["shelfStatus"]["offset"], bottom);
        assert_eq!(last["controls"]["bottom"], 0.);
        assert_eq!(last["controls"]["column"]["offset"], 40.);
        assert_eq!(press(home)["controls"]["shelfStatus"]["offset"], 0.);
    }
    assert_eq!(press("left")["controls"]["column"]["offset"], 0.);
    let clear = app.operation("organize-keys-escape");
    assert_eq!(clear["controls"]["selection"], 0);
    assert_eq!(clear["controls"]["column"]["index"], 5);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn table_header_keeps_focus_while_sorting_and_reveals_offscreen_columns() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("focus-view")["control"], "view");
    key("enter");
    assert_eq!(key("focus-column-sort")["column"]["index"], 3);
    assert_eq!(key("tab")["column"]["index"], 4);
    assert_eq!(key("tab")["column"]["index"], 5);
    for (op, desc) in [("enter", false), ("space", true)] {
        let sorted = key(op);
        assert_eq!(sorted["column"]["index"], 5, "{sorted}");
        assert_eq!(sorted["sidebar"]["browse"]["sort"], "size");
        assert_eq!(sorted["sidebar"]["browse"]["desc"], desc);
    }
    let mut offset = 0.;
    for (i, op) in (6..=14).map(|i| (i, "tab")).chain((3..14).rev().map(|i| (i, "shift-tab"))) {
        let step = key(op);
        let column = &step["column"];
        assert_eq!(column["index"], i, "{step}");
        assert_eq!(column["buttonVisible"], true, "{step}");
        let next = column["offset"].as_f64().unwrap();
        if next != offset {
            assert_eq!(column["visible"], true, "{step}");
            assert_eq!(next > offset, op == "tab", "{step}");
        }
        if i == 14 { assert!(next > 0.); }
        offset = next;
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn context_menu_scrolls_to_both_ends_with_large_text() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let folder = home.path().join("books/volumes");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("note.txt"), "책").unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("organize-keys-detail-small");
    app.operation("root");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let menu = key("context-folder");
    let bounds = &menu["context"]["parent"];
    assert!(bounds[1].as_f64().unwrap() >= 7.);
    assert!(bounds[1].as_f64().unwrap() + bounds[3].as_f64().unwrap() <= 583.);
    // The scrolling area spans the inside of the border, including both 4px insets.
    let items = &menu["context"]["items"];
    for (axis, inset) in [1., 1., -2., -2.].into_iter().enumerate() {
        assert!((items[axis].as_f64().unwrap() - bounds[axis].as_f64().unwrap() - inset).abs() <= 1.);
    }
    let extent = menu["context"]["extent"].as_f64().unwrap();
    assert!(extent > 0.);
    let last = key("end");
    assert_eq!(last["inView"], true);
    assert!((last["scroll"].as_f64().unwrap() - extent).abs() <= 1.);
    let first = key("home");
    assert_eq!(first["inView"], true);
    assert!(first["scroll"].as_f64().unwrap().abs() <= 1.);
    let dragged = key("drag-context-scroll");
    assert!((dragged["scroll"].as_f64().unwrap() - extent).abs() <= 1.);
    key("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
fn seed_cleaner_recent(home: &Path, paths: &[std::path::PathBuf]) -> std::path::PathBuf {
    let profile = home.join("app");
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&profile).unwrap();
    #[cfg(not(unix))]
    fs::create_dir(&profile).unwrap();
    let recent: Vec<_> = paths.iter().enumerate().map(|(i, path)| {
        json!({"filePath":path,"updatedAt":1_750_623_145_000u64 - i as u64})
    }).collect();
    let prefs = profile.join("TextCleaner.json");
    fs::write(&prefs, json!({"version":1,"recent":recent}).to_string()).unwrap();
    prefs
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn file_tool_search_icons_focus_their_own_input() {
    for (width, height) in [(1280, 720), (1440, 900)] {
        let root = tempfile::Builder::new().prefix("bookmanager-search-").tempdir().unwrap();
        let home = root.path().canonicalize().unwrap();
        let launch = sample_books_with(&home, |cmd| {
            cmd.env("BM_WIDTH", width.to_string()).env("BM_HEIGHT", height.to_string());
        });
        let books = home.join("books");
        fs::create_dir(books.join("Optimize")).unwrap();
        for i in 1..=5 {
            fs::copy(books.join("walk.epub"), books.join(format!("Optimize/walk-{i}.epub"))).unwrap();
        }
        fs::create_dir(books.join("CBZ")).unwrap();
        let mut writer = zip::ZipWriter::new(File::create(books.join("CBZ/test.cbz")).unwrap());
        writer.start_file("ComicInfo.xml", zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(b"<ComicInfo><Genre>SF</Genre><Tags>TaG</Tags></ComicInfo>").unwrap();
        writer.finish().unwrap();
        let mut app = launch();
        app.operation("");
        app.operation("organize-keys-tool-cards");
        let opened = app.operation("organize-sample-epub-open");
        assert_eq!(opened["work"]["tools"]["compact"]["count"], 5);
        let hit = app.operation("organize-keys-bar-tool-epub-books-find");
        assert_eq!(hit["work"]["tools"]["compact"]["bookQueryFocus"], true);
        app.operation("organize-sample-epub-slider");
        let hit = app.operation("organize-keys-bar-tool-epub-edge-label");
        let fields = &hit["work"]["tools"]["compact"];
        assert_eq!(fields["dimensionFocus"], true, "{fields}");
        assert_eq!(fields["sliderFocus"], false);
        let hit = app.operation("organize-keys-bar-tool-epub-quality-label");
        let fields = &hit["work"]["tools"]["compact"];
        assert_eq!(fields["sliderFocus"], true, "{fields}");
        assert_eq!(fields["dimensionFocus"], false);
        assert_eq!(fields["quality"], opened["work"]["tools"]["compact"]["quality"]);
        app.operation("organize-sample-epub-show");
        app.operation("organize-sample-epub-bottom");
        let hit = app.operation("organize-keys-bar-tool-epub-assets-find");
        let compact = &hit["work"]["tools"]["compact"];
        assert_eq!(compact["assetQueryFocus"], true, "{compact}");
        assert_eq!(compact["bookQueryFocus"], false);
        app.operation("organize-keys-tool-cards");
        let scan = app.operation("organize-sample-cbz-start");
        assert_eq!(scan["work"]["tools"]["tags"]["genres"], 1, "{}", scan["work"]["tools"]["tags"]);
        let hit = app.operation("organize-keys-bar-tool-tag-scope-find");
        assert_eq!(hit["work"]["tools"]["tags"]["scopeFocus"], true);
        let hit = app.operation("organize-keys-bar-tool-tag-query-find");
        let tags = &hit["work"]["tools"]["tags"];
        assert_eq!(tags["queryFocus"], true, "{tags}");
        assert_eq!(tags["scopeFocus"], false);
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cleaner_samples_tab_and_select_without_editing_and_search_labels_focus_their_fields() {
    for (width, height) in [(1280, 720), (1440, 900)] {
        let home = tempfile::tempdir().unwrap();
        let launch = sample_books_with(home.path(), |cmd| {
            cmd.env("BM_WIDTH", width.to_string()).env("BM_HEIGHT", height.to_string());
        });
        let file = home.path().join("books/Manuscript.txt");
        let original = "제1화\n\n  오늘은  좋은  날이다.\n‘다시  보기’\n".repeat(80);
        fs::write(&file, &original).unwrap();
        let mut app = launch();
        app.operation("");
        app.operation("organize-keys-tool-cards");
        let cleaner = |v: Value| v["work"]["tools"]["cleaner"].clone();
        let opened = cleaner(app.operation("organize-sample-txt-open"));
        let sample = &opened["sample"];
        assert!(sample.is_object(), "{opened}");
        assert_ne!(sample["text"][0], sample["text"][1]);
        let mut key = |key: &str| cleaner(app.operation(&format!("organize-keys-{key}")));
        assert_eq!(key("bar-tool-txt-before")["sample"]["focus"], 0);
        assert_eq!(key("shift-right")["sample"]["selection"][0], json!([0, 1]));
        assert_eq!(key("delete")["sample"]["text"], sample["text"]);
        let second = key("tab");
        assert_eq!(second["sample"]["focus"], 1);
        assert_eq!(second["sample"]["visible"], json!([true, true]));
        assert_eq!(key("ctrl-a")["sample"]["selection"][1][1], sample["text"][1].as_str().unwrap().encode_utf16().count());
        assert_eq!(key("backspace")["sample"]["text"], sample["text"]);
        assert!(key("tab")["sample"]["focus"].is_null());
        assert_eq!(key("shift-tab")["sample"]["focus"], 1);
        assert_eq!(key("shift-tab")["sample"]["focus"], 0);
        assert_eq!(key("bar-tool-txt-after")["sample"]["focus"], 1);
        let next = cleaner(app.operation("organize-sample-txt-next-change"));
        assert_eq!(next["at"], 1);
        assert!(next["sample"]["focus"].is_null());
        let find = cleaner(app.operation("organize-sample-txt-find"));
        assert_eq!(find["searchFocus"], json!([1, 0]));
        for (label, expected) in [("fill", 1), ("term", 0)] {
            let changed = cleaner(app.operation(&format!("organize-keys-bar-tool-txt-{label}")));
            assert_eq!(changed["searchFocus"], json!([1, expected]));
            assert_eq!(changed["manual"], false);
        }
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cleaner_failed_recent_open_keeps_the_entry_and_tab_reaches_remove() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let missing = home.path().join("이동된 원고.txt");
    let prefs = seed_cleaner_recent(home.path(), std::slice::from_ref(&missing));
    let stored = fs::read(&prefs).unwrap();
    let mut app = launch();
    app.operation("");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    key("tool-cards");
    key("bar-tool-txt");
    for _ in 0..3 { key("tab"); }
    assert_eq!(key("tab")["controls"]["control"], "txt-recent");
    let failed = key("enter");
    let cleaner = &failed["work"]["tools"]["cleaner"];
    assert_eq!(cleaner["open"], false);
    assert_eq!(cleaner["loadError"], true);
    assert_eq!(cleaner["recent"], 1);
    assert!(failed["controls"]["control"].is_null());
    assert_eq!(key("tab")["controls"]["control"], "txt-forget");
    assert_eq!(key("shift-tab")["controls"]["control"], "txt-recent");
    assert_eq!(fs::read(&prefs).unwrap(), stored);
    assert!(!missing.exists());
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn cleaner_removing_recent_files_keeps_the_sources_and_tabs_between_the_neighbors() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let paths = ["첫째", "둘째", "셋째"].map(|name| home.path().join(format!("{name}.txt")));
    for path in &paths { fs::write(path, "원본").unwrap(); }
    let prefs = seed_cleaner_recent(home.path(), &paths);
    let mut app = launch();
    app.operation("");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    key("tool-cards");
    key("bar-tool-txt");
    for _ in 0..6 { key("tab"); }
    let middle = key("tab");
    assert_eq!(middle["controls"]["control"], "txt-forget");
    assert_eq!(middle["controls"]["row"], 1);
    let removed = key("enter");
    assert!(removed["controls"]["control"].is_null());
    assert_eq!(key("enter")["work"]["tools"]["cleaner"]["recent"], 2);
    let next = key("tab");
    assert_eq!(next["controls"]["control"], "txt-recent");
    assert_eq!(next["controls"]["row"], 1);
    let previous = key("shift-tab");
    assert_eq!(previous["controls"]["control"], "txt-forget");
    assert_eq!(previous["controls"]["row"], 0);
    key("enter");
    assert_eq!(key("shift-tab")["controls"]["control"], "txt-open");
    assert_eq!(key("tab")["controls"]["control"], "txt-recent");
    assert_eq!(key("tab")["controls"]["control"], "txt-forget");
    assert_eq!(key("enter")["work"]["tools"]["cleaner"]["recent"], 0);
    assert_eq!(key("tab")["controls"]["control"], "build-version");
    let stored: Value = serde_json::from_slice(&fs::read(prefs).unwrap()).unwrap();
    assert_eq!(stored["recent"], json!([]));
    for path in paths { assert_eq!(fs::read_to_string(path).unwrap(), "원본"); }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_image_attributes_stage_changes_until_apply_and_undo_one_step() {
    let root = tempfile::Builder::new().prefix("bookmanager-figure-").tempdir().unwrap();
    let home = root.path().canonicalize().unwrap();
    let launch = sample_books_with(&home, |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    fs::copy("assets/app.png", home.join("books/sample.png")).unwrap();
    fs::write(home.join("books/First 3.txt"), "sample").unwrap();
    let mut app = launch();
    app.operation("");
    for op in ["keys-tool-cards", "keys-bar-tool-writer", "keys-focus-writer-new", "keys-enter", "keys-bar-tool-rack-body",
        "keys-한", "sample-writer-assets", "sample-writer-pic-first", "sample-writer-pic-select"] {
        app.operation(&format!("organize-{op}"));
    }
    let mut key = |op: &str| {
        let prefix = if matches!(op, "p" | "%") { "organize-tool-writer-key" } else { "organize-keys" };
        app.operation(&format!("{prefix}-{op}"))["work"]["tools"]["writer"].clone()
    };
    let opened = key("bar-tool-rack-image-alt");
    let original = &opened["picture"];
    assert_eq!(opened["dialog"], "ImageAlt");
    assert_eq!(original["alt"], false);
    assert_eq!(opened["imageDraft"]["altFocus"], true);
    key("한");
    assert_eq!(key("enter")["imageDraft"]["altChars"], 2);
    assert_eq!(key("tab")["imageDraft"]["checkFocus"], true);
    let decorative = key("space");
    assert_eq!(decorative["imageDraft"]["decorative"], true);
    assert_eq!(decorative["picture"], *original);
    for _ in 0..3 { key("tab"); }
    assert_eq!(key("tab")["imageDraft"]["checkFocus"], true);
    assert_eq!(key("escape")["picture"], *original);
    assert_eq!(key("bar-tool-rack-image-alt")["imageDraft"]["altChars"], 0);
    key("글");
    key("tab");
    key("space");
    let applied = key("bar-tool-rack-image-apply");
    assert_eq!(applied["picture"]["alt"], true);
    assert_eq!(applied["picture"]["decorative"], true);
    let reopened = key("bar-tool-rack-image-alt");
    assert_eq!(reopened["imageDraft"]["checkFocus"], true);
    assert_eq!(reopened["imageDraft"]["altChars"], 1);
    key("bar-tool-rack-image-cancel");
    assert_eq!(key("ctrl-z")["picture"], *original);
    let size = key("bar-tool-rack-image-size");
    assert_eq!(size["dialog"], "ImageSize");
    assert_eq!(size["imageDraft"]["widthFocus"], true);
    key("end");
    assert!(key("0")["imageDraft"]["width"].is_null());
    let invalid = key("enter");
    assert_eq!(invalid["imageDraft"]["widthFocus"], true);
    assert_eq!(invalid["picture"], *original);
    key("backspace");
    assert_eq!(key("shift-tab")["imageDraft"]["sliderFocus"], true);
    assert_eq!(key("home")["imageDraft"]["width"], 1.0);
    assert_eq!(key("right")["imageDraft"]["width"], 2.0);
    assert_eq!(key("end")["imageDraft"]["width"], 100.0);
    assert_eq!(key("tab")["imageDraft"]["widthFocus"], true);
    key("tab");
    assert_eq!(key("p")["imageDraft"]["pixels"], true);
    key("down");
    key("home");
    assert_eq!(key("escape")["imageDraft"]["pixels"], true);
    assert_eq!(key("%")["imageDraft"]["pixels"], false);
    key("down");
    key("end");
    let pixels = key("enter");
    assert_eq!(pixels["imageDraft"]["pixels"], true);
    assert_eq!(pixels["picture"], *original);
    assert_eq!(key("shift-tab")["imageDraft"]["widthFocus"], true);
    let changed = key("down");
    let displayed = changed["imageDraft"]["width"].as_f64().unwrap();
    assert!(displayed > 100.);
    let saved = key("enter");
    assert_eq!(saved["picture"]["unit"], "px");
    assert_eq!(saved["picture"]["width"].as_f64(), Some(displayed));
    assert_eq!(key("ctrl-z")["picture"], *original);
    assert_eq!(key("bar-tool-rack-image-properties")["workspace"]["right"], "Properties");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_book_and_style_labels_focus_fields_without_editing_or_opening_pickers() {
    for (width, height) in [(1280, 720), (1440, 900)] {
        let home = tempfile::tempdir().unwrap();
        let launch = sample_books_with(home.path(), |cmd| {
            cmd.env("BM_WIDTH", width.to_string()).env("BM_HEIGHT", height.to_string());
        });
        let mut app = launch();
        app.operation("");
        let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
        for op in ["tool-cards", "bar-tool-writer", "focus-writer-new", "enter", "bar-tool-rack-book"] { key(op); }
        let focus = |s: Value| s["work"]["tools"]["writer"]["inspectorFocus"].clone();
        assert_eq!(focus(key("bar-tool-rack-book-author-label")), 1);
        assert_eq!(focus(key("bar-tool-rack-book-title-label")), 0);
        assert_eq!(focus(key("tab")), 1);
        let date = key("bar-tool-rack-book-date-label");
        assert_eq!(date["work"]["menu"], "None");
        assert_eq!(focus(date), 4);
        for index in [4, 4, 5, 6] { assert_eq!(focus(key("tab")), index); }
        assert_eq!(focus(key("bar-tool-rack-book-description-label")), 5);
        for index in [6, 7] { assert_eq!(focus(key("tab")), index); }
        let cover = key("tab");
        assert_eq!(cover["controls"]["control"], "book-cover-mode");
        assert_eq!(focus(key("tab")), 8);
        let cover = key("bar-tool-rack-book-cover-label");
        assert_eq!(cover["controls"]["control"], "book-cover-mode");
        assert_eq!(cover["work"]["menu"], "None");
        let styles = key("bar-tool-rack-styles");
        let prior_scroll = cover["work"]["tools"]["writer"]["rightScroll"][0].as_f64().unwrap();
        let offsets = &styles["work"]["tools"]["writer"]["rightScroll"];
        assert!((offsets[0].as_f64().unwrap() - prior_scroll.min(offsets[1].as_f64().unwrap())).abs() < 1.);
        for _ in 0..6 {
            if key("tab")["controls"]["control"] == "book-preset" { break; }
        }
        let font = key("bar-tool-rack-book-font-label");
        assert_eq!(font["controls"]["control"], "book-font");
        assert_eq!(font["work"]["menu"], "None");
        let size = key("bar-tool-rack-book-size-label");
        assert_eq!(size["controls"]["control"], "book-range");
        assert_eq!(size["controls"]["row"], 0);
        assert_eq!(size["work"]["tools"]["writer"]["book"], font["work"]["tools"]["writer"]["book"]);
        key("bar-tool-rack-body");
        key("ctrl-f");
        for (target, index) in [("replace", 4), ("find", 0), ("scope", 7)] {
            let state = key(&format!("bar-tool-rack-{target}-label"));
            assert_eq!(state["work"]["tools"]["writer"]["searchPanel"][0], index);
            assert_eq!(state["work"]["menu"], "None");
        }
        assert_eq!(key("tab")["work"]["tools"]["writer"]["searchPanel"][0], 8);
        key("escape");
        let table = key("bar-tool-rack-table");
        let size = &table["work"]["tools"]["writer"]["tableSize"];
        for (op, index) in [("bar-tool-rack-table-columns-label", 1), ("bar-tool-rack-table-rows-label", 0), ("tab", 1)] {
            let current = key(op);
            let writer = &current["work"]["tools"]["writer"];
            assert_eq!(writer["tableFocus"], index, "{width} {op} {}", writer["dialog"]);
            assert_eq!(&writer["tableSize"], size);
        }
        key("escape");
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_symbol_categories_scroll_on_navigation_and_commit_only_with_enter() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |command| {
        command.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    app.operation("");
    let mut key = |action: &str| app.operation(&format!("organize-keys-{action}"));
    for op in ["tool-cards", "bar-tool-writer", "bar-leave", "bar-tool-rack-guide", "bar-leave",
        "bar-tool-rack-symbols", "bar-leave", "tab"] {
        key(op);
    }
    let picker = |s: &Value| s["work"]["tools"]["cleaner"]["picker"].clone();
    let opened = picker(&key("enter"));
    assert_eq!(opened["dropdown"], 0);
    assert_eq!(picker(&key("down"))["dropdown"], 1);
    let end = key("end");
    let selected = picker(&end);
    assert_eq!(selected["dropdown"], 39);
    assert_eq!(selected["group"], opened["group"]);
    let y = selected["box"][4].as_f64().unwrap();
    assert!(y > 500.);
    assert_scroll_frames(&end, 0., y);
    let home_key = key("home");
    assert_eq!(picker(&home_key)["dropdown"], 0);
    // Home aligns the first option itself, leaving the five-pixel menu inset above it.
    assert_eq!(picker(&home_key)["box"][4], 5.);
    assert_scroll_frames(&home_key, y, 5.);
    key("end");
    let cancelled = picker(&key("tab"));
    assert!(cancelled["dropdown"].is_null());
    assert_eq!(cancelled["grid"], true);
    assert_eq!(cancelled["group"], opened["group"]);
    key("shift-tab");
    assert_eq!(picker(&key("enter"))["dropdown"], 0);
    key("down");
    assert_eq!(picker(&key("enter"))["group"], "recent");
    key("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_format_menus_open_on_down_and_restore_the_trigger_and_tab_order() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |command| {
        command.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    for op in ["", "organize-keys-tool-cards", "organize-keys-bar-tool-writer", "organize-keys-bar-leave",
        "organize-keys-bar-tool-rack-guide", "appearance-english", "organize-keys-bar-leave", "organize-tool-writer-key-alt-f10"] {
        app.operation(op);
    }
    let mut key = |action: &str| app.operation(&format!("organize-keys-{action}"));
    let focus = |state: &Value, name: &str, index: usize| {
        let controls = &state["controls"];
        assert_eq!(controls["control"], name);
        assert_eq!(controls["controlId"], index);
    };
    focus(&key("down"), "writer-menu", 0);
    let hover = key("bar-format-second-over");
    focus(&hover, "writer-menu", 0);
    assert_eq!(hover["work"]["tools"]["writer"]["formatHover"], 1.);
    assert_eq!(key("bar-leave")["work"]["tools"]["writer"]["formatHover"], 0.);
    focus(&key("up"), "writer-manage-format", 10);
    focus(&key("pageup"), "writer-manage-format", 10);
    focus(&key("tab"), "write-command", 21);
    focus(&key("down"), "writer-menu", 0);
    focus(&key("end"), "writer-menu", 11);
    focus(&key("shift-tab"), "write-command", 20);
    for _ in 0..4 { key("tab"); }
    let bold = key("down");
    assert_eq!(bold["work"]["tools"]["writer"]["toolbar"][0], 4);
    let offset = bold["work"]["tools"]["writer"]["rack"][1].as_f64().unwrap();
    assert!((offset - 40.).abs() <= 1.);
    assert_scroll_frames(&bold, 0., offset);
    key("up");
    for _ in 4..12 { key("tab"); }
    focus(&key("down"), "writer-menu", 0);
    focus(&key("end"), "writer-menu", 6);
    focus(&key("escape"), "write-command", 23);
    assert_eq!(key("escape")["work"]["tools"]["writer"]["toolbar"][1], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_toolbar_reveals_the_focused_control_at_the_nearest_visible_edge() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |command| {
        command.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    for op in ["", "organize-keys-tool-cards", "organize-keys-bar-tool-writer", "organize-keys-bar-leave",
        "organize-keys-bar-tool-rack-guide", "appearance-english",
        "organize-keys-bar-leave", "organize-keys-scroll-full", "organize-tool-writer-key-alt-f10"] {
        app.operation(op);
    }
    let check = |state: &Value, control: usize, expected: f64| {
        let editor = &state["work"]["tools"]["writer"];
        assert_eq!(editor["toolbar"][0], control);
        let rack = &editor["rack"];
        let top = rack[1].as_f64().unwrap();
        assert!((top - expected).abs() <= 1., "{control}: {rack}");
        top
    };
    let last = app.operation("organize-keys-end");
    let bottom = check(&last, 42, 45.);
    assert_scroll_frames(&last, 0., bottom);
    let first = app.operation("organize-keys-home");
    let top = check(&first, 0, 9.);
    assert_scroll_frames(&first, bottom, top);
    check(&app.operation("organize-keys-tab"), 1, top);
    let font = check(&app.operation("organize-keys-tab"), 2, 6.);
    // Select fields let the rack scroll without moving focus to another command.
    let scrolled = app.operation("organize-keys-end");
    check(&scrolled, 2, bottom);
    assert_scroll_frames(&scrolled, font, bottom);
    check(&app.operation("organize-keys-pageup"), 2, 0.);
    check(&app.operation("organize-keys-pagedown"), 2, bottom);
    check(&app.operation("organize-keys-home"), 2, 0.);
    check(&app.operation("organize-keys-end"), 2, bottom);
    check(&app.operation("organize-keys-tab"), 3, font);
    check(&app.operation("organize-keys-tab"), 4, font);
    let partial = app.operation("organize-keys-end");
    let edge = check(&partial, 42, 34.);
    assert_scroll_frames(&partial, font, edge);
    app.operation("organize-keys-scroll-reduced");
    let wrap = app.operation("organize-tool-writer-key-right");
    check(&wrap, 0, top);
    assert!(wrap["work"]["scrollFrames"].as_array().unwrap().is_empty());
    assert_eq!(app.operation("organize-keys-escape")["work"]["tools"]["writer"]["toolbar"][1], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_replacement_mode_keeps_focus_and_previews_the_original_until_valid() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |command| {
        command.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    for op in ["", "organize-keys-tool-cards", "organize-keys-bar-tool-writer", "organize-keys-focus-writer-new",
        "organize-keys-enter", "organize-keys-bar-tool-rack-body", "organize-keys-한", "organize-keys-shift-left",
        "organize-tool-writer-key-ctrl-alt-shift-r"] {
        app.operation(op);
    }
    let voice = |state: &Value| state["work"]["tools"]["writer"]["voice"].clone();
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    let hover = voice(&key("bar-tool-voice-replace-over"));
    assert_eq!(hover["replaceHover"], 1.);
    assert_eq!(hover["mode"], "auto");
    assert_eq!(voice(&key("bar-leave"))["replaceHover"], 0.);
    assert_eq!(key("shift-tab")["controls"]["controlId"], 3);
    assert_eq!(key("shift-tab")["controls"]["controlId"], 2);
    let empty = key("enter");
    let draft = voice(&empty);
    assert_eq!(draft["mode"], "replace");
    assert_eq!(draft["warning"], true);
    assert_eq!(draft["original"], "한");
    assert_eq!(draft["spoken"], draft["original"]);
    assert_eq!(empty["controls"]["controlId"], 2);
    assert_eq!(key("tab")["controls"]["controlId"], 3);
    assert_eq!(voice(&key("tab"))["input"], "replacement");
    let typed = voice(&key("글"));
    assert_eq!(typed["spoken"], "글");
    assert_eq!(typed["original"], "한");
    assert_eq!(typed["warning"], false);
    assert_eq!(voice(&key("tab"))["input"], "original");
    assert_eq!(voice(&key("tab"))["input"], "spoken");
    for input in ["original", "replacement", "spoken"] {
        let state = voice(&key(&format!("bar-tool-rack-voice-{input}-label")));
        assert_eq!(state["input"], input, "{state}");
        assert_eq!(state["spoken"], "글");
    }
    key("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_dictionary_reveals_each_new_word_and_tabs_from_the_row_that_was_removed() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |command| {
        command.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    for op in ["", "organize-keys-tool-cards", "organize-keys-bar-tool-writer", "organize-keys-focus-writer-new",
        "organize-keys-enter", "organize-keys-bar-tool-rack-body", "organize-keys-한", "appearance-english",
        "organize-tool-writer-key-ctrl-alt-shift-r", "organize-keys-bar-leave", "organize-keys-tab"] {
        app.operation(op);
    }
    let voice = |state: &Value| state["work"]["tools"]["writer"]["voice"].clone();
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "voice-listen");
    let add = app.operation("organize-keys-tab");
    assert_eq!(add["controls"]["control"], "voice-add");
    let y = voice(&add)["windowScroll"].as_f64().unwrap();
    assert!(y > 180.);
    assert_scroll_frames(&add, 0., y);
    for i in 0..7 {
        let word = voice(&app.operation(if i == 0 { "organize-enter" } else { "organize-keys-bar-tool-voice-add" }));
        assert_eq!(word["field"], i * 2);
        assert_eq!(word["lastVisible"], true, "{word}");
        assert!((word["listScroll"].as_f64().unwrap() - word["listLimit"].as_f64().unwrap()).abs() <= 1., "{word}");
        if i >= 2 {
            let margin = word["windowLimit"].as_f64().unwrap() - word["windowScroll"].as_f64().unwrap();
            assert!((margin - 22.).abs() <= 2., "{word}");
        }
    }
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"));
    assert_eq!(key("shift-tab")["controls"]["control"], "voice-remove");
    assert!(voice(&key("enter"))["field"].is_null());
    assert_eq!(voice(&key("tab"))["field"], 10);
    assert_eq!(key("shift-tab")["controls"]["control"], "voice-remove");
    assert_eq!(voice(&key("enter"))["rows"], 5);
    assert_eq!(key("shift-tab")["controls"]["control"], "voice-remove");
    assert_eq!(voice(&key("shift-tab"))["field"], 7);
    for _ in 0..4 { key("tab"); }
    assert_eq!(voice(&key("enter"))["rows"], 4);
    assert_eq!(key("tab")["controls"]["control"], "voice-cancel");
    assert_eq!(key("tab")["controls"]["control"], "close");
    key("shift-tab");
    for remaining in (0..4).rev() {
        assert_eq!(key("shift-tab")["controls"]["control"], "voice-remove");
        assert_eq!(voice(&key("enter"))["rows"], remaining);
        let expected = if remaining == 0 { "voice-view" } else { "voice-cancel" };
        assert_eq!(key("tab")["controls"]["control"], expected);
    }
    assert_eq!(key("shift-tab")["controls"]["control"], "voice-add");
    key("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn writer_card_and_all_menu_resume_the_same_draft() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("organize-keys-tool-cards");
    let opened = app.operation("organize-keys-bar-tool-writer");
    assert_eq!(opened["work"]["tools"]["tool"], "Writer");
    app.operation("organize-keys-focus-writer-new");
    let blank = app.operation("organize-keys-enter");
    assert_eq!(blank["work"]["tools"]["writer"]["origin"], true);
    app.operation("organize-keys-bar-tool-rack-body");
    app.operation("organize-keys-한");
    app.operation("organize-keys-글");
    let typed = app.operation("organize-keys-left");
    let before = &typed["work"]["tools"]["writer"];
    assert_eq!(before["dirty"], true);
    assert_eq!(before["chars"], 2);
    assert_eq!(before["head"], "한".len());
    assert_eq!(app.operation("organize-work-org")["work"]["tab"], "organizer");
    let listed = app.operation("organize-work-menu");
    let commands = listed["work"]["commands"].as_array().unwrap();
    let matches = commands.iter().enumerate().filter(|(_, cmd)| cmd[1] == "EPUB 제작").collect::<Vec<_>>();
    assert_eq!(matches.len(), 1);
    let (index, command) = matches[0];
    assert_eq!(command[0], "파일 도구");
    for _ in 0..index { app.operation("organize-keys-down"); }
    let resumed = app.operation("organize-keys-enter");
    assert_eq!(resumed["work"]["tab"], "tools");
    assert_eq!(resumed["work"]["tools"]["tool"], "Writer");
    let after = &resumed["work"]["tools"]["writer"];
    for field in ["open", "dirty", "index", "chars", "head", "rev"] {
        assert_eq!(after[field], before[field], "{field}");
    }
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    key("bar-tool-tab");
    let home = key("bar-leave");
    assert_eq!(home["work"]["tools"]["tool"], "Home");
    assert_eq!(home["controls"]["control"], "tool-entry");
    assert_eq!(home["controls"]["row"], 1);
    assert_eq!(key("enter")["work"]["tools"]["writer"]["recent"], 1);
    for name in ["welcome-back", "welcome-open", "writer-continue"] {
        assert_eq!(key("tab")["controls"]["control"], name);
    }
    let restored = key("enter");
    assert_eq!(restored["work"]["tools"]["writer"]["origin"], true);
    assert_eq!(key("tab")["controls"]["control"], "write-home");
    assert_eq!(key("shift-tab")["controls"]["control"], "toolbar");
    assert_eq!(key("tab")["controls"]["control"], "write-home");
    for field in ["open", "index", "chars", "rev"] {
        assert_eq!(restored["work"]["tools"]["writer"][field], before[field], "{field}");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn tool_selects_keep_the_trigger_and_distinguish_typing_from_highlighting() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english-default");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    let focus = |state: &Value, name: &str, index: usize| {
        assert_eq!(state["controls"]["control"], name);
        assert_eq!(state["controls"]["controlId"], index);
    };
    key("tool-cards");
    key("bar-tool-names");
    focus(&key("tab"), "tool-choice", 0);
    focus(&key("up"), "tool-select", 0);
    focus(&key("pagedown"), "tool-select", 2);
    focus(&key("down"), "tool-select", 2);
    focus(&key("left"), "tool-select", 2);
    assert_eq!(key("escape")["work"]["tools"]["optimizer"]["scope"], "All");
    assert_eq!(key("c")["work"]["tools"]["optimizer"]["scope"], "Custom");
    focus(&key("f4"), "tool-select", 2);
    focus(&key("home"), "tool-select", 0);
    assert_eq!(key("enter")["work"]["tools"]["optimizer"]["scope"], "All");
    key("tool-cards");
    key("bar-tool-cover");
    key("bar-tool-cover-label");
    focus(&key("bar-tool-cover-scope"), "tool-select", 0);
    focus(&key("bar-tool-cover-scope"), "tool-choice", 6);
    focus(&key("tab"), "tool-choice", 7);
    focus(&key("shift-tab"), "tool-choice", 6);
    let individual = key("s");
    assert_eq!(individual["work"]["tools"]["art"]["group"], false);
    focus(&individual, "tool-choice", 6);
    focus(&key("f4"), "tool-select", 1);
    focus(&key("up"), "tool-select", 0);
    let group = key("enter");
    assert_eq!(group["work"]["tools"]["art"]["group"], true);
    focus(&group, "tool-choice", 6);
    focus(&key("tab"), "tool-choice", 7);
    focus(&key("down"), "tool-select", 0);
    focus(&key("shift-tab"), "tool-choice", 6);
    key("tool-cards");
    key("bar-tool-writer");
    key("bar-leave");
    key("bar-tool-rack-guide");
    key("bar-leave");
    focus(&key("bar-tool-rack-zoom"), "tool-select", 3);
    key("escape");
    assert_eq!(key("1")["work"]["tools"]["writer"]["zoom"], 110.);
    assert_eq!(key("2")["work"]["tools"]["writer"]["zoom"], 125.);
    focus(&key("up"), "tool-select", 5);
    focus(&key("1"), "tool-select", 3);
    let highlighted = key("7");
    focus(&highlighted, "tool-select", 7);
    assert_eq!(highlighted["work"]["tools"]["writer"]["zoom"], 125.);
    assert_eq!(key("enter")["work"]["tools"]["writer"]["zoom"], 175.);
    assert_eq!(key("tab")["controls"]["control"], "write-focus");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert_eq!(key("bar-tool-cover")["work"]["tools"]["tool"], "Cover");
    let scope = key("bar-tool-cover-label");
    assert_eq!(scope["controls"]["control"], "tool-choice");
    assert_eq!(scope["controls"]["row"], 6);
    assert_eq!(key("tab")["controls"]["row"], 7);
    assert_eq!(key("shift-tab")["controls"]["row"], 6);
    assert_eq!(key("bar-tool-cover-scope")["work"]["menu"], "ToolChoice(Cover(0))");
    key("escape");
    let returned = key("tool-cards");
    assert_eq!(returned["controls"]["control"], "tool-entry");
    assert_eq!(returned["controls"]["row"], 14);
    for (tool, controls) in [
        ("txt", &["welcome-open", "txt-open"][..]),
        ("writer", &["welcome-open", "writer-new", "writer-new", "writer-new", "writer-epub-home", "writer-open"][..]),
    ] {
        key(&format!("bar-tool-{tool}"));
        assert_eq!(key("tab")["controls"]["control"], "welcome-back");
        for name in controls {
            assert_eq!(key("tab")["controls"]["control"], *name);
        }
        for name in controls.iter().rev().skip(1) {
            assert_eq!(key("shift-tab")["controls"]["control"], *name);
        }
        assert_eq!(key("shift-tab")["controls"]["control"], "welcome-back");
        assert_eq!(key("enter")["controls"]["control"], "tool-entry");
    }
    assert_eq!(key("focus-tool-settings")["controls"]["control"],"tool-settings");
    let settings=key("enter");
    assert_eq!(settings["work"]["prefs"]["open"],true);
    assert_eq!(settings["work"]["prefs"]["page"],1);
    key("escape");
    key("tool-cards");
    let card=|v:&Value,index:usize|{
        let c=&v["controls"];
        assert_eq!(c["control"],"tool-entry","{c}");
        assert_eq!(c["row"],index);
        assert_eq!(c["sidebar"]["cardInView"],true,"{c}");
    };
    key("focus-tool-settings");
    card(&key("tab"),0);
    let over = key("bar-tool-org-over");
    assert_eq!(over["controls"]["sidebar"]["cardFocus"], 0);
    assert_eq!(over["controls"]["sidebar"]["cardHover"], 12);
    let moved = key("tab");
    assert_eq!(moved["controls"]["sidebar"]["cardFocus"], 1);
    assert_eq!(moved["controls"]["sidebar"]["cardHover"], 12);
    card(&key("shift-tab"), 0);
    assert_eq!(key("bar-leave")["controls"]["sidebar"]["cardFocus"], 0);
    for arrow in ["right", "left", "down", "up", "escape"] {
        card(&key(arrow),0);
    }
    for (position, (id,tab,tool)) in [
        (0,"tools","Cleaner"),(1,"tools","Writer"),(2,"tools","Names"),
        (12,"organizer","Home"),(13,"renamer","Home"),(14,"tools","Cover"),(15,"tools","Epub"),
        (24,"metadata","Home"),(25,"tools","RemoveTags"),(26,"tools","AddTags"),
    ].into_iter().enumerate() {
        let state=key(if id%2==0 {"enter"} else {"space"});
        assert_eq!(state["work"]["tab"],tab);
        assert_eq!(state["work"]["tools"]["tool"],tool);
        assert_eq!(state["controls"]["sidebar"]["cards"],0);
        if let Some(index) = ["folder", "organizer", "renamer", "metadata"].iter().position(|&name| name == tab) {
            assert!(state["controls"]["control"].is_null());
            let next = key("tab");
            assert_eq!(next["controls"]["control"], "tabs");
            assert_eq!(next["controls"]["row"], index + 1);
            assert_eq!(key("shift-tab")["controls"]["row"], index);
        } else if let Some(first) = match tool {
            "Names" | "Cover" => Some("tool-choice"),
            "Epub" => Some("compact-add"),
            "RemoveTags" | "AddTags" => Some("tag-scope-fold"),
            _ => None,
        } {
            assert_eq!(key("tab")["controls"]["control"], first, "{tool}");
            assert_eq!(key("shift-tab")["controls"]["control"], "work-add-file", "{tool}");
        }
        if tab != "tools" {
            assert_eq!(key("bar-tool-tab")["controls"]["row"], 4);
            key("focus-tool-settings");
            for _ in 0..position { key("tab"); }
            card(&key("tab"), id);
        } else {
            let back = match tool {
                "Writer" => "bar-tool-tab",
                "Cleaner" => "bar-tool-home",
                _ => "bar-tool-list",
            };
            card(&key(back), id);
        }
        if id != 26 { key("tab"); }
    }
    assert_eq!(key("tab")["controls"]["control"], "build-version");
    card(&key("shift-tab"),26);
    key("focus-tool-settings");
    for _ in 0..4 { key("tab"); }
    assert_eq!(key("bar-tool-org")["work"]["tab"], "organizer");
    assert_eq!(key("shift-tab")["controls"]["row"], 0);
    assert_eq!(key("bar-tool-tab")["controls"]["row"], 4);
    assert_eq!(key("tab")["controls"]["row"], 5);
    key("bar-tool-caption");
    assert_eq!(key("tab")["controls"]["control"], "tool-settings");
    key("stacked-tools");
    key("focus-tool-settings");
    card(&key("tab"),0);
    let scrolled=key("end");
    assert_eq!(scrolled["controls"]["row"],0);
    assert!(scrolled["controls"]["sidebar"]["cardScroll"].as_f64().unwrap()>0.);
    assert_eq!(key("escape")["controls"]["row"],0);
    card(&key("tab"),1);
    card(&key("shift-tab"),0);
    assert_eq!(key("home")["controls"]["sidebar"]["cardScroll"].as_f64(),Some(0.));
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn tool_catalog_layout_follows_the_viewport_even_at_large_type() {
    for width in ["1280", "760"] {
        let home = tempfile::tempdir().unwrap();
        let launch = sample_books_with(home.path(), |cmd| {
            cmd.env("BM_WIDTH", width).env("BM_HEIGHT", "720");
        });
        let mut app = launch();
        app.operation("");
        app.operation("appearance-english");
        let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
        assert_eq!(key("tool-cards")["sidebar"]["cards"], 10);
        key("focus-tool-settings");
        let first = key("tab");
        let bounds = &first["sidebar"]["cardBounds"];
        let card_width = bounds[2].as_f64().unwrap();
        if width == "1280" {
            assert!((333.0..=346.0).contains(&card_width), "{bounds}");
            let down = key("down");
            assert_eq!(down["row"], 0);
            assert_eq!(down["sidebar"]["cardScroll"].as_f64(), Some(40.));
            assert_eq!(key("right")["row"], 0);
            key("home");
            for _ in 0..3 { key("tab"); }
            let middle = key("home");
            for _ in 0..4 { key("tab"); }
            let last = key("home");
            assert_eq!(middle["row"], 12);
            assert_eq!(last["row"], 24);
            for item in [&middle, &last] {
                let top = item["sidebar"]["cardBounds"][1].as_f64().unwrap();
                assert!((top - bounds[1].as_f64().unwrap()).abs() < 3., "{item}");
            }
            key("focus-tool-settings");
            for id in [0, 1, 2, 12, 13] { assert_eq!(key("tab")["row"], id); }
            let before = key("tab");
            let after = key("tab");
            assert_eq!(before["row"], 14);
            assert_eq!(after["row"], 15);
            assert_eq!(after["sidebar"]["cardInView"], true);
            let delta = after["sidebar"]["cardScroll"].as_f64().unwrap() - before["sidebar"]["cardScroll"].as_f64().unwrap();
            assert!(delta <= after["sidebar"]["cardBounds"][3].as_f64().unwrap() + 2., "{after}");
            key("enter");
            let restored = key("bar-tool-list");
            assert_eq!(restored["row"], 15);
            assert!((400.0..=426.0).contains(&restored["sidebar"]["cardScroll"].as_f64().unwrap()), "{restored}");
            let metadata = key("tab");
            assert_eq!(metadata["row"], 24);
            assert!(metadata["sidebar"]["cardScroll"].as_f64().unwrap() < 22.0);
            let previous = key("shift-tab");
            assert_eq!(previous["row"], 15);
            assert!((370.0..=396.0).contains(&previous["sidebar"]["cardScroll"].as_f64().unwrap()));
        } else {
            assert!(card_width > 640., "{bounds}");
        }
        key("focus-tool-settings");
        key("tab");
        for op in ["end", "up", "pageup", "pagedown", "left", "escape"] {
            assert_eq!(key(op)["row"], 0);
        }
        let second = key("tab");
        assert_eq!(second["row"], 1);
        assert_eq!(second["sidebar"]["cardInView"], true);
        let first = key("shift-tab");
        assert_eq!(first["row"], 0);
        if width == "1280" { assert_eq!(first["sidebar"]["cardScroll"].as_f64(), Some(0.)); }
        let home = key("home");
        assert_eq!(home["row"], 0);
        assert_eq!(home["sidebar"]["cardScroll"].as_f64(), Some(0.));
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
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
    assert_eq!(key("disk-hold")["sidebar"]["disk"]["scanning"], true);
    key("focus-toggle-side");
    assert_eq!(key("shift-tab")["control"], "directory-stop");
    assert_eq!(key("space")["sidebar"]["disk"]["error"], "stopped");
    key("focus-toggle-side");
    assert_eq!(key("shift-tab")["control"], "directory-retry");
    assert_eq!(key("enter")["sidebar"]["disk"]["error"], "none");
    let missing = key("disk-gone")["sidebar"]["disk"].clone();
    assert_eq!(missing["error"], "missing");
    assert_eq!(missing["issue"][0], "FolderX");
    assert!(!missing["issue"][2].as_str().unwrap().is_empty());
    key("focus-toggle-side");
    assert_eq!(key("shift-tab")["control"], "directory-retry");
    assert_eq!(key("tab")["control"], "toggle-side");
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
    assert_eq!(stopped["issue"][0], "FolderSync");
    assert_eq!(stopped["folders"], 10);
    key("focus-toggle-side");
    assert_eq!(key("tab")["control"], "directory-retry");
    let first = key("enter")["sidebar"]["disk"].clone();
    assert_eq!(first["files"],104);
    assert_eq!(first["folders"],10);
    assert_eq!(key("ctrl-a")["selection"], 114);
    assert_eq!(key("escape")["selection"], 0);
    let compact = key("disk-hold");
    assert!(compact["shelfStatus"]["buttons"].as_array().unwrap().iter().any(|b| b == "directory-stop"));
    key("focus-toggle-side");
    assert_eq!(key("tab")["control"], "directory-stop");
    let cancelled = key("enter");
    assert_eq!(cancelled["sidebar"]["disk"]["error"], "stopped");
    assert_eq!(cancelled["sidebar"]["disk"]["files"], 104);
    assert_eq!(key("disk-retry")["sidebar"]["disk"]["error"], "none");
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
fn processing_settings_skip_disabled_log_details_without_moving_the_form() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english");
    app.operation("organize-keys-preferences");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["work"]["prefs"].take();
    key("tab");
    key("tab");
    assert_eq!(key("down")["page"], 1);
    assert_eq!(key("tab")["form"]["focus"], "Panel");
    for i in 0..=9 {
        let row = key("tab");
        assert_eq!(row["form"]["focus"], format!("Body({i})"));
        assert_eq!(row["form"]["visible"], true);
    }
    let skipped = key("tab");
    assert_eq!(skipped["logging"], false);
    assert_eq!(skipped["form"]["focus"], "Close");
    assert_eq!(key("shift-tab")["form"]["focus"], "Body(9)");
    let enabled = key("space");
    assert_eq!(enabled["logging"], true);
    assert_eq!(enabled["scrollMax"], skipped["scrollMax"]);
    let details = key("tab");
    assert_eq!(details["form"]["focus"], "Body(10)");
    assert_eq!(details["form"]["visible"], true);
    assert_eq!(key("shift-tab")["form"]["focus"], "Body(9)");
    assert_eq!(key("space")["logging"], false);
    assert_eq!(key("tab")["form"]["focus"], "Close");
    key("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn preference_navigation_keeps_the_focused_page_and_api_section_visible() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english");
    app.operation("organize-keys-preferences");
    app.operation("organize-keys-scroll-full");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    assert_eq!(key("tab")["work"]["prefs"]["form"]["focus"], "Dismiss");
    let initial = key("tab");
    let nav_y = |state: &Value| state["work"]["prefs"]["navY"].as_f64().unwrap();
    assert_eq!(initial["work"]["prefs"]["form"]["focus"], "Pages");
    assert_eq!(nav_y(&key("shift-pagedown")), 0.);
    let scrolled = key("pagedown");
    let prefs = &scrolled["work"]["prefs"];
    assert_eq!(prefs["page"], 0);
    assert_eq!(prefs["form"]["focus"], "Pages");
    assert_eq!(prefs["scrollY"], initial["work"]["prefs"]["scrollY"]);
    assert_eq!(prefs["navY"], prefs["navMax"]);
    assert_scroll_frames(&scrolled, 0., nav_y(&scrolled));
    assert_eq!(nav_y(&key("home")), nav_y(&scrolled));
    assert_eq!(nav_y(&key("space")), nav_y(&scrolled));
    assert_eq!(nav_y(&key("pageup")), 0.);
    let last = key("end");
    assert_eq!(last["work"]["prefs"]["page"], 7);
    assert_eq!(last["work"]["prefs"]["navY"], last["work"]["prefs"]["navMax"]);
    assert_scroll_frames(&last, nav_y(&initial), nav_y(&last));
    let first = key("home");
    assert_scroll_frames(&first, nav_y(&last), nav_y(&first));
    assert_eq!(nav_y(&first), 0.);
    for _ in 0..4 { key("down"); }
    let sections = key("tab");
    assert_eq!(sections["work"]["prefs"]["form"]["focus"], "Sections");
    let api_scroll = key("pagedown");
    let prefs = &api_scroll["work"]["prefs"];
    assert!(nav_y(&api_scroll) > nav_y(&sections));
    assert_eq!(prefs["form"]["focus"], "Sections");
    assert_eq!(prefs["scrollY"], sections["work"]["prefs"]["scrollY"]);
    assert_eq!(prefs["section"], 0);
    assert_eq!(nav_y(&key("home")), nav_y(&api_scroll));
    assert_eq!(nav_y(&key("enter")), nav_y(&api_scroll));
    assert_eq!(key("tab")["work"]["prefs"]["form"]["focus"], "Panel");
    let back = key("shift-tab");
    assert!(nav_y(&back) < nav_y(&api_scroll));
    assert!(back["work"]["prefs"]["apiTabTop"].as_f64().unwrap() < -30.);
    assert_eq!(nav_y(&key("pageup")), nav_y(&sections));
    let cache = key("end");
    assert_eq!(cache["work"]["prefs"]["section"], 5);
    assert!(cache["work"]["prefs"]["apiTabTop"].as_f64().unwrap().abs() <= 1.);
    assert_scroll_frames(&cache, nav_y(&sections), nav_y(&cache));
    let page = key("shift-tab");
    assert_eq!(page["work"]["prefs"]["form"]["focus"], "Pages");
    // Home hides the submenu. The clamped old position must not stop the scroll.
    assert_eq!(nav_y(&key("home")), 0.);
    for _ in 0..4 { key("down"); }
    key("tab");
    key("end");
    key("shift-tab");
    let voice = key("down");
    assert_eq!(voice["work"]["prefs"]["page"], 5);
    assert_eq!(nav_y(&voice), nav_y(&last));
    key("home");
    for _ in 0..4 { key("down"); }
    // Before the submenu collapses the speech button is below the viewport.
    let collapsed = key("down");
    assert_eq!(nav_y(&collapsed), nav_y(&last));
    assert_scroll_frames(&collapsed, 0., nav_y(&last));
    key("scroll-reduced");
    let reset = key("home");
    assert_eq!(nav_y(&reset), 0.);
    assert!(reset["work"]["scrollFrames"].as_array().unwrap().is_empty());
    key("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert!((top["position"].as_f64().unwrap()-85.).abs()<2., "{top}");
    let reading=run("second");
    let pending=run("pending");
    assert_eq!(pending["busy"],true);
    assert_eq!(pending["active"],1);
    let shift=pending["limit"].as_f64().unwrap()-reading["limit"].as_f64().unwrap();
    assert!((shift-61.).abs()<2., "{pending}");
    assert!((pending["position"].as_f64().unwrap()-reading["position"].as_f64().unwrap()-shift).abs()<2.);
    let failed=run("offline");
    assert_eq!(failed["error"],true);
    assert_eq!(failed["cached"],true);
    assert_eq!(failed["busy"],false);
    assert_eq!(failed["count"],6);
    assert_eq!(failed["active"],1);
    assert_eq!(failed["position"],pending["position"]);
    let cached=run("first");
    assert!((cached["position"].as_f64().unwrap()-top["position"].as_f64().unwrap()-shift).abs()<2.);
    let restored=run("restore");
    assert_eq!(restored["active"],0);
    assert!((restored["position"].as_f64().unwrap()-top["position"].as_f64().unwrap()).abs()<2.);
    let empty=run("empty");
    assert_eq!(empty["count"],0);
    assert_eq!(empty["cached"],false);
    assert_eq!(empty["error"],false);
    assert_eq!(run("restore")["count"],6);
    app.operation("organize-keys-scroll-full");
    let mut keys = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(keys("focus-release-build")["control"], "release-build");
    assert_eq!(keys("shift-tab")["control"], "refresh-releases");
    assert_eq!(keys("shift-tab")["control"], "guide");
    assert_eq!(keys("tab")["control"], "refresh-releases");
    assert_eq!(keys("tab")["control"], "release-build");
    for name in ["release-inline", "release-image", "release-destination", "release-destination", "release-source"] {
        let tab = keys("tab");
        assert_eq!(tab["control"], name, "{tab}");
        assert_eq!(tab["releaseLink"], true, "{name}");
        assert_eq!(tab["hint"], false, "{name}");
    }
    assert_eq!(keys("shift-tab")["control"], "release-destination");
    let version = keys("focus-version");
    assert_eq!(version["hint"], false);
    assert_eq!(keys("right")["releaseY"], version["releaseY"]);
    assert_eq!(keys("tab")["control"], "version");
    let changed = keys("enter");
    assert!(changed["releaseY"].as_f64().unwrap() > 300., "{changed}");
    let clicked = keys("bar-release-second");
    assert_eq!(clicked["focusedVersion"], 1);
    let third = keys("tab");
    assert_eq!(third["focusedVersion"], 2);
    let start = third["releaseY"].as_f64().unwrap();
    let page = third["releaseHeight"].as_f64().unwrap();
    let mut previous = start;
    for (key, delta) in [("down", 40.), ("pagedown", page), ("up", page - 40.), ("pageup", 0.)] {
        let state = app.operation(&format!("organize-keys-{key}"));
        let moved = &state["controls"];
        assert_eq!(moved["focusedVersion"], 2);
        let y = moved["releaseY"].as_f64().unwrap();
        assert!((y - start - delta).abs() <= 1., "{key} {moved}");
        assert_scroll_frames(&state, previous, y);
        previous = y;
    }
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
fn updates_return_focus_to_the_version_button_that_opened_the_dialog() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut run = |op: &str| app.operation(&format!("organize-{op}"));
    let first = run("keys-bar-version");
    assert_eq!(first["work"]["releases"]["update"]["focus"], "Later");
    assert_eq!(first["work"]["releases"]["update"]["shown"], true);
    assert_eq!(first["controls"]["workspaceFocusVisible"], false);
    assert_eq!(run("keys-shift-tab")["work"]["releases"]["update"]["focus"], "Dismiss");
    let hover = run("keys-bar-leave");
    assert_eq!(hover["work"]["releases"]["update"]["focus"], "Dismiss");
    assert_eq!(hover["controls"]["workspaceFocusVisible"], true);
    assert_eq!(run("keys-escape")["controls"]["control"], "build-version");
    assert_eq!(run("keys-tab")["controls"]["control"], "status-support");
    assert_eq!(run("keys-shift-tab")["controls"]["control"], "build-version");
    assert_eq!(run("keys-enter")["work"]["releases"]["update"]["shown"], true);
    assert_eq!(run("keys-bar-menu-dismiss")["controls"]["control"], "build-version");

    // Visual checks suppress browser launches. A failed handoff stays in
    // the same dialog and keeps the page button available for retry.
    run("keys-bar-version");
    run("keys-tab");
    for key in ["keys-space", "keys-enter"] {
        let state = run(key);
        let dialog = &state["work"]["releases"]["update"];
        assert_eq!(dialog["shown"], true);
        assert_eq!(dialog["focus"], "Continue");
        assert_eq!(dialog["error"], "External");
        assert_eq!(dialog["attempted"], 0);
    }
    assert_eq!(run("keys-tab")["work"]["releases"]["update"]["focus"], "Dismiss");
    assert_eq!(run("keys-space")["controls"]["control"], "build-version");
    let again = run("keys-bar-version");
    assert!(again["work"]["releases"]["update"]["error"].is_null());
    assert_eq!(run("keys-escape")["controls"]["control"], "build-version");

    run("work-news-seed");
    run("work-news-focus");
    assert_eq!(run("keys-focus-release-build")["controls"]["hint"], false);
    assert_eq!(run("keys-bar-release-version")["work"]["releases"]["update"]["selected"], "0.10.0");
    let later = run("keys-enter");
    assert_eq!(later["controls"]["control"], "release-build");
    assert_eq!(later["work"]["releases"]["update"]["attempted"], 0);
    assert_eq!(run("keys-tab")["controls"]["control"], "release-inline");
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
    let notice=run("work-news-waiting");
    assert_eq!(notice["waiting"],true);
    assert_eq!(notice["selected"],"0.10.0");
    assert_eq!(notice["armed"],false);
    assert_eq!(notice["focus"],"Later");
    assert_eq!(run("tab")["focus"],"Dismiss");
    assert_eq!(run("tab")["focus"],"Later");
    assert_eq!(run("backtab")["focus"],"Dismiss");
    assert_eq!(run("enter")["shown"],false);
    assert_eq!(run("work-news-waiting")["waiting"],true);
    assert_eq!(run("key-escape")["waiting"],false);
    let dialog=run("work-news-version");
    assert_eq!(dialog["shown"],true);
    assert_eq!(dialog["yes"],false);
    assert_eq!(dialog["selected"],"0.10.0");
    assert_eq!(dialog["focus"],"Later");
    assert_eq!(run("key-right")["focus"],"Later");
    assert_eq!(run("key-left")["focus"],"Later");
    assert_eq!(run("backtab")["focus"],"Dismiss");
    assert_eq!(run("backtab")["focus"],"Continue");
    assert_eq!(run("tab")["focus"],"Dismiss");
    assert_eq!(run("tab")["focus"],"Later");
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
    assert_eq!(invalid["selected"],"0.10.0");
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
    assert_eq!(blocked["selected"],"0.10.0");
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
fn embedded_guides_keep_the_current_page_and_tab_between_the_header_and_footer() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut run = |op: &str| app.operation(&format!("organize-{op}"));
    run("work-news-seed");
    run("work-news-focus");
    run("work-guide-keys");
    assert_eq!(run("keys-tab")["work"]["guide"]["highlight"], "Page(Support)");
    run("keys-shift-tab");
    assert_eq!(run("keys-shift-tab")["work"]["guide"]["highlight"], "Page(News)");
    assert_eq!(run("keys-shift-tab")["controls"]["control"], "toolbar");
    assert_eq!(run("keys-tab")["work"]["guide"]["highlight"], "Page(News)");
    run("work-guide-editor");
    assert_eq!(run("work-guide-keys")["work"]["guide"]["rows"], 57);
    assert_eq!(run("keys-escape")["work"]["guide"]["hub"], "Keys");
    run("work-guide-editor");
    assert_eq!(run("keys-tab")["work"]["guide"]["highlight"], "Results");
    assert_eq!(run("keys-tab")["controls"]["control"], "build-version");
    assert_eq!(run("keys-shift-tab")["work"]["guide"]["highlight"], "Results");
    run("work-guide-support");
    assert_eq!(run("keys-tab")["work"]["guide"]["highlight"], "Region");
    assert_eq!(run("keys-tab")["work"]["guide"]["highlight"], "Manage");
    let hover = run("keys-bar-leave");
    assert_eq!(hover["work"]["guide"]["highlight"], "Manage");
    assert_eq!(hover["controls"]["workspaceFocusVisible"], true);
    assert_eq!(run("keys-escape")["work"]["guide"]["highlight"], "Manage");
    run("work-guide-pages");
    assert_eq!(run("work-guide-support")["work"]["guide"]["expanded"][6], true);
    let hover = run("keys-support-star");
    assert_eq!(hover["controls"]["supportHover"], json!([0, true]));
    assert_eq!(hover["controls"]["guideHover"], json!([null, false]));
    run("keys-support-leave");
    run("keys-bar-version");
    run("keys-escape");
    let last = run("keys-shift-tab");
    assert_eq!(last["work"]["guide"]["highlight"], "Link(5)");
    assert_eq!(last["controls"]["guideHover"], json!([3, false]));
    assert_eq!(last["controls"]["supportHover"], json!([null, false]));
    assert_eq!(run("keys-tab")["controls"]["control"], "build-version");
    run("work-guide-history");
    assert_eq!(run("keys-tab")["controls"]["control"], "guide");
    assert_eq!(run("keys-enter")["work"]["guide"]["hub"], "Keys");
    assert_eq!(run("keys-tab")["work"]["guide"]["highlight"], "Page(Support)");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn keyboard_guide_clears_only_the_query_and_scrolls_by_the_visible_page() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut guide = |op: &str| app.operation(op)["work"]["guide"].clone();
    guide("organize-work-guide-open");
    guide("organize-work-guide-windows");
    guide("organize-work-guide-editor");
    guide("organize-keys-ctrl-f");
    assert_eq!(guide("organize-work-guide-missing")["rows"], 0);
    assert_eq!(guide("organize-keys-bar-guide-padding")["searchSelection"], serde_json::json!([0, 0]));
    assert_eq!(guide("organize-keys-shift-down")["searchSelection"], json!([0, 12]));
    assert_eq!(guide("organize-keys-shift-up")["searchSelection"], json!([0, 0]));
    assert_eq!(guide("organize-keys-down")["searchSelection"], json!([12, 12]));
    let cleared = guide("organize-keys-bar-guide-clear");
    assert_eq!(cleared["rows"], 57);
    assert_eq!(cleared["mac"], false);
    assert_eq!(cleared["section"], 12);
    assert_eq!(cleared["highlight"], "Search");
    guide("organize-work-guide-editor");
    assert_eq!(guide("organize-keys-end")["scroll"], 0.);
    let results = guide("organize-keys-tab");
    assert_eq!(results["highlight"], "Results");
    let height = results["height"].as_f64().unwrap();
    assert_eq!(guide("organize-keys-down")["scroll"], 40.);
    let page = guide("organize-keys-pagedown");
    assert!((page["scroll"].as_f64().unwrap() - height).abs() < 1.);
    assert_eq!(guide("organize-keys-pageup")["scroll"], 40.);
    assert_eq!(guide("organize-keys-up")["scroll"], 0.);
    assert_eq!(guide("organize-keys-tab")["highlight"], "Close");
    assert_eq!(guide("organize-keys-pagedown")["scroll"], 0.);
    assert_eq!(guide("organize-keys-guide-results-click")["highlight"], "Results");
    assert_eq!(guide("organize-keys-down")["scroll"], 40.);
    assert_eq!(guide("organize-keys-shift-tab")["highlight"], "Topic(12)");
    assert_eq!(guide("organize-keys-home")["scroll"], 40.);
    guide("organize-keys-escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn enlarged_help_scrolls_on_both_axes_and_preserves_the_other_offset() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    app.operation("");
    app.operation("appearance-japanese");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["work"]["guide"].clone();
    key("bar-sidebar-help");
    assert_eq!(key("right")["supportLeft"], 0.);
    assert_eq!(key("tab")["highlight"], "Region");
    let right = key("right");
    let max = right["supportWidth"].as_f64().unwrap();
    assert!(max > 0.);
    assert_eq!(right["supportLeft"], max.min(40.));
    assert_eq!(key("end")["supportLeft"], right["supportLeft"]);
    let bottom = key("left");
    assert_eq!(bottom["supportLeft"], 0.);
    assert!(bottom["scroll"].as_f64().unwrap() > 0.);
    assert_eq!(bottom["scroll"], bottom["limit"]);
    key("home");
    assert_eq!(key("drag-guide-x")["supportLeft"], max);
    let moved = key("drag-guide-y");
    assert_eq!(moved["supportLeft"], max);
    assert_eq!(moved["scroll"], moved["limit"]);
    key("escape");
    key("bar-sidebar-help");
    let last = key("shift-tab");
    assert_eq!(last["highlight"], "Link(5)");
    assert!(last["supportLeft"].as_f64().unwrap() > 0.);
    assert_eq!(last["scroll"], last["limit"]);
    assert_eq!(key("tab")["highlight"], "Close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn guide_buttons_return_keyboard_focus_after_help_and_shortcuts() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    let initial = key("bar-sidebar-help");
    assert_eq!(initial["work"]["guide"]["highlight"], "Close");
    assert_eq!(initial["controls"]["workspaceFocusVisible"], false);
    for stop in ["Region", "Manage", "Shortcut"] {
        assert_eq!(key("tab")["work"]["guide"]["highlight"], stop);
        let hover = key("bar-leave");
        assert_eq!(hover["work"]["guide"]["highlight"], stop);
        assert_eq!(hover["controls"]["workspaceFocusVisible"], true);
    }
    assert_eq!(key("space")["work"]["guide"]["highlight"], "Search");
    assert_eq!(key("escape")["controls"]["control"], "help");
    key("bar-sidebar-help");
    for stop in ["Region", "Manage", "Shortcut", "History", "Question(0)"] {
        assert_eq!(key("tab")["work"]["guide"]["highlight"], stop);
    }
    assert_eq!(key("enter")["work"]["guide"]["expanded"][0], false);
    assert_eq!(key("tab")["work"]["guide"]["highlight"], "Close");
    for stop in ["Link(5)", "Link(4)", "Link(3)", "Link(2)", "Question(8)", "Link(5)"] {
        assert_eq!(key("shift-tab")["work"]["guide"]["highlight"], stop);
    }
    key("escape");
    assert_eq!(key("bar-toolbar-shortcuts")["work"]["guide"]["highlight"], "Search");
    assert_eq!(key("shift-tab")["work"]["guide"]["highlight"], "Close");
    assert_eq!(key("shift-tab")["work"]["guide"]["highlight"], "Results");
    assert_eq!(key("escape")["controls"]["control"], "toolbar");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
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
    assert_eq!(open["rows"],154);
    run("mac");
    let mac=run("cmd");
    assert!(mac["rows"].as_u64().is_some_and(|n|n>0 && n<154));
    assert_eq!(run("windows")["rows"],0);
    assert_eq!(run("ctrl")["rows"],mac["rows"]);
    assert_eq!(run("reader")["rows"],0);
    assert_eq!(run("empty")["rows"],13);
    assert_eq!(run("editor")["rows"],57);
    assert_eq!(run("missing")["rows"],0);
    assert_eq!(app.operation("organize-key-escape")["work"]["menu"],"None");
    let help=app.operation("organize-work-guide-about");
    assert_eq!(help["work"]["guide"]["expanded"][0],true);
    assert_eq!(help["work"]["guide"]["highlight"],"Close");
    assert_eq!(app.operation("organize-tab")["work"]["guide"]["highlight"],"Region");
    assert_eq!(app.operation("organize-tab")["work"]["guide"]["highlight"],"Manage");
    assert_eq!(app.operation("organize-backtab")["work"]["guide"]["highlight"],"Region");
    assert_eq!(app.operation("organize-backtab")["work"]["guide"]["highlight"],"Close");
    assert_eq!(app.operation("organize-backtab")["work"]["guide"]["highlight"],"Link(5)");
    assert_eq!(app.operation("organize-tab")["work"]["guide"]["highlight"],"Close");
    assert_eq!(app.operation("organize-work-guide-pages")["work"]["guide"]["expanded"][6],true);
    assert_eq!(app.operation("organize-work-guide-example")["work"]["guide"]["expanded"][7],true);
    assert_eq!(app.operation("organize-work-guide-external")["work"]["guide"]["dialog"],false);
    let reopened=app.operation("organize-work-guide-about");
    assert_eq!(reopened["work"]["guide"]["expanded"],json!([true,false,false,false,false,false,false,false,false]));
    let mut drag = |op: &str| app.operation(&format!("organize-gesture-contact-{op}"))["work"]["guide"]["selectedChars"].as_u64().unwrap();
    // The two help paragraphs are copied with a blank line between them.
    let selection = "중인 버전과 재현 순서를 적어 주세요. 공개 채널에 보낼 때는 경로·계정·인증 정보를 지워 주세요.\n\n아래 문구는 작성 예시입니다";
    assert_eq!(drag("word-first"), "중인".chars().count() as u64);
    assert_eq!(drag("end-last"), selection.chars().count() as u64);
    assert_eq!(drag("word-last"), "예시입니다".chars().count() as u64);
    assert_eq!(drag("end-first"), selection.chars().count() as u64);
    assert_eq!(drag("paragraph-last"), 31);
    assert_eq!(drag("end-first"), 58 + 2 + 31);
    app.operation("organize-work-guide-pages");
    assert_eq!(app.operation("organize-work-guide-rename")["work"]["tab"],"renamer");
    app.operation("organize-work-guide-about");
    let again=app.operation("organize-work-guide-shortcuts");
    assert_eq!(again["work"]["menu"],"Help");
    assert_eq!(again["work"]["guide"]["rows"],154);
    assert_eq!(app.operation("organize-tab")["work"]["guide"]["highlight"],"Platform(true)");
    assert_eq!(app.operation("organize-backtab")["work"]["guide"]["highlight"],"Search");
    app.operation("organize-key-escape");
    app.operation("organize-work-news-seed");
    app.operation("organize-work-news-focus");
    assert_eq!(app.operation("organize-work-guide-keys")["work"]["guide"]["highlight"],"Page(Keys)");
    let editor=app.operation("organize-work-guide-editor");
    assert_eq!(editor["work"]["guide"]["rows"],57);
    let overlay=app.operation("organize-work-guide-about");
    assert_eq!(overlay["work"]["guide"]["hub"],"Keys");
    assert_eq!(overlay["work"]["guide"]["page"],"Support");
    assert_eq!(overlay["work"]["guide"]["dialog"],true);
    let shortcut=app.operation("organize-work-guide-shortcuts");
    assert_eq!(shortcut["work"]["guide"]["rows"],154);
    assert_eq!(shortcut["work"]["guide"]["highlight"],"Search");
    let tab=app.operation("organize-key-escape");
    assert_eq!(tab["work"]["guide"]["dialog"],false);
    assert_eq!(tab["work"]["guide"]["rows"],57);
    assert_eq!(tab["work"]["guide"]["highlight"],"Topic(12)");
    for (op,page) in [("support","Support"),("history","News")]{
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
fn appearance_respects_modifier_keys_for_swatches_buttons_and_sliders() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    assert_eq!(app.operation("")["viewport"], json!([1280., 720.]));
    let mut run = |op: &str| app.operation(&format!("appearance-{op}"))["appearance"].clone();
    run("english");
    let opened = run("trigger");
    let bottom = &opened["scroll"][1];
    assert!(bottom.as_f64().unwrap() > 40.);
    assert_eq!(run("key-ctrl-end")["scroll"][0], *bottom);
    let swatch = run("key-ctrl-right");
    assert_eq!(swatch["focus"], "Accent");
    assert_eq!(swatch["keyboard"], false);
    assert_eq!(swatch["settings"], opened["settings"]);
    assert_eq!(run("key-ctrl-home")["scroll"][0], 0.);
    #[cfg(target_os = "macos")]
    {
        assert_eq!(run("key-alt-down")["scroll"][0], *bottom);
        assert_eq!(run("key-alt-up")["scroll"][0], 0.);
    }
    run("key-tab");
    assert_eq!(run("key-tab")["focus"], "Group(0)");
    assert_eq!(run("key-down")["scroll"][0], 40.);
    assert_eq!(run("key-end")["scroll"][0], *bottom);
    assert_eq!(run("key-home")["scroll"][0], 0.);
    for target in ["Group(1)", "Background", "Radius", "Slide(Glow)"] {
        assert_eq!(run("key-tab")["focus"], target);
    }
    for (key, value) in [
        ("ctrl-right", 10), ("alt-right", 20), ("ctrl-pageup", 40),
        ("alt-pagedown", 20), ("ctrl-end", 200), ("ctrl-home", 0),
    ] {
        let step = run(&format!("key-{key}"));
        assert_eq!(step["settings"]["app_top_glow"], value, "{key}");
        assert_eq!(step["scroll"][0], *bottom, "{key}");
    }
    let closed = run("key-ctrl-escape");
    assert_eq!(closed["open"], false);
    assert_eq!(closed["toolbar"], 1);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn appearance_focus_reveals_only_the_clipped_control_at_the_minimum_size() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    assert_eq!(app.operation("")["viewport"], json!([1280., 720.]));
    let mut run = |op: &str| app.operation(&format!("appearance-{op}"))["appearance"].clone();
    for lang in ["english", "japanese", "korean"] {
        run(lang);
        let opened = run("trigger");
        assert_eq!(opened["focus"], "Accent");
        assert_eq!(opened["keyboard"], false);
        let width = if lang == "korean" { 334. } else { 498. };
        assert_eq!(opened["swatches"][0], width);
        let height = opened["swatches"][1].as_f64().unwrap();
        assert!((height - (width / 4. + 6.)).abs() <= 1., "{lang} {height}");
        let hover = run("hover-snow");
        assert_eq!(hover["accentLabel"], "스노우");
        assert_eq!(hover["settings"], opened["settings"]);
        assert_eq!(run("leave")["accentLabel"], opened["accentLabel"]);
        assert_eq!(run("click-snow")["settings"]["app_accent"], "snow");
        assert_eq!(run("leave")["accentLabel"], "스노우");
        for target in ["Style", "Group(0)", "Group(1)"] {
            assert_eq!(run("key-tab")["focus"], target);
        }
        assert_eq!(run("key-space")["world"], true);
        let tile = run("key-tab");
        assert_eq!(tile["focus"], "Background");
        assert_eq!(tile["scroll"][0], 0., "{lang} {tile}");
        assert!(tile["scroll"][1].as_f64().unwrap() > 0.);
        assert_eq!(tile["patternLabel"], "연화 단청");
        assert_eq!(run("hover-snow")["patternLabel"], tile["patternLabel"]);
        assert_eq!(run("hover-pattern")["patternLabel"], "비단 조각보");
        assert_eq!(run("hover-pattern-gap")["patternLabel"], "비단 조각보");
        let left = run("leave");
        assert_eq!(left["patternLabel"], opened["patternLabel"]);
        assert_eq!(left["settings"], tile["settings"]);
        assert_eq!(left["focus"], "Background");
        run("key-space");
        let scale = run("key-tab");
        assert_eq!(scale["focus"], "Slide(Scale)");
        if lang != "korean" {
            assert_eq!(scale["scroll"][0], scale["scroll"][1], "{lang} {scale}");
        }
        for target in ["Slide(Density)", "ResetPattern", "Radius", "Slide(Glow)", "Slide(Opacity)", "Slide(Brightness)"] {
            let next = run("key-tab");
            assert_eq!(next["focus"], target);
            assert_eq!(next["hint"], target == "ResetPattern", "{lang} {next}");
        }
        let bottom = run("state");
        assert_eq!(bottom["scroll"][0], bottom["scroll"][1]);
        let label = run("glow-label");
        assert_eq!(label["focus"], "Slide(Glow)");
        assert_eq!(label["keyboard"], false);
        assert_eq!(label["settings"], bottom["settings"]);
        assert_eq!(run("key-right")["settings"]["app_top_glow"], 10);
        let value = run("opacity-value");
        assert_eq!(value["focus"], "Slide(Opacity)");
        assert_eq!(value["settings"]["app_surface_opacity"], 92);
        assert_eq!(run("key-left")["settings"]["app_surface_opacity"], 91);
        assert_eq!(run("key-tab")["focus"], "Slide(Brightness)");
        let reset = run("click-reset");
        assert_eq!(reset["settings"], opened["settings"]);
        assert_eq!(reset["scroll"][0], reset["scroll"][1], "{lang} {reset}");
        assert!(reset["scroll"][0].as_f64().unwrap() > 0.);
        let close = run("key-tab");
        assert_eq!(close["focus"], "Close");
        assert_eq!(close["keyboard"], true);
        let dismissed = run("key-escape");
        assert_eq!(dismissed["toolbar"], 1);
        assert_eq!(dismissed["hint"], false);
        let toggle = run("key-tab");
        assert_eq!(toggle["toolbar"], 2);
        assert_eq!(toggle["hint"], true);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    for expected in ["Mode", "Close", "Reset", "Anchor"] {
        let next = run("key-shift-tab");
        assert_eq!(next["focus"], expected);
        assert_eq!(next["hint"], expected == "Reset", "{next}");
    }
    let refresh = run("key-shift-tab");
    assert_eq!(refresh["open"], false);
    assert_eq!(refresh["toolbar"], 0);
    assert_eq!(run("trigger")["open"], true);
    for expected in ["Style", "Group(0)", "Group(1)"] {
        assert_eq!(run("key-tab")["focus"], expected);
    }
    assert_eq!(run("key-left")["world"], false);
    assert_eq!(run("key-space")["world"], true);
    assert_eq!(run("key-tab")["focus"], "Background");
    assert_eq!(run("key-space")["settings"]["app_background"], "kr-dancheong");
    for (setting, value) in [("app_pattern_scale", 115), ("app_pattern_density", 17)] {
        run("key-tab");
        assert_eq!(run("key-pageup")["settings"][setting], value);
    }
    assert_eq!(run("key-pagedown")["settings"]["app_pattern_density"], 14);
    assert_eq!(run("key-tab")["focus"], "ResetPattern");
    assert_eq!(run("key-tab")["focus"], "Radius");
    for (setting, value) in [("app_top_glow", 20), ("app_surface_opacity", 94), ("app_surface_brightness", 60)] {
        run("key-tab");
        assert_eq!(run("key-pageup")["settings"][setting], value);
    }
    let toggle = run("key-tab");
    assert_eq!(toggle["open"], false);
    assert_eq!(toggle["toolbar"], 2);
    assert_eq!(run("trigger")["open"], true);
    let dark = run("switch");
    assert_eq!(dark["open"], false);
    assert_ne!(dark["dark"], open["dark"]);
    assert_eq!(run("trigger")["open"], true);
    assert_eq!(run("trigger")["open"], false);
    run("open");
    run("reset");
    assert_eq!(run("key-escape")["toolbar"], 1);
    run("open");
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
            ("english", 1, "Smooth", "20 s/screen"),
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
fn archive_result_keeps_the_list_height_when_searching_a_copied_error_at_small_type() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("appearance-korean-small");
    let opened = app.operation("organize-work-result-gone");
    let before = &opened["work"]["log"];
    assert_eq!(before["height"], 366.);
    let searched = app.operation("organize-work-result-error-line");
    let filtered = &searched["work"]["log"];
    assert_eq!(filtered["focus"], "Search");
    assert_eq!(filtered["rows"], 1);
    assert_eq!(filtered["height"], before["height"]);
    assert_eq!(app.operation("organize-work-result-plain")["work"]["log"]["lines"], 3);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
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
    let filtered = run("reason");
    assert_eq!(filtered["lines"],3);
    assert_eq!(filtered["copied"], true);
    assert_eq!(run("none")["rows"],0);
    assert_eq!(run("empty")["lines"],12008);
    assert_eq!(run("end")["bottom"],true);
    assert_eq!(run("none")["rows"],0);
    let cleared = app.operation("organize-keys-bar-log-clear");
    assert_eq!(cleared["work"]["log"]["focus"], "Search");
    assert_eq!(cleared["work"]["log"]["lines"], 12008);
    assert_eq!(app.operation("organize-backtab")["work"]["log"]["focus"], "Dismiss");
    assert_eq!(app.operation("organize-keys-ctrl-f")["work"]["log"]["focus"], "Search");
    assert_eq!(app.operation("organize-enter")["work"]["log"]["focus"], "Search");
    for target in ["Format", "Copy", "Rows"] {
        assert_eq!(app.operation("organize-tab")["work"]["log"]["focus"], target);
    }
    assert_eq!(app.operation("organize-keys-ctrl-a")["work"]["log"]["allSelected"], true);
    assert_eq!(app.operation("organize-keys-ctrl-c")["work"]["log"]["copies"], json!([12008,12008]));
    let down = app.operation("organize-keys-down")["work"]["log"].clone();
    assert_eq!(down["scroll"][1], 40.);
    let page = app.operation("organize-keys-pagedown")["work"]["log"].clone();
    let height = page["height"].as_f64().unwrap();
    assert_eq!(page["scroll"][1], 40. + (height - 40.).max(height * 0.875).floor());
    assert_eq!(app.operation("organize-keys-shift-space")["work"]["log"]["scroll"][1], 40.);
    assert_eq!(app.operation("organize-keys-up")["work"]["log"]["scroll"][1], 0.);
    let dragged = app.operation("organize-keys-thumb-results");
    assert_eq!(dragged["work"]["log"]["bottom"], true);
    assert_eq!(app.operation("organize-keys-home")["work"]["log"]["scroll"][1], 0.);
    assert_eq!(app.operation("organize-tab")["work"]["log"]["allSelected"], false);
    let button = app.operation("organize-keys-down")["work"]["log"].clone();
    assert_eq!(button["focus"], "Close");
    assert_eq!(button["scroll"][1], 0.);
    assert_eq!(app.operation("organize-work-result-none")["work"]["log"]["rows"], 0);
    assert_eq!(app.operation("organize-enter")["work"]["log"]["focus"], "Search");
    for target in ["Format", "Copy", "Close"] {
        assert_eq!(app.operation("organize-tab")["work"]["log"]["focus"], target);
    }
    assert_eq!(app.operation("organize-work-result-last")["work"]["log"]["rows"], 1);
    assert_eq!(app.operation("organize-enter")["work"]["log"]["focus"], "Search");
    for target in ["Format", "Copy", "Rows"] {
        assert_eq!(app.operation("organize-tab")["work"]["log"]["focus"], target);
    }
    assert_eq!(app.operation("organize-keys-ctrl-a")["work"]["log"]["allSelected"], true);
    assert_eq!(app.operation("organize-backtab")["work"]["log"]["allSelected"], false);
    assert_eq!(app.operation("organize-tab")["work"]["log"]["allSelected"], true);
    assert_eq!(app.operation("organize-keys-ctrl-c")["work"]["log"]["copies"], json!([12008,12008,2]));
    assert_eq!(app.operation("organize-key-escape")["work"]["menu"],"None");
    assert_eq!(app.operation("organize-work-result-gone")["work"]["log"]["next"],1);
    let pressed = app.operation("organize-work-result-pointer-down-view");
    assert_eq!(pressed["work"]["log"]["focus"], "Format");
    assert_eq!(pressed["work"]["log"]["keyboard"], false);
    assert_eq!(pressed["work"]["log"]["plain"], false);
    assert_eq!(app.operation("organize-work-result-pointer-up-view")["work"]["log"]["plain"], true);
    assert_eq!(app.operation("organize-work-result-pointer-click-summary")["work"]["log"]["focus"], "Dialog");
    assert_eq!(app.operation("organize-keys-space")["work"]["log"]["plain"], true);
    assert_eq!(app.operation("organize-tab")["work"]["log"]["focus"], "Dismiss");
    assert_eq!(app.operation("organize-tab")["work"]["log"]["focus"], "Search");
    assert_eq!(app.operation("organize-work-result-pointer-click-header")["work"]["log"]["focus"], "Dialog");
    assert_eq!(app.operation("organize-backtab")["work"]["log"]["focus"], "Continue");
    assert_eq!(app.operation("organize-work-result-pointer-click-copy")["work"]["log"]["copied"], true);
    let unavailable = app.operation("organize-work-result-next");
    assert_eq!(unavailable["work"]["log"]["error"],true);
    assert_eq!(unavailable["work"]["log"]["focus"],"Dialog");
    assert_eq!(app.operation("organize-work-result-last")["work"]["log"]["error"], true);
    assert_eq!(app.operation("organize-key-escape")["work"]["menu"],"None");
    assert!(app.operation("organize-work-result-cancel")["work"]["log"]["next"].is_null());
    assert_eq!(app.operation("organize-enter")["work"]["menu"],"None");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn custom_loading_images_rotate_once_per_job_and_keep_only_a_still_in_reduced_motion() {
    let tmp = tempfile::Builder::new().prefix("bm-windows-").tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let launch = sample_books_with(&home, |cmd| { cmd.arg("--window-check"); });
    let media = home.join("app/loading-images");
    let mut private = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut private, 0o700);
    private.recursive(true).create(&media).unwrap();
    let gif = "32f0374f228f41b68910521a93d38730.gif";
    let png = "c733a0017b234ceca765240cf44e281c.png";
    fs::write(media.join(gif), include_bytes!("../assets/working.gif")).unwrap();
    fs::write(media.join(png), include_bytes!("../assets/app.png")).unwrap();
    let settings = json!({"native_preferences": {"loading_images": {
        "random":true, "selected":gif,
        "items":[{"id":gif,"name":"하나.gif"},{"id":png,"name":"둘.png"}]
    }}});
    fs::write(home.join("app/workspace.json"), settings.to_string()).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |op: &str| app.operation(&format!("closing-{op}"))["work"]["job"].clone();
    let mut previous = Value::Null;
    for reduced in [false, false, true, true] {
        run(if reduced { "lock-reduced" } else { "lock-full" });
        let job = run("start");
        let choice = &job["customImage"];
        assert!(choice == gif || choice == png, "{job}");
        assert_ne!(&previous, choice);
        previous = choice.clone();
        let animated = !reduced && choice == gif;
        let started = std::time::Instant::now();
        loop {
            let current = run("lock-wait");
            assert_eq!(&current["customImage"], choice);
            let frames = current["frames"].as_u64().unwrap();
            if frames >= 1 && (frames > 1) == animated { break; }
            assert!(started.elapsed().as_secs() < 8, "{current}");
            thread::sleep(Duration::from_millis(60));
        }
        assert_eq!(&run("lock-index")["customImage"], choice);
        assert!(run("release").is_null());
    }
    run("lock-full");
    assert_eq!(app.operation("epub")["error"], false);
    assert!(app.operation("status")["opening"].is_null());
    assert_eq!(app.operation("viewer-opening")["opening"], json!([112., 112., 0., 0.]));
    assert!(app.operation("status")["opening"].is_null());
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert!(run("start")["frames"].as_u64().is_some_and(|frames| frames > 0));
    let index=run("lock-index");
    assert_eq!(index["mode"],"Index");
    assert!(index["fraction"].is_null());
    assert_eq!(index["current"], "Sample.pdf");
    assert_eq!(index["focused"], true);
    assert!(index["footer"][0].as_str().unwrap().starts_with("라이브러리 인덱싱 중... (검색: 245 / 대상 발견: 234개 / 경과: "));
    assert_eq!(index["footer"][1].as_f64(), Some(0.));
    for key in ["f1","f2","f3","escape","lock-blocked"]{
        assert_eq!(run(key)["cancelled"],false);
    }
    let indexed = run("lock-indexed");
    assert!(indexed["fraction"].is_null());
    assert_eq!(indexed["footer"][0], "라이브러리 인덱싱 중... (처리: 40 / 대상: 234개)");
    let complete=|check:&dyn Fn(&serde_json::Value)->bool,run:&mut dyn FnMut(&str)->serde_json::Value|{
        let started=std::time::Instant::now();
        loop{
            let state=run("lock-wait");
            if check(&state){break state;}
            assert!(started.elapsed().as_secs()<10,"{state}");
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    };
    assert_eq!(run("lock-card")["mode"], "Index");
    let first = complete(&|j| j["images"] == 1, &mut run);
    assert_eq!(first["count"], 1);
    assert_eq!(first["distinctImages"], 1);
    assert_eq!(run("tab")["focused"], false);
    assert_eq!(run("enter")["cancelled"], false);
    assert_eq!(run("space")["cancelled"], false);
    assert_eq!(run("shift-tab")["visibleFocus"], true);
    let pending=run("lock-metadata");
    assert_eq!(pending["current"], "Sample.pdf");
    assert_eq!(pending["footer"][0], "메타데이터 최적화 중... (12/80)");
    assert_eq!(pending["mode"],"Metadata");
    assert_eq!(pending["count"],0);
    assert!(pending["fraction"].as_f64().is_some_and(|n|(n-0.15).abs()<0.001));
    run("lock-card");
    let five = complete(&|j|j["images"]==5 && j["count"]==5 && j["frames"].as_u64().is_some_and(|f|f>1),&mut run);
    assert_eq!(five["distinctImages"], 5);
    let more = complete(&|j| {
        assert_eq!(j["images"], 5, "a rejected cover displaced a visible one: {j}");
        j["jackets"] != five["jackets"]
    }, &mut run);
    assert_eq!(more["distinctImages"], 5);
    assert_eq!(&more["jackets"].as_array().unwrap()[..4], &five["jackets"].as_array().unwrap()[1..]);
    run("lock-broken");
    assert_eq!(run("tab")["focused"], false);
    assert_eq!(run("tab")["focused"],true);
    for key in ["space","escape","enter"]{
        assert_eq!(run(key)["cancelled"],true);
    }
    assert!(run("release").is_null());
    run("lock-restored");
    run("update");
    let update = run("lock-download");
    assert_eq!(update["update"], true);
    assert_eq!(update["versionLabel"], "업데이트 다운로드 중...");
    assert!(update["footer"].is_null());
    assert_eq!(update["frames"], 0);
    assert!(update["fraction"].as_f64().is_some_and(|n| (n - 0.4).abs() < 0.001));
    for key in ["tab", "shift-tab", "space", "enter", "escape"] {
        let progress = run(key);
        assert_eq!(progress["update"], true, "{key}");
        assert_eq!(progress["visibleFocus"], true, "{key}");
        assert_eq!(progress["focused"], false, "{key}");
        assert_eq!(progress["cancelled"], false, "{key}");
    }
    run("release");
    run("lock-restored");
    run("commit");
    assert_eq!(run("enter")["finishing"],true);
    assert_eq!(run("escape")["cancelled"],false);
    run("release");
    run("start");
    let ordinary = run("lock-card");
    assert_eq!(ordinary["mode"], "Files");
    assert_eq!(ordinary["count"], 0);
    run("lock-move-photos");
    let two = complete(&|j|j["images"]==2 && j["mode"]=="Move",&mut run);
    assert_eq!(two["distinctImages"], 2);
    let jackets = two["jackets"].as_array().unwrap();
    assert_ne!(jackets[0], jackets[1]);
    complete(&|j| j["images"] == 2 && j["jackets"] == serde_json::json!([jackets[1], jackets[0]]), &mut run);
    let again = complete(&|j| j["images"] == 2 && j["jackets"] == two["jackets"], &mut run);
    assert_eq!(again["distinctImages"], 2);
    run("release");
    for (task, label) in [("organizer", "처리 중"), ("renamer", "이름 변경 중")] {
        run(task);
        let progress = run("lock-wait");
        assert_eq!(progress["current"], "00 씨앗 여행 01권.cbz");
        assert!(progress["fraction"].as_f64().is_some_and(|n| (n - 0.38).abs() < 0.001));
        assert_eq!(progress["footer"][0], format!("[39/100] {label}: 00 씨앗 여행 01권.cbz"));
        assert_eq!(progress["focused"], true);
        assert_eq!(run("escape")["visibleFocus"], true);
        assert_eq!(run("tab")["focused"], false);
        assert_eq!(run("space")["cancelled"], false);
        assert_eq!(run("tab")["visibleFocus"], true);
        assert_eq!(run("lock-blank")["focused"], false);
        assert_eq!(run("enter")["cancelled"], false);
        assert_eq!(run("lock-over")["over"], true);
        assert_eq!(run("lock-down")["focused"], true);
        assert_eq!(run("lock-outside")["cancelled"], false);
        assert_eq!(run("left")["visibleFocus"], true);
        let stopped = run(if task == "organizer" { "space" } else { "lock-click" });
        assert_eq!(stopped["cancelled"], true);
        assert_eq!(stopped["footer"][0], "중단 처리 중...");
        run("release");
    }
    for (task, label) in [
        ("load-archive", "목록을 불러오는 중입니다..."),
        ("load-rename", "목록을 불러오는 중입니다..."),
        ("load-metadata", "메타데이터 분석 중..."),
        ("load-covers", "파일 확인 중 1/3"),
        ("save-cover", "표지 저장 중…"),
        ("save-covers", "표지 저장 중 1/3"),
    ] {
        run(task);
        let state = run("lock-wait");
        assert_eq!(state["footer"][0], label);
        assert_eq!(state["mode"], "Files");
        assert_eq!(state["count"], 0);
        assert_eq!(state["focused"], task != "save-cover");
        if task == "save-cover" {
            assert_eq!(run("tab")["focused"], false);
            assert_eq!(run("enter")["cancelled"], false);
        } else {
            let stopped = run("enter");
            assert_eq!(stopped["cancelled"], true);
            assert_eq!(stopped["footer"][0], if task == "save-covers" { "현재 파일 완료 후 중단합니다" } else { "중단 처리 중..." });
        }
        run("release");
    }
    for (task, label) in [("tags-scan", "검사 중 · 1개 확인"), ("tags-remove", "제거 중 · 1 / 2"), ("tags-add", "추가 중 · 1 / 2")] {
        run(task);
        let state = run("lock-wait");
        assert!(state["current"].as_str().is_some_and(|v| Path::new(v).ends_with("books/CBZ/같은 시리즈 1권.cbz")));
        assert_eq!(state["footer"][0], label);
        assert_eq!(state["stage"], if task == "tags-scan" { "" } else { "수정 결과 검증" });
        assert_eq!(state["canCancel"], true);
        assert_eq!(state["focused"], true);
        assert_eq!(run("tab")["focused"], false);
        assert_eq!(run("space")["cancelled"], false);
        assert_eq!(run("shift-tab")["focused"], true);
        let cancelled = run("enter");
        assert_eq!(cancelled["cancelled"], true);
        assert!(cancelled["footer"][0].as_str().unwrap().starts_with("중단 요청 중"));
        run("release");
    }
    run("tags-preview");
    assert_eq!(run("lock-wait")["canCancel"], false);
    assert_eq!(run("tab")["focused"], false);
    assert_eq!(run("space")["cancelled"], false);
    run("release");
    run("lock-reduced");
    assert_eq!(run("start")["frames"], 1);
    let reduced = run("lock-metadata");
    assert_eq!(reduced["mode"], "Metadata");
    assert_eq!(reduced["versionLabel"], concat!("Version ", env!("CARGO_PKG_VERSION")));
    assert_eq!(reduced["footer"][0], "메타데이터 최적화 중... (12/80)");
    assert_eq!(reduced["footer"][1], reduced["fraction"]);
    run("lock-card");
    complete(&|j|j["frames"]==1 && j["count"]==0 && j["reduced"]==true,&mut run);
    assert_eq!(run("lock-empty")["current"], "");
    assert_eq!(run("enter")["cancelled"], true);
    run("release");
    run("start");
    let mut previous = 0.;
    for (event, message) in [
        ("lock-move-check", "이동 경로 확인 중... (4개)"),
        ("lock-move-copy", "서재 A 라이브러리로 이동 중... (4개)"),
        ("lock-move-verify", "서재 A 라이브러리로 이동 중... (4개)"),
        ("lock-move-place", "서재 A 라이브러리로 이동 중... (2/4개, 50%)"),
        ("lock-move-index", "라이브러리 인덱싱 중..."),
        ("lock-move-refresh", "목록 갱신 중..."),
    ] {
        let progress = run(event);
        assert_eq!(progress["footer"][0], message);
        assert_eq!(progress["footer"][1], progress["fraction"]);
        let value = progress["fraction"].as_f64().unwrap();
        assert!(value > previous && value < 1., "{event}: {progress}");
        previous = value;
    }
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
    assert_eq!(check("restart","no")["restarting"],true);
    assert_eq!(check("escape","idle")["restarting"],false);
    #[cfg(any(target_os="macos",windows))]
    {
        assert_eq!(check("tray","no")["cancelled"],false);
        check("escape","idle");
    }
    let ticket=check("cmd-w","no")["ticket"].clone();
    let repeated=check("duplicate","no");
    assert_eq!(repeated["ticket"],ticket);
    assert_eq!(repeated["restarting"],false);
    assert_eq!(check("enter","idle")["cancelled"],false);
    check("menu","no");
    check("tab","yes");
    assert_eq!(check("escape","idle")["cancelled"],false);
    check("duplicate","no");
    check("left","yes");
    check("enter","waiting");
    assert_eq!(check("duplicate","waiting")["cancelled"],true);
    check("missing-worker","waiting");
    assert_eq!(check("expire","idle")["cancelled"],true);
    check("release","idle");

    // A completed wait must reach the updater. An unavailable worker
    // cancels shutdown and leaves the reader and current app intact.
    check("commit","idle");
    check("menu","no");
    check("tab","yes");
    check("enter","waiting");
    check("missing-worker","waiting");
    assert_eq!(check("release","idle")["handoffFailed"],true);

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
            for (op, expected) in [
                ("resize-main-width", [1280., 754.]),
                ("resize-main-height", [1320., 720.]),
                ("resize-main", [1280., 720.]),
            ] {
                let resized = app.operation(op);
                assert_eq!(resized["viewport"], json!(expected), "{op}");
                let after = app.operation("home");
                assert_eq!(after["viewport"], json!(expected), "{op} after navigation");
                #[cfg(any(target_os = "macos", windows))]
                assert_eq!(after["surface"], json!([expected[0], expected[1] + 32.]), "{op}");
            }
        }else{
            assert_eq!(main["viewport"],json!([1280.,720.]));
        }
        let viewer = app.operation("pdf");
        let reader_size = if round == 2 { [820., 560.] } else { [831., 575.] };
        if round == 0 {
            app.operation("resize-reader");
            assert_eq!(app.operation("first")["viewport"], json!(reader_size));
        } else {
            assert_eq!(viewer["viewport"], json!(reader_size));
        }
        app.operation("close");
        writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
        app.finished();
        let saved:Value=serde_json::from_slice(&fs::read(home.join("app/workspace.json")).unwrap()).unwrap();
        assert_eq!(saved["windows"][0]["normal"]["width"],1280);
        assert_eq!(saved["windows"][0]["normal"]["height"],720);
        assert_eq!(saved["windows"][1]["normal"]["width"], reader_size[0] as i32);
        assert_eq!(saved["windows"][1]["normal"]["height"], reader_size[1] as i32);
        if round == 0 {
            // A workspace saved before the minimum changed must also reopen at 1280 × 720.
            let mut older = saved;
            older["windows"][0]["normal"]["width"] = json!(862);
            older["windows"][0]["normal"]["height"] = json!(598);
            fs::write(home.join("app/workspace.json"), serde_json::to_vec(&older).unwrap()).unwrap();
        } else if round == 1 {
            let mut older = saved;
            older["windows"][1]["normal"]["width"] = json!(760);
            older["windows"][1]["normal"]["height"] = json!(545);
            fs::write(home.join("app/workspace.json"), serde_json::to_vec(&older).unwrap()).unwrap();
        }
    }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_source_select_preserves_the_checked_provider_on_tab_and_keeps_separate_photo_choices() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    for op in ["", "organize-edit", "organize-enter", "organize-check"] { app.operation(op); }
    let mut key = |k: &str| app.operation(&format!("organize-keys-{k}"))["controls"].clone();
    key("focus-edit-author");
    key("enter");
    assert_eq!(key("shift-tab")["control"], "author-source");
    let opened = key("down");
    let bounds = &opened["authorEditor"]["providerBounds"];
    assert_eq!(bounds[2], 170.);
    assert_eq!(bounds[3], 362.);
    assert_eq!(key("pagedown")["authorEditor"]["providerMenu"], 8);
    assert_eq!(key("end")["authorEditor"]["providerMenu"], 9);
    let cancelled = key("tab");
    assert_eq!(cancelled["authorEditor"]["provider"], "all");
    assert_eq!(cancelled["authorEditor"]["query"], true);
    key("shift-tab");
    assert_eq!(key("한")["authorEditor"]["provider"], "cartoon");
    assert_eq!(key("f4")["authorEditor"]["providerMenu"], 8);
    key("home");
    assert_eq!(key("alt-up")["authorEditor"]["provider"], "cartoon");
    assert_eq!(key("shift-tab")["control"], "author-tab");
    assert_eq!(key("right")["authorEditor"]["provider"], "google");
    key("tab");
    assert_eq!(key("alt-down")["authorEditor"]["providerMenu"], 4);
    assert_eq!(key("end")["authorEditor"]["providerMenu"], 10);
    assert_eq!(key("enter")["authorEditor"]["provider"], "naver");
    key("shift-tab");
    assert_eq!(key("left")["authorEditor"]["provider"], "cartoon");
    assert_eq!(key("right")["authorEditor"]["provider"], "naver");
    key("escape");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_tabs_wrap_across_sources_and_photo_commands_return_to_their_trigger() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for op in ["", "organize-edit", "organize-enter", "organize-check"] { app.operation(op); }
    let key = |app: &mut App, k: &str| app.operation(&format!("organize-keys-{k}"))["controls"].clone();
    key(&mut app, "focus-edit-author");
    let search = key(&mut app, "enter");
    assert_eq!(search["authorEditor"]["profileTab"], 1);
    assert_eq!(search["authorEditor"]["query"], true);
    assert_eq!(key(&mut app, "shift-tab")["control"], "author-source");
    assert_eq!(key(&mut app, "space")["authorEditor"]["providerMenu"], 0);
    assert_eq!(key(&mut app, "down")["authorEditor"]["providerMenu"], 1);
    assert_eq!(key(&mut app, "escape")["authorEditor"]["provider"], "all");
    assert_eq!(key(&mut app, "shift-tab")["control"], "author-tab");
    assert_eq!(key(&mut app, "home")["authorEditor"]["profileTab"], 0);
    assert_eq!(key(&mut app, "left")["authorEditor"]["profileTab"], 3);
    assert_eq!(key(&mut app, "right")["authorEditor"]["profileTab"], 0);
    for field in 0..5 { assert_eq!(key(&mut app, "tab")["authorEditor"]["field"], field); }
    assert_eq!(key(&mut app, "escape")["control"], "edit-author");
    key(&mut app, "focus-author-avatar");
    let photo = key(&mut app, "enter");
    assert_eq!(photo["authorEditor"]["provider"], "google");
    assert_eq!(photo["authorEditor"]["query"], true);
    app.operation("organize-author-images");
    key(&mut app, "focus-author-result");
    assert_eq!(key(&mut app, "shift-f10")["authorEditor"]["pictureMenu"], 0);
    assert_eq!(key(&mut app, "up")["authorEditor"]["pictureMenu"], 4);
    assert_eq!(key(&mut app, "up")["authorEditor"]["pictureMenu"], 2);
    assert_eq!(key(&mut app, "escape")["control"], "author-result");
    key(&mut app, "shift-f10");
    let preview = key(&mut app, "enter");
    assert_eq!(preview["authorEditor"]["candidate"], 0);
    assert_eq!(preview["authorEditor"]["photo"], json!([160, 190]));
    let restored = key(&mut app, "escape");
    assert_eq!(restored["control"], "author-avatar");
    assert_eq!(restored["authorPhotoOpacity"], 1.0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn author_biography_resizes_from_its_corner_and_reopens_at_five_lines() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    for action in ["", "organize-edit", "organize-enter", "organize-check", "organize-author-edit"] {
        app.operation(action);
    }
    let drag = |app: &mut App, op: &str| app.operation(&format!("organize-keys-{op}"))["controls"]["authorEditor"].clone();
    let initial = drag(&mut app, "tab");
    assert!((initial["biographyHeight"].as_f64().unwrap() - 132.5).abs() < 0.1);
    assert_eq!(initial["queryLimit"], 200);
    assert_eq!(initial["profileLimits"], json!([1000, 1000, 1000, 1000, 1000]));
    let pressed = drag(&mut app, "bio-press");
    assert_eq!(pressed["biographyDragging"], true, "{pressed}");
    let moving = drag(&mut app, "bio-move");
    assert_eq!(moving["biographyDragging"], true, "{moving}");
    assert!((moving["biographyHeight"].as_f64().unwrap() - 126.5).abs() < 0.1, "{moving}");
    let compact = drag(&mut app, "bio-short");
    assert_eq!(compact["biographyHeight"], 120.0, "{compact}");
    assert_eq!(compact["biographyDragging"], false);
    let pressed = drag(&mut app, "bio-press");
    assert_eq!(pressed["biographyDragging"], true, "{pressed}");
    let taller = drag(&mut app, "bio-tall");
    assert_eq!(taller["biographyHeight"], 152.0, "{taller}");
    assert_eq!(taller["biographyDragging"], false);
    drag(&mut app, "escape");
    app.operation("organize-author-edit");
    let again = drag(&mut app, "tab");
    assert_eq!(again["biographyHeight"], initial["biographyHeight"]);
    assert_eq!(again["field"], initial["field"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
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
    for action in ["organize-author-enable", "organize-author-disable"] {
        let privacy = app.operation("organize-author-auto");
        assert_eq!(privacy["work"]["prefs"]["page"], 6);
        for _ in 0..2 { app.operation("organize-keys-tab"); }
        let draft = app.operation("organize-keys-space");
        assert_eq!(draft["work"]["prefs"]["dirty"], true);
        for _ in 0..2 { app.operation("organize-keys-tab"); }
        assert_eq!(app.operation("organize-keys-enter")["controls"]["menu"], "author-auto");
        let cancelled = app.operation("organize-keys-escape");
        assert_eq!(cancelled["work"]["prefs"]["open"], true);
        assert_eq!(cancelled["work"]["prefs"]["dirty"], true);
        assert_eq!(app.operation("organize-keys-enter")["controls"]["menu"], "author-auto");
        app.operation(action);
        let saved = app.operation("organize-author-cached");
        assert_eq!(saved["work"]["prefs"]["open"], true);
        assert_eq!(saved["work"]["prefs"]["reports"], draft["work"]["prefs"]["reports"]);
        app.operation("organize-keys-escape");
    }
    app.operation("organize-author-edit");
    app.operation("organize-author-find");
    app.operation("organize-author-use");
    assert_eq!(app.operation("organize-author-cancel")["authors"],json!([1,0,0,0]));
    app.operation("organize-author-profile");
    app.operation("organize-author-edit");
    app.operation("organize-author-find");
    app.operation("organize-author-use");
    app.operation("organize-author-edit-result");
    assert_eq!(app.operation("organize-author-save")["authors"], json!([1,1,0,0]));
    app.operation("organize-author-portrait");
    app.operation("organize-author-drop");
    app.operation("organize-author-upload");
    assert_eq!(app.operation("organize-author-crop")["authors"], json!([1,1,0,0]));
    app.operation("organize-author-rotate");
    app.operation("organize-keys-escape");
    app.operation("organize-author-local-photo");
    app.operation("organize-author-file-name");
    app.operation("organize-author-crop");
    app.operation("organize-author-rotate");
    app.operation("organize-author-apply");
    assert_eq!(app.operation("organize-author-rotated")["authors"], json!([1,1,0,0]));
    app.operation("organize-author-file-name");
    assert_eq!(app.operation("organize-author-save")["authors"],json!([1,1,1,1]));
    app.operation("organize-author-edit");
    app.operation("organize-author-web");
    app.operation("organize-author-stale");
    app.operation("organize-author-web");
    app.operation("organize-author-replace");
    app.operation("organize-author-cancel");
    app.operation("organize-author-replace");
    assert_eq!(app.operation("organize-author-keep")["authors"],json!([1,1,1,1]));
    app.operation("organize-author-kept");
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

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn collection_picker_keeps_the_name_and_delete_confirmation_visible_at_large_scale() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    app.operation("");
    app.operation("appearance-japanese");
    app.operation("organize-choose");
    for op in ["organize-new", "organize-list-second", "organize-list-long"] {
        app.operation(op);
        app.operation("organize-enter");
    }
    app.operation("organize-keys-escape");
    app.operation("organize-choose");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let full = key("tab");
    let initial_height = full["collectionScroll"][0].as_f64().unwrap();
    assert!((195.0..=300.).contains(&initial_height), "{initial_height}");
    assert_eq!(key("bar-collection-rename")["collection"][1], 1);
    let label = key("bar-collection-label");
    assert_eq!(label["collectionField"], true);
    assert_eq!(label["collectionSelected"], false);
    assert_eq!(key("tab")["control"], "list-save");
    assert_eq!(key("shift-tab")["collectionSelected"], true);
    let delete = key("bar-collection-trash");
    assert_eq!(delete["collection"], json!([null, 1, 0]));
    let scroll = &delete["collectionScroll"];
    assert!((70.0..initial_height).contains(&scroll[0].as_f64().unwrap()), "{scroll}");
    assert!(scroll[1].as_f64().unwrap() > 0., "{scroll}");
    assert_eq!(scroll[3], 0., "only the list should scroll: {scroll}");
    assert_eq!(key("bar-undo-delete")["collection"], json!([null, 1, null]));
    let last = key("shift-tab");
    assert_eq!(last["control"], "delete-list");
    assert_eq!(last["row"], 2);
    assert_eq!(key("tab")["collectionField"], true);
    assert_eq!(key("bar-undo-edit")["collection"], json!([null, null, null]));
    assert_eq!(key("tab")["control"], "close-list");
    assert_eq!(key("shift-tab")["collectionField"], true);
    assert_eq!(key("escape")["menu"], "none");
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn collection_manager_tabs_through_visible_actions_and_restores_the_toolbar() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for populated in [false, true] {
        if populated {
            app.operation("organize-choose");
            app.operation("organize-new");
            app.operation("organize-enter");
            app.operation("organize-keys-escape");
        }
        let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
        key("empty-collections");
        let open = key("bar-collection-manage");
        assert_eq!(open["menu"], "new");
        assert_eq!(open["control"], "close");
        if populated {
            assert_eq!(key("tab")["control"], "rename-list");
            assert_eq!(key("tab")["control"], "delete-list");
        }
        assert_eq!(key("tab")["collectionField"], true);
        assert_eq!(key("tab")["control"], "close-list");
        assert_eq!(key("tab")["collectionRoot"], true);
        assert_eq!(key("bar-leave")["collectionOutline"], true);
        let close = key("tab");
        assert_eq!(close["control"], "close");
        assert_eq!(close["collectionOutline"], false);
        assert_eq!(key("escape")["control"], "new-list");
        assert_eq!(key("tab")["control"], "search-go");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn collection_context_and_shortcuts_open_the_selected_list_without_changing_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    for op in ["organize-choose", "organize-new", "organize-enter", "organize-keys-escape", "organize-keys-empty-collections"] {
        app.operation(op);
    }
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("cover-context")["main"], true);
    assert!(key("down")["row"].is_null());
    assert_eq!(key("tab")["menu"], "collection-menu");
    assert_eq!(key("shift-tab")["main"], true);
    assert_eq!(key("escape")["selection"], 1);
    for (action, editing) in [("bar-list-edit", true), ("bar-list-remove", false), ("shift-r", true),
        ("backspace", false), ("delete", false)] {
        key(if action.starts_with("bar-") { "cover-context" } else { "cover-select" });
        let dialog = key(action);
        assert_eq!(dialog["control"], "close", "{action}");
        let expected = if editing { json!([0, 0, null]) } else { json!([0, null, 0]) };
        assert_eq!(dialog["collection"], expected, "{action}");
        assert_eq!(key("escape")["selection"], 1);
        if action.starts_with("bar-") {
            assert_eq!(key("tab")["control"], "build-version", "{action}");
        } else {
            assert_eq!(key("tab")["shelfStatus"]["letter"], 0, "{action}");
        }
    }
    key("cover-context");
    assert_eq!(key("bar-list-open")["menu"], "none");
    assert_eq!(key("shift-tab")["control"], "item-scale");
    assert_eq!(key("tab")["control"], "build-version");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn collection_picker_arrows_start_from_the_focused_unselected_row() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for op in ["organize-choose", "organize-new", "organize-enter", "organize-list-second", "organize-enter",
        "organize-keys-escape", "organize-choose"] {
        app.operation(op);
    }
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    for (name, index) in [("pick-list", 0), ("rename-list", 0), ("delete-list", 0), ("pick-list", 1)] {
        let focus = key("tab");
        assert_eq!(focus["control"], name);
        assert_eq!(focus["row"], index);
        assert_eq!(focus["collection"][0], Value::Null);
    }
    assert_eq!(key("down")["collection"][0], 0);
    assert_eq!(key("tab")["control"], "rename-list");
    assert_eq!(key("tab")["control"], "delete-list");
    let next = key("tab");
    assert_eq!(next["control"], "rename-list");
    assert_eq!(next["row"], 1);
    assert_eq!(next["collection"][0], 0);
    assert_eq!(key("escape")["menu"], "none");
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn collection_picker_separates_selection_edit_and_delete_and_tabs_as_a_radio_group() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    assert_eq!(app.operation("")["stage"], "dashboard");
    assert_eq!(app.operation("organize-choose")["controls"]["control"], "close");
    app.operation("organize-new");
    app.operation("organize-enter");
    app.operation("organize-list-second");
    assert_eq!(app.operation("organize-enter")["controls"]["collection"], json!([1, null, null]));
    app.operation("organize-list-edit");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "delete-list");
    assert_eq!(app.operation("organize-keys-enter")["controls"]["collection"], json!([1, 0, 0]));
    for target in ["pick-list", "rename-list", "delete-list", "confirm-delete-list", "cancel-delete-list"] {
        assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], target);
    }
    assert_eq!(app.operation("organize-keys-enter")["controls"]["collection"], json!([1, 0, null]));
    app.operation("organize-list-verify");
    let field = app.operation("organize-keys-tab");
    assert_eq!(field["controls"]["collectionField"], true);
    assert_eq!(field["controls"]["collectionSelected"], true);
    let click = app.operation("organize-keys-bar-collection-field");
    assert_eq!(click["controls"]["collectionField"], true);
    assert_eq!(click["controls"]["collectionSelected"], false);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "list-save");
    let padding = app.operation("organize-keys-bar-collection-padding");
    assert_eq!(padding["controls"]["collectionField"], true);
    assert_eq!(padding["controls"]["collectionSelected"], false);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "list-save");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["collectionSelected"], true);
    for target in ["delete-list", "rename-list", "pick-list"] {
        let step = app.operation("organize-keys-shift-tab");
        assert_eq!(step["controls"]["control"], target);
        assert_eq!(step["controls"]["row"], 1);
    }
    assert_eq!(app.operation("organize-keys-down")["controls"]["collection"], json!([0, 0, null]));
    assert_eq!(app.operation("organize-keys-left")["controls"]["collection"], json!([1, 0, null]));
    app.operation("organize-keys-escape");
    assert_eq!(app.operation("organize-choose")["controls"]["collection"], json!([null, null, null]));
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "pick-list");
    assert_eq!(app.operation("organize-keys-space")["controls"]["collection"], json!([0, null, null]));
    app.operation("organize-add");
    let repeat = app.operation("organize-choose");
    assert_eq!(repeat["controls"]["control"], "close");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["collectionRoot"], true);
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "close-list");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["collectionRoot"], true);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "close");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "pick-list");
    app.operation("organize-keys-space");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "close");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["collectionRoot"], true);
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "add-members");
    assert_eq!(app.operation("organize-keys-enter")["controls"]["collectionNotice"], true);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn unpinning_favorites_keeps_folders_and_returns_to_the_correct_tab_stop() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for action in ["delete", "backspace", "bar-context-unpin"] {
        app.operation("root");
        let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"))["controls"].clone();
        let pinned = key("bar-path-favorite");
        assert_eq!(pinned["favoriteCount"], 1);
        assert_eq!(pinned["noticeVisible"], false);
        assert_eq!(key("tab")["control"], "rescan");
        assert_eq!(key("shift-tab")["control"], "fav");
        if action == "delete" {
            assert_eq!(key("enter")["favoriteCount"], 0);
            assert_eq!(key("tab")["control"], "rescan");
            assert_eq!(key("shift-tab")["control"], "fav");
            assert_eq!(key("space")["favoriteCount"], 1);
            assert_eq!(key("shift-tab")["address"], true);
            key("escape");
        }
        assert_eq!(key("favorites")["sidebar"]["browse"]["matches"], 1);
        let context = action == "bar-context-unpin";
        assert_eq!(key(if context { "cover-context" } else { "cover-select" })["selection"], 1);
        let unpinned = key(action);
        assert_eq!(unpinned["selection"], 0);
        assert_eq!(unpinned["favoriteCount"], 0);
        assert_eq!(unpinned["noticeVisible"], false);
        if context {
            assert_eq!(key("tab")["control"], "build-version");
        } else {
            assert_eq!(unpinned["main"], true);
        }
        assert!(home.path().join("books/coast.pdf").is_file());
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn recent_removal_targets_only_the_active_book_and_local_read_status_survives_restart() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    assert_eq!(app.operation("")["stage"], "dashboard");
    assert_eq!(app.operation("organize-local-read")["finished"], 2);
    assert_eq!(app.operation("organize-recent-pair")["count"], 2);
    assert_eq!(app.operation("organize-key-backspace")["count"], 1);
    assert_eq!(app.operation("organize-history")["count"], 1);
    assert_eq!(app.operation("organize-key-escape")["count"], 1);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    let mut app = launch();
    assert_eq!(app.operation("")["stage"], "dashboard");
    assert_eq!(app.operation("organize-history")["count"], 1);
    assert_eq!(app.operation("organize-history-clear")["count"], 0);
    app.operation("organize-local-read");
    assert_eq!(app.operation("organize-local-reset")["finished"], 0);
    assert_eq!(app.operation("organize-history")["count"], 2);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn collection_parent_restores_the_filtered_shelf_but_the_sidebar_opens_a_fresh_list() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for op in ["", "organize-choose", "organize-new", "organize-enter", "organize-add"] {
        app.operation(op);
    }
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    key("collections");
    key("cover-select");
    assert_eq!(key("bar-selection-actions")["control"], "actions");
    assert_eq!(key("down")["control"], "actions");
    let next = key("tab");
    assert_eq!(next["menu"], "collection-menu");
    assert_eq!(next["control"], "new-list");
    assert_eq!(key("tab")["control"], "search-go");
    let history = key("tab");
    assert_eq!(history["queryPopup"], true);
    assert_eq!(history["menu"], "collection-menu");
    let dismissed = key("escape");
    assert_eq!(dismissed["queryPopup"], false);
    assert_eq!(dismissed["search"], true);
    assert_eq!(dismissed["menu"], "collection-menu");
    key("shift-tab");
    key("shift-tab");
    let trigger = key("shift-tab");
    assert_eq!(trigger["control"], "actions");
    assert_eq!(trigger["hint"], false);
    assert_eq!(key("escape")["control"], "actions");
    assert_eq!(key("enter")["control"], "actions");
    assert_eq!(key("bar-list-open")["menu"], "none");
    assert_eq!(key("shift-tab")["control"], "detail-handle");
    assert_eq!(key("tab")["control"], "build-version");
    for back in ["bar-nav-up", "alt-up"] {
        assert_eq!(key("collections")["selection"], 0);
        assert_eq!(key("ctrl-f")["search"], true);
        key("collection-query");
        assert_eq!(key("enter")["details"]["query"], "주말");
        assert_eq!(key("escape")["search"], true);
        assert_eq!(key("tab")["control"], "search-clear");
        assert_eq!(key("tab")["control"], "search-history");
        let mut next = key("tab");
        for _ in 0..6 {
            if next["main"] == true { break; }
            next = key("tab");
        }
        assert_eq!(next["main"], true, "{next}");
        assert_eq!(key("home")["selection"], 0);
        assert_eq!(key("down")["selection"], 1);
        assert_eq!(key("end")["active"], 0);
        let inside = key("enter");
        assert_eq!(inside["sidebar"]["browse"]["matches"], 2);
        assert_eq!(inside["details"]["query"], "");
        let returned = key(back);
        assert_eq!(returned["details"]["query"], "주말");
        assert_eq!(returned["sidebar"]["browse"]["matches"], 1);
        assert_eq!(returned["selection"], 1);
        if back == "bar-nav-up" {
            assert_eq!(returned["main"], false);
            assert_eq!(key("shift-tab")["main"], true);
        }
        key("favorites");
        let fresh = key("collections");
        assert_eq!(fresh["details"]["query"], "");
        assert_eq!(fresh["selection"], 0);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn collection_keeps_valid_entries_and_retries_only_the_missing_book() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let books = home.path().join("books");
    let mut app = launch();
    app.operation("");
    app.operation("organize-choose");
    app.operation("organize-new");
    app.operation("organize-enter");
    let epub = books.join("walk.epub");
    let parked = home.path().join("parked.epub");
    fs::rename(&epub, &parked).unwrap();
    let first = app.operation("organize-add");
    assert_eq!(first["controls"]["membership"], "신규 1개 · 이미 등록 0개 · 실패 1개");
    let mut add_again = || {
        for _ in 0..12 {
            if app.operation("organize-keys-tab")["controls"]["control"] == "add-members" {
                return app.operation("organize-keys-enter");
            }
        }
        panic!("collection add action was not focusable");
    };
    assert_eq!(add_again()["controls"]["membership"], "신규 0개 · 이미 등록 1개 · 실패 1개");
    fs::rename(&parked, &epub).unwrap();
    assert_eq!(add_again()["controls"]["membership"], "신규 1개 · 이미 등록 1개 · 실패 0개");
    app.operation("organize-keys-escape");
    assert_eq!(app.operation("organize-open")["count"], 2);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert_eq!(app.operation("organize-add")["stats"][2], 1);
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
    assert_eq!(app.operation("organize-add-duplicate")["count"], 2);
    assert_eq!(app.operation("organize-exclude")["count"], 1);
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
fn metadata_tree_pages_the_real_viewport_and_keeps_focus_clear_of_the_group_header() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| { cmd.env("BM_WIDTH", "808").env("BM_HEIGHT", "590"); });
    for i in 0..10 {
        fs::write(home.path().join(format!("books/serial{i}.txt")), format!("본문 {i}")).unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut run = |key: &str| app.operation(&format!("organize-keys-{key}"));
    run("scroll-full");
    run("book");
    run("ctrl-a");
    assert_eq!(run("bar-batch-metadata")["work"]["metadata"]["rows"], 13);
    run("focus-meta-select-all");
    assert_eq!(run("tab")["controls"]["control"], "meta-fold-all");
    assert_eq!(run("tab")["controls"]["control"], "meta-summary-cover");
    assert_eq!(run("tab")["work"]["metadata"]["treePanel"], true);
    let bottom = run("end");
    let scroll = &bottom["work"]["metadata"]["treeScroll"];
    let value = |s: &serde_json::Value, k: &str| s[k].as_f64().unwrap();
    let height = value(scroll, "height");
    let max = value(scroll, "content") - height;
    assert!(max > height && (value(scroll, "top") - max).abs() < 1.);
    assert_scroll_frames(&bottom, 0., max);
    let back = run("pageup");
    let target = value(&back["work"]["metadata"]["treeScroll"], "top");
    assert!((target - (max - height * 0.875)).abs() < 1.);
    assert_scroll_frames(&back, max, target);
    run("scroll-reduced");
    let jumped = run("home");
    assert_eq!(jumped["work"]["metadata"]["treeScroll"]["top"].as_f64(), Some(0.));
    assert!(jumped["work"]["scrollFrames"].as_array().unwrap().is_empty());
    run("scroll-full");
    let mut step = |key: &str| run(key)["work"]["metadata"].clone();
    step("tab");
    for (index, key) in (1..=12).map(|i| (i, "tab")).chain((1..12).rev().map(|i| (i, "shift-tab"))) {
        let row = step(key);
        assert_eq!(row["treeCursor"], index);
        assert_eq!(row["current"], 0);
        let area = &row["treeScroll"];
        let top = value(area, "cursorTop");
        assert!(top >= value(area, "header") + 9. && top + value(area, "file") <= height + 1., "{area}");
    }
    let scrolled = step("down");
    assert_eq!(scrolled["treeCursor"], 1);
    assert_eq!(scrolled["current"], 0);
    assert_eq!(value(&scrolled["treeScroll"], "top"), 40.);
    assert_eq!(value(&step("up")["treeScroll"], "top"), 0.);
    for key in ["left", "right", "delete", "x", "c", "enter"] {
        let kept = step(key);
        assert_eq!(kept["treeCursor"], 1);
        assert_eq!(kept["current"], 0);
        assert_eq!(kept["rows"], 13);
    }
    assert_eq!(step("shift-tab")["treeCursor"], 0);
    assert_eq!(step("down")["current"], 1);
    assert_eq!(step("down")["treeCursor"], 0);
    let collapsed = step("space");
    assert_eq!(collapsed["rows"], 1);
    assert_eq!(collapsed["treePanel"], true);
    assert_eq!(collapsed["checked"], 12);
    assert_eq!(step("enter")["rows"], 1);
    assert_eq!(step("right")["rows"], 13);
    assert_eq!(step("down")["current"], 0);
    assert_eq!(step("left")["rows"], 1);
    assert_eq!(step("bar-meta-dir")["treePanel"], true);
    assert_eq!(step("tab")["treeCursor"], 0);
    assert_eq!(step("enter")["rows"], 1);
    assert_eq!(step("bar-meta-toggle")["checked"], 0);
    assert_eq!(step("right")["rows"], 13);
    assert_eq!(step("down")["current"], 0);
    assert_eq!(step("down")["current"], 1);
    assert_eq!(step("space")["checked"], 12);
    let fold = step("tab");
    assert_eq!(fold["treePanel"], false);
    if fold["queueButtons"][2].is_array() { step("tab"); }
    assert_eq!(step("tab")["treePanel"], true);
    let removed = step("delete");
    assert_eq!(removed["current"], 1);
    assert_eq!(removed["treePanel"], true);
    assert_eq!(step("up")["current"], 0);
    assert_eq!(step("tab")["treeCursor"], 0);
    assert_eq!(step("down")["current"], 1);
    assert_eq!(step("delete")["treeFocused"], true);
    assert_eq!(step("up")["current"], 0);
    assert_eq!(step("bar-meta-toggle")["checked"], 0);
    assert_eq!(step("bar-meta-check")["checked"], 1);
    assert_eq!(step("bar-meta-second")["current"], 1);
    assert_eq!(step("down")["current"], 2);
    let removed = step("bar-work-remove");
    assert_eq!(removed["current"], 1);
    assert_eq!(removed["treeFocused"], false);
    let previous = step("shift-tab");
    assert_eq!(previous["treeFocused"], true);
    assert_eq!(previous["treeCursor"], 1);
    assert_eq!(step("tab")["treeCursor"], 2);
    assert_eq!(step("space")["checked"], 1);
    assert_eq!(step("bar-work-remove")["current"], 1);
    assert_eq!(step("tab")["treeCursor"], 2);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_reset_and_group_removal_default_to_cancel_and_keep_the_tree() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(step);
    }
    let mut step = |key: &str| {
        let op = if key == "group" { "organize-meta-group".into() } else { format!("organize-keys-{key}") };
        app.operation(&op)
    };
    let reset = step("bar-meta-reset");
    assert_eq!(reset["work"]["menu"], "MetaReset");
    assert_eq!(reset["controls"]["control"], "meta-close");
    assert_eq!(step("enter")["controls"]["control"], "meta-action");
    assert_eq!(step("group")["work"]["metadata"]["group"], 0);
    for cancel in ["escape", "enter"] {
        assert_eq!(step("delete")["controls"]["control"], "meta-close");
        let kept = step(cancel);
        assert_eq!(kept["work"]["menu"], "None");
        assert_eq!(kept["work"]["queues"][2][0], 2);
        assert_eq!(kept["work"]["metadata"]["treeFocused"], true);
    }
    assert_eq!(step("delete")["work"]["menu"], "MetaRemove(0)");
    assert_eq!(step("tab")["controls"]["control"], "meta-confirm");
    assert_eq!(step("enter")["work"]["queues"][2][0], 0);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert!(home.path().join("books/walk.epub").is_file());
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn series_matching_shows_the_outcome_without_opening_results_or_losing_drafts() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(step);
    }
    for (op, status) in [
        ("series", "시리즈 자동 매칭을 적용했습니다."),
        ("series-empty", "자동 매칭 결과가 없습니다."),
        ("series-failed", "검색 응답을 받지 못했습니다."),
    ] {
        let state = app.operation(&format!("organize-meta-api-{op}"));
        let work = &state["work"];
        let metadata = &work["metadata"];
        assert_eq!(work["menu"], "None");
        assert_eq!(metadata["status"], status);
        assert_eq!(metadata["search"]["batchWriter"], "강물, 고은");
        assert_eq!(metadata["search"]["title"], "coast");
        assert_eq!(metadata["search"]["batchTitle"], "해안의 풍경 1");
        assert_eq!(metadata["draft"], true);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn first_drag_selects_the_address_and_an_existing_searchable_caption() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-gesture-field-address");
    let address = app.operation("organize-keys-bar-leave");
    let selected = &address["controls"]["pathSelection"];
    assert_eq!(selected[0], 0);
    assert!((1..10).contains(&selected[1].as_u64().unwrap()), "{selected}");
    for op in ["tab", "book", "shift-right", "bar-batch-metadata", "scroll-reduced", "bar-meta-publish", "bar-meta-publisher"] {
        app.operation(&format!("organize-keys-{op}"));
    }
    app.operation("organize-meta-type-publisher");
    app.operation("organize-keys-tab");
    let dragged = app.operation("organize-gesture-field-publisher");
    let metadata = &dragged["work"]["metadata"];
    assert_eq!(metadata["optionInput"], "나래출판");
    let selection = &metadata["optionSelection"];
    assert_eq!(selection[0], 0);
    assert!((1..4).contains(&selection[1].as_u64().unwrap()), "{selection}");
    app.operation("organize-keys-tab");
    let pressed = app.operation("organize-keys-bar-meta-publisher");
    assert_eq!(pressed["work"]["metadata"]["optionSelection"], json!([0, 4]));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_first_drag_handles_a_fast_reverse_selection_and_a_held_mouse() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for op in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(op);
    }
    let reverse = app.operation("organize-gesture-field-meta-reverse");
    let selection = &reverse["work"]["metadata"]["selection"];
    assert_eq!(selection[1], 0);
    assert!((1..5).contains(&selection[0].as_u64().unwrap()), "{selection}");
    let idle = app.operation("organize-keys-bar-leave");
    assert_eq!(&idle["work"]["metadata"]["selection"], selection);
    app.operation("organize-keys-shift-tab");
    let press = app.operation("organize-gesture-field-meta-press");
    assert_eq!(press["work"]["metadata"]["fieldFocused"], true);
    assert_eq!(press["work"]["metadata"]["selection"], json!([0,0]));
    let quick = app.operation("organize-gesture-field-meta-quick-release");
    assert_eq!(quick["work"]["metadata"]["selection"], json!([0,5]));
    app.operation("organize-keys-shift-tab");
    app.operation("organize-gesture-field-meta-press");
    let released = app.operation("organize-gesture-field-meta-release");
    assert_eq!(released["work"]["metadata"]["selection"], json!([0,5]));
    assert_eq!(released["work"]["metadata"]["draft"], false);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_queue_keeps_the_current_book_while_folding_and_zooming_the_cover() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    for op in ["", "appearance-english", "root", "organize-keys-book", "organize-keys-shift-right"] {
        app.operation(op);
    }
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"));
    let start = key("bar-batch-metadata");
    let queue = &start["work"]["metadata"];
    assert_eq!(queue["toolbarCheck"], false);
    let b = &queue["queueButtons"];
    assert_eq!(b[0][2], b[1][2]);
    assert_eq!(b[0][3], b[1][3]);
    assert!(b[0][0].as_f64().unwrap() + b[0][2].as_f64().unwrap() < b[1][0].as_f64().unwrap());
    assert!(b[2].is_array() && b[3].is_array(), "{b}");
    let query = &queue["queryBounds"];
    assert!(query[2].as_f64().unwrap() >= 100.);
    assert!(query[0].as_f64().unwrap() + query[2].as_f64().unwrap() < b[3][0].as_f64().unwrap());
    for button in queue["actionButtons"].as_array().unwrap().iter().filter(|b| !b.is_null()) {
        assert!(button[0].as_f64().unwrap() + button[2].as_f64().unwrap() <= 1280.);
    }
    let folded = key("bar-meta-fold");
    let queue = &folded["work"]["metadata"];
    assert_eq!(queue["rows"], 1);
    assert_eq!(queue["allClosed"], true);
    assert_eq!(queue["current"], 0);
    assert_eq!(key("bar-meta-toggle")["work"]["metadata"]["checked"], 0);
    assert_eq!(key("tab")["controls"]["control"], "meta-fold-all");
    let expanded = key("space");
    assert_eq!(expanded["work"]["metadata"]["rows"], 3);
    assert_eq!(expanded["work"]["metadata"]["checked"], 0);
    let focused = key("tab");
    assert_eq!(focused["controls"]["control"], "meta-summary-cover");
    let origin = check_cover_origin(&focused);
    let zoomed = key("enter");
    assert_eq!(zoomed["controls"]["coverOrigin"], origin);
    assert_eq!(zoomed["poster"], json!([0,1,1]));
    assert_eq!(zoomed["controls"]["coverFocus"], 0);
    assert_eq!(key("right")["poster"], json!([0,1,1]));
    assert_eq!(key("escape")["controls"]["control"], "meta-summary-cover");
    let clicked = key("bar-meta-summary-cover");
    assert_eq!(clicked["poster"], json!([0,1,1]));
    assert_eq!(clicked["controls"]["coverOrigin"], origin);
    assert_eq!(key("escape")["work"]["metadata"]["current"], 0);
    assert_eq!(key("bar-meta-next")["work"]["metadata"]["current"], 1);
    assert_eq!(key("bar-meta-summary-cover")["poster"], json!([0,1,1]));
    assert_eq!(key("escape")["work"]["metadata"]["current"], 1);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_exact_search_keeps_only_the_full_title_and_preserves_the_unsent_query() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    for op in ["", "appearance-english", "root", "organize-keys-book", "organize-keys-shift-right",
        "organize-keys-bar-batch-metadata"] {
        app.operation(op);
    }
    let mut metadata = |op: &str| app.operation(&format!("organize-{op}"))["work"]["metadata"].take();
    assert_eq!(metadata("keys-bar-meta-exact")["search"]["exact"], true);
    let exact = metadata("meta-api-exact");
    assert_eq!(exact["results"], 1);
    assert_eq!(exact["search"]["index"], 0);
    assert_eq!(exact["search"]["next"], true);
    metadata("meta-type-query");
    let all = metadata("keys-bar-meta-result-exact");
    assert_eq!(all["results"], 4);
    assert_eq!(all["search"]["index"], 1);
    assert_eq!(all["search"]["searchTerm"], "톰 소여");
    assert_eq!(all["queryText"], "Sample");
    metadata("keys-ctrl-f");
    metadata("keys-tab");
    metadata("keys-tab");
    let exact = metadata("keys-space");
    assert_eq!(exact["results"], 1);
    assert_eq!(exact["search"]["exact"], true);
    assert_eq!(exact["search"]["searchTerm"], "톰 소여");
    assert_eq!(metadata("keys-escape")["search"]["exact"], true);
    assert_eq!(metadata("keys-bar-meta-exact")["search"]["exact"], false);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_preview_tabs_center_hidden_tags_and_keep_visible_ones_in_place() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let mut app = launch();
    for op in ["", "appearance-english", "root", "organize-keys-book", "organize-keys-shift-right",
        "organize-keys-bar-batch-metadata", "organize-meta-api-results"] {
        app.operation(op);
    }
    let mut key = |key: &str| {
        let state = app.operation(&format!("organize-keys-{key}"));
        (state["controls"]["control"].clone(), state["work"]["metadata"]["search"].clone(), state["controls"]["hint"].clone())
    };
    for _ in 0..9 { key("tab"); }
    assert_eq!(key("tab").0, "translate-selection");
    let (_, tag, hint) = key("tab");
    assert_eq!(hint, false);
    assert_eq!(tag["focusedTag"], 0);
    let limit = tag["cardLimit"].as_f64().unwrap();
    let top = tag["cardTop"].as_f64().unwrap();
    assert!(top > limit * 0.6 && top <= limit, "{tag}");
    assert_eq!(tag["resultsTop"], 0.);
    assert_eq!(key("shift-tab").1["cardTop"], 0.);
    assert_eq!(key("end").1["cardTop"], limit);
    let (_, visible, hint) = key("tab");
    assert_eq!(visible["cardTop"], limit);
    assert_eq!(hint, true);
    assert_eq!(key("home").1["cardTop"], 0.);
    let (_, second, hint) = key("tab");
    assert_eq!(hint, false);
    assert_eq!(second["focusedTag"], 1);
    assert_eq!(second["cardTop"], top);
    assert_eq!(key("down").1["cardTop"], 0.);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_title_buttons_keep_the_query_cursor_separate_from_the_result_list() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for op in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata",
        "organize-meta-api-results"] {
        app.operation(op);
    }
    let mut step = |key: &str| {
        let op = if key == "titles" { "organize-meta-api-titles".to_owned() } else { format!("organize-keys-{key}") };
        let state = app.operation(&op);
        assert_eq!(state["work"]["menu"], "MetaSearch");
        let meta = &state["work"]["metadata"];
        (state["controls"]["control"].clone(), meta["search"].clone(), meta["queryText"].clone(), meta["queryFocused"].clone())
    };
    assert_eq!(step("titles").1["candidateCell"][3], 35.);
    assert_eq!(step("up").1["assist"]["selected"], 2);
    assert_eq!(step("tab").1["candidateFocus"], 0);
    assert_eq!(step("tab").1["candidateFocus"], 1);
    for (key, index) in [("down", 1), ("down", 2), ("up", 1)] {
        let (_, result, ..) = step(key);
        assert_eq!(result["candidateFocus"], 1);
        assert_eq!(result["assist"]["selected"], 2);
        assert_eq!(result["index"], index);
    }
    assert_eq!(step("enter").2, "Song of the Sea");
    assert_eq!(step("tab").0, "query-close-top");
    step("titles");
    step("tab");
    assert_eq!(step("escape").1["assist"]["candidates"], 0);
    assert_eq!(step("tab").0, "query-close-top");
    step("titles");
    step("up");
    assert_eq!(step("enter").2, "바다의 노래");
    assert_eq!(step("tab").0, "meta-preferences");
    step("titles");
    step("tab");
    assert_eq!(step("space").2, "海の歌");
    step("titles");
    step("bar-meta-candidate-over");
    let (_, result, term, focused) = step("bar-meta-candidate");
    assert_eq!(term, "Song of the Sea");
    assert_eq!(focused, true);
    assert_eq!(result["assist"]["candidates"], 0);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_results_restore_the_source_filters_and_cover_without_losing_the_hit() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(step);
    }
    let mut source = None;
    let mut step = |key: &str| {
        let op = if key.starts_with("api-") { format!("organize-meta-{key}") } else { format!("organize-keys-{key}") };
        let state = app.operation(&op);
        if key == "bar-meta-result-cover-over" {
            source = Some(check_cover_origin(&state));
        } else if let Some(bounds) = &source {
            assert_eq!(&state["controls"]["coverOrigin"], bounds, "{key}");
            if key == "escape" {
                assert_eq!(check_cover_origin(&state), *bounds);
                source = None;
            }
        }
        let metadata = &state["work"]["metadata"];
        (state["work"]["menu"].clone(), state["controls"]["control"].clone(), metadata["search"].clone(),
            metadata["queryFocused"].clone(), metadata["querySelected"].clone())
    };
    assert_eq!(step("api-partial").0, "MetaSearch");
    assert_eq!(step("tab").1, "metadata-search-errors");
    for name in ["down", "up", "end", "home"] {
        let (_, focus, result, ..) = step(name);
        assert_eq!(focus, "metadata-search-errors");
        assert_eq!(result["index"], 0);
    }
    assert_eq!(step("tab").1, "query-close-top");
    step("escape");
    for (name, message) in [
        ("api-failure", "모든 API 검색에 실패했습니다."),
        ("api-empty", "검색 결과가 없습니다."),
        ("api-single", "요청을 처리할 수 없습니다."),
        ("api-missing-key", "환경설정에서 API 키를 입력해주세요."),
        ("api-filtered", "설정한 조건으로 이 페이지의 결과가 모두 숨겨졌습니다."),
    ] {
        let (menu, _, search, ..) = step(name);
        assert_eq!(menu, "MetaSearch");
        assert_eq!(search["status"], message);
        assert_eq!(step("tab").1, "query-close-top");
        assert_eq!(step("c").0, "MetaSearch");
        assert_eq!(step("shift-tab").1, "query-close");
        assert_eq!(step("shift-tab").1, "api-cache");
        if name == "api-single" { assert_eq!(step("shift-tab").1, "api-open-search"); }
        if name != "api-filtered" { assert_eq!(step("shift-tab").1, "identify-local"); }
        step("escape");
    }
    assert_eq!(step("api-results").0, "MetaSearch");
    assert_eq!(step("shift-tab").1, "query-apply");
    assert_eq!(step("shift-tab").1, "query-close");
    assert_eq!(step("shift-tab").1, "api-cache");
    assert_eq!(step("enter").0, "MetaSearch");
    assert_eq!(step("tab").1, "query-close");
    assert_eq!(step("tab").1, "query-apply");
    assert_eq!(step("tab").1, "query-close-top");
    assert_eq!(step("tab").1, "api-source");
    let input = step("tab");
    assert_eq!(input.3, true);
    assert_eq!(input.4, true);
    step("left");
    let caret = step("down");
    assert_eq!(caret.2["index"], 0);
    assert_eq!(caret.3, true);
    assert_eq!(step("ctrl-f").4, false);
    assert_eq!(step("tab").1, "meta-preferences");
    assert_eq!(step("tab").1, "meta-result-exact");
    assert_eq!(step("tab").1, "meta-query");
    assert_eq!(step("tab").1, "identify-local");
    assert_eq!(step("tab").1, "api-hit");
    let paged = step("pagedown").2;
    assert_eq!(paged["index"], 0);
    assert!(paged["resultsTop"].as_f64().unwrap() > 0.);
    assert_eq!(paged["next"], true);
    assert_eq!(step("pageup").2["resultsTop"].as_f64().unwrap(), 0.);
    let down = step("down");
    assert_eq!(down.1, "api-hit");
    assert_eq!(down.2["index"], 1);
    assert_eq!(down.2["focusedHit"], 0);
    assert_eq!(step("alt-up").2["index"], 0);
    assert_eq!(step("shift-down").2["index"], 1);
    let forward = step("tab");
    assert_eq!(forward.1, "query-close-top");
    assert_eq!(forward.2["index"], 1);
    assert_eq!(step("shift-tab").1, "query-apply");
    for _ in 0..7 { step("tab"); }
    assert_eq!(step("tab").2["focusedHit"], 1);
    assert_eq!(step("up").2["index"], 0);
    let reverse = step("shift-tab");
    assert_eq!(reverse.1, "query-apply");
    assert_eq!(reverse.2["index"], 0);
    for _ in 0..7 { step("tab"); }
    assert_eq!(step("tab").2["focusedHit"], 0);
    assert_eq!(step("down").2["index"], 1);
    assert_eq!(step("enter").2["index"], 0);
    assert_eq!(step("tab").1, "api-page");
    assert_eq!(step("shift-tab").2["focusedHit"], 0);
    assert_eq!(step("shift-tab").1, "identify-local");
    assert_eq!(step("shift-tab").1, "meta-query");
    assert_eq!(step("shift-tab").1, "meta-result-exact");
    assert_eq!(step("shift-tab").1, "meta-preferences");
    assert_eq!(step("down").1, "meta-preferences");
    for _ in 0..8 { step("down"); }
    let selected = step("down").2;
    assert_eq!(selected["index"], 10);
    assert!(selected["resultsTop"].as_f64().unwrap() > 0.);
    let (menu, button, retained, ..) = step("bar-meta-result-label");
    assert_eq!(menu, "MetaSearch");
    assert_eq!(button, "api-source");
    assert_eq!(retained["choice"], selected["choice"]);
    assert_eq!(step("bar-meta-result-source").0, "MetaSources");
    assert_eq!(step("bar-meta-result-source").0, "MetaSearch");
    assert_eq!(step("bar-meta-result-source").0, "MetaSources");
    let (menu, button, kept, ..) = step("end");
    assert_eq!(menu, "MetaSources");
    assert_eq!(button, "api-source");
    assert_eq!(kept["index"], selected["index"]);
    assert_eq!(kept["choice"], selected["choice"]);
    let (menu, _, kept, ..) = step("tab");
    assert_eq!(menu, "MetaSearch");
    assert_eq!(kept["choice"], selected["choice"]);
    assert_eq!(kept["resultsTop"], selected["resultsTop"]);
    assert_eq!(step("shift-tab").1, "api-source");
    assert_eq!(step("f4").0, "MetaSources");
    step("home");
    let (menu, trigger, current, ..) = step("enter");
    assert_eq!(menu, "MetaSearch");
    assert_eq!(trigger, "api-source");
    assert_eq!(current["choice"], "통합검색");
    assert_eq!(current["index"], selected["index"]);
    assert_eq!(step("bar-meta-result-settings").0, "MetaFilters");
    let (menu, trigger, current, ..) = step("escape");
    assert_eq!(menu, "MetaSearch");
    assert_eq!(trigger, "meta-preferences");
    assert_eq!(current["index"], selected["index"]);
    assert_eq!(current["resultsTop"], selected["resultsTop"]);
    let square = step("api-result-image").2["coverButton"].clone();
    assert!(square[0].as_f64().unwrap() > 80. && square[0] == square[1], "{square}");
    assert_eq!(step("bar-meta-result-cover-over").0, "MetaSearch");
    assert_eq!(step("bar-meta-result-cover").0, "MetaCover");
    assert!(step("tab").1.is_null());
    assert_eq!(step("enter").0, "MetaCover");
    assert_eq!(step("shift-tab").1, "preview-control");
    let (menu, trigger, current, ..) = step("escape");
    assert_eq!(menu, "MetaSearch");
    assert_eq!(trigger, "preview-api-image");
    assert_eq!(current["index"], selected["index"]);
    let titles = step("api-titles");
    assert_eq!(titles.2["assist"]["candidates"], 3);
    assert_eq!(titles.3, true);
    for _ in 0..3 { assert_eq!(step("tab").1, "cover-candidate"); }
    assert_eq!(step("tab").1, "meta-preferences");
    assert_eq!(step("shift-tab").2["assist"]["candidates"], 3);
    assert_eq!(step("tab").1, "cover-candidate");
    assert_eq!(step("shift-tab").3, true);
    assert_eq!(step("up").2["assist"]["selected"], 2);
    assert_eq!(step("down").2["assist"]["selected"], 0);
    assert_eq!(step("bar-meta-candidate-over").2["assist"]["selected"], 1);
    let collapsed = step("escape");
    assert_eq!(collapsed.0, "MetaSearch");
    assert_eq!(collapsed.2["assist"]["candidates"], 0);
    assert_eq!(collapsed.2["index"], selected["index"]);
    assert_eq!(collapsed.2["resultsTop"], selected["resultsTop"]);
    assert_eq!(collapsed.3, true);
    assert_eq!(step("escape").0, "None");
    let files = ["coast.pdf", "walk.epub"].map(|name| home.path().join("books").join(name));
    let originals = files.each_ref().map(|path| fs::read(path).unwrap());
    let other = app.operation("organize-meta-second");
    app.operation("organize-meta-first");
    for exit in ["escape", "c"] {
        app.operation("organize-keys-secondary-f");
        app.operation("organize-meta-api-results");
        app.operation("organize-keys-ctrl-f");
        let edited = app.operation("organize-meta-type-query");
        assert_eq!(edited["work"]["metadata"]["queryText"], "Sample");
        assert_eq!(edited["work"]["metadata"]["editorQuery"], "01 Coast");
        app.operation("organize-keys-tab");
        let returned = app.operation(&format!("organize-keys-{exit}"));
        assert_eq!(returned["work"]["menu"], "None");
        assert_eq!(returned["work"]["metadata"]["queryText"], "01 Coast");
        assert_eq!(returned["work"]["metadata"]["queryFocused"], true);
        if exit == "c" {
            assert_eq!(returned["work"]["metadata"]["status"], "검색 결과를 일괄 편집창에 불러왔습니다.");
            assert_eq!(returned["notice"], "검색 결과를 일괄 편집창에 불러왔습니다.");
            assert_eq!(returned["work"]["metadata"]["search"]["title"], "coast");
            assert_eq!(returned["work"]["metadata"]["search"]["batchTitle"], "해안의 풍경 1");
        }
    }
    for key in ["shift-enter", "enter"] {
        let attempt = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(attempt["work"]["metadata"]["queryText"], "01 Coast");
        assert_eq!(attempt["work"]["metadata"]["queryFocused"], true);
    }
    let unchanged = app.operation("organize-meta-second");
    for field in ["title", "batchTitle"] {
        assert_eq!(unchanged["work"]["metadata"]["search"][field], other["work"]["metadata"]["search"][field]);
    }
    for (path, bytes) in files.iter().zip(originals) {
        assert!(fs::read(path).unwrap() == bytes, "{} was modified", path.display());
    }
    app.operation("organize-meta-first");
    let pdf = app.operation("organize-meta-api-series");
    assert_eq!(pdf["work"]["metadata"]["queryText"], "coast");
    assert_eq!(pdf["work"]["metadata"]["search"]["title"], "coast");
    app.operation("organize-meta-second");
    let matched = app.operation("organize-meta-api-series");
    assert_eq!(matched["work"]["metadata"]["queryText"], "해안의 풍경 1");
    app.operation("organize-meta-type-query");
    let draft = app.operation("organize-meta-edit");
    assert_eq!(draft["work"]["metadata"]["queryText"], "Sample");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_auto_buttons_keep_keyboard_hints_while_the_completion_toast_is_visible() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(step);
    }
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"))["controls"].clone();
    assert_eq!(key("bar-meta-auto-title")["controlId"], 1);
    key("bar-leave");
    for (op, index) in [("shift-tab", 0), ("tab", 1), ("tab", 2)] {
        let auto = key(op);
        assert_eq!(auto["control"], "meta-auto");
        assert_eq!(auto["controlId"], index);
        assert_eq!(auto["hint"], true);
    }
    for index in 0..=1 {
        let save = key("tab");
        assert_eq!(save["control"], "meta-save");
        assert_eq!(save["controlId"], index);
        assert_eq!(save["hint"], false);
    }
    assert_eq!(key("tab")["control"], "build-version");
    assert_eq!(key("shift-tab")["controlId"], 1);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_epub_images_wrap_page_search_and_keep_the_draft_until_commit() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| { cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720"); });
    let epub = home.path().join("books/walk.epub");
    let mut archive = ZipWriter::new_append(fs::File::options().read(true).write(true).open(&epub).unwrap()).unwrap();
    let long = "달과 해와 바다를 지나 첫째 날에 머무른 마을과 지도".repeat(5);
    for n in 1..=56 {
        let name = match n {
            2 => format!("art02-{long}.png"),
            56 => "zebra.png".to_owned(),
            _ => format!("art{n:02}.png"),
        };
        archive.start_file(format!("OPS/images/{name}"), SimpleFileOptions::default()).unwrap();
        archive.write_all(include_bytes!("../assets/app.png")).unwrap();
    }
    archive.finish().unwrap();
    let before = fs::read(&epub).unwrap();
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata",
        "organize-meta-art-book", "organize-keys-scroll-full"] {
        app.operation(step);
    }
    let mut key = |name: &str| app.operation(&format!("organize-keys-{name}"));
    let open = key("bar-meta-images");
    let panel = &open["work"]["metadata"];
    let bounds = &panel["picturePosition"];
    let field = &panel["pictureField"];
    assert_eq!(panel["coverCount"], 56);
    assert_eq!(panel["status"], "완료");
    assert_eq!(panel["pictureCursor"], 0);
    assert_eq!(bounds[2], 520.);
    assert_eq!(bounds[0], field[0]);
    assert_eq!(bounds[1].as_f64().unwrap(), field[1].as_f64().unwrap() + field[3].as_f64().unwrap() + 4.);
    assert_eq!(key("pagedown")["work"]["metadata"]["pictureCursor"], 8);
    let page = key("pagedown");
    let panel = &page["work"]["metadata"];
    let offset = panel["picturePosition"][4].as_f64().unwrap();
    assert_eq!(panel["pictureCursor"], 16);
    assert_eq!(panel["pictureSelected"], 0);
    assert_eq!(panel["artwork"], false);
    assert!(offset > 17. * 35. + 7. - bounds[3].as_f64().unwrap());
    assert_scroll_frames(&page, 0., offset);
    assert_eq!(key("pageup")["work"]["metadata"]["pictureCursor"], 8);
    assert_eq!(key("z")["work"]["metadata"]["pictureCursor"], 56);
    let tab = key("tab");
    assert_eq!(tab["controls"]["control"], "meta-art-select");
    assert_eq!(tab["work"]["metadata"]["artwork"], false);
    assert_eq!(tab["work"]["menu"], "None");
    assert_eq!(key("shift-tab")["controls"]["control"], "meta-art-images");
    assert_eq!(key("f4")["work"]["metadata"]["pictureCursor"], 0);
    key("scroll-reduced");
    let last = key("end");
    assert_eq!(last["work"]["metadata"]["pictureCursor"], 56);
    assert!(last["work"]["scrollFrames"].as_array().unwrap().is_empty());
    let chosen = key("space");
    assert_eq!(chosen["work"]["metadata"]["coverEntry"], "OPS/images/zebra.png");
    assert_eq!(chosen["work"]["metadata"]["status"], "EPUB 내부 이미지를 새 표지로 선택했습니다.");
    assert_eq!(chosen["controls"]["control"], "meta-art-images");
    let reopen = key("up");
    assert_eq!(reopen["work"]["metadata"]["pictureCursor"], 56);
    assert_eq!(reopen["work"]["metadata"]["pictureSelected"], 56);
    assert_eq!(reopen["work"]["metadata"]["picturePosition"], last["work"]["metadata"]["picturePosition"]);
    key("home");
    assert_eq!(key("alt-up")["work"]["menu"], "None");
    assert_eq!(key("down")["work"]["metadata"]["pictureCursor"], 56);
    assert_eq!(key("f4")["work"]["menu"], "None");
    key("enter");
    key("home");
    let same = key("enter");
    assert_eq!(same["work"]["metadata"]["coverEntry"], "OPS/images/zebra.png");
    assert_eq!(key("bar-meta-art-cancel")["work"]["metadata"]["status"], "EPUB 표지 변경을 취소했습니다.");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert_eq!(fs::read(&epub).unwrap(), before);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_selects_keep_the_source_language_publisher_and_epub_image() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    fs::create_dir_all(home.path().join("app")).unwrap();
    fs::write(home.path().join("app/qa-cover.png"), include_bytes!("../assets/app.png")).unwrap();
    let epub = home.path().join("books/walk.epub");
    let mut archive = ZipWriter::new_append(fs::File::options().read(true).write(true).open(&epub).unwrap()).unwrap();
    for name in ["OPS/a/art10.png", "OPS/b/art.png", "OPS/a/art2.png"] {
        archive.start_file(name, SimpleFileOptions::default()).unwrap();
        archive.write_all(include_bytes!("../assets/app.png")).unwrap();
    }
    archive.finish().unwrap();
    let before = fs::read(&epub).unwrap();
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(step);
    }
    let mut step = |key: &str| {
        let op = if key.starts_with("meta-") { format!("organize-{key}") } else { format!("organize-keys-{key}") };
        let state = app.operation(&op);
        (state["controls"]["control"].clone(), state["work"]["metadata"].clone())
    };
    let (button, query) = step("bar-meta-source-label");
    assert_eq!(button, "meta-sources");
    assert!(query["sourceCursor"].is_null());
    assert_eq!(step("tab").1["queryFocused"], true);
    let source = step("bar-meta-source").1["source"].clone();
    let (trigger, last) = step("end");
    assert_eq!(trigger, "meta-sources");
    assert_eq!(last["source"], source);
    assert!(last["sourceCursor"].as_u64().unwrap() > 8);
    let (button, unchanged) = step("escape");
    assert_eq!(button, "meta-sources");
    assert_eq!(unchanged["source"], source);
    step("f4");
    step("end");
    let (_, query) = step("tab");
    assert_eq!(query["source"], source);
    assert_eq!(query["queryFocused"], true);
    assert_eq!(step("shift-tab").0, "meta-sources");
    step("bar-meta-source");
    step("home");
    assert_eq!(step("enter").1["source"], "통합검색");
    step("bar-meta-publish");
    assert_eq!(step("bar-meta-language").1["optionCount"], 10);
    step("home");
    step("down");
    step("down");
    let (button, selected) = step("enter");
    assert_eq!(button, "meta-pick");
    assert_eq!(selected["language"], "en");
    assert_eq!(step("f4").1["optionCursor"], 2);
    step("home");
    assert_eq!(step("pagedown").1["optionCursor"], 8);
    step("end");
    assert_eq!(step("pageup").1["optionCursor"], 1);
    let german = step("d").1;
    assert_eq!(german["optionCursor"], 8);
    assert_eq!(german["language"], "en");
    assert_eq!(step("enter").1["language"], "de");
    assert_eq!(step("up").1["optionCursor"], 8);
    step("home");
    let (button, cancelled) = step("alt-up");
    assert_eq!(button, "meta-pick");
    assert_eq!(cancelled["language"], "de");
    assert!(cancelled.get("optionPosition").is_none());
    step("space");
    step("end");
    let (button, cancelled) = step("tab");
    assert_eq!(button, "meta-copy");
    assert_eq!(cancelled["language"], "de");
    assert_eq!(step("shift-tab").0, "meta-pick");
    step("enter");
    step("home");
    step("down");
    step("down");
    assert_eq!(step("space").1["language"], "en");
    let (button, typed) = step("d");
    assert_eq!(button, "meta-pick");
    assert_eq!(typed["language"], "de");
    assert!(typed.get("optionPosition").is_none());
    assert_eq!(step("f4").1["optionCursor"], 8);
    step("home");
    step("down");
    step("down");
    assert_eq!(step("enter").1["language"], "en");
    let initial = step("bar-meta-publisher").1;
    assert!(initial["optionCount"].as_u64().unwrap() > 0);
    let custom = step("meta-type-publisher").1;
    assert_eq!(custom["publisher"], "나래출판");
    assert_eq!(custom["optionCount"], 1);
    // The first item starts after the 4px gap, 1px border and 5px padding.
    for opened in [custom, step("form-wheel").1, step("form-wheel-top").1] {
        assert_eq!(opened["optionListOffset"], 10.0);
        assert_eq!(opened["optionFocus"], true);
    }
    let dismissed = step("escape").1;
    assert_eq!(dismissed["publisher"], "나래출판");
    assert_eq!(dismissed["optionFocus"], true);
    assert_eq!(step("up").1["optionInput"], "나래출판");
    assert_eq!(step("enter").1["optionFocus"], true);
    let edited = step("backspace").1;
    assert_eq!(edited["publisher"], "나래출");
    assert_eq!(edited["rows"], initial["rows"]);
    assert_eq!(step("enter").1["publisher"], "나래출");
    step("ctrl-a");
    let cleared = step("delete").1;
    assert_eq!(cleared["publisher"], "");
    assert_eq!(cleared["rows"], initial["rows"]);
    step("meta-type-publisher");
    assert_eq!(step("escape").1["optionFocus"], true);
    assert_eq!(step("down").1["optionCount"], 1);
    let closed = step("tab").1;
    assert_eq!(closed["afterOptions"], true);
    assert_eq!(closed["optionFocus"], false);
    assert_eq!(closed["publisher"], "나래출판");
    let (button, typed) = step("tab");
    assert_eq!(button, "meta-copy");
    assert_eq!(typed["publisher"], "나래출판");
    assert_eq!(step("meta-art-book").1["coverCount"], 3);
    assert_eq!(step("bar-meta-first").1["section"], 0);
    step("bar-meta-images");
    step("down");
    let (button, cover) = step("enter");
    assert_eq!(button, "meta-art-images");
    assert_eq!(cover["coverEntry"], "OPS/a/art2.png");
    assert_eq!(cover["coverLabel"], "art2.png");
    step("bar-meta-images");
    step("end");
    assert_eq!(step("escape").1["coverEntry"], "OPS/a/art2.png");
    assert_eq!(step("bar-meta-art-cancel").1["artwork"], false);
    let local = step("meta-art-local").1;
    assert_eq!(local["coverLabel"], "qa-cover.png");
    assert_eq!(local["status"], "로컬 이미지 파일을 새 표지로 선택했습니다.");
    step("meta-first");
    assert_eq!(step("meta-art-book").1["coverLabel"], "qa-cover.png");
    let (_, reset) = step("bar-meta-art-cancel");
    assert_eq!(reset["artwork"], false);
    assert_eq!(reset["coverLabel"], "");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert_eq!(fs::read(&epub).unwrap(), before);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_cover_actions_tab_from_the_picked_or_disabled_button() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let audio = books.join("오디오 1.wav");
    let before = fs::read(&audio).unwrap();
    fs::write(books.join("노트 1.txt"), "바다를 보았다.").unwrap();
    fs::create_dir_all(home.path().join("app")).unwrap();
    fs::write(home.path().join("app/qa-cover.png"), include_bytes!("../assets/app.png")).unwrap();
    let mut app = App::launch_configured(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()], |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for op in ["", "root", "organize-keys-book", "organize-keys-ctrl-a", "organize-keys-bar-batch-metadata"] {
        app.operation(op);
    }
    let mut step = |key: &str| {
        let op = if key.starts_with("meta-") { format!("organize-{key}") } else { format!("organize-keys-{key}") };
        let state = app.operation(&op);
        (state["controls"]["control"].clone(), state["work"]["metadata"].clone())
    };
    step("meta-art-audio");
    assert_eq!(step("bar-meta-art-select").0, "meta-art-select");
    let picked = step("meta-art-local").1;
    assert_eq!(picked["hasCover"], true);
    assert!(picked["audioCoverButtons"].as_array().unwrap().iter().all(|b| b[3] == 34.));
    assert_eq!(step("tab").0, "meta-art-embedded");
    assert_eq!(step("shift-tab").0, "meta-art-select");
    assert_eq!(step("shift-tab").0, "meta-art-save");
    assert_eq!(step("bar-meta-art-save").0, "meta-art-save");
    assert_eq!(step("tab").0, "meta-art-select");
    assert_eq!(step("tab").0, "meta-art-embedded");
    assert_eq!(step("enter").1["artwork"], false);
    let title = step("tab").1;
    assert_eq!(title["editing"], "title");
    assert_eq!(title["fieldSelected"], true);
    assert_eq!(step("shift-tab").0, "meta-art-select");
    step("meta-art-local");
    step("bar-meta-art-embedded");
    assert_eq!(step("shift-tab").0, "meta-art-select");
    for media in ["meta-art-text", "meta-art-book"] {
        step(media);
        step("bar-meta-art-select");
        step("meta-art-local");
        if media == "meta-art-text" {
            assert_eq!(step("tab").0, "meta-art-remove");
            assert_eq!(step("bar-meta-art-remove").1["hasCover"], false);
        }
        assert_eq!(step("tab").0, "meta-art-cancel");
        assert_eq!(step("bar-meta-art-cancel").1["artwork"], false);
        assert_eq!(step("tab").1["editing"], "title");
        assert_eq!(step("shift-tab").0, "meta-art-select");
    }
    app.operation("appearance-english");
    app.operation("organize-meta-art-audio");
    let enlarged = app.operation("organize-meta-art-local");
    let fields = &enlarged["work"]["metadata"];
    for group in ["actionButtons", "audioCoverButtons", "saveButtons"] {
        assert!(fields[group].as_array().unwrap().iter().all(|b| b[3] == 43.), "{group} {}", fields[group]);
    }
    #[cfg(target_os = "macos")]
    {
        // At 155% the five legacy actions exceed the first row by less than a pixel.
        let actions = &fields["actionButtons"];
        assert_eq!(actions[3][1], actions[0][1]);
        assert_eq!(actions[4][1].as_f64().unwrap() - actions[0][1].as_f64().unwrap(), 48.);
        for (b, expected) in fields["audioCoverButtons"].as_array().unwrap().iter().zip([154.55, 190.98, 108.30]) {
            assert!((b[2].as_f64().unwrap() - expected).abs() < 1.1, "{b}");
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert_eq!(fs::read(audio).unwrap(), before);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn metadata_search_settings_keep_drafts_by_type_and_return_to_the_gear() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    for step in ["", "root", "organize-keys-book", "organize-keys-shift-right", "organize-keys-bar-batch-metadata"] {
        app.operation(step);
    }
    app.operation("organize-keys-scroll-full");
    let mut step = |key: &str| {
        let op = if key.starts_with("filter-") { format!("organize-meta-{key}") } else { format!("organize-keys-{key}") };
        let state = app.operation(&op);
        (state["controls"]["control"].clone(), state["work"]["metadata"]["search"].clone(), state)
    };
    let (button, settings, _) = step("bar-meta-settings");
    assert_eq!(button, "close");
    assert_eq!(settings["type"], "pdf");
    let (button, selection, _) = step("bar-meta-type-label");
    assert_eq!(button, "meta-filter-type");
    assert!(selection["openType"].is_null());
    assert_eq!(step("shift-tab").0, "close");
    assert_eq!(step("shift-tab").1["dialogFocused"], true);
    assert_eq!(step("shift-tab").0, "meta-filter-apply");
    assert_eq!(step("tab").1["dialogFocused"], true);
    assert_eq!(step("tab").0, "close");
    assert_eq!(step("tab").0, "meta-filter-type");
    assert_eq!(step("enter").1["openType"], 3);
    assert_eq!(step("end").1["openType"], 4);
    let (_, next, _) = step("tab");
    assert_eq!(next["type"], "pdf");
    assert_eq!(next["termFocus"]["group"], 0);
    assert_eq!(step("shift-tab").0, "meta-filter-type");
    assert_eq!(step("f4").1["openType"], 3);
    step("pageup");
    assert_eq!(step("alt-up").1["type"], "pdf");
    assert_eq!(step("up").1["openType"], 3);
    step("down");
    assert_eq!(step("shift-tab").0, "close");
    assert_eq!(step("tab").0, "meta-filter-type");
    assert_eq!(step("space").1["openType"], 3);
    step("home");
    assert_eq!(step("enter").1["type"], "comic");
    step("tab");
    step("filter-compose");
    assert_eq!(step("enter").1["terms"], json!([0,0,0]));
    step("filter-type");
    assert_eq!(step("enter").1["terms"], json!([2,0,0]));
    assert_eq!(step("backspace").1["terms"], json!([1,0,0]));
    step("tab");
    step("filter-type");
    assert_eq!(step("tab").1["terms"], json!([1,2,0]));
    assert_eq!(step("shift-tab").1["termFocus"]["group"], 1);
    assert_eq!(step("shift-tab").1["termFocus"]["remove"], 1);
    assert_eq!(step("enter").1["terms"], json!([1,1,0]));
    assert_eq!(step("enter").1["terms"], json!([1,1,0]));
    assert_eq!(step("tab").1["termFocus"]["group"], 1);
    step("filter-type");
    assert_eq!(step("enter").1["terms"], json!([1,2,0]));
    step("bar-meta-kind");
    step("end");
    let (_, audio, _) = step("enter");
    assert_eq!(audio["type"], "audio");
    assert_eq!(audio["terms"], json!([0,0,0]));
    step("bar-meta-kind");
    step("home");
    assert_eq!(step("enter").1["terms"], json!([1,2,0]));
    assert_eq!(step("escape").0, "meta-settings");
    assert_eq!(step("bar-meta-settings").1["terms"], json!([0,0,0]));
    assert_eq!(step("tab").0, "meta-filter-type");
    step("tab");
    step("filter-many");
    let many = step("enter").1;
    assert_eq!(many["terms"], json!([42,0,0]));
    assert_eq!(many["termFocus"]["top"].as_f64(), Some(0.));
    let last = step("shift-tab");
    assert_eq!(last.0, "meta-unset-term");
    assert_eq!(last.1["termFocus"]["remove"], 41);
    let bottom = last.1["termFocus"]["top"].as_f64().unwrap();
    assert_scroll_frames(&last.2, 0., bottom);
    assert_eq!(step("tab").1["termFocus"]["group"], 0);
    step("filter-type");
    assert_eq!(step("bar-meta-last-term-over").1["terms"], json!([42,0,0]));
    assert_eq!(step("bar-meta-last-term").1["terms"], json!([41,0,0]));
    let committed = step("tab").1;
    assert_eq!(committed["terms"], json!([43,0,0]));
    assert_eq!(committed["termFocus"]["group"], 1);
    assert_eq!(committed["termFocus"]["tops"][0], committed["termFocus"]["limits"][0]);
    assert_eq!(step("tab").1["termFocus"]["visible"], true);
    step("filter-many");
    assert_eq!(step("enter").1["termFocus"]["top"].as_f64(), Some(0.));
    assert!(step("filter-type").1["termFocus"]["top"].as_f64().unwrap() > 0.);
    assert_eq!(step("enter").1["terms"], json!([43,0,44]));
    assert_eq!(step("bar-meta-purge").1["confirmCache"], true);
    assert_eq!(step("escape").1["draft"], true);
    let blocked = home.path().join("app/metadata-cache/search-v1.sqlite3");
    fs::create_dir_all(&blocked).unwrap();
    for failed in [true, false] {
        assert_eq!(step("bar-meta-purge").1["confirmCache"], true);
        let mut search = step("bar-meta-cache-yes").1;
        for _ in 0..20 {
            if search["clearingCache"] == false { break; }
            search = step("tab").1;
        }
        assert_eq!(search["clearingCache"], false);
        assert_eq!(search["filterError"], failed);
        assert!(search["searchTerm"].is_null());
        assert_eq!(search["terms"], json!([43,0,44]));
        if failed { fs::remove_dir(&blocked).unwrap(); }
    }
    assert_eq!(step("escape").1["draft"], false);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_clear_all_releases_only_the_current_queue_and_keeps_the_original() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let source = home.path().join("books/00 시리즈 01권.cbz");
    comic(&source);
    let before = fs::read(&source).unwrap();
    let mut app = launch();
    app.operation("");
    for index in 1..=3 {
        app.operation("organize-work-one");
        let added = app.operation(&format!("organize-keys-f{index}"));
        assert_eq!(added["work"]["queues"][index - 1][0], 1, "F{index}");
    }
    let mut counts = [1, 1, 1];
    for (slot, tab) in ["org", "ren", "meta"].into_iter().enumerate() {
        app.operation(&format!("organize-work-{tab}"));
        let pressed = app.operation("organize-keys-bar-work-clear-down");
        assert_eq!(pressed["work"]["queues"][slot][0], 1);
        let empty = app.operation("organize-keys-bar-work-clear-up");
        assert_eq!(empty["work"]["menu"], "None", "{tab}");
        counts[slot] = 0;
        for (i, count) in counts.iter().enumerate() {
            assert_eq!(empty["work"]["queues"][i][0], *count, "{tab}/{i}");
        }
        assert!(empty["work"]["archiveStatus"].is_null());
        assert_eq!(fs::read(&source).unwrap(), before);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_skipped_lists_toggle_in_place_and_keep_their_own_state() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    for (slot, tab) in ["org", "ren"].into_iter().enumerate() {
        app.operation(&format!("organize-work-{tab}"));
        let status = app.operation("organize-work-skipped");
        assert_eq!(status["work"]["menu"], "WorkReport");
        assert_eq!(status["work"]["queues"][slot][2], 1);
        assert!(status["work"]["archiveStatus"].as_str().unwrap().contains("열리지 않는 압축파일 04.cbz"));
        app.operation("organize-keys-escape");
        let expanded = app.operation("organize-keys-bar-archive-skipped");
        assert_eq!(expanded["work"]["skippedOpen"][slot], true);
        assert_eq!(expanded["work"]["menu"], "None");
        let batch = app.operation("organize-work-skipped-many");
        assert_eq!(batch["work"]["queues"][slot][2], 21);
        assert_eq!(batch["controls"]["control"], "work-report-ok");
        let scrolled = app.operation("organize-keys-pagedown");
        assert!(scrolled["work"]["reportScroll"][0].as_f64().unwrap() > 0.);
        let end = app.operation("organize-keys-end");
        assert_eq!(end["work"]["reportScroll"][0], end["work"]["reportScroll"][1]);
        assert_eq!(app.operation("organize-keys-home")["work"]["reportScroll"][0].as_f64(), Some(0.));
        assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "close");
        assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "work-report-ok");
        assert_eq!(app.operation("organize-keys-enter")["work"]["menu"], "None");
        let drag = app.operation("organize-gesture-skipped-end");
        let dragged = drag["work"]["skippedTop"][slot].as_u64().unwrap();
        assert!(dragged > 0, "{tab} scrollbar");
        app.operation("organize-keys-focus-archive-skipped");
        app.operation("organize-keys-home");
        for key in ["end", "pageup", "home", "down"] {
            let scrolled = app.operation(&format!("organize-keys-{key}"));
            assert_eq!(scrolled["work"]["skippedOpen"][slot], true, "{key}");
            let height = scrolled["work"]["skippedHeight"][slot].as_f64().unwrap();
            let cap = scrolled["work"]["viewportHeight"].as_f64().unwrap() * [0.17, 0.13][slot];
            assert!(height > 0. && height <= cap, "{tab}/{key}: {height} > {cap}");
            let start = scrolled["work"]["skippedTop"][slot].as_u64().unwrap();
            if key == "end" { assert_eq!(start, dragged, "{tab} scrollbar and End"); }
            if key == "home" { assert_eq!(start, 0); }
            assert_eq!(scrolled["work"]["queues"][slot], batch["work"]["queues"][slot]);
        }
        assert_eq!(app.operation("organize-keys-space")["work"]["skippedOpen"][slot], false);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_skipped_summary_sits_between_the_last_page_move_and_run_note() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    comic(&home.path().join("books/00 Pages.cbz"));
    let mut app = launch();
    for op in ["", "organize-work-one", "organize-keys-f2", "organize-work-skipped",
        "organize-keys-escape", "organize-keys-focus-archive-skipped"] {
        app.operation(op);
    }
    for _ in 0..2 {
        let up = app.operation("organize-keys-shift-tab");
        let editor = &up["work"]["renamer"];
        assert_eq!(editor["field"], "Up");
        assert_eq!(editor["fieldRow"], 11);
        assert_eq!(editor["row"], 0);
        assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-skipped");
        assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-info");
        assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "archive-skipped");
        app.operation("organize-keys-space");
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_tree_separates_the_source_title_and_counts_each_output_even_when_folded() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let path = home.path().join("books/00 모험 묶음.zip");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for n in (1..=1001).rev() {
        zip.start_file(format!("모험 {n}권/1.png"), SimpleFileOptions::default()).unwrap();
        zip.write_all(b"page").unwrap();
    }
    zip.finish().unwrap();
    let mut app = launch();
    for op in ["", "organize-work-org", "organize-work-one", "organize-keys-f1"] { app.operation(op); }
    for (op, count, open) in [
        ("organize-keys-home", "1,001개", true),
        ("organize-keys-left", "1,001개", false),
        ("organize-keys-right", "1,001개", true),
        ("organize-keys-down", "1,001개", true),
        ("appearance-english", "1,001 items", true),
    ] {
        let state = app.operation(op);
        let row = &state["work"]["organizerFocus"]["firstRow"];
        assert_eq!(row["count"], count, "{op} {row}");
        assert_eq!(row["fits"], true, "{op} {row}");
        if open {
            let originals = &state["work"]["organizerFocus"]["originals"];
            for n in 1..=11 {
                assert_eq!(originals[n - 1], format!("모험 {n}권"), "{op}");
            }
            assert_eq!(row["separator"], json!([10., 1., 10.]), "{op} {row}");
        } else {
            assert!(row["separator"].is_null(), "{op} {row}");
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_tree_reveals_late_conflicts_after_unfolding_and_keeps_keyboard_focus() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let path = home.path().join("books/00 모험 묶음.zip");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    let names = (1..=39).map(|i| format!("모험 {i:02}권"))
        .chain(["서고 부록".to_owned(), "하루 미공개".to_owned()]);
    for name in names {
        zip.start_file(format!("{name}/001.png"), SimpleFileOptions::default()).unwrap();
        zip.write_all(include_bytes!("../assets/app.png")).unwrap();
    }
    zip.finish().unwrap();
    let mut app = launch();
    for op in ["", "organize-work-org", "organize-work-one", "organize-keys-f1", "organize-keys-home"] {
        app.operation(op);
    }
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    let folded = key("left");
    assert_eq!(folded["work"]["organizer"][1], 1);
    assert_eq!(folded["work"]["organizer"][4], 2);
    let current = |state: &Value, index: usize| {
        let focus = &state["work"]["organizerFocus"];
        assert_eq!(focus["active"], index);
        assert_eq!(focus["tree"], true);
        focus["scroll"].as_f64().unwrap()
    };
    let first = key("bar-org-conflicts");
    let y = current(&first, 40);
    assert_scroll_frames(&first, 0., y);
    let last = key("bar-org-conflicts");
    let bottom = current(&last, 41);
    assert_scroll_frames(&last, y, bottom);
    assert_eq!(current(&key("bar-org-conflicts"), 40), bottom);
    current(&key("up"), 39);
    assert_eq!(current(&key("home"), 0), 0.);
    assert_eq!(current(&key("bar-org-conflicts"), 40), y);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_tree_keeps_dotted_titles_distinct_when_switching_batch_units() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let path = home.path().join("books/00 모험 묶음.zip");
    let mut book = ZipWriter::new(Cursor::new(Vec::new()));
    book.start_file("01.png", SimpleFileOptions::default()).unwrap();
    book.write_all(include_bytes!("../assets/app.png")).unwrap();
    let bytes = book.finish().unwrap().into_inner();
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for name in [
        "모험.01.zip", "모험.제1권.zip", "모험..zip", "모험 02권 미완 (개선판).zip",
        "겨울 제1권~제3권.zip", "모험 1부.zip", "모험 제2부.zip", "겨울 1편.zip",
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap();
    let original = fs::read(&path).unwrap();
    let mut app = launch();
    for op in ["", "organize-work-org", "organize-work-one", "organize-keys-f1"] {
        app.operation(op);
    }
    let outer = "00 모험 묶음.zip";
    let check = |state: Value, mut expected: [&str; 8]| {
        let warnings = expected.iter().filter(|name| **name == outer).count();
        assert_eq!(state["work"]["organizer"], json!([1, 9, 1, 8, warnings]));
        let names = |key: &str| {
            let mut titles = state["work"]["organizerFocus"][key].as_array().unwrap()
                .iter().map(|title| title.as_str().unwrap()).collect::<Vec<_>>();
            titles.sort();
            titles
        };
        expected.sort();
        assert_eq!(names("proposed"), expected);
        let reserved = names("titles");
        assert_eq!(reserved.len(), 8);
        assert!(reserved.windows(2).all(|pair| pair[0] != pair[1]));
        if warnings > 0 {
            for suffix in 1..warnings {
                assert!(reserved.contains(&format!("00 모험 묶음_{suffix}.zip").as_str()));
            }
        }
    };
    let volumes = [outer, "모험.01 01권.zip", "모험. 01권.zip", "모험 미완 02권.zip",
        "겨울 ~ 01권.zip", outer, outer, outer];
    check(app.operation("organize-keys-home"), volumes);
    for (index, expected) in [
        (1, [outer, "모험.01 01화.zip", "모험. 01화.zip", "모험 미완 02화.zip",
            "겨울 ~ 01화.zip", outer, outer, outer]),
        (2, ["모험..zip", "모험.01.zip", "모험.제1권.zip", "모험 02권 미완 (개선판).zip",
            "겨울 제1권~제3권.zip", "모험 1부.zip", "모험 제2부.zip", "겨울 1편.zip"]),
        (1, ["모험 .화.zip", "모험 .01화.zip", "모험.제 1화.zip", "모험 02권 미완 (개선판).zip",
            "겨울 제1권~제 3화.zip", "모험 1부.zip", "모험 제2부.zip", "겨울 1편.zip"]),
        (0, ["모험 .권.zip", "모험 .01권.zip", "모험.제 1권.zip", "모험 02권 미완 (개선판).zip",
            "겨울 제1권~제 3권.zip", "모험 1부.zip", "모험 제2부.zip", "겨울 1편.zip"]),
        (4, volumes),
    ] {
        app.operation("organize-keys-bar-org-batch");
        for _ in 0..=index { app.operation("organize-keys-tab"); }
        app.operation("organize-keys-enter");
        check(app.operation("organize-keys-bar-leave"), expected);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    assert_eq!(fs::read(path).unwrap(), original);
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_preview_keeps_the_book_artwork_for_unreadable_pages_and_limits_tall_images() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    for (width, height) in [(1280, 720), (1920, 1170)] {
        let home = tempfile::tempdir().unwrap();
        let launch = sample_books_with(home.path(), |cmd| {
            cmd.env("BM_WIDTH", width.to_string()).env("BM_HEIGHT", height.to_string());
        });
        let path = home.path().join("books/00 표지 확인 01권.cbz");
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        zip.start_file("001.jpg", SimpleFileOptions::default()).unwrap();
        zip.write_all(b"unreadable image").unwrap();
        zip.start_file("002.png", SimpleFileOptions::default()).unwrap();
        zip.write_all(include_bytes!("../assets/app.png")).unwrap();
        zip.finish().unwrap();
        let mut app = launch();
        app.operation("");
        app.operation("organize-work-one");
        let first = app.operation("organize-keys-f2")["work"].clone();
        assert_eq!(first["images"], json!([false, false]));
        for size in first["previewSizes"].as_array().unwrap() {
            let w = size[0].as_f64().unwrap();
            let h = size[1].as_f64().unwrap();
            assert!((w - h * 0.75).abs() < 1. && h > 100. && h <= 276., "{width} {size}");
        }
        let next = app.operation("organize-keys-bar-page-next")["work"].clone();
        assert_eq!(next["images"], json!([false, true]));
        assert_eq!(next["previewSizes"][0], first["previewSizes"][0]);
        assert_eq!(next["previewSizes"][1][1], first["previewSizes"][1][1]);
        // A failed cover must not prevent the selected page from receiving
        // its own filtered image after the asynchronous decode.
        let settled = app.operation("organize-keys-end");
        assert_eq!(settled["work"]["filteredPreviews"], json!([false, true]));
        assert_eq!(settled["work"]["previewSizes"], next["previewSizes"]);
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn inline_fields_select_text_on_the_first_drag_even_before_the_editor_is_painted() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let path = home.path().join("books/00 테스트.cbz");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for i in 0..2 {
        zip.start_file(format!("01권/page{i}.png"), SimpleFileOptions::default()).unwrap();
        zip.write_all(include_bytes!("../assets/app.png")).unwrap();
    }
    zip.finish().unwrap();
    let before = fs::read(&path).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("organize-work-one");
    app.operation("organize-keys-f1");
    let path_field = app.operation("organize-gesture-field-destination");
    let path_selection = &path_field["work"]["organizerFocus"]["selection"];
    assert_eq!(path_selection[0], 0);
    assert!(path_selection[1].as_u64().unwrap() > 0, "{path_selection}");
    app.operation("organize-keys-enter");
    app.operation("organize-work-shelf");
    app.operation("organize-keys-f2");
    let page = app.operation("organize-gesture-field-page");
    let name = &page["work"]["renamer"]["selection"];
    assert_eq!(name[0], 0);
    assert!((1..6).contains(&name[1].as_u64().unwrap()), "{name}");
    assert_eq!(page["work"]["dragging"], false);
    assert_eq!(fs::read(&path).unwrap(), before);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_tree_and_renamer_keep_inline_edits_and_menu_focus() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut originals = Vec::new();
    for i in 1..=3 {
        let path = home.path().join("books").join(format!("00 씨앗 여행 {i:02}권.cbz"));
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for j in 0..8 {
            zip.start_file(format!("chapter {}/page {}.png", j/3 + 1, j + 1), SimpleFileOptions::default()).unwrap();
            zip.write_all(include_bytes!("../assets/app.png")).unwrap();
        }
        zip.finish().unwrap();
        originals.push((path.clone(), fs::read(path).unwrap()));
    }
    let mut app = launch();
    app.operation("");
    app.operation("organize-work-one");
    app.operation("organize-keys-shift-right");
    app.operation("organize-keys-shift-right");
    let group = app.operation("organize-keys-f1");
    assert_eq!(group["work"]["organizer"], json!([1,10,0,9,9]));
    let crumbs = &group["work"]["organizerFocus"]["firstRow"]["trail"];
    assert_eq!(crumbs[0], true);
    assert_eq!(crumbs[1].as_array().unwrap().len(), 3);
    assert_eq!(crumbs[1][2], "books");
    for (target, expected) in [("org-title-over", [1., 0.]), ("org-volume-over", [0., 1.]), ("leave", [0., 0.])] {
        let hover = app.operation(&format!("organize-keys-bar-{target}"));
        assert_eq!(hover["work"]["organizerFocus"]["rowHover"], json!(expected), "{target}");
        assert_eq!(hover["work"]["organizer"], group["work"]["organizer"]);
        assert_eq!(hover["work"]["menu"], "None");
    }
    assert_eq!(app.operation("organize-keys-bar-org-folders-over")["work"]["menu"], "OrgFolders");
    assert_eq!(app.operation("organize-keys-bar-org-names-over")["work"]["menu"], "OrgRules");
    assert_eq!(app.operation("organize-keys-bar-leave")["work"]["menu"], "None");
    for (control, menu) in [("org-folder", "OrgFolders"), ("org-batch", "OrgRules")] {
        assert_eq!(app.operation(&format!("organize-keys-bar-{control}"))["work"]["menu"], menu);
        assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], control);
    }
    // The isolated desktop has no external protocol handler or system clipboard.
    for (control, reason) in [("org-copy-folder", "폴더명을 복사하지 못했습니다."), ("org-search-folder", "Everything 검색을 열지 못했습니다.")] {
        let click = app.operation(&format!("organize-keys-bar-{control}"));
        assert_eq!(click["work"]["organizer"], group["work"]["organizer"]);
        assert_eq!(click["work"]["menu"], "None");
        assert!(app.operation("organize-gap-notice")["notice"].as_str().unwrap().starts_with(reason));
    }
    let path = app.operation("organize-keys-bar-org-path-padding");
    assert_eq!(path["work"]["organizerFocus"]["path"], true);
    assert_eq!(path["work"]["organizerFocus"]["pathSelected"], false);
    assert!(path["work"]["organizerFocus"]["caret"].as_u64().unwrap() > 0);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "org-open");
    let opened = app.operation("organize-keys-enter");
    assert_eq!(opened["work"]["organizerFocus"]["opened"], path["work"]["organizerFocus"]["pathValue"]);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "org-folder");
    for row in 0..3 {
        let option = app.operation("organize-keys-tab");
        assert_eq!(option["work"]["menu"], "OrgFolders");
        assert_eq!(option["controls"]["cursor"], row);
    }
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "org-batch");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["cursor"], 0);
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "org-batch");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "org-folder");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "org-open");
    assert_eq!(app.operation("organize-keys-shift-tab")["work"]["organizerFocus"]["pathSelected"], true);
    let path_end = app.operation("organize-ime-ctrl-end")["work"]["organizerFocus"]["caret"].as_u64().unwrap();
    let word = app.operation("organize-ime-ctrl-left");
    let focus = &word["work"]["organizerFocus"];
    assert_eq!(focus["path"], true);
    assert!(focus["caret"].as_u64().unwrap() < path_end);
    assert_eq!(word["work"]["organizer"], group["work"]["organizer"]);
    assert_eq!(app.operation("organize-ime-ctrl-right")["work"]["organizerFocus"]["caret"], path_end);
    assert_eq!(app.operation("organize-ime-shift-home")["work"]["organizerFocus"]["pathSelected"], true);
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "org-group");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "org-expand");
    assert_eq!(app.operation("organize-keys-space")["work"]["organizer"][1], 1);
    assert_eq!(app.operation("organize-keys-enter")["work"]["organizer"][1], 10);
    app.operation("organize-keys-tab");
    assert_eq!(app.operation("organize-keys-tab")["work"]["organizerFocus"]["path"], true);
    let done = app.operation("organize-keys-enter");
    assert_eq!(done["work"]["organizerFocus"]["tree"], true);
    assert_eq!(done["work"]["organizerFocus"]["missingPath"], false);
    assert_eq!(app.operation("organize-keys-bar-org-fold")["work"]["organizer"][1], 1);
    for i in [1, 2, 3, 4, 5, 6, 7, 8, 9, 1] {
        let result = app.operation("organize-keys-bar-org-conflicts");
        assert_eq!(result["work"]["organizerFocus"]["active"], i);
        assert_eq!(result["work"]["organizer"][1], 10);
    }
    assert_eq!(app.operation("organize-keys-delete")["work"]["queues"][0][0], 3);
    for op in ["keys-enter", "keys-escape", "keys-space", "keys-pagedown", "keys-pageup", "gesture-org-double"] {
        let kept = app.operation(&format!("organize-{op}"));
        assert_eq!(kept["work"]["menu"], "None", "{op}");
        assert_eq!(kept["work"]["organizerFocus"]["active"], 1, "{op}");
        assert_eq!(kept["work"]["organizer"], json!([1,10,1,9,9]), "{op}");
        assert_eq!(kept["work"]["queues"][0][1], 3, "{op}");
    }
    assert_eq!(app.operation("organize-gesture-org-blank")["work"]["organizer"][2], 0);
    assert_eq!(app.operation("organize-gesture-org-hold")["work"]["organizer"][2], 0);
    assert_eq!(app.operation("organize-gesture-org-release")["work"]["organizer"][2], 3);
    assert_eq!(app.operation("organize-gesture-org-item")["work"]["organizer"][2], 1);
    assert_eq!(app.operation("organize-keys-shift-r")["work"]["menu"], "Rename");
    app.operation("organize-keys-tab");
    let returned = app.operation("organize-keys-escape");
    assert_eq!(returned["work"]["organizerFocus"]["tree"], true);
    assert_eq!(returned["work"]["organizerFocus"]["active"], 1);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "org-expand");
    app.operation("organize-work-shelf");
    let start = app.operation("organize-keys-f2");
    assert_eq!(start["work"]["queues"][1], json!([3,3,0,0]));
    assert_eq!(start["work"]["renamer"]["names"][0], "00.png");
    assert_eq!(start["work"]["images"], json!([true, true]));
    assert_eq!(start["work"]["samePreview"], true);
    assert_eq!(start["work"]["archiveView"][1][3].as_f64(), Some(0.));
    for key in ["delete", "escape", "space"] {
        let untouched = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(untouched["work"]["queues"][1], json!([3,3,0,0]), "{key}");
        assert_eq!(untouched["work"]["filteredPreviews"], json!([true, true]), "{key}");
    }
    let first_options = &start["work"]["renamer"]["confirmed"];
    for (target, field, next, position) in [("file-mark", "Check", "Optimize", 0), ("file-opt", "Optimize", "Strip", 1)] {
        let changed = app.operation(&format!("organize-keys-bar-{target}"));
        assert_eq!(changed["work"]["renamer"]["field"], field);
        assert_ne!(changed["work"]["renamer"]["confirmed"][position], first_options[position]);
        assert_eq!(app.operation("organize-keys-space")["work"]["renamer"]["confirmed"], *first_options);
        assert_eq!(app.operation("organize-keys-tab")["work"]["renamer"]["field"], next);
        assert_eq!(app.operation("organize-keys-shift-tab")["work"]["renamer"]["field"], field);
    }
    assert_eq!(app.operation("organize-keys-bar-file-menu")["work"]["menu"], "ArchiveSource");
    assert_eq!(app.operation("organize-keys-down")["work"]["renamer"]["active"], 1);
    let refreshed = app.operation("organize-keys-bar-file-reload");
    assert_eq!(refreshed["work"]["renamer"]["active"], 0);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-info");
    app.operation("organize-keys-bar-file-menu");
    let other = app.operation("organize-keys-bar-file-other");
    assert_eq!(other["work"]["menu"], "None");
    assert_eq!(other["work"]["renamer"]["active"], 1);
    assert_eq!(app.operation("organize-keys-bar-file-menu")["work"]["menu"], "ArchiveSource");
    let stayed = app.operation("organize-keys-escape");
    assert_eq!(stayed["work"]["menu"], "ArchiveSource");
    assert_eq!(stayed["work"]["renamer"]["table"], 0);
    let next = app.operation("organize-keys-down");
    assert_eq!(next["work"]["renamer"]["active"], 1);
    assert_eq!(next["work"]["renamer"]["source"], 0);
    let all = app.operation("organize-keys-tab");
    assert_eq!(all["work"]["menu"], "ArchiveSource");
    assert_eq!(all["controls"]["control"], "archive-all");
    assert_eq!(app.operation("organize-keys-tab")["work"]["renamer"]["field"], "Check");
    assert_eq!(app.operation("organize-keys-bar-file-menu")["work"]["menu"], "ArchiveSource");
    app.operation("organize-keys-down");
    let name = app.operation("organize-keys-bar-file-rename");
    assert_eq!(name["work"]["menu"], "ArchiveName");
    assert_eq!(name["work"]["renamer"]["source"], 0);
    assert_eq!(name["work"]["renamer"]["active"], 1);
    assert_eq!(name["work"]["renamer"]["selectedAll"], true);
    app.operation("organize-keys-right");
    let caret = app.operation("organize-keys-left")["work"]["renamer"]["caret"].clone();
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-cancel");
    let label = app.operation("organize-keys-bar-tool-archive-name-label");
    assert_eq!(label["work"]["renamer"]["editing"], true);
    assert_eq!(label["work"]["renamer"]["caret"], caret);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-cancel");
    assert_eq!(app.operation("organize-keys-shift-tab")["work"]["renamer"]["editing"], true);
    assert_eq!(app.operation("organize-keys-escape")["work"]["renamer"]["active"], 1);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-info");
    let last_move = app.operation("organize-keys-shift-tab");
    assert_eq!(last_move["work"]["renamer"]["field"], "Up");
    assert_eq!(last_move["work"]["renamer"]["fieldRow"], 7);
    assert_eq!(last_move["work"]["renamer"]["row"], 0);
    app.operation("organize-keys-end");
    app.operation("organize-keys-home");
    let marked = app.operation("organize-keys-bar-page-delete");
    assert_eq!(marked["work"]["renamer"]["active"], 1);
    assert_eq!(marked["work"]["renamer"]["pageCounts"], json!([7, 1]));
    assert_eq!(marked["work"]["pages"], json!([8, 0, 0]));
    assert_eq!(app.operation("organize-keys-space")["work"]["renamer"]["pageCounts"], json!([8, 0]));
    app.operation("organize-keys-bar-file-next");
    assert_eq!(app.operation("organize-keys-home")["work"]["renamer"]["active"], 0);
    let clicked = app.operation("organize-keys-bar-page-name");
    assert_eq!(clicked["work"]["renamer"]["editing"], true);
    assert_eq!(clicked["work"]["renamer"]["caret"], "00.png".len());
    assert_eq!(clicked["work"]["renamer"]["selectedAll"], false);
    assert_eq!(app.operation("organize-keys-home")["work"]["renamer"]["caret"], 0);
    let padding = app.operation("organize-keys-bar-page-name-padding");
    assert_eq!(padding["work"]["renamer"]["caret"], "00.png".len());
    assert_eq!(padding["work"]["renamer"]["editing"], true);
    let selection = app.operation("organize-gesture-page-select");
    assert_eq!(selection["work"]["renamer"]["selectedAll"], true);
    assert_eq!(selection["work"]["renamer"]["order"], clicked["work"]["renamer"]["order"]);
    let down = app.operation("organize-keys-tab");
    assert_eq!(down["work"]["renamer"]["field"], "Down");
    assert_eq!(down["work"]["renamer"]["row"], 0);
    let preview = app.operation("organize-keys-down");
    assert_eq!(preview["work"]["renamer"]["row"], 1);
    assert_eq!(preview["work"]["renamer"]["field"], "Down");
    assert_eq!(preview["work"]["renamer"]["fieldRow"], 0);
    let moved = app.operation("organize-keys-enter");
    assert_eq!(moved["work"]["renamer"]["row"], 1);
    assert_eq!(moved["work"]["renamer"]["order"][1], start["work"]["renamer"]["currentPage"]);
    assert_eq!(moved["work"]["renamer"]["order"][0], start["work"]["renamer"]["order"][1]);
    assert_eq!(moved["work"]["renamer"]["names"], start["work"]["renamer"]["names"]);
    app.operation("organize-keys-bar-page-name");
    app.operation("organize-keys-tab");
    let back = app.operation("organize-keys-shift-tab");
    assert_eq!(back["work"]["renamer"]["editing"], true);
    assert_eq!(back["work"]["renamer"]["selectedAll"], true);
    assert_eq!(back["work"]["renamer"]["selection"], json!([6, 0]));
    assert_eq!(app.operation("organize-keys-left")["work"]["renamer"]["selection"], json!([0, 0]));
    assert_eq!(app.operation("organize-keys-shift-end")["work"]["renamer"]["selection"], json!([0, 6]));
    assert_eq!(app.operation("organize-ren-duplicate")["work"]["renamer"]["conflicts"], 2);
    for key in ["enter", "escape"] {
        let duplicate = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(duplicate["work"]["renamer"]["editing"], true);
        assert_eq!(duplicate["work"]["renamer"]["conflicts"], 2);
    }
    let restored = app.operation("organize-keys-ctrl-z");
    assert_eq!(restored["work"]["renamer"]["conflicts"], 0);
    assert_eq!(restored["work"]["renamer"]["names"][0], "00.png");
    let before_drag = &restored["work"]["renamer"]["order"];
    assert_eq!(app.operation("organize-gesture-page-hold")["work"]["renamer"]["order"], *before_drag);
    let dropped = app.operation("organize-gesture-page-drop");
    assert_eq!(dropped["work"]["renamer"]["order"][1], before_drag[0]);
    assert_eq!(dropped["work"]["renamer"]["row"], 1);
    assert_eq!(dropped["work"]["renamer"]["names"], restored["work"]["renamer"]["names"]);
    assert_eq!(app.operation("organize-gesture-page-reverse")["work"]["renamer"]["order"], *before_drag);
    assert_eq!(app.operation("organize-gesture-page-outside")["work"]["renamer"]["order"], *before_drag);
    let edge = app.operation("organize-gesture-page-edge");
    let scroll = &edge["work"]["renamer"]["scroll"][1];
    assert!(scroll[3].as_f64().unwrap() > 0., "{scroll}");
    assert_eq!(edge["work"]["renamer"]["order"], *before_drag);
    let exit = app.operation("organize-gesture-page-exit");
    assert_eq!(exit["work"]["renamer"]["order"], *before_drag);
    assert_eq!(exit["work"]["renamer"]["row"], 0);
    let stayed = app.operation("organize-keys-home");
    assert_eq!(stayed["work"]["renamer"]["scroll"][1][3], exit["work"]["renamer"]["scroll"][1][3]);
    app.operation("organize-keys-down");
    let top = app.operation("organize-keys-home");
    assert_eq!(top["work"]["renamer"]["scroll"][1][3].as_f64(), Some(0.));
    for marked in [true, false, true] {
        let changed = app.operation("organize-keys-bar-page-delete");
        let (remaining, removed, first, second) = if marked { (7, 1, "", "00.png") } else { (8, 0, "00.png", "01.png") };
        assert_eq!(changed["work"]["pages"], json!([remaining, removed, 0]));
        assert_eq!(changed["work"]["renamer"]["names"][0], first);
        assert_eq!(changed["work"]["renamer"]["names"][1], second);
    }
    let page = app.operation("organize-keys-bar-page-next");
    assert_eq!(page["work"]["renamer"]["row"], 1);
    assert_eq!(page["work"]["images"], json!([true, true]));
    assert_eq!(page["work"]["samePreview"], false);
    for key in ["delete", "backspace", "space", "pageup", "pagedown", "enter", "escape", "f2"] {
        let step = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(step["work"]["pages"], page["work"]["pages"], "{key}");
        assert_eq!(step["work"]["renamer"]["row"], 1);
        assert_eq!(step["work"]["renamer"]["table"], 1, "{key}");
        assert_eq!(step["work"]["renamer"]["editing"], false);
    }
    assert_eq!(app.operation("organize-keys-end")["work"]["renamer"]["row"], 7);
    let away = app.operation("organize-keys-pageup");
    let same = app.operation("organize-keys-end");
    assert_eq!(same["work"]["renamer"]["scroll"][1], away["work"]["renamer"]["scroll"][1]);
    let remove = app.operation("organize-keys-shift-tab");
    let field = &remove["work"]["renamer"];
    assert_eq!(field["field"], "Remove");
    assert_eq!(field["fieldRow"], 2);
    assert_eq!(field["active"], 0);
    assert_eq!(field["row"], 7);
    let strip = app.operation("organize-keys-shift-tab");
    assert_eq!(strip["work"]["renamer"]["field"], "Strip");
    assert_eq!(strip["work"]["renamer"]["active"], 2);
    assert_eq!(strip["work"]["renamer"]["row"], 0);
    assert_eq!(app.operation("organize-keys-bar-file-next")["work"]["renamer"]["active"], 1);
    for key in ["pageup", "pagedown", "f2"] {
        let stayed = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(stayed["work"]["menu"], "None");
        assert_eq!(stayed["work"]["renamer"]["active"], 1, "{key}");
        assert_eq!(stayed["work"]["renamer"]["table"], 0);
    }
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-all");
    let first = app.operation("organize-keys-tab");
    assert_eq!(first["work"]["renamer"]["field"], "Check");
    assert_eq!(first["work"]["renamer"]["active"], 0);
    assert_eq!(first["work"]["renamer"]["names"][0], "");
    assert_eq!(first["work"]["renamer"]["row"], 0);
    for key in ["down", "end", "delete", "backspace", "home"] {
        let kept = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(kept["work"]["renamer"]["field"], "Check", "{key}");
        assert_eq!(kept["work"]["renamer"]["active"], 0, "{key}");
        assert_eq!(kept["work"]["queues"][1], first["work"]["queues"][1], "{key}");
    }
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "archive-all");
    assert_eq!(app.operation("organize-keys-bar-file-next")["work"]["renamer"]["active"], 1);
    assert_eq!(app.operation("organize-keys-bar-tool-pattern-label")["work"]["menu"], "ArchivePattern");
    assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], "rename-pattern");
    let start = app.operation("organize-keys-bar-tool-start-label");
    assert_eq!(start["work"]["renamer"]["editing"], true);
    assert_eq!(start["work"]["renamer"]["selectedAll"], false);
    assert_eq!(start["work"]["renamer"]["caret"], 1);
    assert_eq!(app.operation("organize-keys-home")["work"]["renamer"]["caret"], 0);
    app.operation("organize-keys-tab");
    let back = app.operation("organize-keys-bar-tool-start-label");
    assert_eq!(back["work"]["renamer"]["caret"], 0);
    app.operation("organize-keys-tab");
    assert_eq!(app.operation("organize-keys-bar-archive-start")["work"]["renamer"]["editing"], true);
    for (key, expected) in [("down", 0), ("up", 1), ("up", 2), ("down", 1), ("backspace", 0), ("up", 1), ("escape", 1)] {
        let edit = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(edit["work"]["renamer"]["start"], expected, "{key}");
        assert_eq!(edit["work"]["renamer"]["editing"], true);
    }
    for key in ["space", "x"] {
        app.operation("organize-keys-ctrl-a");
        let zero = app.operation(&format!("organize-keys-{key}"));
        assert_eq!(zero["work"]["renamer"]["startText"], "0", "{key}");
        assert_eq!(zero["work"]["renamer"]["names"][0], "00.png");
        let padded = app.operation("organize-keys-3");
        assert_eq!(padded["work"]["renamer"]["startText"], "03");
        assert_eq!(padded["work"]["renamer"]["names"][0], "03.png");
        assert_eq!(app.operation("organize-keys-tab")["work"]["renamer"]["startText"], "03");
        assert_eq!(app.operation("organize-keys-shift-tab")["work"]["renamer"]["selectedAll"], true);
    }
    app.operation("organize-keys-ctrl-a");
    app.operation("organize-keys-1");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "rename-step");
    assert_eq!(app.operation("organize-keys-space")["work"]["renamer"]["start"], 0);
    assert_eq!(app.operation("organize-keys-tab")["work"]["renamer"]["editing"], true);
    app.operation("organize-keys-1");
    let renumbered = app.operation("organize-keys-enter");
    assert_eq!(renumbered["work"]["renamer"]["start"], 1);
    assert_eq!(renumbered["work"]["renamer"]["names"][0], "01.png");
    assert_eq!(renumbered["work"]["renamer"]["editing"], true);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "rename-step");
    assert_eq!(app.operation("organize-keys-bar-rename-pattern")["work"]["menu"], "ArchivePattern");
    app.operation("organize-keys-end");
    assert_eq!(app.operation("organize-keys-enter")["work"]["renamer"]["editing"], true);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "rename-step");
    assert_eq!(app.operation("organize-keys-bar-rename-keep")["controls"]["control"], "rename-keep");
    assert_eq!(app.operation("organize-keys-space")["work"]["renamer"]["editing"], true);
    app.operation("organize-keys-2");
    assert_eq!(app.operation("organize-keys-enter")["work"]["renamer"]["names"][0], "2_01.png");
    app.operation("organize-keys-bar-file-next");
    assert_eq!(app.operation("organize-keys-delete")["work"]["queues"][1], json!([2,2,0,0]));
    app.operation("organize-keys-bar-file-menu");
    let closed = app.operation("organize-keys-backspace");
    assert_eq!(closed["work"]["menu"], "None");
    assert_eq!(closed["work"]["queues"][1], json!([1,1,0,0]));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    for (path, bytes) in originals { assert_eq!(fs::read(path).unwrap(), bytes); }
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_tree_restores_folded_scroll_and_tabs_to_the_first_group_without_losing_the_last_selection() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    let names = ["Alps", "Bird", "Comet", "Dawn", "Earth", "Fawn", "Grass", "Hills", "Ice", "Juno"];
    for name in names {
        let path = home.path().join("books").join(format!("00 {name} 01권.cbz"));
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        for index in 1..=3 {
            zip.start_file(format!("chapter {index}/page.png"), SimpleFileOptions::default()).unwrap();
            zip.write_all(include_bytes!("../assets/app.png")).unwrap();
        }
        zip.finish().unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("appearance-english");
    app.operation("organize-work-one");
    for _ in 1..names.len() { app.operation("organize-keys-shift-right"); }
    app.operation("organize-keys-f1");
    app.operation("organize-keys-home");
    let returned = app.operation("organize-gesture-org-end-home")["work"]["organizerFocus"].clone();
    assert_eq!(returned["active"], 0);
    assert_eq!(returned["scroll"].as_f64(), Some(0.));
    let end = app.operation("organize-keys-end")["work"]["organizerFocus"].clone();
    assert!(end["scroll"].as_f64().unwrap() > 0.);
    let pressed = app.operation("organize-gesture-org-home-end")["work"]["organizerFocus"].clone();
    assert_eq!(pressed["active"], end["active"]);
    assert_eq!(pressed["scroll"], end["scroll"]);
    app.operation("organize-keys-home");
    let swept = app.operation("organize-gesture-org-sweep")["work"]["organizerFocus"].clone();
    assert!(swept["scroll"].as_f64().unwrap() > 0.);
    assert!(swept["preview"].as_u64().unwrap() > 1, "{swept}");
    let dropped = app.operation("organize-gesture-org-sweep-end");
    assert_eq!(dropped["work"]["organizer"][2], swept["preview"], "{} {swept}", dropped["work"]["organizerFocus"]);
    app.operation("organize-keys-home");
    let drag = app.operation("organize-gesture-org-thumb-end")["work"]["organizerFocus"].clone();
    assert_eq!(drag["scroll"], drag["extent"]);
    for target in ["volume", "heading", "path", "columns"] {
        app.operation("organize-keys-home");
        let wheel = app.operation(&format!("organize-gesture-org-wheel-{target}"));
        assert!(wheel["work"]["organizerFocus"]["scroll"].as_f64().unwrap() > 0., "{target}");
        assert_eq!(wheel["work"]["organizerFocus"]["active"], 0, "{target}");
    }
    let sticky = app.operation("organize-gesture-org-wheel-heading");
    assert!(sticky["work"]["organizerFocus"]["scroll"].as_f64().unwrap() > 48.);
    assert!(sticky["work"]["scrollFrames"].as_array().unwrap().is_empty());
    app.operation("organize-keys-home");
    let mut wheel = |target: &str| {
        let work = app.operation(&format!("organize-gesture-org-wheel-{target}"))["work"].clone();
        let offset = work["organizerFocus"]["scroll"].as_f64().unwrap();
        let frames: Vec<_> = work["scrollFrames"].as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect();
        (offset, frames)
    };
    let (step, frames) = wheel("step");
    assert!(step > 0. && frames.iter().any(|&y| y > 0. && y < step), "{step}: {frames:?}");
    assert!(frames.windows(2).all(|p| p[1] >= p[0]));
    let (repeated, _) = wheel("repeat");
    assert!((repeated - 4. * step).abs() < 0.5, "{repeated} vs {step}");
    let (reversed, frames) = wheel("reverse");
    assert!((reversed - 3. * step).abs() < 0.5 && frames.windows(2).all(|p| p[1] <= p[0]));
    let (reduced, frames) = wheel("reduced");
    assert!(frames.is_empty() && (reduced - repeated).abs() < 0.5);
    wheel("heading");
    let mut key = |key: &str| app.operation(&format!("organize-keys-{key}"))["work"].clone();
    for (op, index) in [("home", 0), ("down", 1), ("down", 2), ("up", 1), ("up", 0),
        ("right", 1), ("up", 0), ("left", 0), ("down", 1), ("right", 2), ("down", 3), ("up", 2)] {
        assert_eq!(key(op)["organizerFocus"]["active"], index, "{op} => {index}");
    }
    assert_eq!(key("shift-down")["organizer"][2], 2);
    assert_eq!(key("shift-up")["organizer"][2], 1);
    let folded = key("left");
    assert_eq!(folded["organizerFocus"]["active"], 1);
    assert_eq!(folded["organizer"][1], 34);
    assert_eq!(key("right")["organizer"][1], 37);
    assert_eq!(key("right")["organizerFocus"]["active"], 2);
    key("home");
    key("right");
    let last = app.operation("organize-keys-end");
    let offset = last["work"]["organizerFocus"]["scroll"].as_f64().unwrap();
    assert!(last["work"]["scrollFrames"].as_array().unwrap().iter().any(|n| {
        let y = n.as_f64().unwrap();
        y > 0. && y < offset
    }));
    assert!(offset > 500.);
    app.operation("organize-keys-ctrl-a");
    let folded = app.operation("organize-keys-left");
    assert!(folded["work"]["organizerFocus"]["scroll"].as_f64().unwrap() < offset);
    assert_eq!(app.operation("organize-keys-right")["work"]["organizerFocus"]["scroll"].as_f64(), Some(offset));
    app.operation("organize-keys-left");
    let manual = app.operation("organize-keys-pageup");
    assert_eq!(app.operation("organize-keys-right")["work"]["organizerFocus"]["scroll"], manual["work"]["organizerFocus"]["scroll"]);
    app.operation("organize-keys-end");
    let title = app.operation("organize-keys-tab");
    assert_eq!(title["controls"]["control"], "org-expand");
    assert_eq!(title["controls"]["controlId"], 0);
    assert!(title["work"]["organizerFocus"]["scroll"].as_f64().unwrap() < 64.);
    assert_eq!(title["work"]["organizerFocus"]["active"], 36);
    app.operation("organize-keys-shift-tab");
    for index in (32..36).rev() {
        assert_eq!(app.operation("organize-keys-up")["work"]["organizerFocus"]["active"], index);
    }
    let removed = app.operation("organize-keys-backspace");
    assert_eq!(removed["work"]["organizer"][2], 1);
    assert_eq!(removed["work"]["organizerFocus"]["active"], 32);
    let removed_last = app.operation("organize-keys-delete");
    assert_eq!(removed_last["work"]["organizerFocus"]["active"], 28);
    assert!(names.iter().all(|name| home.path().join("books").join(format!("00 {name} 01권.cbz")).is_file()));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_group_menu_opens_above_lower_rows_and_scrolls_to_the_last_option() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    for name in ["00 Forest.cbz", "01 River.cbz", "02 Sea.cbz"] {
        let mut zip = ZipWriter::new(File::create(home.path().join("books").join(name)).unwrap());
        for index in 1..=3 {
            zip.start_file(format!("chapter {index}/page.png"), SimpleFileOptions::default()).unwrap();
            zip.write_all(include_bytes!("../assets/app.png")).unwrap();
        }
        zip.finish().unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("organize-work-one");
    app.operation("organize-keys-shift-right");
    app.operation("organize-keys-shift-right");
    app.operation("organize-keys-f1");
    app.operation("appearance-english");
    app.operation("organize-keys-home");
    let all = app.operation("organize-keys-ctrl-a");
    assert_eq!(all["work"]["organizer"][2], 3);
    assert_eq!(all["work"]["organizerFocus"]["scroll"].as_f64(), Some(0.));
    assert_eq!(app.operation("organize-keys-left")["work"]["organizer"][1], 3);
    let expanded = app.operation("organize-keys-right");
    assert_eq!(expanded["work"]["organizer"][2], 3);
    assert_eq!(expanded["work"]["organizerFocus"]["scroll"].as_f64(), Some(0.));
    for index in (4..8).rev() {
        assert_eq!(app.operation("organize-keys-up")["work"]["organizerFocus"]["active"], index);
    }
    assert_eq!(app.operation("organize-keys-alt-up")["work"]["organizerFocus"]["active"], 4);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "org-expand");
    assert_eq!(app.operation("organize-keys-space")["work"]["organizerFocus"]["active"], 1);
    assert_eq!(app.operation("organize-keys-enter")["work"]["organizerFocus"]["active"], 4);
    assert_eq!(app.operation("organize-keys-home")["work"]["organizerFocus"]["tree"], true);
    let opened = app.operation("organize-keys-bar-org-batch-second");
    assert_eq!(opened["work"]["menu"], "OrgRules");
    let list = &opened["controls"]["dropdown"];
    assert!(list["top"].as_f64().unwrap() >= list["tree"][0].as_f64().unwrap(), "{list}");
    assert!(list["bottom"].as_f64().unwrap() <= list["triggerTop"].as_f64().unwrap(), "{list}");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["cursor"], 0);
    let inside = app.operation("organize-keys-down");
    assert_eq!(inside["controls"]["cursor"], 0);
    assert_eq!(inside["controls"]["scroll"].as_f64(), Some(40.));
    let end = app.operation("organize-keys-end");
    assert_eq!(end["controls"]["scroll"], list["extent"]);
    assert_eq!(end["work"]["organizerFocus"]["scroll"].as_f64(), Some(0.));
    for row in 1..9 {
        let next = app.operation("organize-keys-tab");
        assert_eq!(next["controls"]["cursor"], row);
        assert_eq!(next["controls"]["inView"], true);
    }
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["cursor"], 7);
    assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], "org-batch");
    app.operation("organize-keys-bar-org-batch-second");
    let down = app.operation("organize-keys-down");
    assert_eq!(down["work"]["menu"], "None");
    assert_eq!(down["controls"]["control"], "org-batch");
    assert_eq!(down["work"]["organizerFocus"]["scroll"].as_f64(), Some(40.));
    let again = app.operation("organize-keys-down");
    assert_eq!(again["work"]["menu"], "None");
    assert_eq!(again["work"]["organizerFocus"]["scroll"].as_f64(), Some(80.));
    let bottom = app.operation("organize-keys-end");
    let tree = &bottom["work"]["organizerFocus"];
    assert_eq!(tree["scroll"], tree["extent"]);
    assert_eq!(tree["active"], opened["work"]["organizerFocus"]["active"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn archive_large_text_keeps_both_tables_visible_and_follows_keyboard_focus() {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "808").env("BM_HEIGHT", "590");
    });
    let path = home.path().join("books/00 모험.cbz");
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for index in 0..4 {
        zip.start_file(format!("장 {index}/page.png"), SimpleFileOptions::default()).unwrap();
        zip.write_all(include_bytes!("../assets/app.png")).unwrap();
    }
    zip.finish().unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("organize-work-one");
    app.operation("organize-keys-f1");
    let large = app.operation("appearance-english");
    let organizer = &large["work"]["archiveView"][0];
    assert!(organizer[4].as_f64().unwrap() > 115., "{organizer}");
    app.operation("organize-keys-home");
    assert_eq!(app.operation("organize-keys-bar-org-path")["work"]["organizerFocus"]["path"], true);
    app.operation("organize-keys-enter");
    for (control, menu) in [("org-folder", "OrgFolders"), ("org-batch", "OrgRules")] {
        let opened = app.operation(&format!("organize-keys-bar-{control}"));
        assert_eq!(opened["work"]["menu"], menu);
        let list = &opened["controls"]["dropdown"];
        assert!(list["top"].as_f64().unwrap() >= list["tree"][0].as_f64().unwrap(), "{list}");
        assert!(list["bottom"].as_f64().unwrap() <= list["tree"][1].as_f64().unwrap() - 3., "{list}");
        if menu == "OrgRules" {
            assert!(list["extent"].as_f64().unwrap() > 0., "{list}");
            let first = app.operation("organize-keys-tab");
            assert_eq!(first["controls"]["cursor"], 0);
            let end = app.operation("organize-keys-end");
            assert_eq!(end["controls"]["scroll"], list["extent"]);
            assert_eq!(end["controls"]["cursor"], 0);
            let start = app.operation("organize-keys-home");
            assert_eq!(start["controls"]["cursor"], 0);
            assert_eq!(start["controls"]["inView"], true);
            for row in 1..8 {
                let next = app.operation("organize-keys-tab");
                assert_eq!(next["controls"]["cursor"], row);
                assert_eq!(next["controls"]["inView"], true);
                if row == 7 { assert!(next["controls"]["scroll"].as_f64().unwrap() > 0.); }
            }
        }
        assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], control);
    }
    app.operation("organize-work-shelf");
    let large = app.operation("organize-keys-f2");
    let tables = &large["work"]["archiveView"][1];
    assert!(tables[3].as_f64().unwrap() > 0., "{tables}");
    // The action bar stays below the scroll viewport even when the stacked
    // tables are taller than the window.
    assert!(tables[1].as_f64().unwrap() < 540., "{tables}");
    assert!(tables[4].as_f64().unwrap() >= 47. && tables[5].as_f64().unwrap() >= 47., "{tables}");
    app.operation("organize-keys-bar-rename-pattern");
    app.operation("organize-keys-escape");
    let mut key = |reverse| app.operation(if reverse { "organize-keys-shift-tab" } else { "organize-keys-tab" });
    let first_page = (0..18).map(|_| key(false)).find(|s| s["work"]["renamer"]["field"] == "Delete").unwrap();
    assert!(first_page["work"]["archiveView"][1][2].as_f64().unwrap() > 0.);
    assert_eq!(first_page["work"]["archiveView"][1][1], tables[1]);
    let pattern = (0..18).map(|_| key(true)).find(|s| s["controls"]["control"] == "rename-pattern").unwrap();
    assert!(pattern["work"]["archiveView"][1][2].as_f64().unwrap() < 12.);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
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
    let sent = app.operation("organize-key-f3");
    assert_eq!(sent["work"]["menu"], "None");
    assert_eq!(sent["work"]["queues"][2], json!([2,2,0,0]));
    assert_eq!(app.operation("organize-key-space")["work"]["queues"][2], json!([2,2,0,0]));
    assert_eq!(app.operation("organize-keys-bar-meta-task")["work"]["metadata"]["treePanel"], true);
    assert_eq!(app.operation("organize-key-space")["work"]["queues"][2], json!([2,2,0,0]));
    let checked = app.operation("organize-keys-bar-meta-check");
    assert_eq!(checked["work"]["metadata"]["treeFocused"], true);
    assert_eq!(checked["work"]["queues"][2], json!([2,1,0,0]));
    assert_eq!(app.operation("organize-key-space")["work"]["queues"][2], json!([2,2,0,0]));
    assert_eq!(app.operation("organize-key-space")["work"]["queues"][2], json!([2,1,0,0]));
    app.operation("organize-work-replace");
    assert_eq!(app.operation("organize-work-cancel")["work"]["queues"][2],json!([2,1,0,0]));
    app.operation("organize-work-one");
    assert_eq!(app.operation("organize-key-f1")["work"]["queues"][0],json!([1,1,0,0]));
    app.operation("organize-work-shelf");
    let repeated = app.operation("organize-key-f1");
    assert_eq!(repeated["work"]["queues"][0], json!([1,1,0,1]));
    assert_eq!(repeated["work"]["menu"], "None");
    app.operation("organize-key-escape");
    app.operation("organize-work-shelf");
    let renamed=app.operation("organize-key-f2");
    assert_eq!(renamed["work"]["queues"][1],json!([1,1,0,0]));
    assert_eq!(renamed["work"]["images"],json!([true,true]));
    app.operation("organize-ren-edit");
    app.operation("organize-enter");
    let marked=app.operation("organize-ren-delete");
    assert_eq!(marked["work"]["pages"][1],1);
    assert_eq!(marked["work"]["renamer"]["field"], "Delete");
    assert_eq!(marked["work"]["renamer"]["names"][1], "Page_02.png");
    assert_eq!(marked["work"]["renamer"]["names"][2], "");
    assert_eq!(app.operation("organize-key-space")["work"]["pages"][1],0);
    app.operation("organize-key-escape");
    let blocked = app.operation("organize-ren-run");
    assert_eq!(blocked["work"]["menu"], "None");
    assert_eq!(blocked["work"]["pages"][0], 12);
    let cbr = app.operation("organize-ren-cbr-preview");
    assert_eq!(cbr["work"]["menu"], "ArchiveConfirm");
    assert_eq!(cbr["controls"]["control"], "archive-confirm-run");
    for name in ["archive-cancel", "archive-confirm-cbr", "archive-confirm-bak", "close"] {
        assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], name);
    }
    app.operation("organize-keys-tab");
    app.operation("organize-keys-tab");
    assert_eq!(app.operation("organize-keys-enter")["work"]["menu"], "ArchiveConfirm");
    assert_eq!(app.operation("organize-keys-space")["work"]["renamer"]["legacyCbr"], true);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "archive-cancel");
    assert_eq!(app.operation("organize-keys-enter")["work"]["menu"], "None");
    assert_eq!(app.operation("organize-ren-cbr-preview")["work"]["renamer"]["legacyCbr"], false);
    app.operation("organize-keys-escape");
    app.operation("organize-keys-bar-work-clear-down");
    assert_eq!(app.operation("organize-keys-bar-work-clear-away")["work"]["queues"][1], json!([1,1,0,0]));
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
    let drop = app.operation("organize-work-meta-drop");
    assert_eq!(drop["work"]["menu"], "MetadataScope");
    let added=app.operation("organize-work-parents");
    assert_eq!(added["work"]["queues"][2],json!([3,2,0,0]));
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
    assert_eq!(fs::read(archive).unwrap(),before);
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn shelf_drag_keeps_the_hovered_tab_and_distinguishes_tabs_from_workspaces() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    app.operation("root");
    let mut step = |op: &str| app.operation(&format!("organize-{op}"))["work"].clone();
    step("keys-1");
    step("gesture-sweep-cover");
    assert!(step("gesture-carry-over-folder")["dragTab"].is_null());
    assert_eq!(step("gesture-carry-over-renamer")["dragTab"], "renamer");
    thread::sleep(Duration::from_millis(440));
    let cancelled = step("keys-escape");
    assert_eq!(cancelled["tab"], "renamer");
    assert_eq!(cancelled["dragging"], false);
    assert!(cancelled["fan"].is_null());
    assert_eq!(cancelled["queues"][1][0], 0);
    step("work-shelf");
    step("gesture-sweep-cover");
    let tools = step("gesture-carry-drop-tools");
    assert_eq!(tools["tab"], "tools");
    assert_eq!(tools["menu"], "None");
    step("work-shelf");
    step("gesture-sweep-cover");
    step("gesture-carry-over-metadata");
    thread::sleep(Duration::from_millis(440));
    let over = step("gesture-carry-over-folder");
    assert_eq!(over["tab"], "metadata");
    assert!(over["dragTab"].is_null());
    let body = step("gesture-carry-drop-body");
    assert_eq!(body["menu"], "MetadataScope");
    assert_eq!(body["queues"][2][0], 0);
    step("work-cancel");
    step("work-shelf");
    step("gesture-sweep-cover");
    let header = step("gesture-carry-drop-metadata");
    assert_eq!(header["tab"], "metadata");
    assert_eq!(header["menu"], "None");
    assert_eq!(header["queues"][2][0], 1);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn shelf_drag_replaces_the_same_book_over_the_cover_group_header() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    comic(&home.path().join("books/00.cbz"));
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut step = |name: &str| app.operation(&format!("organize-{name}"))["work"].clone();
    step("keys-tool-cards");
    step("keys-bar-tool-cover");
    for target in ["body", "replace"] {
        if target == "replace" {
            assert_eq!(step("keys-bar-work-check")["tools"]["checked"], 0);
        }
        step("work-shelf");
        step("keys-1");
        step("gesture-sweep-cover");
        assert_eq!(step("gesture-carry-over-tools")["dragTab"], "tools");
        thread::sleep(Duration::from_millis(440));
        let over = step(&format!("gesture-carry-over-{target}"));
        assert_eq!(over["tab"], "tools");
        assert!(over["dragTab"].is_null());
        let dropped = step(&format!("gesture-carry-drop-{target}"));
        assert!(dropped["fan"].is_null());
        assert_eq!(dropped["tools"]["count"], 1);
        assert_eq!(dropped["tools"]["checked"], 1);
    }
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn drag_cards_keep_unsupported_drops_on_the_shelf_and_send_only_matching_paths() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let archive = home.path().join("books/zz.cbz");
    comic(&archive);
    let original = fs::read(&archive).unwrap();
    let mut app = launch();
    app.operation("");
    app.operation("root");
    let mut step = |name: &str| app.operation(&format!("organize-{name}"))["work"].clone();
    step("keys-1");
    let one = step("gesture-sweep-cover");
    assert_eq!(one["fan"]["counts"], json!([0, 0, 1]));
    assert!(step("gesture-fan-over-0")["fan"]["active"].is_null());
    let rejected = step("gesture-fan-drop-0");
    assert_eq!(rejected["tab"], "folder");
    assert!(rejected["fan"].is_null());
    assert_eq!(rejected["queues"][0], json!([0, 0, 0, 0]));
    step("keys-ctrl-a");
    let three = step("gesture-sweep-cover");
    assert_eq!(three["fan"]["counts"], json!([1, 1, 3]));
    assert_eq!(three["fan"]["total"], 3);
    for i in 0..3 {
        assert_eq!(step(&format!("gesture-fan-over-{i}"))["fan"]["active"], i);
    }
    let cancel = step("keys-escape");
    assert_eq!(cancel["selected"], 3);
    assert_eq!(cancel["dragging"], false);
    step("gesture-sweep-cover");
    step("gesture-fan-over-1");
    let sent = step("gesture-fan-drop-1");
    assert_eq!(sent["tab"], "renamer");
    assert_eq!(sent["queues"], json!([[0,0,0,0],[1,1,0,0],[0,0,0,0]]));
    assert!(sent["fan"].is_null());
    assert_eq!(fs::read(&archive).unwrap(), original);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature="visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn marquee_preview_and_file_drag_use_the_visible_handles_and_modifiers() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for i in 0..8 {
        fs::write(home.path().join(format!("books/{i}.txt")), "산책").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-keys-1");
    let mut step = |name: &str| app.operation(&format!("organize-{name}"))["work"].clone();
    for from in ["cover", "name"] {
        let file = step(&format!("gesture-sweep-{from}"));
        assert!(file["dragging"] == true && file["marquee"].is_null(), "{from}: {file}");
        step("keys-escape");
    }
    let preview = step("gesture-sweep-start");
    assert_eq!(preview["selected"], 0);
    assert_eq!(preview["marquee"], json!([true, true, true, false, false, false]));
    let done = step("gesture-sweep-finish");
    assert_eq!(done["selected"], 3);
    assert_eq!(done["active"], 2);
    assert!(step("gesture-sweep-selected")["marquee"].is_null());
    assert_eq!(step("keys-escape")["selected"], 3);
    assert_eq!(step("gesture-sweep-click")["selected"], 1);
    assert_eq!(step("gesture-sweep-add")["selected"], 3);
    let reverse = step("gesture-sweep-shift");
    assert_eq!(reverse["selected"], 2, "{reverse}");
    assert_eq!(reverse["active"], 1);
    step("keys-escape");
    step("keys-2");
    let file = step("gesture-sweep-title");
    assert!(file["dragging"] == true && file["marquee"].is_null());
    step("keys-escape");
    let tile = step("gesture-sweep-tile");
    assert_eq!(tile["marquee"], json!([true, true, false, false, false, false]));
    assert_eq!(step("keys-escape")["selected"], 0);
    step("keys-3");
    let grid = step("gesture-sweep-grid");
    assert_eq!(grid["marquee"], json!([true, true, true, false, false, false]));
    let cancelled = step("keys-escape");
    assert_eq!(cancelled["selected"], 0);
    assert_eq!(cancelled["dragging"], false);
    assert_eq!(cancelled["queues"], json!([[0,0,0,0], [0,0,0,0], [0,0,0,0]]));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn table_horizontal_wheel_preserves_the_visible_rows() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    for i in 0..82 {
        fs::write(home.path().join(format!("books/{i:03}.txt")), "별과 파도").unwrap();
    }
    let mut app = launch();
    app.operation("");
    let table = app.operation("organize-work-table");
    let start = &table["work"]["tableScroll"];
    let max = start[1].as_f64().unwrap();
    assert!(max > 0., "{start}");
    let mut x = 0.;
    for (op, delta) in [("shift", 72.), ("side", 72.), ("trackpad", -32.)] {
        let state = app.operation(&format!("organize-gesture-table-{op}"));
        let scroll = &state["work"]["tableScroll"];
        x = f64::clamp(x + delta, 0., max);
        assert_eq!(scroll[0].as_f64(), Some(x), "{op} {scroll}");
        assert_eq!(scroll[2], start[2], "{op} {scroll}");
    }
    // Leaving a table before the first frame must cancel the pending wheel step.
    let home = app.operation("organize-gesture-table-home");
    assert_eq!(home["route"], "Dashboard");
    assert_eq!(home["work"]["tableScroll"][0].as_f64(), Some(x));
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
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
    app.operation("root");
    app.operation("organize-keys-1");
    let preview = app.operation("organize-gesture-sweep-start");
    assert_eq!(preview["work"]["marquee"], json!([true, true, true, false, false, false]));
    let wheeled = app.operation("organize-gesture-sweep-wheel");
    assert_eq!(wheeled["work"]["marquee"], json!([true, true, true, true, true, true]));
    let released = app.operation("organize-gesture-sweep-finish");
    assert!(released["work"]["selected"].as_u64().unwrap() >= 6);
    app.operation("organize-keys-home");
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
fn webtoon_keeps_fractional_zoom_between_scroll_modes_until_a_manual_change() {
    let home = tempfile::tempdir().unwrap();
    let mut app = launch_reader_samples(&home);
    app.operation("");
    app.operation("sample-cbz");
    let auto = app.operation("auto-mode");
    assert_eq!(auto["comic"]["webtoon"], true);
    assert_eq!(auto["comic"]["width"], 800.);
    assert_eq!(auto["comic"]["zoom"], 64.27);
    let scroll = app.operation("scroll");
    assert_eq!(scroll["comic"]["zoom"], auto["comic"]["zoom"]);
    assert!(scroll["comic"]["width"].as_f64().unwrap() < 800.);
    assert_eq!(app.operation("auto-mode")["comic"]["width"], auto["comic"]["width"]);
    let step = app.operation("zoom");
    assert_eq!(step["comic"]["zoom"], 69.27);
    assert!(step["comic"]["width"].as_f64().unwrap() > 800.);
    assert_eq!(app.operation("single")["prefs"]["zoom"], 69.27);
    app.operation("close");
    assert_eq!(app.operation("sample-cbz")["prefs"]["zoom"], 69.27);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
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
    assert_eq!(app.operation("immersive")["ambient"]["glows"], 1);
    let middle=app.operation("scroll-thumb");
    let bands=middle["comic"]["bands"].as_array().unwrap();
    assert!((1..=8).contains(&bands.len()));
    assert!(bands[0].as_u64().unwrap()>0);
    assert_eq!(middle["ambient"]["glows"], 1);
    assert_eq!(middle["ambient"]["cached"], 1);
    assert_eq!(middle["page"]["broken"],0);
    assert_eq!(app.operation("bookmark")["marks"],1);
    let enlarged=app.operation("zoom-pointer");
    assert!(enlarged["scrollY"].as_f64().unwrap()>middle["scrollY"].as_f64().unwrap());
    #[cfg(feature = "visual-checks")]
    {
        let height = |view: &Value| {
            let displayed = view["ambient"]["frames"][0]["h"].as_f64().unwrap();
            assert_eq!(view["ambient"]["heights"][0], displayed);
            displayed
        };
        assert!(height(&enlarged) > height(&middle));
    }
    let bottom=app.operation("scroll-end");
    assert_eq!(bottom["comic"]["bands"].as_array().unwrap().last(),Some(&json!(9*2048)));
    assert_eq!(bottom["ambient"]["glows"], 1);
    assert_eq!(app.operation("solid")["ambient"]["cached"], 0);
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
    let system = app.operation("font-system");
    assert_eq!(system["fonts"]["open"], true);
    assert_eq!(app.operation("fonts")["fonts"]["open"], false);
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
    let marked = app.operation("mark-underline");
    assert_eq!(marked["panel"], true);
    assert_eq!(marked["highlights"], 1);
    assert_eq!(app.operation("escape")["panel"], false);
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
    #[cfg(feature = "visual-checks")]
    {
        // The ten-character underline spans parts of both matches. Removing
        // it should reveal both search hits without resubmitting the query.
        assert_eq!(second["paintedMarks"], 1);
        assert_eq!(second["highlights"], 1);
        let exposed = app.operation("viewer-delete-note");
        assert_eq!(exposed["highlights"], 0);
        assert_eq!(exposed["paintedMarks"], 2);
    }
    assert_eq!(second["panel"],true);
    assert_eq!(app.operation("find-no")["results"],0);
    assert_eq!(app.operation("find")["results"],200);
    #[cfg(feature = "visual-checks")]
    {
        app.operation("viewer-focus-nav-entry");
        let down = app.operation("viewer-key-down");
        assert_eq!(down["panelY"], -40.);
        assert_eq!(down["controlIndex"], 0);
        assert_eq!(app.operation("viewer-key-up")["panelY"], 0.);
        assert!(app.operation("viewer-key-pagedown")["panelY"].as_f64().unwrap() < -100.);
        assert_eq!(app.operation("viewer-key-pageup")["panelY"], 0.);
    }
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

#[cfg(feature="visual-checks")]
fn audiobook_fixture(home: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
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
    let books=home.canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("coast.pdf");
    let epub=books.join("walk.epub");
    fs::write(&pdf,include_bytes!("../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let audio=books.join("오디오 1.wav");
    wav(&audio,90);
    wav(&books.join("오디오 2.wav"),12);
    wav(&books.join("오디오 11.wav"),30);
    let manifest=home.join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub,"organize":true,"samples":{"sample-wav":audio}}).to_string()).unwrap();
    (books, manifest)
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_mini_controls_keep_their_hover_and_keyboard_order() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch(home.path(), &flags);
    app.operation("");
    app.operation("sample-wav");
    assert_eq!(app.operation("audio-transfer")["audioMini"], true);
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(run("bar-mini-play")["miniHover"], json!([1., 0., 0.]));
    assert_eq!(run("bar-mini-restore")["miniHover"], json!([0., 1., 0.]));
    assert_eq!(run("bar-mini-close")["miniHover"], json!([0., 0., 1.]));
    assert_eq!(run("bar-leave")["miniHover"], json!([0., 0., 0.]));
    assert_eq!(run("focus-mini-seek")["control"], "mini-seek");
    for control in ["mini-play", "mini-restore", "mini-close"] {
        let focused = run("tab");
        assert_eq!(focused["control"], control);
        assert_eq!(focused["hint"], false);
    }
    assert_eq!(run("shift-tab")["control"], "mini-restore");
    app.operation("audio-restore");
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_removed_bookmark_does_not_pass_enter_to_the_next_delete_button() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let mut app = App::launch(home.path(), &["--folder", books.to_str().unwrap(),
        "--reader-check", manifest.to_str().unwrap()]);
    app.operation("");
    app.operation("sample-wav");
    for i in 1..=4 {
        app.operation(&format!("audio-ms-{}", i * 10000));
        assert_eq!(app.operation("audio-key-b")["marks"], i);
    }
    app.operation("audio-marks");
    assert_eq!(app.operation("audio-ui-tab")["field"], "add-mark");
    assert_eq!(app.operation("audio-ui-tab")["markFocus"], 0);
    assert_eq!(app.operation("audio-ui-enter")["position"], 10.);
    assert_eq!(app.operation("audio-ui-tab")["markFocus"], 1);
    assert_eq!(app.operation("audio-ui-enter")["marks"], 3);
    let repeat = app.operation("audio-ui-enter");
    assert!(repeat["field"].is_null() && repeat["markFocus"].is_null());
    assert_eq!(repeat["bookmarks"], serde_json::json!([20., 30., 40.]));
    for i in 0..4 {
        assert_eq!(app.operation("audio-ui-tab")["markFocus"], i);
    }
    assert_eq!(app.operation("audio-ui-space")["marks"], 2);
    assert_eq!(app.operation("audio-ui-shift-tab")["markFocus"], 1);
    assert_eq!(app.operation("audio-ui-tab")["markFocus"], 2);
    assert_eq!(app.operation("audio-ui-tab")["markFocus"], 3);
    assert_eq!(app.operation("audio-ui-enter")["marks"], 1);
    assert_eq!(app.operation("audio-ui-tab")["field"], "dialog");
    assert_eq!(app.operation("audio-ui-shift-tab")["markFocus"], 1);
    assert_eq!(app.operation("audio-ui-enter")["marks"], 0);
    assert_eq!(app.operation("audio-ui-shift-tab")["field"], "add-mark");
    assert_eq!(app.operation("audio-ui-escape")["field"], "bookmarks");
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_lists_page_independently_and_only_the_focused_list_takes_playback_shortcuts() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    for i in 12..21 {
        fs::copy(books.join("오디오 2.wav"), books.join(format!("오디오 {i}.wav"))).unwrap();
    }
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch(home.path(), &flags);
    app.operation("");
    app.operation("sample-wav");
    app.operation("audio-compact");
    assert_eq!(app.operation("audio-ui-shift-tab")["field"], "queue");
    assert_eq!(app.operation("audio-ui-down")["cursor"], 1);
    let page = app.operation("audio-ui-pagedown");
    assert_eq!(page["cursor"], 1);
    assert_eq!(page["playerQueueOffset"], -109.);
    app.operation("audio-motion-full");
    assert_eq!(app.operation("audio-ui-tab")["field"], "playlist");
    let returned = app.operation("audio-ui-shift-tab");
    assert_eq!(returned["cursor"], 1);
    assert_eq!(returned["playerQueueOffset"], -44.);
    assert_scroll_frames(&returned, 109., 44.);
    assert_eq!(app.operation("audio-ui-pageup")["playerQueueOffset"], 0.);
    assert_eq!(app.operation("audio-ui-end")["cursor"], 11);
    assert_eq!(app.operation("audio-ui-right")["position"], 30.);
    assert_eq!(app.operation("audio-ui-left")["position"], 15.);
    assert_eq!(app.operation("audio-ui-tab")["field"], "playlist");
    assert_eq!(app.operation("audio-ui-enter")["field"], "close-sheet");
    assert_eq!(app.operation("audio-ui-right")["position"], 15.);
    assert_eq!(app.operation("audio-ui-tab")["cursor"], 0);
    assert_eq!(app.operation("audio-ui-down")["cursor"], 1);
    assert_eq!(app.operation("audio-ui-right")["position"], 45.);
    assert_eq!(app.operation("audio-ui-m")["muted"], true);
    assert_eq!(app.operation("audio-ui-b")["marks"], 1);
    let page = app.operation("audio-ui-pagedown");
    assert_eq!(page["cursor"], 1);
    assert_eq!(page["queueOffset"], -149.);
    assert_eq!(app.operation("audio-ui-shift-tab")["field"], "close-sheet");
    let returned = app.operation("audio-ui-tab");
    assert_eq!(returned["cursor"], 1);
    assert_eq!(returned["queueOffset"], -44.);
    assert_scroll_frames(&returned, 149., 44.);
    app.operation("audio-motion-reduced");
    app.operation("audio-ui-pagedown");
    app.operation("audio-ui-shift-tab");
    let instant = app.operation("audio-ui-tab");
    assert_eq!(instant["queueOffset"], -44.);
    assert_eq!(instant["scrollFrames"], json!([]));
    app.operation("audio-ui-pagedown");
    assert_eq!(app.operation("audio-ui-down")["queueOffset"], -88.);
    let back = app.operation("audio-ui-escape");
    assert_eq!(back["field"], "playlist");
    assert_eq!(back["cursor"], 11);
    assert_eq!(back["playerQueueOffset"], -403.);
    assert_eq!(back["bookmarks"], json!([45.]));
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_long_lists_keep_their_overlap_and_restore_the_paused_track() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    for i in 12..39 {
        fs::copy(books.join("오디오 2.wav"), books.join(format!("오디오 {i}.wav"))).unwrap();
    }
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch(home.path(), &flags);
    app.operation("");
    app.operation("sample-wav");
    app.operation("audio-wide");
    assert_eq!(app.operation("audio-ui-shift-tab")["field"], "queue");
    assert_eq!(app.operation("audio-ui-right")["position"], 30.);
    assert_eq!(app.operation("audio-ui-down")["cursor"], 1);
    assert_eq!(app.operation("audio-click-current")["cursor"], 0);
    assert_eq!(app.operation("audio-ui-pagedown")["playerQueueOffset"], -231.);
    let list = app.operation("audio-ui-tab");
    assert_eq!(list["field"], "playlist");
    app.operation("audio-ui-enter");
    app.operation("audio-ui-tab");
    assert_eq!(app.operation("audio-ui-enter")["position"], 30.);
    let next = app.operation("audio-ui-pagedown");
    assert_eq!(next["queueOffset"], -571.);
    assert_eq!(next["cursor"], 0);
    // Mouse paging uses a different overlap, even on the same track.
    app.operation("audio-bar-hover-602");
    app.operation("audio-bar-hold-602");
    assert_eq!(app.operation("audio-bar-release-602")["queueOffset"], -709.);
    // Back at the beginning, a click below the thumb advances 535px.
    app.operation("audio-ui-home");
    app.operation("audio-bar-hover-602");
    app.operation("audio-bar-hold-602");
    assert_eq!(app.operation("audio-bar-release-602")["queueOffset"], -535.);
    app.operation("audio-bar-hover-8");
    app.operation("audio-bar-hold-8");
    assert_eq!(app.operation("audio-bar-release-8")["queueOffset"], 0.);
    app.operation("audio-bar-hover-70");
    app.operation("audio-bar-hold-70");
    let moved = app.operation("audio-bar-drag-155");
    assert_eq!(moved["cursor"], 0);
    assert!((183.0..=185.).contains(&moved["queueOffset"].as_f64().unwrap().abs()));
    app.operation("audio-bar-release-155");
    app.operation("audio-ui-end");
    app.operation("audio-ui-up");
    app.operation("audio-ui-enter");
    let opened = app.operation("audio-still-open");
    assert_eq!(opened["index"], 28);
    assert_eq!(opened["sheet"], false);
    assert_eq!(opened["paused"], true);
    assert_eq!(opened["position"], 0.);
    app.operation("audio-ui-shift-tab");
    app.operation("audio-ui-home");
    app.operation("audio-ui-space");
    let back = app.operation("audio-still-back");
    assert_eq!(back["index"], 0);
    assert_eq!(back["position"], 30.);
    assert_eq!(back["paused"], true);
    assert_eq!(back["playerQueueOffset"], 0.);
    app.operation("audio-end");
    app.operation("audio-size-820x560");
    let small = app.operation("audio-still-short");
    assert_eq!(small["playerMaxScroll"], 0.);
    assert_eq!(small["playerQueueBounds"]["height"], 98.);
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_dialogs_scroll_from_the_close_button_and_reveal_bookmark_actions() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch(home.path(), &flags);
    app.operation("");
    app.operation("sample-wav");
    app.operation("audio-compact");
    let info = app.operation("audio-info");
    assert_eq!(info["field"], "close-sheet");
    assert_eq!(info["scroll"], 0.);
    assert_eq!(app.operation("audio-ui-down")["scroll"], 40.);
    let end = app.operation("audio-ui-pagedown");
    assert_eq!(end["scroll"], info["maxScroll"]);
    assert_eq!(end["field"], "close-sheet");
    assert_eq!(app.operation("audio-ui-home")["scroll"], 0.);
    app.operation("audio-ui-escape");
    for i in 1..=14 {
        app.operation(&format!("audio-ms-{}", i * 6000));
        assert_eq!(app.operation("audio-key-b")["marks"], i);
    }
    let marks = app.operation("audio-marks");
    assert_eq!(marks["scroll"], 0.);
    assert!((392.0..=396.).contains(&marks["maxScroll"].as_f64().unwrap()), "{marks}");
    app.operation("audio-motion-full");
    assert_eq!(app.operation("audio-ui-end")["scroll"], marks["maxScroll"]);
    let add = app.operation("audio-ui-tab");
    assert_scroll_frames(&add, marks["maxScroll"].as_f64().unwrap(), 0.);
    assert_eq!(add["field"], "add-mark");
    assert_eq!(add["scroll"], 0.);
    assert_eq!(app.operation("audio-ui-tab")["markFocus"], 0);
    assert_eq!(app.operation("audio-ui-escape")["field"], "bookmarks");
    app.operation("audio-marks");
    assert_eq!(app.operation("audio-ui-shift-tab")["field"], "dialog");
    let last = app.operation("audio-ui-shift-tab");
    assert_eq!(last["markFocus"], 27);
    assert_eq!(last["scroll"], marks["maxScroll"]);
    assert_scroll_frames(&last, 0., marks["maxScroll"].as_f64().unwrap());
    assert_eq!(app.operation("audio-ui-shift-tab")["markFocus"], 26);
    app.operation("audio-ui-escape");
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_loading_waits_for_the_track_and_dialog_dismissal_waits_for_release() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let mut app = App::launch(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()]);
    app.operation("");
    app.operation("sample-wav");
    app.operation("audio-size-1280x720");
    for (motion, side, top) in [("full", 106., 279.5), ("reduced", 36., 314.5)] {
        app.operation(&format!("audio-motion-{motion}"));
        let waiting = app.operation("audio-loading");
        let opening = &waiting["opening"];
        assert!(waiting["toggleRect"].is_null());
        assert_eq!(opening[0], side);
        assert_eq!(opening[1], side);
        assert!((opening[2].as_f64().unwrap() - top).abs() <= 1., "{opening}");
        assert_eq!(opening[3], 18.);
        assert!(app.operation("audio-loaded")["toggleRect"].is_array());
    }
    app.operation("audio-settings");
    let down = app.operation("audio-press-outside");
    assert_eq!(down["sheet"], true);
    assert_eq!(down["field"], "dialog");
    assert_eq!(app.operation("audio-release-inside")["sheet"], true);
    app.operation("audio-press-outside");
    let released = app.operation("audio-release-outside");
    assert_eq!(released["sheet"], false);
    assert_eq!(released["field"], "settings");
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_slider_previews_volume_and_seeks_only_on_release() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch(home.path(), &flags);
    assert_eq!(app.operation("")["stage"], "dashboard");
    assert_eq!(app.operation("sample-wav")["duration"], 90.);
    app.operation("audio-status");
    assert_eq!(app.operation("audio-key-space")["paused"], false);
    let start = app.operation("audio-hold-volume");
    assert_eq!(start["field"], "volume");
    assert_eq!(start["dragging"], true);
    assert_eq!(start["volume"], 25);
    assert_eq!(app.operation("audio-move-volume")["volume"], 75);
    assert_eq!(app.operation("audio-release-volume")["volume"], 40);
    assert_eq!(app.operation("audio-ui-right")["volume"], 41);
    assert_eq!(app.operation("audio-key-space")["paused"], true);
    app.operation("audio-ms-4000");
    let start = app.operation("audio-hold-position");
    assert_eq!(start["field"], "position");
    assert_eq!(start["dragging"], true);
    assert_eq!(start["position"], 4.);
    assert_eq!(app.operation("audio-move-position")["position"], 4.);
    assert_eq!(app.operation("audio-release-position")["position"], 36.);
    assert_eq!(app.operation("audio-ui-right")["position"], 36.1);
    assert_eq!(app.operation("audio-status")["dragging"], false);
    app.operation("audio-settings");
    assert_eq!(app.operation("audio-click-settings-volume")["volume"], 50);
    assert_eq!(app.operation("audio-hold-settings-volume")["volume"], 25);
    assert_eq!(app.operation("audio-move-settings-volume")["volume"], 75);
    assert_eq!(app.operation("audio-release-settings-volume")["volume"], 40);
    assert_eq!(app.operation("audio-ui-right")["volume"], 41);
    assert_eq!(app.operation("audio-click-volume-label")["field"], "settings-volume");
    assert_eq!(app.operation("audio-click-continuous-label")["continuous"], false);
    assert_eq!(app.operation("audio-click-continuous-label")["continuous"], true);
    assert_eq!(app.operation("audio-click-continuous")["continuous"], false);
    app.operation("audio-ui-escape");
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
    let mut reopened = App::launch(home.path(), &flags);
    reopened.operation("");
    let status = reopened.operation("sample-wav");
    assert_eq!(status["volume"], 41);
    assert_eq!(status["position"], 36.1);
    assert_eq!(status["continuous"], false);
    reopened.operation("audio-close");
    writeln!(reopened.0.stdin.as_mut().unwrap(), "quit").unwrap();
    reopened.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_interval_and_rate_menus_commit_only_when_confirmed() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let mut app = App::launch(home.path(), &["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()]);
    app.operation("");
    app.operation("sample-wav");
    app.operation("audio-compact");
    app.operation("audio-settings");
    assert_eq!(app.operation("audio-ui-tab")["field"], "skip-back");
    for key in ["left", "right", "home", "end", "pageup", "pagedown"] {
        let still = app.operation(&format!("audio-ui-{key}"));
        assert_eq!(still["back"], 15);
        assert!(still["slot"].is_null());
    }
    assert_eq!(app.operation("audio-ui-down")["slot"], 2);
    assert_eq!(app.operation("audio-ui-down")["slot"], 3);
    assert_eq!(app.operation("audio-ui-right")["slot"], 3);
    assert_eq!(app.operation("audio-ui-pageup")["slot"], 0);
    assert_eq!(app.operation("audio-ui-pagedown")["slot"], 4);
    let forward = app.operation("audio-ui-tab");
    assert_eq!(forward["back"], 15);
    assert_eq!(forward["field"], "skip-front");
    assert!(forward["slot"].is_null());
    assert_eq!(app.operation("audio-ui-up")["slot"], 3);
    assert_eq!(app.operation("audio-ui-home")["forward"], 30);
    assert_eq!(app.operation("audio-ui-enter")["forward"], 5);
    assert_eq!(app.operation("audio-click-back-label")["slot"], 2);
    assert_eq!(app.operation("audio-ui-6")["slot"], 4);
    assert_eq!(app.operation("audio-ui-alt-up")["back"], 15);
    assert_eq!(app.operation("audio-click-skip-back")["slot"], 2);
    assert_eq!(app.operation("audio-over-option-last")["slot"], 2);
    assert_eq!(app.operation("audio-ui-down")["slot"], 3);
    assert_eq!(app.operation("audio-click-option-first")["back"], 5);
    let rate = app.operation("audio-click-rate-label");
    assert_eq!(rate["field"], "rate");
    assert_eq!(rate["slot"], 1);
    assert_eq!(app.operation("audio-ui-end")["slot"], 5);
    assert_eq!(app.operation("audio-ui-escape")["rate"], 1.);
    assert_eq!(app.operation("audio-ui-f4")["slot"], 1);
    assert_eq!(app.operation("audio-ui-down")["slot"], 2);
    assert_eq!(app.operation("audio-ui-space")["rate"], 1.25);
    assert_eq!(app.operation("audio-click-rate")["slot"], 2);
    assert_eq!(app.operation("audio-ui-end")["slot"], 5);
    let cancel = app.operation("audio-click-rate");
    assert!(cancel["slot"].is_null());
    assert_eq!(cancel["rate"], 1.25);
    app.operation("audio-ui-escape");
    app.operation("audio-focus-rate");
    assert_eq!(app.operation("audio-ui-up")["slot"], 2);
    assert_eq!(app.operation("audio-ui-down")["slot"], 3);
    let leave = app.operation("audio-ui-shift-tab");
    assert_eq!(leave["rate"], 1.25);
    assert!(leave["slot"].is_null());
    app.operation("audio-focus-rate");
    assert_eq!(app.operation("audio-ui-1")["rate"], 1.5);
    assert_eq!(app.operation("audio-ui-.")["rate"], 1.5);
    assert_eq!(app.operation("audio-ui-7")["rate"], 1.75);
    app.operation("audio-settings");
    assert_eq!(app.operation("audio-ui-tab")["field"], "skip-back");
    assert_eq!(app.operation("audio-ui-3")["back"], 30);
    assert_eq!(app.operation("audio-ui-tab")["field"], "skip-front");
    assert_eq!(app.operation("audio-ui-1")["forward"], 10);
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[cfg(feature="visual-checks")]
#[ignore="requires a desktop session"]
fn audiobook_tracks_shortcuts_sleep_bookmarks_and_resume_without_device() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let launch=||App::launch(home.path(),&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    let mut app=launch();
    assert_eq!(app.operation("")["stage"],"dashboard");
    let opened=app.operation("sample-wav");
    assert_eq!(opened["duration"],90.);
    assert_eq!(opened["back"],15);
    assert_eq!(opened["forward"],30);
    assert_eq!(app.operation("audio-mini")["audioMini"], false);
    let info=app.operation("audio-info");
    assert_eq!(info["field"], "close-sheet");
    assert_eq!(info["tracks"],3);
    assert_eq!(info["codec"],true);
    assert_eq!(info["info"],true);
    assert_eq!(app.operation("audio-key-escape")["sheet"],false);
    assert_eq!(app.operation("audio-key-[")["index"],0);
    assert_eq!(app.operation("audio-list")["field"], "close-sheet");
    assert_eq!(app.operation("audio-ui-tab")["field"], "queue");
    let moved_cursor = app.operation("audio-ui-down");
    assert_eq!(moved_cursor["cursor"], 1);
    assert_eq!(moved_cursor["index"], 0);
    assert_eq!(moved_cursor["volume"], 100);
    assert_eq!(app.operation("audio-ui-end")["cursor"], 2);
    assert_eq!(app.operation("audio-ui-home")["cursor"], 0);
    assert_eq!(app.operation("audio-ui-escape")["field"], "playlist");
    assert_eq!(app.operation("audio-ui-shift-tab")["field"], "queue");
    assert_eq!(app.operation("audio-ui-end")["cursor"], 2);
    app.operation("audio-list");
    assert_eq!(app.operation("audio-ui-tab")["cursor"], 0);
    assert_eq!(app.operation("audio-ui-down")["cursor"], 1);
    app.operation("audio-ui-escape");
    let player = app.operation("audio-ui-shift-tab");
    assert_eq!(player["field"], "queue");
    assert_eq!(player["cursor"], 2);
    assert_eq!(player["index"], 0);
    assert_eq!(app.operation("audio-settings")["field"], "close-sheet");
    assert_eq!(app.operation("audio-ui-tab")["field"], "skip-back");
    assert_eq!(app.operation("audio-ui-enter")["slot"], 2);
    assert_eq!(app.operation("audio-ui-down")["slot"], 3);
    assert_eq!(app.operation("audio-ui-escape")["field"], "skip-back");
    for field in ["skip-front", "continuous", "rate", "settings-volume", "timer"] {
        assert_eq!(app.operation("audio-ui-tab")["field"], field);
    }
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
    assert_eq!(app.operation("audio-transfer")["audioMini"], true);
    assert_eq!(app.operation("audio-mini")["audioMini"], true);
    let restored = app.operation("audio-restore");
    assert_eq!(restored["position"], moved["position"]);
    assert_eq!(restored["marks"], 2);
    assert_eq!(restored["paused"], true);
    assert_eq!(app.operation("audio-mini")["audioMini"], false);
    for field in ["playlist", "bookmarks", "info", "fullscreen", "settings", "position", "mute", "volume",
        "back", "toggle", "ahead", "next", "rate", "queue", "playlist"] {
        assert_eq!(app.operation("audio-ui-tab")["field"], field);
    }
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

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn dashboard_passage_scrolls_separately_and_tab_reaches_only_enabled_actions() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let profile = home.path().join("app");
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut fs::DirBuilder::new(), 0o700).create(&profile).unwrap();
    #[cfg(not(unix))]
    fs::create_dir(&profile).unwrap();
    let db = rusqlite::Connection::open(profile.join("Reader.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE storage(book,field,json,updated,PRIMARY KEY(book,field));").unwrap();
    let path = home.path().canonicalize().unwrap().join("books/coast.pdf");
    for count in [1, 2] {
        let notes = (0..count).map(|i| json!({
            "text": format!("{i} 달빛이 비추는 투명한 모래. ").repeat(65),
            "pageIndex": i + 1, "color": 2, "createdAt": "2026-06-11T10:04:04.000Z"
        })).collect::<Vec<_>>();
        db.execute("INSERT OR REPLACE INTO storage VALUES(?1,'highlights',?2,1)",
            rusqlite::params![path.to_str().unwrap(), json!(notes).to_string()]).unwrap();
        let mut app = launch();
        app.operation("");
        let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
        key("dashboard");
        key("focus-quote-link");
        assert_eq!(key("tab")["control"], "passage-expand");
        let open = key("enter");
        assert_eq!(open["passageScroll"][0], 0.);
        assert!(open["passageScroll"][1].as_f64().unwrap() > 0.);
        assert!((open["passageScroll"][2].as_f64().unwrap() - 324.).abs() <= 1.);
        let dragged = key("drag-quote-scroll");
        assert_eq!(dragged["passageScroll"][0], open["passageScroll"][1]);
        assert_eq!(dragged["journal"]["scroll"], open["journal"]["scroll"]);
        key("focus-passage-expand");
        assert_eq!(key("shift-tab")["control"], "quote-link");
        for name in ["passage-expand", "passage-open", "passage-copy"] {
            assert_eq!(key("tab")["control"], name);
        }
        if count == 1 {
            assert_ne!(key("tab")["control"], "passage-next");
        } else {
            assert_eq!(key("tab")["control"], "passage-next");
            assert!(key("enter")["passageScroll"].is_null());
        }
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn journal_book_scrollbar_moves_with_the_list_without_dragging_the_dashboard() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    for name in ["alpha.txt", "bravo.txt"] {
        fs::write(home.path().join("books").join(name), "day").unwrap();
    }
    let mut app = launch();
    app.operation("");
    app.operation("organize-journal-books");
    let mut run = |key: &str| app.operation(&format!("organize-keys-{key}"));
    run("scroll-full");
    run("focus-weekly-link");
    let journal = run("enter");
    let panel = &journal["controls"]["journal"];
    assert_eq!(panel["section"], true);
    let expected = panel["journalTop"].as_f64().unwrap().min(panel["limit"].as_f64().unwrap());
    assert!((panel["scroll"].as_f64().unwrap() - expected).abs() <= 1.);
    for _ in 0..3 { run("tab"); }
    let book = run("tab");
    assert_eq!(book["controls"]["control"], "day-book");
    let first = &book["controls"]["journal"];
    let limit = first["dayLimit"].as_f64().unwrap();
    assert!(limit > 0., "{first}");
    assert_eq!(first["dayScroll"], 0.);
    let dragged = run("drag-day-scroll");
    let last = &dragged["controls"]["journal"];
    assert_eq!(last["scroll"], first["scroll"]);
    assert_eq!(last["dayScroll"], limit);
    let edge = run("day-wheel");
    assert_eq!(edge["controls"]["journal"]["dayScroll"], limit);
    assert_eq!(edge["controls"]["journal"]["scroll"], first["scroll"]);
    let home = run("home");
    assert_eq!(home["controls"]["journal"]["scroll"], first["scroll"]);
    assert_scroll_frames(&home, limit, 0.);
    let edge = run("day-wheel-top");
    assert_eq!(edge["controls"]["journal"]["scroll"], first["scroll"]);
    let end = run("end");
    assert_eq!(end["controls"]["journal"]["scroll"], first["scroll"]);
    assert_scroll_frames(&end, 0., limit);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn month_goal_and_calendar_remain_visible_at_large_scale_in_the_minimum_window() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("appearance-english");
    app.operation("organize-keys-scroll-full");
    app.operation("organize-keys-focus-weekly-link");
    let end = app.operation("organize-keys-end");
    let from = end["controls"]["journal"]["limit"].as_f64().unwrap();
    assert_eq!(end["controls"]["journal"]["scroll"].as_f64(), Some(from));
    let weekday = app.operation("organize-keys-tab");
    assert_eq!(weekday["controls"]["control"], "weekday");
    let to = weekday["controls"]["journal"]["scroll"].as_f64().unwrap();
    assert!(to < from);
    assert_scroll_frames(&weekday, from, to);
    let weekly = app.operation("organize-keys-shift-tab");
    assert_eq!(weekly["controls"]["control"], "weekly-link");
    let section = app.operation("organize-keys-enter");
    assert_eq!(section["controls"]["journal"]["section"], true);
    let position = |step: &Value| step["controls"]["journal"]["scroll"].as_f64().unwrap();
    assert!(position(&section) > position(&weekly));
    assert_scroll_frames(&section, position(&weekly), position(&section));
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(key("tab")["control"], "today");
    assert_eq!(key("tab")["control"], "prev-month");
    let grid = key("tab");
    assert_eq!(grid["journal"]["focused"], true);
    assert_eq!(grid["journal"]["dateVisible"], true);
    let over = key("bar-calendar-over");
    assert_eq!(over["journal"]["hover"], 1., "{over}");
    assert_eq!(over["journal"]["focusRing"], true);
    let away = key("bar-leave");
    assert_eq!(away["journal"]["hover"], 0.);
    assert_eq!(away["journal"]["focusRing"], true);
    assert_eq!(key("up")["journal"]["dateVisible"], true);
    assert_eq!(key("tab")["control"], "goal");
    let form = key("enter");
    assert_eq!(form["journal"]["inputsVisible"], true, "{form}");
    let hours = key("tab");
    assert_eq!(hours["journal"]["input"], 1);
    assert_eq!(hours["journal"]["selected"][1], true);
    let books = key("shift-tab");
    assert_eq!(books["journal"]["input"], 0);
    assert_eq!(books["journal"]["selected"][0], true);
    assert_eq!(key("escape")["control"], "goal");
    assert_eq!(key("shift-tab")["journal"]["dateVisible"], true);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn month_goal_holds_switch_direction_and_stop_on_release_outside_the_field() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books(home.path())();
    app.operation("");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"]["journal"].clone();
    run("focus-weekly-link");
    run("enter");
    run("focus-goal");
    run("enter");
    let first = run("goal-press");
    assert_eq!(first["steppingUp"], true, "{first}");
    assert_eq!(first["values"][0], "1");
    thread::sleep(Duration::from_millis(700));
    let back = run("goal-back");
    assert_eq!(back["steppingUp"], false, "{back}");
    let high = back["values"][0].as_str().unwrap().parse::<u32>().unwrap();
    assert!(high > 1, "{back}");
    thread::sleep(Duration::from_millis(150));
    let stop = run("goal-release");
    assert!(stop["steppingUp"].is_null(), "{stop}");
    assert!(stop["values"][0].as_str().unwrap().parse::<u32>().unwrap() < high);
    thread::sleep(Duration::from_millis(150));
    assert_eq!(run("escape")["values"], stop["values"]);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn month_goal_is_inline_keeps_invalid_input_and_returns_to_its_trigger() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-journal");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    run("focus-weekly-link");
    let section = run("enter");
    assert_eq!(section["journal"]["section"], true);
    assert_eq!(section["journal"]["focused"], false);
    let today_button = run("tab");
    assert_eq!(today_button["control"], "today", "{today_button}");
    let month = today_button["journal"]["month"].clone();
    assert_eq!(run("tab")["control"], "prev-month");
    let grid = run("tab");
    assert_eq!(grid["journal"]["focused"], true, "{grid}");
    let today = grid["journal"]["day"].as_u64().unwrap();
    assert_eq!(run("right")["journal"]["day"], today);
    assert_eq!(run("up")["journal"]["day"], today.saturating_sub(7).max(1));
    assert_eq!(run("tab")["control"], "goal");
    let form = run("enter");
    assert_eq!(form["menu"], "none");
    assert_eq!(form["journal"]["input"], 0, "{form}");
    assert_eq!(run("up")["journal"]["values"][0], "1");
    assert_eq!(run("tab")["journal"]["input"], 1);
    assert_eq!(run("up")["journal"]["values"][1], "1");
    assert_eq!(run("down")["journal"]["values"][1], "0");
    run("goal-overflow");
    let invalid = run("enter");
    assert_eq!(invalid["journal"]["values"], json!(["1", "745"]));
    assert_eq!(invalid["journal"]["error"], true);
    assert_eq!(invalid["journal"]["input"], 1);
    assert_eq!(run("up")["journal"]["values"][1], "745");
    assert_eq!(run("down")["journal"]["values"][1], "744");
    assert_eq!(run("down")["journal"]["values"][1], "743");
    assert_eq!(run("tab")["control"], "goal-cancel");
    assert_eq!(run("tab")["control"], "goal-save");
    let cancelled = run("escape");
    assert_eq!(cancelled["journal"]["goal"], json!([0, 0]));
    assert_eq!(cancelled["control"], "goal", "{cancelled}");
    run("enter");
    run("up");
    run("tab");
    run("goal-sample");
    let saved = run("enter");
    assert_eq!(saved["journal"]["goal"], json!([1, 90]), "{saved}");
    assert_eq!(saved["control"], "goal");
    assert_eq!(run("tab")["control"], "tracking");
    assert_eq!(run("space")["journal"]["details"], true);
    let end = run("end");
    assert_eq!(end["control"], "tracking");
    assert_eq!(end["journal"]["scroll"], end["journal"]["limit"]);
    let previous = run("pageup");
    assert!(previous["journal"]["scroll"].as_f64() < end["journal"]["scroll"].as_f64());
    assert_eq!(run("home")["journal"]["scroll"], 0.);
    assert_eq!(run("down")["journal"]["scroll"], 40.);
    assert_eq!(run("up")["journal"]["scroll"], 0.);
    assert_eq!(run("pagedown")["control"], "tracking");
    run("shift-tab");
    run("enter");
    run("focus-prev-month");
    let previous = run("enter");
    assert_ne!(previous["journal"]["month"], month);
    assert_eq!(previous["journal"]["edit"], false);
    assert_eq!(previous["journal"]["day"], 1);
    assert_eq!(previous["journal"]["goal"], json!([0, 0]));
    assert_eq!(previous["journal"]["animatedDays"], json!([]));
    run("scroll-full");
    assert_eq!(run("tab")["control"], "next-month");
    assert_eq!(run("tab")["journal"]["focused"], true);
    let second = run("right");
    assert_eq!(second["journal"]["day"], 2);
    assert_eq!(second["journal"]["animatedDays"], json!([1, 2]));
    run("scroll-reduced");
    let ninth = run("down");
    assert_eq!(ninth["journal"]["day"], 9);
    assert_eq!(ninth["journal"]["animatedDays"], json!([]));
    run("focus-today");
    let restored = run("enter");
    assert_eq!(restored["journal"]["month"], month);
    assert_eq!(restored["journal"]["goal"], json!([1, 90]));
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn daily_card_skips_the_container_and_mouse_open_does_not_draw_a_keyboard_outline() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-daily");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    let mouse = run("bar-rec-settings");
    assert_eq!(mouse["control"], "close-daily", "{mouse}");
    assert_eq!(mouse["keyboardFocus"], false);
    assert_eq!(run("bar-daily-library-over")["preferences"]["libraries"], 0);
    assert_eq!(run("bar-daily-library-down")["preferences"]["libraries"], 0);
    assert_eq!(run("bar-daily-library-up")["preferences"]["libraries"], 1);
    assert_eq!(run("bar-daily-library")["preferences"]["libraries"], 0);
    assert_eq!(run("bar-daily-library")["preferences"]["libraries"], 1);
    assert_eq!(run("bar-daily-all")["preferences"]["libraries"], 0);
    assert_eq!(run("escape")["control"], "rec-settings");
    let previous = run("shift-tab");
    assert!(previous["control"].is_string(), "{previous}");
    assert_eq!(run("tab")["control"], "rec-settings");
    let keyboard = run("enter");
    assert_eq!(keyboard["control"], "close-daily");
    assert_eq!(keyboard["keyboardFocus"], true);
    assert_eq!(run("escape")["control"], "rec-settings");
    assert_eq!(run("tab")["control"], "shuffle");
    assert_eq!(run("tab")["control"], "read-rec");
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn daily_preferences_scroll_the_focused_list_then_the_form_and_keep_search_editable() {
    let home = tempfile::tempdir().unwrap();
    let mut app = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    })();
    app.operation("");
    app.operation("root");
    app.operation("organize-daily");
    let mut key = |op: &str| app.operation(&format!("organize-keys-{op}"));
    key("scroll-full");
    key("focus-rec-settings");
    key("enter");
    key("daily-many");
    let body = |v: &Value| v["controls"]["preferences"]["bodyScroll"].as_f64().unwrap();
    let list = |v: &Value| v["controls"]["preferences"]["scroll"].as_f64().unwrap();
    assert_eq!(body(&key("down")), 0.);
    assert_eq!(key("tab")["controls"]["control"], "daily-all");
    let down = key("down");
    assert_eq!(body(&down), 40.);
    assert_scroll_frames(&down, 0., 40.);
    key("home");
    for _ in 0..3 { key("tab"); }
    let query = key("end");
    assert_eq!(query["controls"]["preferences"]["search"], true);
    assert_eq!(body(&query), body(&key("down")));
    assert!(body(&key("pagedown")) > body(&query));
    key("pageup");
    let first = key("tab");
    assert_eq!(first["controls"]["control"], "daily-genre");
    let second = key("down");
    assert_eq!(list(&second), 40.);
    assert_eq!(body(&second), body(&first));
    assert_eq!(second["controls"]["controlId"], 0);
    let end = key("end");
    assert_eq!(list(&end), end["controls"]["preferences"]["limit"].as_f64().unwrap());
    assert_eq!(body(&end), body(&first));
    let outer = key("end");
    assert_eq!(body(&outer), outer["controls"]["preferences"]["bodyLimit"].as_f64().unwrap());
    assert!(body(&outer) > body(&end));
    let top = key("home");
    assert_eq!(list(&top), 0.);
    assert_eq!(body(&top), body(&outer));
    assert_eq!(body(&key("home")), 0.);
    assert_eq!(key("escape")["controls"]["control"], "rec-settings");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn daily_preferences_keep_tab_order_nested_scrolling_and_search_independent_from_reset() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "808").env("BM_HEIGHT", "590");
    });
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-daily");
    let mut run = |op: &str| app.operation(&format!("organize-keys-{op}"))["controls"].clone();
    assert_eq!(run("focus-rec-settings")["hint"], false);
    let dialog = run("enter");
    assert_eq!(dialog["menu"], "recommendations");
    assert_eq!(dialog["control"], "close-daily", "{dialog}");
    run("daily-many");
    assert_eq!(run("tab")["control"], "daily-all");
    assert_eq!(run("tab")["control"], "daily-library");
    let checked = run("space");
    assert_eq!(checked["preferences"]["libraries"], 1);
    assert_eq!(checked["hint"], false);
    assert_eq!(run("tab")["controlId"], 1);
    assert_eq!(run("tab")["preferences"]["search"], true);
    for id in 0..14 {
        let row = run("tab");
        assert_eq!(row["control"], "daily-genre", "{row}");
        assert_eq!(row["controlId"], id);
    }
    let lower = run("space");
    assert_eq!(lower["preferences"]["genres"], json!(["genre 14"]));
    assert!(lower["preferences"]["scroll"].as_f64().unwrap() > 0.);
    assert_eq!(lower["inView"], true, "{lower}");
    for _ in 0..14 { run("shift-tab"); }
    let filter = run("daily-search");
    assert_eq!(filter["preferences"]["search"], true);
    let cleared = run("bar-clear-field");
    assert_eq!(cleared["preferences"]["search"], true);
    assert_eq!(cleared["preferences"]["query"], "");
    run("daily-search");
    assert_eq!(run("tab")["control"], "daily-genre");
    assert_eq!(run("space")["preferences"]["genres"], json!(["genre 14", "genre 24"]));
    assert_eq!(run("tab")["controlId"], 2);
    assert_eq!(run("tab")["control"], "daily-format");
    assert_eq!(run("space")["preferences"]["formats"], json!(["epub"]));
    for _ in 0..4 { run("tab"); }
    let exclude = run("tab");
    assert_eq!(exclude["control"], "exclude-book", "{exclude}");
    assert_eq!(run("space")["preferences"]["excluded"], 1);
    let restore = run("tab");
    assert_eq!(restore["control"], "restore-book", "{restore}");
    assert_eq!(run("space")["preferences"]["excluded"], 0);
    run("escape");
    assert_eq!(run("enter")["control"], "close-daily");
    assert_eq!(run("shift-tab")["preferences"]["root"], true);
    assert_eq!(run("shift-tab")["control"], "apply-daily");
    assert_eq!(run("tab")["preferences"]["root"], true);
    assert_eq!(run("tab")["control"], "close-daily");
    run("daily-search");
    assert_eq!(run("shift-tab")["preferences"]["root"], true);
    run("shift-tab");
    run("shift-tab");
    assert_eq!(run("shift-tab")["control"], "daily-reset");
    let reset = run("space");
    assert_eq!(reset["preferences"]["query"], "ＧＥＮＲＥ 24");
    assert_eq!(reset["preferences"]["excluded"], 0);
    assert_eq!(reset["preferences"]["formats"], json!([]));
    assert_eq!(run("escape")["control"], "rec-settings");

    assert_eq!(run("enter")["control"], "close-daily");
    run("tab");
    assert_eq!(run("tab")["control"], "daily-library");
    assert_eq!(run("space")["preferences"]["libraries"], 1);
    assert_eq!(run("enter")["control"], "rec-settings");
    let reopened = run("enter");
    assert_eq!(reopened["preferences"]["libraries"], 1);
    assert_eq!(run("escape")["control"], "rec-settings");
}

#[cfg(feature = "visual-checks")]
#[test]
#[ignore = "requires a desktop session"]
fn daily_shuffle_cancels_before_commit_and_explains_an_unchanged_list() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-daily");
    let original = app.operation("organize-daily-next")["daily"].clone();
    app.operation("organize-daily-stage-wall");
    let active = app.operation("organize-keys-tab")["controls"].clone();
    assert_eq!(active["shuffle"]["root"], true, "{active}");
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "shuffle-close");
    assert_eq!(active["menu"], "shuffle");
    assert_eq!(active["shuffle"]["static"], false);
    assert!(active["shuffle"]["current"].is_number());
    for op in ["lift", "book", "land"] {
        assert_eq!(app.operation(&format!("organize-daily-stage-{op}"))["daily"], original);
    }
    let cancelled = app.operation("organize-keys-escape");
    assert_eq!(cancelled["daily"], original);
    assert_eq!(cancelled["controls"]["control"], "shuffle");
    app.operation("organize-daily-reduced");
    app.operation("organize-daily-stage-reduced");
    let reduced = app.operation("organize-keys-tab")["controls"].clone();
    assert_eq!(reduced["shuffle"]["static"], true);
    assert_eq!(reduced["shuffle"]["book"], active["shuffle"]["book"]);
    app.operation("organize-keys-escape");
    app.operation("organize-daily-settings");
    app.operation("organize-daily-filter");
    assert_eq!(app.operation("organize-daily-apply")["daily"][0], 1);
    app.operation("organize-keys-focus-shuffle");
    let message = app.operation("organize-keys-enter")["controls"].clone();
    assert_eq!(message["shuffle"]["message"], "추천할 다른 책이 없습니다.", "{message}");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "shuffle-dismiss");
    assert_eq!(app.operation("organize-keys-tab")["controls"]["shuffle"]["root"], true);
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["control"], "shuffle-dismiss");
    let dismissed = app.operation("organize-keys-enter");
    assert_eq!(dismissed["daily"], json!([1, 0, true, false]));
    assert_eq!(dismissed["controls"]["control"], "shuffle");
}

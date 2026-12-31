use super::*;

#[test]
#[ignore = "requires a desktop session"]
fn position_strip_preserves_independent_drafts_record_and_visible_excerpts()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    let manifest=home.path().join("test.json");
    let text=home.path().canonicalize()?.join("books/test.txt");
    let lines=(1..=1200).map(|i|format!("{i}번째 문장을 읽고 다음 장을 펼쳤다.\n")).collect::<String>();
    fs::write(&text,lines)?;
    let mut selection:Value=serde_json::from_slice(&fs::read(&manifest)?)?;
    selection["samples"]=json!({"sample-txt":text});
    fs::write(manifest,selection.to_string())?;
    let mut app=launch();
    app.operation("");
    for kind in ["sample-txt","epub","pdf"] {
        let book=app.operation(kind);
        if book["comic"]["tray"].as_array().unwrap().is_empty() {app.operation("toggle-tray");}
        if book["toolbar"]==false {app.operation("position-tab");}
        app.operation("single");
        app.operation("first");
        let view=app.operation("position-vertical");
        let pos=&view["comic"]["position"];
        let count=view["pages"].as_u64().unwrap();
        assert!(count>=3,"{kind}");
        assert_eq!(pos["rtl"],false);
        assert_eq!(view["saved"],0);
        if kind=="sample-txt" {
            assert_eq!(pos["offset"],23.5);
            assert_eq!(app.operation("position-horizontal")["comic"]["position"]["offset"],0.);
            let away=app.operation("position-scroll-end");
            assert_eq!(away["saved"],0);
            assert!(away["comic"]["tray"][0].as_u64().unwrap()>0);
            assert_eq!(away["comic"]["position"]["captions"],away["comic"]["position"]["requested"]);
            assert!(away["comic"]["position"]["requested"].as_u64().unwrap()<count);
            let focused = app.operation("viewer-focus-tray");
            let index = focused["controlIndex"].as_u64().unwrap();
            assert!(index > 0 && index < count - 1);
            for key in ["home", "end", "down", "up", "pageup", "pagedown"] {
                let still = app.operation(&format!("viewer-key-{key}"));
                assert_eq!(still["activeControl"], "tray");
                assert_eq!(still["controlIndex"], index);
                assert_eq!(still["comic"]["position"]["first"], away["comic"]["position"]["first"]);
                assert_eq!(still["comic"]["position"]["offset"], away["comic"]["position"]["offset"]);
                assert_eq!(still["saved"], 0);
            }
            assert_eq!(app.operation("viewer-key-left")["controlIndex"], index);
            assert_eq!(app.operation("viewer-key-tab")["controlIndex"], index + 1);
            assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], index);
            assert_eq!(app.operation("viewer-key-right")["saved"], 0);
            assert_eq!(app.operation("viewer-key-enter")["saved"], index);
            app.operation("first");
        }
        if kind!="pdf" {
            assert!(pos["captions"].as_u64().unwrap()>0);
            assert_eq!(pos["requested"],view["comic"]["tray"].as_array().unwrap().len());
            assert_eq!(app.operation("toggle-tray")["comic"]["position"]["requested"],0);
            app.operation("toggle-tray");
        }
        let preview=app.operation("position-preview");
        assert_eq!(preview["saved"],0);
        assert_eq!(preview["comic"]["position"]["draft"],count-1);
        assert_eq!(app.operation("position-cancel")["comic"]["position"]["draft"],0);
        for cancel in ["position-blur","position-cancel"] {
            assert_eq!(app.operation("position-g")["comic"]["position"]["focused"],true);
            let draft=app.operation("position-input");
            assert_eq!(draft["saved"],0);
            assert_eq!(draft["comic"]["position"]["typed"],2);
            let canceled=app.operation(cancel);
            assert_eq!(canceled["comic"]["position"]["draft"],0,"{kind} {cancel}");
            assert_eq!(canceled["comic"]["position"]["typed"],0,"{kind} {cancel}");
            assert_eq!(canceled["comic"]["position"]["focused"],false);
        }
        app.operation("position-g");
        app.operation("position-zero");
        assert_eq!(app.operation("position-enter")["saved"],0);
        app.operation("position-g");
        app.operation("position-input");
        assert_eq!(app.operation("position-enter")["saved"],2);
        let left=app.operation("position-left");
        assert_eq!(left["saved"],2,"{kind}");
        assert_eq!(left["comic"]["position"]["draft"],0,"{kind} left preview");
        let canceled=app.operation("position-cancel");
        assert_eq!(canceled["saved"],2,"{kind}");
        assert_eq!(canceled["comic"]["position"]["draft"],2,"{kind} cancel preview");
        assert_eq!(canceled["comic"]["position"]["typed"],2,"{kind} cancel preview");
        app.operation("close");
        assert_eq!(app.operation(kind)["saved"],2,"{kind}");
        app.operation("position-preview");
        assert_eq!(app.operation("position-finish")["saved"],count-1);
        app.operation("close");
    }
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    app.finished();
    Ok(())
}

#[test]
#[ignore = "requires a desktop session"]
fn epub_restores_the_nearest_quote_in_the_named_chapter_then_keeps_the_newer_record()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    let path=home.path().canonicalize()?.join("books/walk.epub");
    let mut zip=zip::ZipWriter::new(File::create(&path)?);
    let body=format!(r#"<html><head><style>p.next{{page-break-before:always}}</style></head>
        <body><p>{}</p><p class="next">같은 글</p><p class="next">중간</p><p class="next">같은 글</p></body></html>"#,"문".repeat(100));
    for (name,data) in [
        ("META-INF/container.xml",r#"<container><rootfile full-path="book.opf"/></container>"#),
        ("book.opf",r#"<package><manifest>
            <item id="a" href="other.xhtml" media-type="application/xhtml+xml"/>
            <item id="b" href="Text/chapter.xhtml" media-type="application/xhtml+xml"/>
            </manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#),
        ("other.xhtml","<html><body><p>같은 글</p></body></html>"),
        ("Text/chapter.xhtml",body.as_str()),
    ] {
        zip.start_file(name,zip::write::SimpleFileOptions::default())?;
        zip.write_all(data.as_bytes())?;
    }
    drop(zip.finish()?);
    let mut app=launch();
    app.operation("");
    app.operation("epub");
    app.operation("original");
    let before=app.operation("single");
    assert_eq!(before["pages"],5);
    app.operation("close");

    let db=rusqlite::Connection::open(home.path().join("app/Reader.sqlite"))?;
    let book:String=db.query_row("SELECT book FROM storage WHERE field='state'",[],|row|row.get(0))?;
    let set=|quote:&str,progress:f64|->anyhow::Result<()>{
        let record=json!({"legacyPosition":true,"updatedAt":200,"pageIndex":0,"pageCount":5,
            "epubPosition":{"entryName":"Text/chapter.xhtml","chapterIndex":0,
                "chapterProgress":progress,"textQuote":quote}});
        assert_eq!(db.execute("UPDATE storage SET json=?1 WHERE book=?2 AND field='state'",
            rusqlite::params![json!({"updatedAt":100,"pageIndex":0}).to_string(),book])?,1);
        db.execute("INSERT OR REPLACE INTO storage(book,field,json,updated) VALUES(?1,'legacy-position',?2,200)",
            rusqlite::params![book,record.to_string()])?;
        Ok(())
    };
    set("같은글",100./108.)?;
    assert_eq!(app.operation("epub")["saved"],2);
    assert_eq!(app.operation("next")["saved"],3);
    app.operation("close");
    assert_eq!(app.operation("epub")["saved"],3);
    app.operation("close");
    set("바뀐 문장",103./108.)?;
    assert_eq!(app.operation("epub")["saved"],3);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    assert!(app.0.wait()?.success());
    Ok(())
}

#[test]
#[ignore = "requires a desktop session"]
fn thumbnail_tabs_reveal_only_hidden_groups_in_both_reading_directions() {
    for rtl in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let mut app = launch_reader_samples_with(&home, "comic.cbz", 40, |c| {
            c.env("BM_READER_SIZE", "820x560");
        });
        for op in ["", "sample-cbz", "reduce", "first"] { app.operation(op); }
        if rtl {
            app.operation("spread");
            app.operation("direction");
        }
        let start = app.operation("viewer-focus-tray");
        assert_eq!(start["comic"]["position"]["rtl"], rtl);
        assert_eq!(start["comic"]["position"]["width"], 576.);
        assert_eq!(start["controlIndex"], 0);
        let arrow = if rtl { "viewer-key-left" } else { "viewer-key-right" };
        let scrolled = app.operation(arrow);
        assert_eq!(scrolled["comic"]["position"]["offset"], 40.);
        assert_eq!(scrolled["controlIndex"], 0);
        for n in 1..=12 {
            let moved = app.operation("viewer-key-tab");
            let pos = &moved["comic"]["position"];
            assert_eq!(moved["controlIndex"], if rtl { n * 2 - 1 } else { n }, "Tab {n}, rtl {rtl}");
            assert_eq!(moved["page"]["index"], 0);
            let (first, offset) = match (rtl, n) {
                (true, 10..) => (15, 7.),
                (true, 6..) => (7, 7.),
                (false, 9..) => (5, 58.),
                _ => (0, 40.),
            };
            assert_eq!(pos["first"], first, "Tab {n}, rtl {rtl}");
            assert_eq!(pos["offset"], offset, "Tab {n}, rtl {rtl}");
        }
        let prior = if rtl { 21 } else { 11 };
        assert_eq!(app.operation("viewer-key-shift-tab")["controlIndex"], prior);
        let selected = app.operation("viewer-key-enter");
        assert_eq!(selected["page"]["index"], prior);
        assert!(selected["activeControl"].is_null());
        app.operation("close");
    }
}

#[test]
#[ignore = "requires a desktop session"]
fn thumbnail_highlights_follow_page_and_keyboard_focus_independently() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let mut app = launch_reader_samples(&home);
    for op in ["", "sample-cbz", "single", "first", "turn-none", "full-motion"] { app.operation(op); }
    let start = app.operation("viewer-over-none");
    assert_eq!(start["litThumbnails"], json!([0]));
    let page = app.operation("viewer-key-right");
    assert_eq!(page["litThumbnails"], json!([1]));
    assert!(page["thumbnailFrames"].as_u64() > start["thumbnailFrames"].as_u64());
    let focus = app.operation("viewer-focus-tray");
    assert_eq!(focus["litThumbnails"], json!([0, 1]));
    assert!(focus["thumbnailFrames"].as_u64() > page["thumbnailFrames"].as_u64());
    let same = app.operation("viewer-key-tab");
    assert_eq!(same["litThumbnails"], json!([1]));
    let reduced = app.operation("reduce");
    let scrolled = app.operation("viewer-key-right");
    assert_eq!(scrolled["controlIndex"], 1);
    assert_eq!(scrolled["litThumbnails"], json!([1]));
    let moved = app.operation("viewer-key-tab");
    assert_eq!(moved["litThumbnails"], json!([1, 2]));
    assert_eq!(moved["thumbnailFrames"], reduced["thumbnailFrames"]);
    assert_eq!(app.operation("viewer-key-shift-tab")["litThumbnails"], json!([1]));
    assert_eq!(app.operation("viewer-key-tab")["controlIndex"], 2);
    let selected = app.operation("viewer-key-enter");
    assert_eq!(selected["litThumbnails"], json!([2]));
    assert_eq!(selected["thumbnailFrames"], reduced["thumbnailFrames"]);
    assert!(selected["activeControl"].is_null());
    assert_eq!(app.operation("viewer-key-right")["page"]["index"], 3);
    for (button, key, index) in [("tray-prev", "space", 2), ("next", "enter", 3)] {
        app.operation(&format!("viewer-focus-{button}"));
        let moved = app.operation(&format!("viewer-key-{key}"));
        assert!(moved["activeControl"].is_null());
        assert_eq!(moved["page"]["index"], index);
    }
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit")?;
    app.finished();
    Ok(())
}

#[test]
#[ignore = "requires a desktop session"]
fn comic_flipbook_keeps_unpaired_portrait_pages_against_the_spine() -> anyhow::Result<()> {
    fn assert_leaf(state: &Value, index: u64, right: bool) {
        assert_eq!(state["comic"]["sheets"], json!([index]));
        let page = &state["page"];
        let rect = &page["rect"];
        let spine = page["area"]["w"].as_f64().unwrap() / 2.;
        let edge = rect["x"].as_f64().unwrap() + if right { 0. } else { rect["w"].as_f64().unwrap() };
        assert!((edge - spine).abs() <= 0.5, "{page}");
        assert_eq!(state["ambient"]["glows"], 1);
    }
    let home = tempfile::tempdir()?;
    let mut app = launch_reader_samples(&home);
    app.operation("");
    app.operation("sample-cbz");
    app.operation("reduce");
    app.operation("immersive");
    app.operation("turn-page");
    assert_leaf(&app.operation("first"), 0, true);
    assert_leaf(&app.operation("last"), 11, false);
    assert_leaf(&app.operation("direction"), 11, true);
    assert_leaf(&app.operation("first"), 0, false);
    app.operation("direction");
    assert_eq!(app.operation("next")["comic"]["sheets"], json!([1, 2]));
    assert_eq!(app.operation("comic-right")["comic"]["chosen"], 2);
    assert_leaf(&app.operation("comic-isolate"), 2, false);
    assert_leaf(&app.operation("previous"), 1, false);
    assert_leaf(&app.operation("direction"), 1, true);
    assert_leaf(&app.operation("next"), 2, true);
    app.operation("comic-right");
    assert_eq!(app.operation("comic-isolate")["comic"]["sheets"], json!([2, 1]));
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit")?;
    app.finished();
    Ok(())
}

#[test]
#[ignore = "requires a desktop session"]
fn comic_arrows_follow_the_selected_policy_through_the_last_spread() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let launch = sample_books(home.path());
    let file = home.path().canonicalize()?.join("books/atlas.cbz");
    comic(&file);
    let mut app = launch();
    app.operation("");
    // Use the library queue. A standalone file has no adjacent books.
    app.operation("pdf");
    assert_eq!(app.operation("prior-file")["stage"], "comic");
    app.operation("turn-none");
    app.operation("spread");
    app.operation("first");
    let window = app.operation("file-state")["window"].clone();
    assert_eq!(app.operation("direction")["comic"]["position"]["rtl"], true);
    let second = app.operation("forward-rtl")["saved"].as_u64().unwrap();
    assert!(second > 0);
    app.operation("arrows-fixed");
    assert_eq!(app.operation("forward-rtl")["saved"], 0);
    assert_eq!(app.operation("forward-ltr")["saved"], second);
    app.operation("arrows-natural");
    app.operation("last");
    assert_eq!(app.operation("file-state")["canForward"], true);
    assert_eq!(app.operation("forward-rtl")["stage"], "pdf");
    assert_eq!(app.operation("file-state")["window"], window);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit")?;
    app.finished();
    Ok(())
}

#[test]
#[ignore = "requires a desktop session"]
fn next_file_requires_a_new_input_at_the_boundary_and_keeps_the_reader_window()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    let mut app=launch();
    app.operation("");
    let opened=app.operation("pdf");
    let count=opened["pages"].as_u64().unwrap();
    assert!(count>=3);
    let first=app.operation("file-state");
    let window=first["window"].as_u64().unwrap();
    assert_eq!(first["another"],true);
    assert_eq!(first["canBack"],false);
    assert_eq!(first["hint"],false);
    app.operation("full-motion");
    for effect in ["turn-fade","turn-slide","turn-page"] {
        app.operation("first");
        app.operation("single");
        let view=app.operation(effect);
        let step=if view["spread"]==true {2}else{1};
        let result=app.operation("forward-burst");
        assert_eq!(result["saved"],step,"{effect}");
        assert_eq!(app.operation("file-state")["window"],window);
    }
    for mode in ["single","spread","scroll"] {
        app.operation("turn-none");
        app.operation(mode);
        app.operation("first");
        let last=app.operation(if mode=="scroll" {"scroll-end"}else{"last"});
        let edge=app.operation("file-state");
        assert_eq!(edge["kind"],"pdf");
        assert_eq!(edge["atEnd"],true,"{mode}");
        assert_eq!(edge["canForward"],true);
        assert_eq!(edge["hint"],true);
        assert_eq!(app.operation("forward-held")["saved"],last["saved"]);
        if mode=="scroll" {
            app.operation("scroll-wheel");
            assert_eq!(app.operation("file-state")["kind"],"pdf");
        }
        let next=if mode=="spread" {
            // Even a saved RTL layout must not reverse the arrows for a PDF.
            app.operation("direction");
            let previous = app.operation("forward-rtl");
            assert!(previous["saved"].as_u64().unwrap() < last["saved"].as_u64().unwrap());
            app.operation("last");
            app.operation("forward-ltr")
        } else {app.operation("forward-burst")};
        assert_eq!(next["stage"],"epub","{mode}");
        let switched=app.operation("file-state");
        assert_eq!(switched["window"],window);
        assert_eq!(switched["another"],false);
        app.operation("single");
        app.operation("last");
        let end=app.operation("file-state");
        assert_eq!(end["atEnd"],true);
        assert_eq!(end["hint"],false);
        assert_eq!(end["canForward"],false);
        app.operation("next");
        assert_eq!(app.operation("file-state")["kind"],"epub");
        assert_eq!(app.operation("prior-file")["stage"],"pdf");
        assert_eq!(app.operation("file-state")["window"],window);
        if mode=="spread" {app.operation("direction");}
    }
    app.operation("single");
    app.operation("last");
    let epub=home.path().join("books/walk.epub");
    let held=home.path().join("moved.epub");
    fs::rename(&epub,&held)?;
    let failed=app.operation("next");
    let stayed=app.operation("file-state");
    assert_eq!(failed["saved"],count-1);
    assert_eq!(stayed["window"],window);
    assert_eq!(stayed["failedOpen"],true);
    assert_eq!(stayed["canForward"],true);
    fs::rename(held,epub)?;
    assert_eq!(app.operation("next")["stage"],"epub");
    assert_eq!(app.operation("file-state")["window"],window);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    app.finished();
    Ok(())
}

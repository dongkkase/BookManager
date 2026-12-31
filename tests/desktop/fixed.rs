use super::*;

fn illustrated()->anyhow::Result<Vec<u8>> {
    let mut epub=zip::ZipWriter::new(Cursor::new(Vec::new()));
    let chapter=format!(r#"<html><body><h1 id="walk">다음 장</h1>{}<p>마지막구절</p></body></html>"#,
        "<p>골목 끝에서 길을 건너 바다로 향했다.</p>".repeat(64));
    let files=[
        ("META-INF/container.xml",r#"<container><rootfile full-path="O/content.opf"/></container>"#),
        ("O/content.opf",r#"<package><metadata><meta property="rendition:layout">pre-paginated</meta></metadata>
            <manifest><item id="a" href="intro.xhtml" media-type="application/xhtml+xml"/>
            <item id="b" href="walk.xhtml" media-type="application/xhtml+xml"/>
            <item id="empty" href="blank.xhtml" media-type="application/xhtml+xml"/>
            <item id="island" href="island.svg" media-type="image/svg+xml"/></manifest>
            <spine><itemref idref="a"/><itemref idref="empty"/>
            <itemref idref="b" properties="rendition:layout-reflowable"/></spine></package>"#),
        ("O/intro.xhtml",r##"<html><head><meta name="viewport" content="width=600,height=800"/>
            <style>body {margin:0} .link {position:absolute;bottom:64px;left:40px;font-size:22px;}
            .heading {position:absolute;top:50px;left:76px;font-size:32px;margin:0}</style></head>
            <body><img style="position:absolute;top:200px;width:600px;height:300px" src="island.svg"/>
            <h1 class="heading">첫번째구절 산책길을 따라 걷다</h1>
            <a class="link" href="walk.xhtml#walk">다음 장으로</a></body></html>"##),
        ("O/island.svg",r##"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="300"><rect width="600" height="300" fill="#81b2b9"/></svg>"##),
        ("O/blank.xhtml",r#"<head><meta name="viewport" content="width=600,height=800"/></head><body></body>"#),
        ("O/walk.xhtml",chapter.as_str())
    ];
    for (name,value) in files {
        epub.start_file(name,zip::write::SimpleFileOptions::default())?;
        epub.write_all(value.as_bytes())?;
    }
    Ok(epub.finish()?.into_inner())
}

#[test]
#[ignore = "requires a desktop session"]
fn fixed_epub_uses_illustrated_link_and_keeps_marks_when_page_count_changes()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    fs::write(home.path().join("books/walk.epub"),illustrated()?)?;
    let mut app=launch();
    app.operation("");
    let opened=app.operation("epub");
    assert_eq!(opened["page"]["original"],true);
    assert_eq!(opened["page"]["images"],1);
    assert!(opened["pages"].as_u64().unwrap()>=4);
    assert_eq!(app.operation("highlight")["visibleHighlight"],true);
    assert_eq!(app.operation("epub-tap-link")["saved"],2);
    assert_eq!(app.operation("bookmark")["visibleBookmark"],true);
    #[cfg(feature = "visual-checks")]
    {
        app.operation("bookmark-editor");
        app.operation("viewer-focus-settings");
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], "epub-document");
        assert_eq!(app.operation("viewer-key-tab")["activeControl"], "page-input");
        assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "epub-document");
        assert_eq!(app.operation("viewer-key-shift-tab")["activeControl"], "settings");
        assert_eq!(app.operation("viewer-key-escape")["bookmarkEditor"], false);
    }
    let optimized=app.operation("optimized");
    assert_eq!(optimized["page"]["original"],false);
    assert_eq!(optimized["visibleBookmark"],true);
    assert_eq!(optimized["saved"],1);
    let origin=app.operation("original");
    assert_eq!(origin["saved"],2);
    assert_eq!(origin["visibleBookmark"],true);
    assert_eq!(app.operation("epub-return")["saved"],0);
    assert_eq!(app.operation("find-first")["results"],1);
    assert_eq!(app.operation("hit-first")["visibleHighlight"],true);
    assert_eq!(app.operation("optimized")["results"],1);
    assert_eq!(app.operation("original")["results"],1);
    assert_eq!(app.operation("first-bookmark")["saved"],2);
    app.operation("close");
    let reopened=app.operation("epub");
    assert_eq!(reopened["saved"],2);
    assert_eq!(reopened["visibleBookmark"],true);
    assert_eq!(app.operation("first")["visibleHighlight"],true);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    app.finished();
    Ok(())
}

fn empty_epub()->anyhow::Result<Vec<u8>> {
    let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name,body) in [
        ("META-INF/container.xml",r#"<container><rootfile full-path="book.opf"/></container>"#),
        ("book.opf",r#"<package><manifest><item id="empty" href="empty.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="empty"/></spine></package>"#),
        ("empty.xhtml","<html><head><title>서식</title></head><body>  </body></html>")
    ] {
        zip.start_file(name,zip::write::SimpleFileOptions::default())?;
        zip.write_all(body.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

#[test]
#[ignore = "requires a desktop session"]
fn empty_epub_gives_a_specific_message_without_overwriting_progress()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    let path=home.path().join("books/walk.epub");
    let original=fs::read(&path)?;
    let mut app=launch();
    app.operation("");
    app.operation("epub");
    let end=app.operation("last")["saved"].clone();
    assert!(end.as_u64().unwrap()>0);
    app.operation("bookmark");
    app.operation("close");
    let records=||->rusqlite::Result<Vec<(String,String,i64)>>{
        let db=rusqlite::Connection::open_with_flags(home.path().join("app/Reader.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut rows=db.prepare("SELECT field,json,updated FROM storage ORDER BY book,field")?;
        rows.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?.collect()
    };
    let before=records()?;
    assert!(!before.is_empty());
    for (data,empty) in [(empty_epub()?,true),(b"not an epub".to_vec(),false)] {
        fs::write(&path,data)?;
        writeln!(app.0.stdin.as_mut().unwrap(),"epub")?;
        let failure:Value=loop {
            if let Some(value)=app.line().strip_prefix("BM ") {break serde_json::from_str(value)?;}
        };
        assert_eq!(failure["error"],true);
        assert_eq!(failure["comic"]["emptyEpub"],empty);
        app.operation("close");
        assert_eq!(records()?,before);
    }
    fs::write(&path,original)?;
    let result=app.operation("epub");
    assert_eq!(result["saved"],end);
    assert_eq!(result["visibleBookmark"],true);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    app.finished();
    Ok(())
}

fn art_only()->anyhow::Result<Vec<u8>> {
    let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name,body) in [
        ("META-INF/container.xml",r#"<container><rootfile full-path="index.opf"/></container>"#),
        ("index.opf",r#"<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
            <item id="image" href="blue.svg" media-type="image/svg+xml"/></manifest>
            <spine><itemref idref="a"/></spine></package>"#),
        ("a.xhtml",r#"<html><body style="margin:0;background-image:url('blue.svg');background-size:contain"></body></html>"#),
        ("blue.svg",r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="80"><rect width="60" height="80" fill="#629bd8"/></svg>"##),
    ] {
        zip.start_file(name,zip::write::SimpleFileOptions::default())?;
        zip.write_all(body.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

#[test]
#[ignore = "requires a desktop session"]
fn original_only_epub_does_not_reset_the_preference_for_the_next_book()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    let path=home.path().join("books/walk.epub");
    let regular=fs::read(&path)?;
    let mut app=launch();
    app.operation("");
    fs::write(&path,art_only()?)?;
    assert_eq!(app.operation("epub")["page"]["original"],true);
    app.operation("bookmark");
    let kept=app.operation("optimized");
    assert_eq!(kept["page"]["original"],true);
    assert_eq!(kept["page"]["originalOnly"],true);
    assert_eq!(kept["visibleBookmark"],true);
    assert_eq!(kept["pages"],1);
    app.operation("close");

    fs::write(&path,&regular)?;
    assert_eq!(app.operation("epub")["page"]["original"],true);
    assert_eq!(app.operation("optimized")["page"]["original"],false);
    app.operation("close");
    fs::write(&path,art_only()?)?;
    let opened=app.operation("epub");
    assert_eq!(opened["page"]["originalOnly"],true);
    assert_eq!(opened["page"]["original"],true);
    assert_eq!(opened["page"]["broken"],0);
    assert_eq!(app.operation("optimized")["page"]["original"],true);
    app.operation("close");
    fs::write(&path,regular)?;
    let next=app.operation("epub");
    assert_eq!(next["page"]["originalOnly"],false);
    assert_eq!(next["page"]["original"],false);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    app.finished();
    Ok(())
}

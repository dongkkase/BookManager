use super::*;
use rars::{ArchiveVersion,Builder,EntrySource,WriterResources};
use sevenz_rust2::{ArchiveEntry,ArchiveWriter,SourceReader};
use std::time::Instant;

fn comics(dir:&Path)->anyhow::Result<Value> {
    let mut pages=Vec::new();
    for i in 0..32 {
        let mut bytes=Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(96,138+i,image::Rgba([16,i as u8,100,255]))
            .write_to(&mut bytes,image::ImageFormat::Png)?;
        pages.push((format!("본문/{i}.png"),bytes.into_inner()));
    }
    let mut manifest=json!({});
    for ext in ["cbz","cb7","cbr"] {
        let path=dir.join(format!("만화.{ext}"));
        let mut file=File::create(&path)?;
        match ext {
            "cbz"=>{
                let mut writer=zip::ZipWriter::new(&mut file);
                for (name,data) in &pages {
                    writer.start_file(name,zip::write::SimpleFileOptions::default())?;
                    writer.write_all(data)?;
                }
                writer.finish()?;
            }
            "cb7"=>{
                let mut writer=ArchiveWriter::new(&mut file)?;
                writer.push_archive_entries(
                    pages.iter().map(|(name,_)|ArchiveEntry::new_file(name)).collect(),
                    pages.iter().map(|(_,data)|SourceReader::new(data.as_slice())).collect(),
                )?;
                writer.finish()?;
            }
            _=>{
                let mut writer=Builder::new(ArchiveVersion::Rar50).store(true);
                for (name,data) in &pages {
                    writer.add_source(name.as_bytes().to_vec(),EntrySource::from_bytes(data.clone()),None,None)?;
                }
                writer.write_to(&mut file,&WriterResources::new(96<<20),None)?;
            }
        }
        drop(file);
        let other=match ext {"cbz"=>"zip","cb7"=>"7z",_=>"rar"};
        let copy=path.with_extension(other);
        fs::copy(&path,&copy)?;
        manifest[format!("sample-{ext}")]=json!(path);
        manifest[format!("sample-{other}")]=json!(copy);
    }
    Ok(manifest)
}

fn wait_for_release(app:&mut App) {
    let start=Instant::now();
    loop {
        let status=app.operation("comic-usage");
        if status["usage"]==json!([0,0,0,0,0,0]) {return;}
        assert!(start.elapsed()<Duration::from_secs(5),"comic resources still active: {status}");
        thread::sleep(Duration::from_millis(15));
    }
}

#[test]
#[ignore = "requires a desktop session"]
fn archive_windows_release_jobs_and_cache_on_close_and_replacement()->anyhow::Result<()> {
    let home=tempfile::tempdir()?;
    let launch=sample_books(home.path());
    let manifest=home.path().join("test.json");
    let mut selection:Value=serde_json::from_slice(&fs::read(&manifest)?)?;
    selection["samples"]=comics(&home.path().canonicalize()?.join("books"))?;
    fs::write(manifest,selection.to_string())?;
    let mut app=launch();
    app.operation("");
    wait_for_release(&mut app);
    for (i,ext) in ["cbz","7z","cbr","zip","cb7","rar"].into_iter().enumerate() {
        let key=format!("sample-{ext}");
        let book=app.operation(&key);
        assert_eq!(book["pages"],32,"{ext}");
        assert_eq!(book["page"]["broken"],0);
        assert_eq!(book["page"]["type"],"comic");
        app.operation("single");
        app.operation("first");
        if book["comic"]["tray"].as_array().unwrap().is_empty() {app.operation("toggle-tray");}
        let start=app.operation("status");
        assert_eq!(start["comic"]["tray"][0],0);
        let second=app.operation("tray-next");
        assert_eq!(second["comic"]["position"]["first"],start["comic"]["tray"].as_array().unwrap().len());
        assert_eq!(app.operation("tray-back")["comic"]["tray"],start["comic"]["tray"]);
        if i==0 {
            app.operation("turn-none");
            for _ in 0..9 { app.operation("next"); }
            let centered = app.operation("status");
            assert_eq!(centered["saved"], 9);
            let position = &centered["comic"]["position"];
            let offset = |value: &Value| {
                let p = &value["comic"]["position"];
                p["first"].as_f64().unwrap() * 78. + p["offset"].as_f64().unwrap()
            };
            let middle = position["width"].as_f64().unwrap() * 0.5;
            assert_eq!(offset(&centered), 9. * 78. + 34. - middle);
            let moved = app.operation("position-diagonal");
            assert_eq!(moved["saved"], 9);
            assert_eq!(offset(&moved), offset(&centered) + 23.5);
            assert_eq!(offset(&app.operation("status")), offset(&moved));
            assert_eq!(offset(&app.operation("next")), offset(&centered) + 78.);
            app.operation("first");
            assert_eq!(app.operation("direction")["comic"]["position"]["rtl"],true);
            let strip=app.operation("position-horizontal");
            assert_eq!(strip["comic"]["position"]["offset"],23.5);
            assert_eq!(strip["saved"],0);
            let left=app.operation("position-left");
            assert_eq!(left["comic"]["position"]["draft"],31);
            assert_eq!(left["saved"],0);
            assert_eq!(app.operation("position-cancel")["comic"]["position"]["draft"],0);
            app.operation("position-left");
            assert_eq!(app.operation("position-end")["saved"],31);
            app.operation("position-preview");
            assert_eq!(app.operation("position-finish")["saved"],0);
            assert_eq!(app.operation("direction")["comic"]["position"]["rtl"],false);
        }
        app.operation("turn-none");
        assert_eq!(app.operation("burst")["saved"],2);
        let usage=app.operation("comic-usage");
        let active=&usage["usage"];
        assert!(active[0].as_u64().unwrap()>=1 && active[2].as_u64().unwrap()<=2);
        assert!((1..=12).contains(&active[4].as_u64().unwrap()));
        assert!((1..=64<<20).contains(&active[5].as_u64().unwrap()));
        assert_eq!(app.operation("last")["saved"],31);
        if i%2==0 {
            assert_eq!(app.operation("close")["active"],false);
            wait_for_release(&mut app);
        }
    }
    assert_eq!(app.operation("pdf")["page"]["type"],"pdf");
    wait_for_release(&mut app);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(),"quit")?;
    app.finished();
    Ok(())
}

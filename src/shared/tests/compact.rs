use super::*;
use crate::{publication::optimize::{Analysis,Settings,Kind,Exception},work::Progress};
use std::io::{Read,Write,Cursor};
use zip::{ZipArchive,ZipWriter,write::SimpleFileOptions,CompressionMethod};

fn make(path:&Path,mode:&str)->Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut file=ZipWriter::new(fs::File::create(path)?);
    let options=SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut add=|name:&str,bytes:&[u8]|->Result<()> {
        file.start_file(name,options)?;
        file.write_all(bytes)?;
        Ok(())
    };
    add("META-INF/container.xml",br#"<container><rootfiles><rootfile full-path="OEBPS/book.opf"/>
        <rootfile full-path="OEBPS/book2.opf"/></rootfiles></container>"#)?;
    add("mimetype",b"application/epub+zip")?;
    let mut manifest=r#"<package version="3.0"><metadata><meta name="cover" content="front"/>
        <meta property="rendition:layout">pre-paginated</meta></metadata><manifest>
        <item id="p" href="chapter.xhtml" media-type="application/xhtml+xml" fallback="backup"/>
        <item id="backup" href="backup.jpg" media-type="image/jpeg"/>
        <item id="front" href="cover.png" media-type="image/png"/>
        <item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
        <item id="font" href="font%20a.ttf" media-type="font/ttf"/>
        <item id="lost" href="gone.jpg" media-type="image/jpeg"/>
        <item id="inner" href="inner.png" media-type="image/png"/>
        <item id="unused" href="unused.jpg" media-type="image/jpeg"/>
        <item id="bg" href="background.png" media-type="image/png"/>
        <item id="audio" href="sound.mp3" media-type="audio/mpeg"/>
        <item id="style" href="style.css" media-type="text/css"/>
        </manifest><spine><itemref idref="p"/></spine></package>"#.to_owned();
    if mode=="old" {manifest=manifest.replace("3.0","2.0");}
    if mode=="body" {manifest=manifest.replace("idref=\"p\"","idref=\"lost\"");}
    if mode=="ncx" {manifest=manifest.replace("<spine>","<spine toc=\"lost\">");}
    for name in ["OEBPS/book.opf","OEBPS/book2.opf"] {add(name,manifest.as_bytes())?;}
    add("OEBPS/chapter.xhtml",br#"<!DOCTYPE html><html><head><link href="style.css"/>
        <style><![CDATA[@font-face {src:url('font%20a.ttf') format('truetype');}]]></style>
        </head><body><img src="inner.png"/></body></html>"#)?;
    if mode!="nav" {add("OEBPS/nav.xhtml",b"<html><body/></html>")?;}
    if mode=="script" {add("OEBPS/a.js",b"play()")?;}
    if mode=="signed" {add("META-INF/signatures.xml",b"<Signatures/>")?;}
    if mode=="drm" || mode=="obfuscation" {
        let alg=if mode=="drm" {"unsupported"} else {"http://www.idpf.org/2008/embedding"};
        add("META-INF/encryption.xml",format!(r#"<encryption><EncryptedData><EncryptionMethod Algorithm="{alg}"/>
            <CipherData><CipherReference URI="OEBPS/font%20a.ttf"/></CipherData></EncryptedData></encryption>"#).as_bytes())?;
    }
    if mode=="font" {add("OEBPS/font a.ttf",&fs::read("assets/Reader500.ttf")?)?;}
    else {add("OEBPS/font a.ttf",b"font")?;}
    add("OEBPS/style.css",if mode=="unknown" {b"@import url('https://example.invalid/a.css');"}
        else {br#"/* leave other bytes */ @font-face {font-family: ABC; src: url(font%20a.ttf) format("opentype");}
            body {background:url(backgrou\6e d.png)}"#})?;
    let image=image::RgbaImage::from_fn(640,320,|x,y|image::Rgba([x as u8,y as u8,(x+y) as u8,(x^y) as u8]));
    let mut buf=Cursor::new(Vec::new());
    image.write_to(&mut buf,image::ImageFormat::Png)?;
    for name in ["cover","background","inner"] {add(&format!("OEBPS/{name}.png"),buf.get_ref())?;}
    add("OEBPS/sound.mp3",&[0;4096])?;
    add("OEBPS/backup.jpg",b"backup")?;
    add("OEBPS/unused.jpg",&[1;1024])?;
    file.set_comment("untouched");
    file.finish()?;
    Ok(())
}

#[test]
fn unreferenced_only_across_packages_fixed_layout_exceptions_and_cas()->Result<()> {
    let Fixture{_folder,link,book}=sandbox(None)?;
    make(&book,"")?;
    let p=Progress::default();
    let analysis=Analysis::read(&book,&p)?;
    let mut opts=Settings::default();
    assert_eq!(analysis.missing.len(),2);
    assert!(analysis.fixed);
    let cover = analysis.resources.iter().find(|r| r.name == "OEBPS/cover.png").unwrap();
    assert!(cover.cover);
    assert_eq!(cover.dimensions, Some((640, 320)));
    let mut original_cover = Vec::new();
    ZipArchive::new(fs::File::open(&book)?)?.by_name(&cover.name)?.read_to_end(&mut original_cover)?;
    assert_eq!(opts.estimate(&analysis).candidates,[1,0,1]);
    let inner=analysis.resources.iter().find(|r|r.name.ends_with("inner.png")).unwrap();
    assert_eq!(opts.action(inner,true).dimension,0);
    opts.general.remove=[true;3];
    opts.general.manual=true;
    opts.resources.insert("OEBPS/unused.jpg".into(),Exception{remove:Some(false),..Default::default()});
    opts.resources.insert(inner.name.clone(),Exception{dimension:Some(256),..Default::default()});
    assert_eq!(opts.estimate(&analysis).remove,[0,0,1]);
    let backup=book.parent().unwrap().join("bak");
    fs::create_dir(&backup)?;
    fs::write(backup.join(book.file_name().unwrap()),b"keep")?;
    let before=fs::read(&book)?;
    let outcome=analysis.save(&opts,true,&link,&p)?;
    assert!(outcome.size<analysis.stamp.size && outcome.changed>0);
    assert_eq!(outcome.removed,["OEBPS/sound.mp3"]);
    let copy=outcome.backup.unwrap();
    assert!(copy.to_string_lossy().ends_with("_1.epub"));
    assert_eq!(fs::read(copy)?,before);
    assert_eq!(fs::read(backup.join(book.file_name().unwrap()))?,b"keep");
    assert!(analysis.save(&opts,true,&link,&p).is_err());
    let next=outcome.updated.unwrap();
    assert_eq!(next.missing,analysis.missing);
    let dims=|name:&str|next.resources.iter().find(|r|r.name.ends_with(name)).unwrap().dimensions;
    assert_eq!(dims("inner.png"),Some((256,128)));
    assert_eq!(dims("cover.png"),Some((640,320)));
    let db=link.read()?;
    assert_eq!(db.query_row("SELECT size FROM files",[],|r|r.get::<_,u64>(0))?,outcome.size);
    assert_eq!(db.query_row("SELECT page_count FROM files",[],|r|r.get::<_,u64>(0))?,12);
    let mut zip=ZipArchive::new(fs::File::open(&book)?)?;
    assert_eq!(zip.by_index(0)?.name(),"mimetype");
    assert_eq!(zip.comment(),b"untouched");
    let mut saved_cover = Vec::new();
    zip.by_name("OEBPS/cover.png")?.read_to_end(&mut saved_cover)?;
    assert_eq!(saved_cover, original_cover);
    for name in ["OEBPS/book.opf","OEBPS/book2.opf"] {
        let mut s=String::new();
        zip.by_name(name)?.read_to_string(&mut s)?;
        assert!(!s.contains("sound.mp3") && s.contains("unused.jpg") && s.contains("gone.jpg"));
    }
    opts.preset(2);
    opts.general.fonts=false;
    opts.general.repack=false;
    let no_op=next.save(&opts,true,&link,&p)?;
    assert!(no_op.backup.is_none() && no_op.updated.is_none() && no_op.size==next.stamp.size);
    assert_eq!(fs::read_dir(backup)?.count(),2);
    Ok(())
}

#[test]
fn changes_font_media_and_every_hint_without_touching_glyphs_or_paths()->Result<()> {
    let Fixture{_folder,link,book}=sandbox(None)?;
    make(&book,"font")?;
    let p=Progress::default();
    let analysis=Analysis::read(&book,&p)?;
    let result=analysis.save(&Settings::default(),false,&link,&p)?;
    assert!(result.updated.is_some() && result.backup.is_none());
    let mut zip=ZipArchive::new(fs::File::open(&book)?)?;
    for name in ["OEBPS/style.css","OEBPS/chapter.xhtml","OEBPS/book.opf","OEBPS/book2.opf"] {
        let mut s=String::new();
        zip.by_name(name)?.read_to_string(&mut s)?;
        assert!(s.contains("font%20a.ttf") && s.contains(if name.ends_with(".opf") {"font/woff"} else {"format(\"woff\")"}));
    }
    let mut bytes=Vec::new();
    zip.by_name("OEBPS/font a.ttf")?.read_to_end(&mut bytes)?;
    assert_eq!(leaf::epub::unpack_font(&bytes,32<<20).unwrap(),fs::read("assets/Reader500.ttf")?);
    Ok(())
}

#[test]
fn refuses_missing_required_documents_drm_signatures_and_uncertain_deletions()->Result<()> {
    let Fixture{_folder,link,book}=sandbox(None)?;
    let p=Progress::default();
    for mode in ["body","nav","ncx","drm","signed","script","unknown","old","obfuscation"] {
        make(&book,mode)?;
        let analysis=Analysis::read(&book,&p);
        if matches!(mode,"body"|"nav"|"ncx"|"drm"|"signed") {assert!(analysis.is_err(),"{mode}");continue;}
        let analysis=analysis?;
        if mode=="unknown" || mode=="script" {assert!(!analysis.resources.iter().any(|r|r.removable()));}
        let font=analysis.resources.iter().find(|r|r.kind==Kind::Font).unwrap();
        assert!(!font.reason.is_empty());
        if mode=="obfuscation" {assert!(!font.repackable() && !font.removable());}
    }
    let original=fs::read(&book)?;
    let analysis=Analysis::read(&book,&p)?;
    link.write(|db|Ok(db.execute_batch("CREATE TRIGGER fail_size BEFORE UPDATE OF size ON files
        BEGIN SELECT RAISE(ABORT,'verify rollback'); END;")?))?;
    assert!(analysis.save(&Settings::default(),false,&link,&p).is_err());
    assert_eq!(fs::read(&book)?,original);
    let analysis=Analysis::read(&book,&p)?;
    p.cancel();
    assert!(analysis.save(&Settings::default(),true,&link,&p).is_err());
    assert_eq!(fs::read(&book)?,original);
    assert_eq!(fs::read_dir(book.parent().unwrap())?.count(),1);
    Ok(())
}

#[test]
#[ignore = "requires an isolated read-only catalog snapshot and local EPUBs"]
fn optimize_private_epub_copies_and_compare_every_chapter()->Result<()> {
    use sha2::{Sha256,Digest};
    let dir=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").context("snapshot")?);
    ensure!(dir.join("library.db").metadata()?.permissions().readonly());
    let db=snapshot::open(&dir)?;
    let mut query=db.prepare("SELECT path FROM (
        SELECT path,ntile(24) OVER (ORDER BY size,path) AS bucket FROM files
        WHERE lower(ltrim(ext,'.'))='epub' AND size BETWEEN 4096 AND 33554432)
        GROUP BY bucket ORDER BY bucket")?;
    let paths=query.query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let Fixture{_folder,link,book}=sandbox(None)?;
    fs::create_dir(book.parent().unwrap())?;
    let p=Progress::default();
    let (mut tried,mut inspected,mut read,mut saved,mut failed,mut safe)=(0,0,0,0,0,0);
    let (mut before,mut after)=(0,0);
    let mut uncertain=0;
    let mut reasons=std::collections::BTreeMap::new();
    let chapters=|data:Vec<u8>|->Result<Vec<[u8;32]>>{
        let mut result=Vec::new();
        leaf::epub::spine_text(data.into(),|text|{
            result.push(Sha256::digest(text.as_bytes()).into());
            true
        })?;
        Ok(result)
    };
    for path in paths {
        let path=Path::new(&path);
        if !path.symlink_metadata().is_ok_and(|m|m.is_file() && m.len()<=32<<20) {continue;}
        let Ok(data)=fs::read(path) else {continue;};
        tried+=1;
        fs::write(&book,&data)?;
        let analysis=match Analysis::read(&book,&p) {
            Ok(v)=>v,
            Err(e)=>{
                let text=e.to_string();
                let category=["ZIP","탐색","보호","참조","패키지","경로","DRM","압축","자료","서명","mimetype","XML","목차","EPUB"]
                    .into_iter().find(|s|text.contains(s)).unwrap_or("other");
                *reasons.entry(category).or_insert(0)+=1;
                continue;
            }
        };
        uncertain+=usize::from(analysis.warnings.iter().any(|s|s.contains("불명확")));
        inspected+=1;
        safe+=usize::from(analysis.resources.iter().any(|r|r.removable()));
        let Ok(original)=chapters(data) else {continue;};
        read+=1;
        match analysis.save(&Settings::default(),false,&link,&p) {
            Ok(out)=>{
                before+=analysis.stamp.size;
                after+=out.size;
                assert!(out.size<=analysis.stamp.size);
                saved+=usize::from(out.updated.is_some());
                ensure!(original==chapters(fs::read(&book)?)?,"EPUB chapter text changed");
            }
            Err(_)=>failed+=1,
        }
    }
    eprintln!("epub copies={tried} analyzed={inspected} candidates={safe} held={uncertain} rejected={reasons:?} readable={read} saved={saved} failed={failed} size={before}->{after}");
    ensure!(read>0 && failed==0);
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlink_keeps_its_target_and_bad_backups_or_corrupt_unused_records_never_replace()->Result<()> {
    use std::os::unix::fs::symlink;
    let Fixture{_folder,link,book}=sandbox(None)?;
    let path=book.with_file_name("linked.epub");
    let dir=book.parent().unwrap();
    make(&book,"")?;
    symlink(&book,&path)?;
    let p=Progress::default();
    let mut settings=Settings::default();
    settings.general.remove=[true;3];
    let before=fs::read(&book)?;
    let input=Analysis::read(&path,&p)?;
    let bak=dir.join("bak");
    fs::write(&bak,b"block")?;
    assert!(input.save(&settings,true,&link,&p).is_err());
    assert_eq!(fs::read(&book)?,before);
    fs::remove_file(bak)?;
    let out=input.save(&settings,true,&link,&p)?;
    assert!(path.is_symlink() && fs::read_link(&path)?==book);
    assert_eq!(fs::read(out.backup.unwrap())?,before);
    assert!(out.size<before.len() as u64);
    let mut corrupt=before;
    let mut reader=ZipArchive::new(Cursor::new(&corrupt))?;
    let start=reader.by_name("OEBPS/sound.mp3")?.data_start();
    drop(reader);
    corrupt[start as usize]^=1;
    fs::write(&book,&corrupt)?;
    let input=Analysis::read(&path,&p)?;
    assert!(input.save(&settings,true,&link,&p).is_err());
    assert_eq!(fs::read(&book)?,corrupt);
    assert_eq!(fs::read_dir(dir.join("bak"))?.count(),1);
    Ok(())
}

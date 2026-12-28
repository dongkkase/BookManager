use super::*;
use std::{fs,io::{Cursor,Write}};
use zip::{ZipWriter,CompressionMethod,write::SimpleFileOptions};

#[test]
fn import_warnings_keep_first_seen_order_and_count_beyond_the_sample() {
    let mut report = Report::default();
    report.warn(Notice::Link, "z");
    for i in (0..23).rev() {
        report.warn(Notice::Style, &format!("s{i}"));
        report.warn(Notice::Style, &format!("s{i}"));
    }
    assert_eq!(report.issues[&Notice::Style].len(), 23);
    assert_eq!(report.samples[0], (Notice::Link, vec!["z".to_owned()]));
    assert_eq!(report.samples[1].1.len(), 20);
    assert_eq!(report.samples[1].1[0], "s22");
    assert_eq!(report.samples[1].1[19], "s3");
}

fn fixture(path:&Path,nav:bool,include_cover_link:bool,encrypted:bool)->Result<()> {
    let mut zip=ZipWriter::new(fs::File::create(path)?);
    let mut add=|name:&str,raw:&[u8]|->Result<()> {
        zip.start_file(name,SimpleFileOptions::default().compression_method(CompressionMethod::Stored))?;
        zip.write_all(raw)?;
        Ok(())
    };
    add("mimetype",MIME.as_bytes())?;
    add("META-INF/container.xml",br#"<container><rootfile full-path="OPS/b.opf"/></container>"#)?;
    if encrypted {add("META-INF/encryption.xml",b"<encryption><EncryptedData/></encryption>")?;}
    let entry=if nav {r#"<item id="nav" properties="nav" href="nav.xhtml" media-type="application/xhtml+xml"/>"#} else {""};
    let cover=if nav {r#"properties="cover-image""#} else {""};
    let meta=if nav {""} else {r#"<meta name="cover" content="pic"/>"#};
    add("OPS/b.opf",format!(r#"<package unique-identifier="id"><metadata><title>작은 섬</title><creator>가</creator>
        <creator>나</creator><identifier id="id">urn:isbn:12345</identifier>{meta}</metadata>
        <manifest>{entry}<item id="toc" href="book.ncx" media-type="application/x-dtbncx+xml"/>
        <item id="front" href="front.xhtml" media-type="application/xhtml+xml"/>
        <item id="a" href="x/a.xhtml" media-type="application/xhtml+xml"/>
        <item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
        <item id="missing" href="gone.png" media-type="image/png"/>
        <item id="pic" href="그림%201.png" {cover} media-type="image/png"/></manifest>
        <spine toc="toc"><itemref idref="front"/><itemref idref="a"/><itemref idref="b"/></spine></package>"#).as_bytes())?;
    let mut data=Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(46,23).write_to(&mut data,image::ImageFormat::Png)?;
    add("OPS/그림 1.png",&data.into_inner())?;
    add("OPS/front.xhtml",r#"<html><body><img src="그림%201.png"/></body></html>"#.as_bytes())?;
    add("OPS/book.ncx",br#"<ncx><navPoint><navLabel><text>NCX</text></navLabel><content src="x/a.xhtml"/></navPoint></ncx>"#)?;
    add("OPS/nav.xhtml",br#"<html><nav role="doc-toc"><a href="x/a.xhtml#p">nav</a></nav></html>"#)?;
    let extra=if include_cover_link {r#"<a href="../front.xhtml">표지</a>"#} else {""};
    let body=format!(r#"<!DOCTYPE html><html><body><p id="p"><strong>하늘&nbsp;</strong><a href="../b.xhtml#end">이동</a>{extra}
        <a href="javascript:void(0)">글</a></p><figure style="width:80%"><img width="50%" src="../그림%201.png"/>
        <figcaption>바다</figcaption></figure><p style="text-align:center;color:#147"><em>끝</em></p>
        <table><tr><th colspan="2">제목</th></tr></table><script>skip</script>
        <img src="https://example.invalid/img.jpg" alt="대체"/></body></html>"#);
    add("OPS/x/a.xhtml",body.as_bytes())?;
    add("OPS/b.xhtml",br#"<html><body><ol start="4"><li><p id="end">Hello</p></li></ol></body></html>"#)?;
    zip.finish()?;
    Ok(())
}

#[test]
fn nav_and_ncx_internal_links_width_and_duplicate_cover()->Result<()> {
    let temp=tempfile::tempdir()?;
    let path=temp.path().join("source.epub");
    for flag in [true,false] {
        fixture(&path,flag,!flag,false)?;
        let (book,report)=read(&path,"ko",&Progress::default())?;
        for kind in [Notice::Style,Notice::Structure,Notice::Media,Notice::Missing,Notice::Link] {
            assert!(!report.issues[&kind].is_empty());
        }
        let p=book.project;
        assert_eq!(p.meta("author"),"가, 나");
        assert_eq!(p.meta("isbn"),"12345");
        assert_eq!(p.assets.len(),1);
        assert_eq!(p.cover["mode"],"image");
        let i=usize::from(!flag);
        assert_eq!(p.chapters.len(),2+i);
        assert_eq!(p.chapters[i].title,if flag {"nav"} else {"NCX"});
        let next=&p.chapters[i+1];
        let id=next.content.at(&[0,0,0]).unwrap().attr("id");
        let ch=&p.chapters[i].content;
        assert!(ch.flatten().contains("하늘\u{a0}이동"));
        assert!(ch.flatten().contains("대체") && !ch.flatten().contains("skip"));
        assert_eq!(ch.at(&[0,1]).unwrap().marks[0].attrs["href"],format!("epub:{}#{id}",next.id));
        assert_eq!(ch.at(&[1]).unwrap().attrs["width"].as_f64(),Some(40.));
        assert_eq!(ch.at(&[1]).unwrap().attr("caption"),"바다");
        assert_eq!(ch.at(&[2]).unwrap().attr("textAlign"),"center");
        assert_eq!(ch.at(&[3,0,0]).unwrap().attrs["colspan"],2);
    }
    Ok(())
}

#[test]
fn no_local_paths_network_dtd_or_encryption()->Result<()> {
    for invalid in ["../file","file:///private/a","http://example.invalid","/a","%2e%2e/b","a%5cb","a%00","%ee","%q0"] {
        assert!(reference("b.xhtml",invalid).is_none());
    }
    let temp=tempfile::tempdir()?;
    let path=temp.path().join("test.epub");
    fixture(&path,false,false,true)?;
    assert!(read(&path,"ko",&Progress::default()).is_err());
    assert!(xml::decode(br#"<!DOCTYPE html [<!ENTITY t "no">]><p>&t;</p>"#).is_err());
    assert!(parse(&format!("{}{}","<b>".repeat(66),"</b>".repeat(66))).is_err());
    Ok(())
}

#[test]
#[ignore="compare the two local converters using isolated EPUBs sampled from a read-only snapshot"]
fn compare_private_epub_conversions()->Result<()> {
    use sha2::{Sha256,Digest};
    let dir=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").context("snapshot")?);
    ensure!(dir.join("library.db").metadata()?.permissions().readonly());
    let db=crate::snapshot::open(&dir)?;
    let mut query=db.prepare("SELECT path FROM (
        SELECT path,ntile(24) OVER (ORDER BY size,path) AS bucket FROM files
        WHERE lower(ltrim(ext,'.'))='epub' AND size BETWEEN 4096 AND 33554432)
        GROUP BY bucket ORDER BY bucket")?;
    let paths=query.query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let (mut tried,mut imported,mut both,mut text,mut counts,mut verified,mut chapters,mut assets)=(0,0,0,0,0,0,0,0);
    let (mut original,mut matched_assets,mut matched_titles,mut matched_nodes)=(0,0,0,0);
    let mut failures=BTreeMap::<String,usize>::new();
    let script=r#"
        import { importEpubPackage } from './backup/legacy2/electron/epubEditor/epubImport.js';
        import { openProjectPackage } from './backup/legacy2/electron/epubEditor/package.js';
        import { createHash } from 'node:crypto';
        import { existsSync } from 'node:fs';
        const [source, directory, packageFile] = process.argv.slice(1);
        let result={};
        try {
            const {project} = await importEpubPackage(source,directory+'/assets');
            result.counts=[project.chapters.length,project.assets.length];
            const hash=createHash('sha256'), nodes=createHash('sha256');
            const contents=n=>{nodes.update(n.type+'|');if(n.type==='text')hash.update(n.text);for(const child of n.content||[])contents(child);};
            for(const ch of project.chapters){contents(ch.content);hash.update('\u0000');}
            result.text=hash.digest('hex');
            result.nodes=nodes.digest('hex');
            const titles=createHash('sha256'), assets=createHash('sha256');
            for(const ch of project.chapters) titles.update(ch.title+'\u0000');
            for(const a of project.assets) assets.update(a.name+'\u0000'+a.mime+'\u0000'+a.size+'\u0000');
            result.titles=titles.digest('hex');
            result.assets=assets.digest('hex');
        } catch (error) {
            result.skipped=true;
            result.code=/^EPUB_[A-Z_]+$/.test(error.code)?error.code:'other';
        }
        if (existsSync(packageFile)) {
            try {await openProjectPackage(packageFile,directory+'/again');result.verified=true;}
            catch {result.verified=false;}
        }
        console.log(JSON.stringify(result));
    "#;
    for path in paths {
        let path=Path::new(&path);
        if !path.symlink_metadata().is_ok_and(|m|m.is_file() && m.len()<=32<<20) {continue;}
        let Ok(data)=fs::read(path) else {continue;};
        let temp=tempfile::tempdir()?;
        let work=temp.path().canonicalize()?;
        let src=work.join("book.epub");
        let dest=work.join("draft.bmepub");
        fs::write(&src,&data)?;
        tried+=1;
        let native=read(&src,"ko",&Progress::default());
        let mut fingerprint=None;
        if let Ok((book,_))=&native {
            imported+=1;
            let p=&book.project;
            chapters+=p.chapters.len();
            assets+=p.assets.len();
            let mut hash=Sha256::new();
            let mut nodes=Sha256::new();
            let mut titles=Sha256::new();
            let mut files=Sha256::new();
            for a in &p.assets {files.update(format!("{}\0{}\0{}\0",a.name,a.mime,a.size).as_bytes());}
            for ch in &p.chapters {
                titles.update(format!("{}\0",ch.title).as_bytes());
                ch.content.visit(&mut |n|{nodes.update(n.kind.as_bytes());nodes.update(b"|");});
                ch.content.visit(&mut |n|if n.kind=="text" {hash.update(n.text.as_bytes());});
                hash.update([0]);
            }
            let hashes=[hash,nodes,titles,files].map(|h|crate::shared::metadata::hex_digest(&h.finalize()));
            fingerprint=Some((json!([p.chapters.len(),p.assets.len()]),hashes));
            book.save(&Target::read(&dest,&||false)?,&Progress::default())?;
        } else if let Err(e)=&native {
            let category=if e.to_string().contains("ZIP") || e.to_string().contains("앞뒤") {"archive"}
                else if e.to_string().contains("XML") {"xml"}
                else if e.to_string().contains("필수 EPUB 자료") {"missing"}
                else if e.to_string().contains("본문") {"content"}
                else if e.to_string().contains("암호화") {"encryption"}
                else if e.to_string().contains("압축") {"compression"} else {"other"};
            *failures.entry(category.into()).or_default()+=1;
        }
        let output=std::process::Command::new("node").args(["--input-type=module","-e",script])
            .arg(&src).arg(temp.path()).arg(&dest).output()?;
        ensure!(output.status.success(),"기존 변환기 실행에 실패했습니다.");
        let outcome:Value=serde_json::from_slice(&output.stdout)?;
        if outcome["verified"]==true {verified+=1;}
        if outcome["skipped"]!=true {original+=1;}
        else { *failures.entry(format!("legacy-{}",outcome["code"])).or_default()+=1; }
        if outcome["skipped"]!=true && let Some((n,[sha,nodes,titles,files]))=fingerprint {
            matched_nodes+=usize::from(outcome["nodes"]==nodes);
            matched_titles+=usize::from(outcome["titles"]==titles);
            matched_assets+=usize::from(outcome["assets"]==files);
            both+=1;
            text+=usize::from(outcome["text"]==sha);
            counts+=usize::from(outcome["counts"]==n);
        }
        ensure!(fs::read(src)?==data);
    }
    eprintln!("original {original} matching node order {matched_nodes} titles {matched_titles} assets {matched_assets}");
    eprintln!("tried {tried} imported {imported} both {both} matching chapter and asset counts {counts} matching chapter text {text} legacy verified {verified} chapters {chapters} assets {assets} exclusions {failures:?}");
    ensure!(tried>0 && verified==imported && both>0);
    Ok(())
}

#[test]
fn import_can_ignore_a_trailer_without_allowing_rewrites()->Result<()> {
    let dir=tempfile::tempdir()?;
    let path=dir.path().join("book.epub");
    fixture(&path,true,false,false)?;
    fs::OpenOptions::new().append(true).open(&path)?.write_all(b"foreign-trailer")?;
    let raw=fs::read(&path)?;
    assert!(Archive::open(&path).is_err());
    assert_eq!(read(&path,"ko",&Progress::default())?.0.project.chapters.len(),2);
    let mut src=Archive::for_import(&path)?;
    let output=dir.path().join("out.epub");
    assert!(src.write(&output,&||false,|_,_|unreachable!()).is_err());
    assert!(!output.exists());
    assert_eq!(fs::read(path)?,raw);
    Ok(())
}

#[test]
fn embedded_videos_become_editable_blocks_without_remote_markup()->Result<()> {
    let html=r#"<body>
        <p>앞<iframe id="clip" src="//www.youtube.com/embed/abcdefghijk?start=&amp;t=2m13s" title="설명 &amp; 제목"></iframe>뒤</p>
        <object data="https://player.vimeo.com/video/123456?h=38b3ffb4df" title="두 번째"/>
        <embed src="https://www.youtube-nocookie.com/embed/abcdefghijk/"/>
        <figure data-media-url="https://vimeo.com/123" data-title="내 제목"><figcaption>대체</figcaption></figure>
        <figure class="external-media"><figcaption>본문 유지</figcaption><p>설명 <a href="https://vimeo.com/124">주소</a></p></figure>
        <iframe src="https://untrusted.invalid/evil" title="꺼내지 않음"></iframe>
        <pre>https://youtu.be/abcdefghijk</pre></body>"#;
    let doc=parse(html)?;
    let mut report=Report::default();
    let (root,ids)=markup::convert(doc.root_element(),"content/a.xhtml",&HashMap::new(),&mut report)?;
    let items=root.content.iter().filter(|n|n.kind=="media").collect::<Vec<_>>();
    assert_eq!(items.len(),4);
    assert_eq!(ids.get("clip").map(String::as_str),Some(items[0].attr("id")));
    assert_eq!(items[0].attr("title"),"설명 & 제목");
    assert_eq!(items[0].attr("url"),"https://www.youtube.com/watch?v=abcdefghijk&t=133");
    assert_eq!(items[1].attr("url"),"https://vimeo.com/123456/38b3ffb4df");
    assert_eq!(items[2].attr("url"),"https://www.youtube.com/watch?v=abcdefghijk");
    assert_eq!(items[3].attr("title"),"내 제목");
    assert!(report.issues.contains_key(&Notice::Structure));
    assert!(root.flatten().contains("앞뒤본문 유지설명 주소"));
    assert!(!root.flatten().contains("꺼내지 않음"));
    assert_eq!(root.content.last().unwrap().kind,"codeBlock");
    Ok(())
}

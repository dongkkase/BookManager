use super::*;
use crate::publication::packed::epub::Archive;
use std::{fs,process::Command};

fn sample()->Result<Book> {
    let mut book=Book::new("essay","ko");
    let mut bytes=std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(40,60).write_to(&mut bytes,image::ImageFormat::Png)?;
    let image=book.add("바다.png",bytes.into_inner())?;
    let p=&mut book.project;
    p.metadata["title"]=json!("하늘 & 바다 <1>");
    p.metadata["author"]=json!("편집자");
    let target=p.chapters[1].id.clone();
    p.common_css="p{line-height:1.85}".into();
    p.tts=tts::settings(&[tts::Word{id:uid("tts"),source:"새벽".into(),replacement:"이른 아침".into()}])?;
    let link=Mark::new("link",json!({"href":format!("epub:{target}#start")}));
    let ch=Arc::make_mut(&mut p.chapters[0]);
    ch.css="h1{color:#308347}".into();
    ch.title="바다".into();
    let heading=|level:usize,id:&str,title:&str|Node::group("heading",json!({"level":level,"id":id}),vec![Node::run(title,vec![])]);
    ch.content=Node::doc(vec![
        Node::paragraph(""),
        heading(1,"intro","  바다 "),
        heading(2,"a","작은 섬"),
        heading(3,"b","오솔길"),
        heading(4,"c","나무"),
        heading(2,"d","회상"),
        Node::group("paragraph",json!({"indentLevel":1,"firstLineIndent":-0.5}),vec![
            Node::run("새",vec![Mark::new("italic",Value::Null)]),Node::run("벽",vec![]),
            Node::leaf("footnote",json!({"id":"moon","text":"물결 <강조> & 새벽"})),
            Node::run("다음 글",vec![link]),
        ]),
        Node::leaf("horizontalRule",json!({"dividerStyle":"stars"})),
        Node::leaf("image",json!({"width":40,"align":"right","textWrap":"left","caption":"새벽 풍경","alt":"해 뜨는 바다","assetId":image})),
        table::create(3,2,true)?,
        Node::leaf("media",json!({"title":"영상","url":"https://youtu.be/dQw4w9WgXcQ?t=100"})),
    ]);
    Arc::make_mut(&mut p.chapters[1]).content=Node::doc(vec![heading(2,"start","밤바다"),Node::paragraph("불빛을 보았다.")]);
    Arc::make_mut(&mut p.chapters[2]).content=Node::doc(vec![Node::paragraph("끝.")]);
    Ok(book)
}

#[test]
fn inspection_keeps_reading_order_and_chapter_targets_beyond_a_thousand_warnings() -> Result<()> {
    let mut book = Book::new("blank", "ko");
    let p = &mut book.project;
    p.metadata["author"] = json!("");
    p.chapters = (0..1200).map(|i| Arc::new(Chapter::new(&format!("장 {i}")))).collect();
    Arc::make_mut(&mut p.chapters[1199]).css = "p { color:".into();
    let report = book.inspect(&Progress::default())?;
    assert_eq!(report.issues.len(), report.warnings + report.errors);
    assert_eq!(report.issues.first().unwrap().code, "AUTHOR_MISSING");
    assert_eq!(report.issues.iter().filter(|issue| issue.code == "CHAPTER_EMPTY").count(), 1200);
    let tail = &report.issues[report.issues.len() - 2..];
    assert_eq!([tail[0].code, tail[1].code], ["CSS_INVALID", "CHAPTER_EMPTY"]);
    assert!(tail.iter().all(|issue| issue.spot.chapter() == Some(1199)));
    Ok(())
}

fn target(path:&Path)->Result<Target> {Target::read(path,&||false)}

#[test]
fn validates_references_and_positions_and_preserves_existing_results()->Result<()> {
    let tmp=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let file=tmp.path().join("test.epub");
    fs::write(&file,b"saved")?;
    let old=target(&file)?;
    let mut b=sample()?;
    let progress=Progress::default();
    assert_eq!(b.inspect(&progress)?.errors,0);
    progress.cancel();
    assert!(b.export(&old,&progress).is_err());
    assert_eq!(fs::read(&file)?,b"saved");
    let backup=b.clone();
    b.project.metadata["title"]=json!("");
    b.project.metadata["language"]=json!("잘못됨");
    b.project.cover["mode"]=json!("none");
    b.project.common_css="p{background:url(remote)}".into();
    b.project.chapters.remove(1);
    let first=Arc::make_mut(&mut b.project.chapters[0]);
    first.css="p { color:".into();
    first.title=String::new();
    for ch in &mut b.project.chapters {Arc::make_mut(ch).in_toc=false;}
    b.resources.clear();
    let progress=Progress::default();
    let problems=b.inspect(&progress)?;
    assert_eq!(problems.errors,8);
    assert_eq!(problems.warnings,1);
    assert!(problems.issues.iter().any(|item|item.spot.chapter()==Some(0) && item.code=="BROKEN_LINK"));
    assert!(b.export(&old,&progress).is_err());
    assert_eq!(fs::read(&file)?,b"saved");
    fs::write(&file,b"other")?;
    assert!(backup.export(&old,&progress).is_err());
    assert_eq!(fs::read(&file)?,b"other");
    Ok(())
}

#[test]
fn preview_spine_cover_and_reference_order_survive_reopening()->Result<()> {
    let tmp=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let b=sample()?;
    let file=tmp.path().join("test.epub");
    b.export(&target(&file)?,&Progress::default())?;
    let mut archive=Archive::open(&file)?;
    assert!(archive.standard);
    assert_eq!(archive.read(0,1000)?,b"application/epub+zip");
    let nav=String::from_utf8(archive.read(3,1<<20)?)?;
    assert!(nav.contains("xhtml#c") && !nav.contains("xhtml#intro"));
    let i=archive.entries.iter().position(|e|e.name.starts_with("EPUB/text/")).unwrap();
    let html=String::from_utf8(archive.read(i,1<<20)?)?;
    assert_eq!(html,source(&b.project,0)?);
    for fragment in ["data-bm-tts-text=\"이른 아침\"","<colgroup>","data-text-wrap=\"left\"","epub:type=\"footnote\"","role=\"doc-backlink\"","</table>","<a href=\"https://www.youtube.com/"] {
        assert!(html.contains(fragment),"{fragment}");
    }
    assert!(!html.contains("chapter-title") && !html.contains("iframe"));
    {
        use leaf::Source as _;
        let mut reader=leaf::epub::Document::new(std::fs::read(&file)?,leaf::epub::Layout::default())?;
        let mut readings=crate::narration::Replacements::default();
        let mut original=String::new();
        let mut spoken=String::new();
        for i in 0..reader.meta().sizes.len() {
            let text=reader.text(i)?;
            original.push_str(&text.value);
            spoken.push_str(&readings.extract(&text,0..text.value.len())?);
        }
        assert!(original.contains("새벽") && !original.contains("이른 아침"));
        assert!(spoken.contains("이른 아침") && !spoken.contains("새벽"));
    }
    let (mut reopened,_)=incoming::read(&file,"ko",&Progress::default())?;
    assert_eq!(reopened.project.meta("title"),b.project.meta("title"));
    assert!(reopened.project.chapters.iter().any(|ch|ch.content.flatten().contains("불빛을 보았다.")));
    let mut changed=None;
    for (index,chapter) in reopened.project.chapters.iter_mut().enumerate() {
        let flow=Flow::new(&chapter.content);
        let Some(row)=flow.rows.iter().find(|r|r.node.kind=="media") else {continue;};
        assert_eq!(row.node.attr("title"),"영상");
        assert_eq!(row.node.attr("url"),"https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=100");
        let root=&mut Arc::make_mut(chapter).content;
        flow.media(root,row.start..row.end,"https://youtu.be/abcdefghijk?t=1m31s","<다시> & 설명",true)?;
        changed=Some(index);
    }
    let preview=source(&reopened.project,changed.context("영상 정보가 유지되지 않았습니다.")?)?;
    assert!(preview.contains("&lt;다시&gt; &amp; 설명"));
    assert!(preview.contains("https://www.youtube.com/watch?v=abcdefghijk&amp;t=91"));
    assert!(!preview.contains("<iframe") && !preview.contains("<script"));
    Ok(())
}

#[test]
#[ignore="Requires isolated legacy workspace copies, JS dependencies and the optional EPUBCheck release"]
fn reference_exports()->Result<()> {
    let tmp=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let cache=std::env::current_dir()?.join(".cache/native-dev");
    let legacy=cache.join("writer-audit/epub-editor");
    ensure!(legacy.is_dir() && !legacy.is_symlink(),"검사 전용 복사본이 필요합니다.");
    let store=Store::sandbox(tmp.path(),Some(legacy));
    let (records,bad)=store.list()?;
    assert_eq!(bad,0);
    assert!(!records.is_empty());
    let jar=PathBuf::from(std::env::var_os("BM_EPUBCHECK").context("검사기 경로가 필요합니다.")?);
    let mut checked=0;
    let mut chapters=0;
    let mut assets=0;
    for i in 0..=records.len() {
        let b=if i==0 {sample()?} else {store.resume(&records[i-1],&||false)?.book};
        let report=b.inspect(&Progress::default())?;
        let file=tmp.path().join(format!("out{i}.epub"));
        let project=tmp.path().join(format!("source{i}.json"));
        fs::write(&project,serde_json::to_vec(&b.project)?)?;
        if report.errors==0 {
            b.export(&target(&file)?,&Progress::default())?;
        } else {
            eprintln!("item {i} blocked {} {:?}",report.errors,report.issues.iter().filter(|a|a.error).take(5).map(|a|a.code).collect::<Vec<_>>());
        }
        let result=Command::new("node").args(["--input-type=module","-e",r#"
            import fs from 'node:fs';
            import Zip from './backup/legacy2/node_modules/adm-zip/adm-zip.js';
            import {epubTextEntries} from './backup/legacy2/electron/epubEditor/package.js';
            import {inspectProject} from './backup/legacy2/electron/epubEditor/model.js';
            const p=JSON.parse(fs.readFileSync(process.argv[1]));
            const codes=inspectProject(p).filter(i=>i.severity==="error").map(i=>i.code);
            if(codes.length) {
                if(fs.existsSync(process.argv[2]))process.exit(2);
                console.log(JSON.stringify(['blocked',codes.slice(0,8)]));
            } else {
                const zip=new Zip(process.argv[2]);
                const opf=zip.readAsText('EPUB/package.opf');
                const at=opf.match(/dcterms:modified">([^<]+)/)[1];
                const expected=epubTextEntries(p,at);
                const diff={};
                for(const item of expected) {
                    const text=zip.readAsText(item.name);
                    if(text===item.data) continue;
                    const key=item.name.split('.').pop();
                    diff[key]=(diff[key]||0)+1;
                }
                if(zip.getEntries().length!==expected.length+p.assets.length)process.exit(3);
                console.log(JSON.stringify(diff));
            }
        "#]).arg(&project).arg(&file).output()?;
        ensure!(result.status.success(),"기존 생성기 결과를 확인하세요. 항목 {i}");
        let diff=String::from_utf8(result.stdout)?;
        eprintln!("item {i} {} chapters {} assets, comparison {}",b.project.chapters.len(),b.project.assets.len(),diff.trim());
        if report.errors>0 {continue;}
        ensure!(diff.trim()=="{}","기존 생성기의 문서와 다릅니다. 항목 {i}");
        checked+=1;
        chapters+=b.project.chapters.len();
        assets+=b.project.assets.len();
        let log=tmp.path().join(format!("test{i}.json"));
        let result=Command::new("java").arg("-Xmx1g").arg("-jar").arg(&jar).arg(&file).arg("--json").arg(&log).output()?;
        let doc:Value=serde_json::from_slice(&fs::read(log)?)?;
        let mut counts=std::collections::BTreeMap::new();
        for m in doc["messages"].as_array().into_iter().flatten() {
            *counts.entry(format!("{} {}",m["severity"],m["ID"])).or_insert(0)+=1;
        }
        eprintln!("check {i} successful={}, grouped diagnostics {:?}",result.status.success(),counts);
        ensure!(result.status.success(),"표준 검사를 통과하지 못했습니다. 항목 {i}");
    }
    eprintln!("publications {checked} chapters {chapters} assets {assets}");
    Ok(())
}

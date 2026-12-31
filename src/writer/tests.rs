use super::*;
use std::fs;
use crate::work::Progress;

#[test]
fn chapter_counts_include_block_separators_but_not_formatting_or_nested_breaks() {
    let mut chapter = Chapter::new("장 제목");
    assert_eq!(chapter.character_count(), 0);
    chapter.content = Node::doc(vec![
        Node::paragraph("첫 문단"),
        Node::paragraph(""),
        Node::group("blockquote", json!({}), vec![
            Node::paragraph("가"),
            Node::paragraph("𠀀"),
        ]),
        Node::group("paragraph", json!({}), vec![
            Node::run("ab", vec![Mark::new("bold", json!({}))]),
            Node::leaf("hardBreak", json!({})),
            Node::run("cd", vec![]),
        ]),
    ]);
    assert_eq!(chapter.character_count(), "첫 문단\n\n가𠀀\nabcd".encode_utf16().count());
}

fn sample()->Result<Book> {
    let mut book=Book::new("guide","ko");
    let mut raw=std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(18,30).write_to(&mut raw,image::ImageFormat::Png)?;
    let id=book.add("표지.png",raw.into_inner())?;
    book.project.cover["mode"]=json!("image");
    book.project.cover["assetId"]=json!(id);
    let first=Arc::make_mut(&mut book.project.chapters[0]);
    first.content=Node::doc(vec![
        Node::group("heading",json!({"level":2}),vec![Node::run("작은 섬",vec![Mark::new("bold",Value::Null)])]),
        Node::paragraph("파도를 보았다."),
        Node::leaf("image",json!({"assetId":id,"align":"center","alt":"작은 섬","width":70})),
    ]);
    book.project.validate()?;
    Ok(book)
}

#[test]
fn new_chapters_keep_distinct_paragraph_anchors_in_source()->Result<()> {
    let mut project=Project::new("guide","ko");
    project.add_chapter(1,"새 장")?;
    let mut ids=std::collections::HashSet::new();
    for (index,chapter) in project.chapters.iter().enumerate() {
        let first=&chapter.content.content[0];
        let id=first.attr("id");
        assert_eq!(first.kind,"paragraph");
        assert!(id.starts_with("n_") && ids.insert(id));
        let html=output::source(&project,index)?;
        assert!(html.contains(&format!("<p id=\"{id}\"><br /></p>")));
        assert_eq!(output::source(&project,index)?,html);
    }
    Ok(())
}

#[test]
fn templates_ids_language_and_safe_marks()->Result<()> {
    let a=Book::new("guide","en");
    assert_eq!(a.project.chapters[0].name(),"Introduction");
    assert_eq!(a.project.style,preset("modern"));
    assert_eq!(a.project.meta("language"),"en");
    let b=Book::new("essay","ja");
    assert_eq!(b.project.chapters[2].title,"エピローグ");
    assert_ne!(a.project.id,b.project.id);
    let mut bad=Book::new("blank","ko").project;
    let mut chapter=Chapter::new("");
    chapter.content=Node::doc(vec![Node::group("paragraph",Value::Null,vec![Node::run("접속",vec![Mark::new("link",json!({"href":"file:///tmp/file"}))])])]);
    bad.chapters[0]=Arc::new(chapter);
    assert!(bad.validate().is_err());
    assert!(media::video("https://youtube.com.evil.invalid/watch?v=00000000000").is_none());
    assert_eq!(media::video("https://youtu.be/12345678901?t=1m30s").as_deref(),Some("https://www.youtube.com/watch?v=12345678901&t=90"));
    assert!(media::video("https://vimeo.com/1234").is_some());
    Ok(())
}

#[test]
fn package_save_as_conflicts_and_opened_bytes()->Result<()> {
    let tmp=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let path=tmp.path().join("file.bmepub");
    let book=sample()?;
    let target=Target::read(&path,&||false)?;
    let hash=book.save(&target,&Progress::default())?;
    assert!(book.save(&target,&Progress::default()).is_err());
    let original=fs::read(&path)?;
    let work=Recovery::opened(&path,&||false)?;
    assert_eq!(work.saved_hash.as_ref(),Some(&hash));
    assert_eq!(work.book.project,book.project);
    assert_eq!(work.book.resources,book.resources);
    assert!(!work.dirty());
    let target=Target::read(&path,&||false)?;
    let p=Progress::default();
    p.cancel();
    assert!(book.save(&target,&p).is_err());
    assert_eq!(fs::read(&path)?,original);
    fs::write(&path,b"external")?;
    assert!(book.save(&target,&Progress::default()).is_err());
    assert_eq!(fs::read(&path)?,b"external");
    let other=tmp.path().join("copy.bmepub");
    book.save(&Target::read(&other,&||false)?,&Progress::default())?;
    let target=Target::read(&other,&||false)?;
    let mut revised=book.clone();
    revised.project.metadata["title"]=json!("두 번째 제목");
    revised.save(&target,&Progress::default())?;
    assert_eq!(Book::open(&other,&||false)?.0.project,revised.project);
    Ok(())
}

#[test]
fn duplicate_titles_follow_the_editor_language_and_utf16_limit() -> Result<()> {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let store = Store::sandbox(tmp.path(), None);
    let mut book = Book::new("blank", "ko");
    let title = format!("{}𠮷다", "가".repeat(1995));
    Arc::make_mut(&mut book.project.chapters[0]).title = title.clone();
    book.project.duplicate_chapter(0)?;
    assert_eq!(book.project.chapters[1].title, format!("{} (2)", "가".repeat(1995)));
    assert_eq!(book.project.chapters[0].title, title);
    book.project.metadata["title"] = json!(format!("{}𠮷{}", "가".repeat(1993), "다".repeat(5)));
    let mut work = Recovery::new(book);
    store.persist(&mut work, &|| false)?;
    let original = store.list()?.0.remove(0);
    for (language, expected) in [("ko", " (복사본)"), ("ko", " (복사본 2)"), ("ja", " (コピー)")] {
        let id = store.duplicate(&original, language, &|| false)?;
        let record = store.list()?.0.into_iter().find(|r| r.id == id).unwrap();
        let limit = 2000 - expected.encode_utf16().count();
        assert_eq!(record.title, format!("{}{expected}", "가".repeat(limit.min(1993))));
    }
    Ok(())
}

#[test]
fn checkpoints_reuse_unchanged_chapters_and_never_delete_project_files()->Result<()> {
    let tmp=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let store=Store::sandbox(tmp.path(),None);
    let mut work=Recovery::new(sample()?);
    let session=tmp.path().join("epub-editor").join(&work.id);
    let file=tmp.path().join("book.bmepub");
    work.saved(file.clone(),work.book.save(&Target::read(&file,&||false)?,&Progress::default())?);
    store.persist(&mut work,&||false)?;
    assert!(!work.pending());
    let header=||->Result<Value>{Ok(serde_json::from_slice(&fs::read(session.join("recovery.json"))?)?)};
    let first=header()?;
    let stale=store.list()?.0.remove(0);
    let mut copy=work.clone();
    Arc::make_mut(&mut work.book.project.chapters[1]).title="달라진 장".into();
    work.book.project.revision+=1;
    assert!(work.dirty());
    assert!(store.persist(&mut work,&||true).is_err());
    assert_eq!(first,header()?);
    store.persist(&mut work,&||false)?;
    assert!(store.persist(&mut copy,&||false).is_err());
    let last=header()?;
    for i in 0..3 {assert_eq!(first["chapterFiles"][i]==last["chapterFiles"][i],i!=1);}
    assert_eq!(fs::read_dir(session.join("chapters"))?.count(),3);
    assert!(store.remove(&stale).is_err());
    let current=store.list()?.0.remove(0);
    let id = store.duplicate(&current, "en", &|| false)?;
    let second=store.list()?.0.into_iter().find(|v|v.id==id).unwrap();
    assert_eq!(second.title, format!("{} (Copy)", work.book.project.meta("title")));
    store.remove(&current)?;
    assert_eq!(store.list()?.0.len(),1);
    assert!(file.is_file());
    let duplicated=store.resume(&second,&||false)?;
    assert_ne!(duplicated.book.project.id,work.book.project.id);
    assert_ne!(duplicated.book.project.meta("identifier"),work.book.project.meta("identifier"));
    assert_eq!(duplicated.book.project.chapters,work.book.project.chapters);
    assert_eq!(duplicated.book.resources,work.book.resources);
    assert!(duplicated.saved_path.is_none());
    Ok(())
}

#[test]
fn legacy_list_and_recovery_links_are_read_only_and_reject_bad_paths()->Result<()> {
    let tmp=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let old=Store::sandbox(tmp.path(),None);
    let mut draft=Recovery::new(sample()?);
    old.persist(&mut draft,&||false)?;
    let base=tmp.path().join("epub-editor");
    let file=base.join(&draft.id).join("recovery.json");
    let raw=fs::read(&file)?;
    let store=Store::sandbox(&tmp.path().join("profile"),Some(base));
    let record=store.list()?.0.remove(0);
    assert_eq!(record.origin,Origin::Legacy);
    let mut opened=store.resume(&record,&||false)?;
    assert!(opened.pending());
    store.persist(&mut opened,&||false)?;
    assert_eq!(store.list()?.0.len(),1);
    let migrated=store.list()?.0.remove(0);
    assert_eq!(migrated.origin,Origin::Native);
    store.remove(&migrated)?;
    assert!(store.list()?.0.is_empty());
    assert_eq!(fs::read(&file)?,raw);
    let mut malformed:Value=serde_json::from_slice(&raw)?;
    malformed["chapterFiles"][0]=json!("../x.json");
    fs::write(&file,serde_json::to_vec(&malformed)?)?;
    assert_eq!(old.list()?.1,1);
    assert!(old.resume(&record,&||false).is_err());
    Ok(())
}

#[test]
#[ignore = "reads a private, read-only copy of the legacy author's working folders"]
fn existing_workspaces_round_trip()->Result<()> {
    let tmp=tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let legacy=std::env::current_dir()?.join(".cache/native-dev/writer-audit/epub-editor");
    ensure!(legacy.is_dir() && !legacy.is_symlink(),"검사 전용 복사본이 필요합니다.");
    let store=Store::sandbox(tmp.path(),Some(legacy));
    let (records,bad)=store.list()?;
    assert_eq!(bad,0);
    assert!(!records.is_empty());
    let (mut chapters,mut assets)=(0,0);
    for (i,record) in records.iter().enumerate() {
        let mut work=store.resume(record,&||false).with_context(||format!("회복 작업 {i}"))?;
        chapters+=work.book.project.chapters.len();
        assets+=work.book.project.assets.len();
        store.persist(&mut work,&||false)?;
        let project=tmp.path().join(format!("temp{i}.bmepub"));
        let path=Target::read(&project,&||false)?;
        work.book.save(&path,&Progress::default())?;
        let copy=Book::open(&project,&||false)?.0;
        assert!(copy.project==work.book.project && copy.resources==work.book.resources);
        drop(copy);
        let output=std::process::Command::new("node").args(["--input-type=module","-e",
            "import {openProjectPackage} from './backup/legacy2/electron/epubEditor/package.js'; const project=await openProjectPackage(process.argv[1],process.argv[2]); console.log(project.chapters.length,project.assets.length);"])
            .arg(&project).arg(tmp.path().join(format!("verified{i}"))).output()?;
        ensure!(output.status.success(),"기존 앱의 프로젝트 검증이 실패했습니다. 항목 {i}");
        assert_eq!(String::from_utf8(output.stdout)?.trim(),format!("{} {}",work.book.project.chapters.len(),work.book.project.assets.len()));
    }
    eprintln!("projects {}, chapters {chapters}, assets {assets}, excluded {bad}",records.len());
    Ok(())
}

#[test]
fn rich_edits_and_structural_links_survive_splitting_and_merging()->Result<()> {
    let mut book=sample()?.project;
    let first=book.chapters[0].id.clone();
    let source=Arc::make_mut(&mut book.chapters[0]);
    source.css="#dest { color: #abcdef; }".into();
    let paragraph=Node::edit(&mut source.content,&[1])?;
    paragraph.attrs=json!({"id":"dest"});
    let initial=Flow::new(&source.content);
    let start=initial.rows[1].start;
    initial.change_marks(&mut source.content,start..start+6,|marks|marks.push(Mark::new("italic",Value::Null)))?;
    let flow=Flow::new(&source.content);
    assert_eq!(flow.row(start).marks(start+3)[0].kind,"italic");
    assert!(flow.row(start).marks(start+9).is_empty());
    flow.apply_text(&mut source.content,start+6..start+6,"와",None)?;
    let flow=Flow::new(&source.content);
    assert_eq!(source.content.at(&[1,0]).unwrap().text,"파도와");
    let referral=Node::group("paragraph",Value::Null,vec![Node::run("연결",vec![
        Mark::new("link",json!({"href":format!("epub:{first}#dest")}))])]);
    Arc::make_mut(&mut book.chapters[1]).content=Node::doc(vec![referral]);
    book.split_chapter(0,&flow.position(start))?;
    let next=book.chapters[1].id.clone();
    let target=|n:usize,book:&Project|book.chapters[n].content.at(&[0,0]).unwrap().marks[0].attrs["href"].clone();
    assert_eq!(target(2,&book),format!("epub:{next}#dest"));
    book.duplicate_chapter(1)?;
    assert_eq!(book.chapters[2].title, format!("{} (2)", book.chapters[1].title));
    assert_ne!(book.chapters[2].content.at(&[0]).unwrap().attr("id"),"dest");
    book.merge_chapters(0,2,"바닷가",true)?;
    assert_eq!(target(1,&book),format!("epub:{first}#dest"));
    assert!(book.chapters[0].content.flatten().contains("파도와"));
    assert!(book.chapters[0].css.contains("#abcdef"));
    book.validate()?;
    Ok(())
}

#[test]
fn list_split_continues_numbering_and_protects_tables()->Result<()> {
    let mut project=Project::new("blank","ko");
    let list=Node::group("orderedList",json!({"start":3}),["가","나","다"].into_iter().map(|v|
        Node::group("listItem",Value::Null,vec![Node::paragraph(v)])).collect());
    let table=Node::group("table",Value::Null,vec![Node::group("tableRow",Value::Null,vec![
        Node::group("tableCell",Value::Null,vec![Node::paragraph("표")])])]);
    Arc::make_mut(&mut project.chapters[0]).content=Node::doc(vec![list,table]);
    let flow=Flow::new(&project.chapters[0].content);
    let before=project.clone();
    assert!(project.split_chapter(0,&flow.position(flow.rows[3].start)).is_err());
    assert_eq!(project,before);
    project.split_chapter(0,&flow.position(flow.rows[1].start))?;
    assert_eq!(project.chapters[1].content.content[0].attrs["start"],4);
    project.validate()?;
    Ok(())
}

#[test]
fn local_body_css_and_book_order_undo_keep_independent_changes()->Result<()> {
    use history::{History,Scope,Point};
    let mut p=sample()?.project;
    let mut h=History::default();
    let first=p.chapters[0].id.clone();
    let second=p.chapters[1].id.clone();
    let text=Scope::Text(second.clone());
    let before=Point::capture(&text,&p,1,0..0);
    Arc::make_mut(&mut p.chapters[1]).content=Node::doc(vec![Node::paragraph("문장")]);
    h.push(text.clone(),before,Point::capture(&text,&p,1,6..6),false);
    let before=Point::capture(&Scope::Structure,&p,1,6..6);
    p.relocate(1,0)?;
    h.push(Scope::Structure,before,Point::capture(&Scope::Structure,&p,0,6..6),false);
    let style=Scope::Css(Some(first.clone()));
    let before=Point::capture(&style,&p,1,0..3);
    Arc::make_mut(&mut p.chapters[1]).css="p { margin: 0 }".into();
    h.push(style.clone(),before,Point::capture(&style,&p,1,0..3),false);
    assert_eq!(h.step(&mut p,&Scope::Structure,false)?,Some((1,6..6)));
    assert_eq!(p.chapters[0].id,first);
    assert!(!p.chapters[0].css.is_empty());
    assert_eq!(h.step(&mut p,&style,false)?,Some((0,0..3)));
    assert_eq!(h.step(&mut p,&text,false)?,Some((1,0..0)));
    assert!(p.chapters[1].content.flatten().is_empty());
    assert_eq!(h.step(&mut p,&Scope::Structure,true)?,Some((0,6..6)));
    assert!(p.chapters[0].content.flatten().is_empty());
    assert_eq!(h.step(&mut p,&text,true)?,Some((0,6..6)));
    assert_eq!(p.chapters[0].content.flatten(),"문장");
    assert!(p.chapters[1].css.is_empty());
    p.validate()
}

#[test]
fn inserting_reused_picture_preserves_unicode_runs_and_usage_guard()->Result<()> {
    let mut b=sample()?;
    let id=b.project.assets[0].id.clone();
    let dir=tempfile::tempdir()?;
    let path=dir.path().join("duplicate.png");
    fs::write(&path,&b.resources[&id])?;
    assert_eq!(b.register(&path)?,id);
    assert_eq!(b.project.assets.len(),1);
    assert!(b.discard_asset(&id).is_err());
    let first=Arc::make_mut(&mut b.project.chapters[0]);
    let image=first.content.content[2].clone();
    let flow=Flow::new(&first.content);
    let sel=flow.insert_blocks(&mut first.content,6,vec![image])?;
    assert_eq!(first.content.content[0].flatten(),"작은");
    assert_eq!(first.content.content[2].flatten()," 섬");
    assert_eq!(first.content.content[2].content[0].marks[0].kind,"bold");
    let next=Flow::new(&first.content);
    assert_eq!(next.text.byte_slice(sel),flow::OBJECT);
    b.project.cover["assetId"]=json!("");
    assert!(b.discard_asset(&id).is_err());
    Arc::make_mut(&mut b.project.chapters[0]).content=Node::doc(vec![]);
    b.discard_asset(&id)?;
    assert!(b.project.assets.is_empty() && b.resources.is_empty());
    Ok(())
}

#[test]
fn a_late_checkpoint_does_not_acknowledge_a_new_package_path()->Result<()> {
    let dir=tempfile::tempdir()?;
    let store=Store::sandbox(dir.path(),None);
    let mut work=Recovery::new(sample()?);
    let mut checkpoint=work.clone();
    store.persist(&mut checkpoint,&||false)?;
    work.saved(dir.path().join("next.bmepub"),"a".repeat(64));
    work.accept_checkpoint(checkpoint);
    assert!(work.pending());
    store.persist(&mut work,&||false)?;
    let reopened=store.resume(&store.list()?.0[0],&||false)?;
    assert_eq!(reopened.saved_path,work.saved_path);
    assert!(!reopened.dirty() && !reopened.pending());
    Ok(())
}

#[test]
fn inserting_before_an_anchored_paragraph_keeps_links_on_the_original_text() -> Result<()> {
    for text in ["", "하늘을 걷는 밤"] {
        let mut original = Node::paragraph(text);
        Arc::make_mut(&mut original).attrs["id"] = json!("n_target");
        let mut root = Node::doc(vec![original, Node::paragraph("다음 문단")]);
        let image = Node::leaf("image", json!({"id":"n_picture","assetId":"photo"}));
        let range = Flow::new(&root).insert_at(&mut root, Insertion::Caret(0), vec![image])?;
        assert_eq!(root.content.len(), 3);
        assert_eq!(root.content[0].kind, "image");
        assert_eq!(Flow::new(&root).row(range.start).node.attr("assetId"), "photo");
        assert_eq!(root.content[1].attr("id"), "n_target");
        assert_eq!(root.content[1].flatten(), text);
    }
    Ok(())
}

#[test]
fn asset_guides_respect_object_boundaries_and_korean_text()->Result<()> {
    let original=Node::leaf("image",json!({"assetId":"i","id":"original"}));
    let sound=Node::leaf("audio",json!({"assetId":"s"}));
    let other=Node::leaf("image",json!({"assetId":"j"}));
    let doc=Node::doc(vec![original.clone(),Node::paragraph("한글 문장")]);
    let flow=Flow::new(&doc);
    for (point,expected) in [
        (Insertion::Before(0),["s","j","i"]),
        (Insertion::After(0),["i","s","j"]),
    ] {
        let mut root=doc.clone();
        let sel=flow.insert_at(&mut root,point,vec![sound.clone(),other.clone()])?;
        let first=Flow::new(&root);
        assert_eq!(first.row(sel.start).node.attr("assetId"),"s");
        assert_eq!(root.content.iter().take(3).map(|n|n.attr("assetId")).collect::<Vec<_>>(),expected);
        assert!(root.content.iter().any(|n|Arc::ptr_eq(n,&original)));
    }
    let mut root=doc.clone();
    let start=flow.rows[1].start;
    assert!(flow.insert_at(&mut root,Insertion::Caret(start+1),vec![other.clone()]).is_err());
    assert!(Arc::ptr_eq(&root,&doc));
    flow.insert_at(&mut root,Insertion::Caret(start+"한글".len()),vec![other.clone()])?;
    assert_eq!(root.content[1].flatten(),"한글");
    assert_eq!(root.content[2].attr("assetId"),"j");
    assert_eq!(root.content[3].flatten()," 문장");
    Ok(())
}

#[test]
fn removing_the_current_chapter_opens_the_first_surviving_chapter() -> Result<()> {
    let mut project = sample()?.project;
    let first = project.chapters[0].id.clone();
    project.add_chapter(project.chapters.len(), "마지막 장")?;
    assert_eq!(project.remove_chapter(1)?, 0);
    assert_eq!(project.chapters[0].id, first);
    while project.chapters.len() > 1 {
        let next = project.chapters[1].id.clone();
        assert_eq!(project.remove_chapter(0)?, 0);
        assert_eq!(project.chapters[0].id, next);
    }
    assert!(project.remove_chapter(0).is_err());
    assert_eq!(project.chapters.len(), 1);
    Ok(())
}

#[test]
fn text_undo_crosses_an_import_and_keeps_reordering_separate() -> Result<()> {
    use history::{History, Point, Scope};
    let mut project = sample()?.project;
    let mut history = History::default();
    let chapter = project.chapters[0].id.clone();
    let previous = project.chapters[0].content.clone();
    let replace = |p: &mut Project, value: &str| {
        Arc::make_mut(&mut p.chapters[0]).content = Node::doc(vec![Node::paragraph(value)]);
    };
    let text = Scope::Text(chapter.clone());
    let snapshot = |p: &Project| Point::capture(&Scope::Structure, p, 0, 0..0);
    let first = snapshot(&project);
    replace(&mut project, "가져온 문장");
    history.push_structure(first, snapshot(&project), true);
    assert!(!history.order_only(false));
    let typed = Point::capture(&text, &project, 0, 0..0);
    replace(&mut project, "가져온 문장👍🏽");
    history.push(text.clone(), typed, Point::capture(&text, &project, 0, 0..0), false);
    for (redo, expected) in [(false, text.clone()), (false, Scope::Structure), (true, Scope::Structure), (true, text.clone())] {
        let scope = history.selected(&chapter, redo);
        assert_eq!(scope, expected);
        assert!(history.step(&mut project, &scope, redo)?.is_some());
        if !redo && scope == Scope::Structure { assert_eq!(project.chapters[0].content, previous); }
    }
    assert_eq!(project.chapters[0].content.flatten(), "가져온 문장👍🏽");
    let order = snapshot(&project);
    project.chapters.swap(0, 1);
    history.push_structure(order, Point::capture(&Scope::Structure, &project, 1, 0..0), false);
    history.chapter(&chapter);
    assert_eq!(history.selected(&chapter, false), text);
    assert!(history.order_only(false));
    history.step(&mut project, &Scope::Structure, false)?;
    assert!(!history.order_only(false));
    assert!(history.order_only(true));
    Ok(())
}

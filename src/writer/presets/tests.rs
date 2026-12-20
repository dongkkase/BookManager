use super::*;

fn style(name:&str)->Format {
    let mut style=Format::new();
    style.0["name"]=json!(name);
    style.0["base"]=json!("heading2");
    style.0["firstLineIndent"]=json!(-1.5);
    style.0["fontSize"]=json!(23);
    style
}

#[test]
fn read_only_inheritance_conflict_and_snapshot()->Result<()> {
    let path=tempfile::tempdir()?;
    let old=Store::sandbox(&path.path().join("old"),None);
    let mut first=Library::<Format>::load(&old)?;
    let one=style("제목");
    first.save(one.clone(),&Resources::new())?;
    let next=Store::sandbox(path.path(),Some(old.root.clone()));
    let mut second=Library::<Format>::load(&next)?;
    let mut stale=second.clone();
    assert_eq!(second.records,vec![one.clone()]);
    assert!(second.save(style("제목"),&Resources::new()).is_err());
    let mut root=Node::doc(vec![Node::paragraph("hello"),Node::paragraph("abc")]);
    let flow=Flow::new(&root);
    one.apply(&flow,&mut root,0..8)?;
    assert_eq!(root.content[1].attrs["level"],2);
    assert_eq!(Format::capture(&Flow::new(&root),0).0["firstLineIndent"],-1.5);
    second.remove(0)?;
    assert!(stale.remove(0).is_err());
    assert!(Library::<Format>::load(&next)?.records.is_empty());
    assert_eq!(Library::<Format>::load(&old)?.revision,1);
    assert_eq!(root.content[0].attrs["paragraphFormat"],one.0);
    let mut illegal=Node::doc(vec![Node::paragraph("abc"),Node::group("bulletList",Value::Null,
        vec![Node::group("listItem",Value::Null,vec![Node::paragraph("xy")])])]);
    let before=illegal.clone();
    let flow=Flow::new(&illegal);
    assert!(one.apply(&flow,&mut illegal,0..5).is_err());
    assert_eq!(illegal,before);
    Ok(())
}

#[test]
fn builtin_templates_insert_in_each_language()->Result<()> {
    let project=Project::new("blank","ko");
    for lang in ["ko","ja","en"] {
        let entries=Template::defaults(lang)?;
        assert_eq!(entries.len(),10);
        for item in entries {
            let (value,_)=item.for_chapter(&Resources::new(),&project,0)?;
            let mut root=Node::doc(vec![Node::paragraph("beforeafter")]);
            Flow::new(&root).replace_fragment(&mut root,6..6,&value.content,false)?;
            let mut c=Chapter::new("test");
            c.content=root;
            c.validate()?;
        }
    }
    Ok(())
}

#[test]
fn isolated_template_import_rekeying_and_last_reference()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let store=Store::sandbox(tmp.path(),None);
    let mut b=Book::new("blank","ko");
    let mut raw=std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(10,12).write_to(&mut raw,image::ImageFormat::Png)?;
    let media=b.add("file.png",raw.into_inner())?;
    let href=format!("epub:{}#n_here",b.project.chapters[0].id);
    let doc=Node::doc(vec![Node::group("paragraph",json!({"id":"n_here"}),vec![
        Node::run("in",vec![Mark::new("link",json!({"href":href}))]),
        Node::run("out",vec![Mark::new("link",json!({"href":"epub:c_other"}))]),
        Node::run("www",vec![Mark::new("link",json!({"href":"https://example.org"}))])]),
        Node::leaf("image",json!({"assetId":media,"align":"center","width":80}))]);
    let (mut t,bytes,dropped)=Template::capture(&b,0,doc,None)?;
    assert_eq!(dropped,1);
    assert_ne!(t.assets[0].id,media);
    t.name="My sample".into();
    let mut library=Library::<Template>::load(&store)?;
    assert!(library.save(t.clone(),&Resources::new()).is_err());
    library.save(t.clone(),&bytes)?;
    let mut copy=t.clone();
    copy.name="Another".into();
    copy.id=uid("tpl");
    library.save(copy,&Resources::new())?;
    let mut library=Library::<Template>::load(&store)?;
    library.remove(0)?;
    let loaded=library.resources(&library.records[0])?;
    let project=Project::new("blank","ko");
    let (placed,files)=t.for_chapter(&loaded,&project,0)?;
    let n=&placed.content.content[0];
    assert_eq!(n.content[0].marks[0].attrs["href"],format!("epub:{}#{}",project.chapters[0].id,n.attr("id")));
    assert!(n.content[1].marks.is_empty());
    assert_eq!(n.content[2].marks[0].attrs["href"],"https://example.org");
    assert_ne!(placed.assets[0].id,t.assets[0].id);
    library.remove(0)?;
    assert!(!store.root.join("template-assets").join(t.assets[0].filename()).exists());
    assert_eq!(files[&placed.assets[0].id],b.resources[&media]);
    Ok(())
}

use super::*;
use container::Item;
use roxmltree::Document;

const ORIGINAL:&str=r#"<ComicInfo xmlns:a="extra"><Title>봄</Title><PageCount>2</PageCount>
    <Pages><Page Image='0' Type="FrontCover, Story" ImageWidth="711" Bookmark="시작"/>
    <Page Image="1" Type="Story" a:Feature="0"/></Pages></ComicInfo>"#;

fn read(archive:&mut Archive,name:&str)->Result<Vec<u8>> {
    let i=archive.entries.iter().position(|v|v.name==name).with_context(||name.to_owned())?;
    archive.read(i,3<<20)
}

#[test]
fn a_record_without_images_allows_only_explicit_add_and_never_hides_text() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let job = Progress::default();
    let image = Candidate::new(include_bytes!("../../../../assets/app.png"))?;
    let source = dir.path().join("record.cbz");
    let dest = dir.path().join("result.cbz");
    let xml = dir.path().join("record");
    fs::write(&xml, ORIGINAL)?;
    let mut items = vec![Item { name: "ComicInfo.xml".into(), file: Some(xml.clone()) }];
    container::pack(Kind::Zip, &source, &items, b"", false, &job)?;
    assert!(write(&source, &dest, &image, false, true, &job).is_err());
    for renumber in [false, true] {
        let map = write(&source, &dest, &image, true, renumber, &job)?;
        assert_eq!(map.total, 1);
        assert!(map.pages.is_empty());
        let mut archive = Archive::open(&dest, &job)?;
        let bytes = read(&mut archive, "ComicInfo.xml")?;
        let doc = Document::parse(std::str::from_utf8(&bytes)?)?;
        assert_eq!(doc.descendants().filter(|p| p.has_tag_name("Page")).count(), 1);
        assert_eq!(doc.descendants().find(|p| p.has_tag_name("PageCount")).unwrap().text(), Some("1"));
    }
    items.push(Item { name: "chapter.txt".into(), file: Some(xml) });
    container::pack(Kind::Zip, &source, &items, b"", false, &job)?;
    assert!(write(&source, &dest, &image, true, true, &job).is_err());
    Ok(())
}

#[test]
fn prepend_and_replace_in_each_container_keep_unrelated_entries_and_labels()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path();
    let job=Progress::default();
    let image=Candidate::new(include_bytes!("../../../../assets/app.png"))?;
    let mut items=vec![];
    for (name,content) in [("002.jpg","body"),("inside/!010.jpg","cover"),("ComicInfo.xml",ORIGINAL),("license.txt","notes")] {
        let path=dir.join(format!("item{}",items.len()));
        fs::write(&path,content)?;
        items.push(Item{name:name.into(),file:Some(path)});
    }
    for kind in [Kind::Zip,Kind::Seven,Kind::Rar] {
        let source=dir.join("original");
        container::pack(kind,&source,&items,b"comment",false,&job)?;
        if kind==Kind::Zip {fs::OpenOptions::new().append(true).open(&source)?.write_all(b"trailer")?;}
        let original=fs::read(&source)?;
        for (add,sequence) in [(true,false),(true,true),(false,false),(false,true)] {
            let dest=dir.join("result");
            let adjustment=write(&source,&dest,&image,add,sequence,&job)?;
            assert_eq!(fs::read(&source)?,original);
            let added=usize::from(add);
            assert_eq!(adjustment,Map{pages:vec![added,1+added],total:2+added});
            let mut output=Archive::open(&dest,&job)?;
            assert_eq!(Kind::detect(&dest)?,if kind==Kind::Seven {Kind::Seven} else {Kind::Zip});
            if kind==Kind::Zip {
                assert_eq!(output.comment()?,b"comment");
                assert!(fs::read(&dest)?.ends_with(b"trailer"));
            }
            let front=if sequence {"0000.png"} else if add {"!0000-cover.png"} else {"inside/!010.png"};
            assert_eq!(read(&mut output,front)?,image.bytes()?);
            assert_eq!(read(&mut output,"license.txt")?,b"notes");
            if add {assert_eq!(read(&mut output,if sequence {"0001.jpg"} else {"inside/!010.jpg"})?,b"cover");}
            let body=if !sequence {"002.jpg"} else if add {"0002.jpg"} else {"0001.jpg"};
            assert_eq!(read(&mut output,body)?,b"body");
            let xml=String::from_utf8(read(&mut output,"ComicInfo.xml")?)?;
            let doc=Document::parse(&xml)?;
            let old=doc.descendants().find(|v|v.attribute("Bookmark")==Some("시작")).unwrap();
            assert_eq!(old.attribute("Image"),Some(if add {"1"} else {"0"}));
            assert_eq!(old.attribute("Type"),Some(if add {"Story"} else {"FrontCover"}));
            assert_eq!(old.attribute("ImageWidth"),if add {Some("711")} else {None});
            assert_eq!(xml.matches("FrontCover").count(),1);
            assert!(xml.contains("<Title>봄</Title>") && xml.contains("a:Feature=\"0\""));
        }
    }
    Ok(())
}

#[test]
fn deleting_and_reordering_pages_keeps_the_surviving_labels_and_allows_a_cover_edit() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let job = Progress::default();
    let dir = tmp.path();
    let xml = r#"<ComicInfo xmlns:test="urn:test"><PageCount>3</PageCount><test:Keep>yes</test:Keep>
        <Pages><Page Image="0" Bookmark="first"/><Page Image="1" Bookmark="middle"/>
        <Page Image="2" Bookmark="last" test:Flag="keep"/></Pages></ComicInfo>"#;
    let mut items = vec![];
    for (name, data) in [("3.jpg", "last"), ("2.png", "middle"), ("1.jfif", "first"),
        ("ComicInfo.xml", xml), (".old/ComicInfo.xml", "ignore")] {
        let path = dir.join(format!("item{}", items.len()));
        fs::write(&path, data)?;
        items.push(Item { name: name.into(), file: Some(path) });
    }
    let image = Candidate::new(include_bytes!("../../../../assets/app.png"))?;
    for kind in [Kind::Zip, Kind::Seven, Kind::Rar] {
        let original = dir.join("original");
        container::pack(kind, &original, &items, b"", false, &job)?;
        let dest = dir.join("changed");
        let archive = Archive::open(&original, &job)?;
        let slots = archive.entries.iter().enumerate().filter_map(|(index, entry)| {
            let name = match entry.name.as_str() {
                "3.jpg" => "00.jpg", "2.png" => return None, "1.jfif" => "01.jfif", other => other,
            };
            Some(Slot { index, name: name.into() })
        }).collect();
        let mut recipe = container::Recipe { slots, format: "none", compression: "auto", policy: Default::default() };
        let stats = recipe.render(&original, &dest, true, &job)?;
        assert_eq!(stats.pages, Some(Map { pages: vec![1, 0, 0], total: 2 }));
        let mut changed = Archive::open(&dest, &job)?;
        assert_eq!(read(&mut changed, "00.jpg")?, b"last");
        assert_eq!(read(&mut changed, "01.jfif")?, b"first");
        assert_eq!(read(&mut changed, ".old/ComicInfo.xml")?, b"ignore");
        let xml = String::from_utf8(read(&mut changed, "ComicInfo.xml")?)?;
        let doc = Document::parse(&xml)?;
        assert!(xml.contains("<PageCount>2</PageCount>") && xml.contains("<test:Keep>yes</test:Keep>"));
        assert!(!xml.contains("middle"));
        for (bookmark, index) in [("first", "1"), ("last", "0")] {
            let node = doc.descendants().find(|n| n.attribute("Bookmark") == Some(bookmark)).unwrap();
            assert_eq!(node.attribute("Image"), Some(index));
        }
        assert!(xml.contains(r#"test:Flag="keep""#));
        let covered = dir.join("with-cover");
        let map = write(&dest, &covered, &image, false, false, &job)?;
        assert_eq!(map.total, 2);
    }
    Ok(())
}

#[test]
fn a_mixed_archive_keeps_the_leading_scan_and_swaps_the_previewed_cover() -> Result<()> {
    let entries = ["01.JFIF", "03.png", "04.jpg", "__MACOSX/00.jpg"].map(|name| Entry {
        name: name.into(), size: 1, directory: false,
    });
    for renumber in [true, false] {
        let replacement = plan(&entries, "png", false, renumber)?;
        assert_eq!(replacement.cover, 1);
        assert_eq!(replacement.mapping.pages, [1, 0, 2]);
        assert!(replacement.order.iter().any(|s| s.index == 0 && s.name.ends_with(".JFIF")));
        assert_eq!(plan(&entries, "png", true, renumber)?.mapping.pages, [1, 2, 3]);
        assert_eq!(plan(&entries[..1], "png", false, renumber)?.cover, 0);
    }
    Ok(())
}

#[test]
fn malformed_page_maps_and_colliding_names_abort_cleanly()->Result<()> {
    let map=Map{pages:vec![1,2],total:3};
    for bad in [ORIGINAL.replace("Image=\"1\"","Image=\"0\""),ORIGINAL.replace("Image=\"1\"","Image=\"7\""),
        ORIGINAL.replace("Image='0'",""),ORIGINAL.replace("</Pages>","</Pages><Pages/>")] {
        assert!(xml::update(&bad,&map,1).is_err());
    }
    for input in ["<ComicInfo/>","<ComicInfo><Pages/><PageCount/></ComicInfo>",
        "<d:ComicInfo xmlns:d='abc'><d:Pages/></d:ComicInfo>"] {
        let xml=String::from_utf8(xml::update(input,&map,12)?)?;
        assert!(xml.contains("FrontCover") && xml.contains("ImageSize=\"12\"") && xml.contains("PageCount>3<"));
    }
    let entries=[Entry{name:"0000.png/".into(),size:0,directory:true},Entry{name:"1.png".into(),size:4,directory:false}];
    assert!(plan(&entries,"png",true,true).is_err());
    Ok(())
}

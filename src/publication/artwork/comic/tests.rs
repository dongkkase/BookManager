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

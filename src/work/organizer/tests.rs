use super::{Batch,Source,Progress,Queue,Tab,Path,layout,tree};
use anyhow::Result;
use std::{fs,io::{Cursor,Write}};
use zip::{ZipWriter,write::SimpleFileOptions};

fn zipped(entries:&[(&str,&[u8])])->Result<Vec<u8>> {
    let mut writer=ZipWriter::new(Cursor::new(Vec::new()));
    for (name,bytes) in entries {
        writer.start_file(*name,SimpleFileOptions::default())?;
        writer.write_all(bytes)?;
    }
    Ok(writer.finish()?.into_inner())
}

fn source(dir:&Path,name:&str,entries:&[(&str,&[u8])])->Result<Source> {
    let path=dir.join(name);
    fs::write(&path,zipped(entries)?)?;
    Source::inspect(path,Tab::Organizer,&Progress::default())
}

#[test]
fn seasons_independent_inner_archives_and_same_name_wrapper_keep_all_attachments()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let first=zipped(&[("2.png",b"test")])?;
    let entries=zipped(&[
        ("winter/season 1/01/page.png",b"1"),("winter/season 1/02/page.png",b"2"),
        ("winter/season 1/02/ComicInfo.xml",b"<ComicInfo/>"),("winter/03.cbz",&first),
    ])?;
    let file=source(&dir,"winter.zip",&[("winter.zip",&entries),("note.txt",b"Keep")])?;
    let volumes=&file.org.volumes;
    assert_eq!(file.org.wrapper,Some(0));
    assert!(file.org.extra);
    assert_eq!(volumes.len(),3);
    assert!(volumes.iter().any(|v|v.nested.is_some()));
    assert!(volumes.iter().any(|v|v.slots.iter().any(|s|s.name=="ComicInfo.xml")));
    let mut q=Queue::default();
    q.receive(Batch{items:vec![file],..Default::default()},true);
    let mut layout=layout::Layout::default();
    layout.rebuild(&mut q,true);
    assert_eq!(layout.rows.len(),4);
    assert!(layout.selected.is_empty());
    for metrics in [tree::Metrics::new(808.,590.),tree::Metrics::new(1440.,875.)] {
        for i in 0..4 {
            let top = metrics.top(&layout,i);
            assert_eq!(metrics.at(&layout,top),i);
            assert_eq!(metrics.at(&layout,metrics.top(&layout,i+1)-0.5),i);
        }
    }
    layout.select(1,false,false);
    layout.select(3,true,false);
    assert_eq!(layout.selected.len(),3);
    layout.expand(None,false);
    assert_eq!(layout.rows.len(),1);
    Ok(())
}

#[test]
fn a_user_folder_survives_regroup_and_numbers_reset_only_by_output_folder()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let files=["봄 1권.cbz","봄 2권.zip","여름 1권.zip"].into_iter()
        .map(|name|source(&dir,name,&[("01.png",b"test")])).collect::<Result<Vec<_>>>()?;
    let mut queue=Queue::default();
    queue.receive(Batch{items:files,..Default::default()},true);
    let mut view=layout::Layout::default();
    view.rebuild(&mut queue,true);
    assert_eq!(view.groups.len(),2);
    assert_eq!(queue.files[0].org.target,dir.join("봄"));
    view.action(&mut queue,None,7);
    let names=queue.files.iter().map(|f|f.org.volumes[0].name.clone()).collect::<Vec<_>>();
    assert_eq!(names,["봄 01권","봄 02권","여름 01권"]);
    view.path_rule(&mut queue,Some(0),0);
    queue.files[1].org.target=dir.join("사용자");
    view.rebuild(&mut queue,false);
    assert_eq!(queue.files[1].org.target,dir.join("사용자"));
    assert_eq!(queue.files[0].org.target,dir);
    queue.toggle(1);
    assert_eq!(view.targets(&queue,None),vec![0,2]);
    assert_eq!(view.targets(&queue,Some(0)),vec![0,1]);
    Ok(())
}

#[test]
fn every_repeated_path_warns_and_the_outer_extension_is_preserved() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let nested = zipped(&[("p.png", b"inside")])?;
    let mut file = source(&dir, "제목.cbz", &[("a/page.png", b"1"), ("b/page.png", b"2"), ("c.zip", &nested)])?;
    assert_eq!(file.org.volumes.len(), 3);
    for v in &mut file.org.volumes { v.name = "두 권".into(); }
    let files = [file];
    let desired = layout::desired(&files, "none");
    assert!(desired.iter().all(|v| v.path == dir.join("두 권.cbz")));
    assert!(layout::desired(&files, "7z").iter().all(|v| v.path == dir.join("두 권.7z")));
    let outputs = layout::resolve(desired, || false)?;
    assert!(outputs.values().all(|output| output.conflict));
    for (i, name) in ["두 권.cbz", "두 권_1.cbz", "두 권_2.cbz"].iter().enumerate() {
        assert_eq!(outputs[&(0,i)].path, dir.join(name));
        assert!(!dir.join(name).exists());
    }
    Ok(())
}

#[test]
fn current_file_and_reserved_names_are_not_overwritten()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let mut file=source(&dir,"series.zip",&[("1/page.png",b"a"),("2/page.png",b"b")])?;
    for v in &mut file.org.volumes {v.name="book".into();}
    fs::write(dir.join("book.zip"),b"existing")?;
    let outputs=layout::resolve(layout::desired(&[file],"zip"),||false)?;
    assert_eq!(outputs[&(0,0)].path,dir.join("book_1.zip"));
    assert_eq!(outputs[&(0,1)].path,dir.join("book_2.zip"));
    assert!(outputs[&(0,0)].conflict && outputs[&(0,1)].conflict);
    assert_eq!(fs::read(dir.join("book.zip"))?,b"existing");
    Ok(())
}

#[test]
fn flatten_five_archives_in_place_without_backups()->Result<()> {
    use super::engine::{Input,build};
    use crate::{files::output::Batch as Outputs,work::renamer::Options};
    let tmp=tempfile::tempdir()?;
    let base=tmp.path().canonicalize()?;
    let dir=base.join("books");
    let root=base.join("profile");
    fs::create_dir(&dir)?;
    let opts=Options{flatten:true,backup:false,..Default::default()};
    let p=Progress::default();
    let mut batch=Outputs::default();
    for n in 1..=5 {
        let name=format!("시리즈／한글 {n}권.zip");
        let file=source(&dir,&name,&[("권/상/01.png",b"first"),("권/하/02.png",b"second"),
            ("권/ComicInfo.xml",b"<ComicInfo/>")])?;
        let path=file.path.clone();
        let original=fs::read(&path)?;
        let item=Input{file,paths:vec![path.clone()]};
        let mut part=Outputs::default();
        assert!(build(&item,&opts,&mut part,&p)?);
        batch.join_stages(part)?;
        batch.replace(&path,&item.file.stamp,&path,opts.backup)?;
        assert_eq!(fs::read(&path)?,original);
    }
    batch.check(&[&root])?;
    let warning=batch.publish(&root,&p,|outputs|{
        assert_eq!(outputs.len(),5);
        for output in outputs {
            let mut zip=zip::ZipArchive::new(fs::File::open(&output.path)?)?;
            assert_eq!(zip.len(),3);
            for (name,expected) in [("01.png","first"),("02.png","second"),("ComicInfo.xml","<ComicInfo/>")] {
                assert_eq!(std::io::read_to_string(zip.by_name(name)?)?,expected);
            }
        }
        Ok(())
    })?;
    assert!(!warning);
    assert_eq!(fs::read_dir(&dir)?.count(),5);
    assert!(!root.join("outputs.pending.json").exists());
    Ok(())
}

#[test]
fn uncommitted_stages_never_touch_the_originals_or_leave_partial_parts()->Result<()> {
    use super::engine::{Input,build};
    use crate::{files::output::Batch as Outputs,work::renamer::Options};
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let folder=dir.join("outputs");
    let inner=zipped(&[("one.png",b"a"),("ComicInfo.xml",b"<ComicInfo/>")])?;
    let source=source(&dir,"Outer.zip",&[("A.cbz",&inner),("B.cbz",&inner),("extra.txt",b"retain")])?;
    let saved=fs::read(&source.path)?;
    assert!(source.org.extra);
    let item=Input{file:source,paths:vec![folder.join("A.cbz"),folder.join("B.cbz")]};
    let p=Progress::default();
    {
        let mut batch=Outputs::default();
        batch.create_parent(&item.paths[0])?;
        let mut part=Outputs::default();
        assert!(build(&item,&Options::default(),&mut part,&p)?);
        batch.join_stages(part)?;
        batch.replace(&item.file.path,&item.file.stamp,&item.paths[0],true)?;
        assert_eq!(batch.outputs.len(),2);
        assert!(item.paths.iter().all(|v|!v.exists()));
        p.cancel();
        assert!(batch.publish(&dir,&p,|_|panic!("unexpected commit")).is_err());
    }
    assert!(!folder.exists());
    assert!(!dir.join("bak").exists());
    assert_eq!(fs::read(&item.file.path)?,saved);
    assert_eq!(fs::read_dir(&dir)?.count(),1);
    Ok(())
}

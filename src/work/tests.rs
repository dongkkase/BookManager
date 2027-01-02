use super::{Queue,Tab,Progress,intake};
use anyhow::Result;
use std::{collections::HashSet,fs::{self,File},io::Write,path::{Path,PathBuf}};
use unicode_normalization::UnicodeNormalization;

fn make(path:&Path,names:&[&str])->Result<()> {
    let mut zip=zip::ZipWriter::new(File::create(path)?);
    for &name in names {
        zip.start_file(name,zip::write::SimpleFileOptions::default())?;
        zip.write_all(b"test")?;
    }
    zip.finish()?;
    Ok(())
}

#[test]
fn path_policy_preserves_posix_spelling_and_resolves_windows_and_unc() {
    let nfd="책장".nfd().collect::<String>();
    let paths=vec![format!("/x/{nfd}"),"/x/책장".into(),r"C:\A\Books".into(),"c:/a/books".into(),
        r"\\server\Share\A".into(),"//SERVER/share/a".into(),String::new(),"/x/책장\0".into()];
    let paths:Vec<PathBuf>=paths.into_iter().map(PathBuf::from).collect();
    let first=intake::unique(paths.clone(),false);
    assert_eq!(first.len(),3);
    assert_eq!(first[0].to_str(),Some(format!("/x/{nfd}").as_str()));
    assert_eq!(intake::unique(paths,true).len(),4);
    let variants=[r"C:\Books\한글",r"\\?\C:\Books\한글","c:/books//./한글/",
        r"\\?\UNC\Server\Share\한글",r"\/SERVER/share/한글",r"\\server\Share\한글"];
    let originals=intake::unique(variants.map(PathBuf::from),false);
    assert_eq!(originals,vec![PathBuf::from(variants[0]),PathBuf::from(variants[3])]);
    let lifted=intake::unique([PathBuf::from(format!(r"C:\Shelf\{nfd}")),PathBuf::from(r"C:\Shelf\책장")],true);
    assert_eq!(lifted.len(),2);
    assert_eq!(intake::unique(lifted,false).len(),1);
    assert_ne!(intake::combined("/Case",false),intake::combined("/case",false));
    assert_eq!(Tab::resolve("tools",Some(4)),Tab::Tools);
    assert_eq!(Tab::resolve("4",None),Tab::Sharing);
    assert_eq!(Tab::resolve("invalid",Some(5)),Tab::Releases);
    assert_eq!(Tab::resolve("8",None),Tab::Folder);
    assert!(intake::accepts(Tab::Metadata,"mp3"));
    assert!(!intake::accepts(Tab::Organizer,"epub"));
    assert!(intake::accepts(Tab::Metadata,&intake::ext(Path::new("a.ePub\u{200b} "))));
}

#[test]
fn duplicate_and_failed_replacements_leave_the_selection_and_source_intact()->Result<()> {
    let dir=tempfile::tempdir()?;
    let base=dir.path().canonicalize()?;
    let archive=base.join("sample.CBZ");
    let nested=base.join("nested.zip");
    let bad=base.join("invalid.cbz");
    let text=base.join("text.ZIP");
    let traversal=base.join("bad.zip");
    make(&archive,&["pages/10.png","pages/2.png","__MACOSX/.ignored.jpg"])?;
    make(&nested,&["Volume 01.zip"])?;
    fs::write(&bad,b"invalid")?;
    make(&text,&["hello.txt"])?;
    make(&traversal,&["../unacceptable.png"])?;
    fs::create_dir(base.join("bak"))?;
    make(&base.join("bak/old.zip"),&["old.png"])?;
    let before=fs::read(&archive)?;
    let collect=|tab,roots:Vec<PathBuf>|intake::collect(tab,roots,HashSet::new(),Progress::default(),2, None);
    let mut q=Queue::default();
    let batch=collect(Tab::Renamer,vec![base.clone(),archive.clone()])?;
    assert_eq!(batch.items.len(),1);
    assert_eq!(batch.omitted.len(),4);
    assert_eq!(batch.items[0].members.len(),2);
    assert_eq!(batch.items[0].members[0].name,"pages/2.png");
    assert_eq!(q.receive(batch,true),1);
    q.toggle(0);
    let batch=intake::collect(Tab::Renamer,vec![archive.clone()],HashSet::from([intake::key(&archive)]),Progress::default(),2, None)?;
    assert_eq!(q.receive(batch,false),0);
    assert_eq!((q.checked,q.duplicates,q.files.len()),(0,1,1));
    assert_eq!(q.receive(collect(Tab::Organizer,vec![bad])?,true),0);
    assert_eq!(q.files.len(),1);
    let batch=collect(Tab::Organizer,vec![base.clone()])?;
    assert_eq!(q.receive(batch,false),2);
    assert_eq!(q.checked,1);
    q.remove(false);
    assert_eq!(q.files[0].path,archive);
    q.check_all(true);
    q.remove(false);
    assert!(q.files.is_empty());
    let abort=Progress::default();
    abort.cancel();
    assert!(intake::collect(Tab::Organizer,vec![base],HashSet::new(),abort,1, None).is_err());
    assert_eq!(fs::read(archive)?,before);
    Ok(())
}

#[test]
fn cover_folders_visit_books_before_each_numeric_subfolder_without_reordering_requests() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let base = dir.path().canonicalize()?;
    for name in ["1", "2", "2/1", "10", ".hidden", "BaK"] {
        fs::create_dir(base.join(name))?;
        fs::write(base.join(name).join("1.txt"), b"one")?;
    }
    for name in ["10.txt", "02.txt", "2.txt", "1.txt", "B.txt", "a.txt", ".note.txt", "photo.jpg"] {
        fs::write(base.join(name), b"two")?;
    }
    let files = vec![base.join("B.txt"), base.clone(), base.join("1.txt")];
    let batch = intake::collect(Tab::Tools, files.clone(), HashSet::new(), Progress::default(), 2, None)?;
    let paths: Vec<_> = batch.items.iter().map(|item| &item.path).collect();
    let expected = ["B.txt", ".note.txt", "1.txt", "02.txt", "2.txt", "10.txt", "a.txt",
        "1/1.txt", "2/1.txt", "2/1/1.txt", "10/1.txt"].map(|p| base.join(p));
    assert_eq!(paths, expected.iter().collect::<Vec<_>>());
    let walked = intake::walk_book_files(files, &Progress::default(),
        |p| p.extension().is_some_and(|ext| ext == "txt"), &mut Vec::new())?;
    assert_eq!(walked, expected);
    assert!(batch.omitted.is_empty());
    Ok(())
}

#[test]
fn archive_omissions_follow_the_current_analysis_or_accumulate_in_the_page_editor() {
    let analysis = |names: &[&str]| intake::Batch {
        omitted: names.iter().map(|name| (PathBuf::from(name), "경로를 읽을 수 없음".into())).collect(),
        ..Default::default()
    };
    let mut q = Queue::default();
    q.receive_analysis(Tab::Organizer, analysis(&["A.cbz"]), false);
    q.receive_analysis(Tab::Organizer, analysis(&["B.cbz"]), false);
    assert_eq!(q.omitted.len(), 1);
    assert_eq!(q.omitted[0].0, PathBuf::from("B.cbz"));
    q.receive_analysis(Tab::Renamer, analysis(&["B.cbz", "C.cbz"]), false);
    q.receive_analysis(Tab::Renamer, analysis(&["C.cbz"]), false);
    assert_eq!(q.omitted.len(), 2);
    q.receive_analysis(Tab::Renamer, analysis(&[]), true);
    assert!(q.omitted.is_empty());
}

#[test]
fn metadata_collects_actual_books_and_replaces_duplicates_without_checking_them_again()->Result<()> {
    let pdf=Path::new("examples/books/01 Coast.pdf").canonicalize()?;
    let epub=Path::new("examples/books/02 바다를 걷는 시간.epub").canonicalize()?;
    let collect=|items|intake::collect(Tab::Metadata,items,HashSet::new(),Progress::default(),2, None);
    let mut q=Queue::default();
    assert_eq!(q.receive(collect(vec![epub.clone()])?,false),1);
    assert!(!q.files[0].fields.is_empty());
    q.toggle(0);
    assert_eq!(q.receive(collect(vec![epub.clone(),pdf.clone()])?,false),2);
    assert_eq!(q.active,Some(1));
    assert_eq!(q.checked,1);
    assert_eq!(q.files.len(),2);
    assert!(!q.files[0].checked);
    assert_eq!(q.receive(collect(vec![epub])?,true),1);
    assert_eq!(q.active,Some(0));
    assert_eq!(q.checked,1);
    Ok(())
}

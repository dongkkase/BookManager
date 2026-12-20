use super::*;
use crate::{publication::metadata::get,shared::metadata::tags as batch};
use std::collections::HashSet;

#[test]
fn cbz_tags_edit_and_sync_fields_without_overwriting_metadata_work()->Result<()> {verify_cbz(None)}

#[test]
#[ignore="requires an isolated read-only schema snapshot"]
fn cbz_tags_update_the_same_columns_in_full_schema()->Result<()> {
    let dir=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
    verify_cbz(Some(&dir))
}

fn verify_cbz(snapshot:Option<&Path>)->Result<()> {
    use zip::{ZipWriter,write::SimpleFileOptions};
    use std::io::Write;
    let f=sandbox(snapshot)?;
    let dir=tempfile::Builder::new().prefix("bm-cbz-tags-").tempdir()?;
    let shelf=dir.path().canonicalize()?;
    let link=&f.link;
    let root=f.link.0.source.parent().unwrap().join("native");
    let file=shelf.join("같은 시리즈 02권.cbz");
    let other=shelf.join("같은 시리즈 08권.cbz");
    link.patch(|v|{v["libraries"]=json!([shelf]);Ok(())})?;
    let path=key(&file)?;
    for name in [&file,&other] {
        let mut w=ZipWriter::new(fs::File::create(name)?);
        w.start_file("01.png",SimpleFileOptions::default())?;
        w.write_all(b"image")?;
        w.start_file("ComicInfo.xml",SimpleFileOptions::default())?;
        w.write_all("<ComicInfo><Title>기존 작품</Title><Genre>보관, 제거</Genre><Tags>태그</Tags><Number>4</Number><Volume>7</Volume><Count>20</Count></ComicInfo>".as_bytes())?;
        w.finish()?;
    }
    let original=fs::read(&file)?;
    link.write(|db|{
        if snapshot.is_none() {
            db.execute_batch("ALTER TABLE files ADD COLUMN tags; ALTER TABLE files ADD COLUMN volume;
                ALTER TABLE files ADD COLUMN number; ALTER TABLE files ADD COLUMN volume_count;")?;
        }
        db.execute("INSERT INTO files(path,title,writer,ext,genre,tags,volume,number,volume_count,thumb_path,rating_override,page_count)
            VALUES(?1,'책 이름','보관','.cbz','보관, 제거','태그','7','4','20','old.jpg','9',44)",[&path])?;
        Ok(())
    })?;
    let p=Job::default();
    let (mut draft,mut stamp,mut fields)=load(link,&file)?;
    fields.insert("title","미저장 제목".into());
    fields.insert("genre","제거, 미저장".into());
    fields.insert("tags","내 태그".into());
    fields.insert("volume","17".into());
    let books=std::slice::from_ref(&shelf);
    let scan=batch::Scan::read(Some(link),books,true,true,&p)?;
    let input=batch::Input::Add{values:["새 장르".into(),"태그, 새 태그".into()],auto:true};
    let plan=scan.preview(input.clone(),true,&p)?;
    assert_eq!(plan.len(),2);
    link.patch(|v|{v["libraries"]=json!([]);Ok(())})?;
    assert!(plan.apply(link,&root,&p).is_err());
    assert_eq!(fs::read(&file)?,original);
    let plan=batch::Scan::read(Some(link),books,false,true,&p)?.preview(input,true,&p)?;
    let out=plan.apply(link,&root,&p)?;
    assert_eq!(out.saved.len(),2,"{:?}",out.errors);
    let row=out.saved.iter().find(|r|r.path==file).unwrap();
    assert!(row.db_error.is_none(),"{:?}",row.db_error);
    assert_eq!(fs::read(row.backup.as_ref().unwrap())?,original);
    assert!(fs::read(&file)?.starts_with(&original));
    assert!(!row.sync(&mut stamp,&mut fields,Some(&mut draft)));
    assert_eq!(get(&fields,"title"),"미저장 제목");
    assert_eq!(get(&fields,"genre"),"제거, 미저장, 새 장르");
    assert_eq!(get(&fields,"tags"),"내 태그, 새 태그");
    assert_eq!(get(&fields,"volume"),"17");
    assert_eq!(get(&draft.saved,"volume"),"2");
    assert_eq!(get(&draft.saved,"volume_count"),"8");
    assert!(file_key(&link.read()?,&other)?.is_none());
    let input=batch::Input::Remove([HashSet::from(["제거".to_string()]),HashSet::new()]);
    let scan=batch::Scan::read(Some(link),std::slice::from_ref(&file),false,false,&p)?;
    let out=scan.preview(input,false,&p)?.apply(link,&root,&p)?;
    assert_eq!(out.saved.len(),1,"{:?}",out.errors);
    let row=&out.saved[0];
    assert!(row.backup.is_none() && row.db_error.is_none());
    assert!(row.sync(&mut stamp,&mut fields,Some(&mut draft)));
    assert_eq!(get(&fields,"genre"),"미저장, 새 장르");
    let db=link.read()?;
    let values=db.query_row("SELECT title,writer,genre,tags,CAST(volume AS TEXT),CAST(volume_count AS TEXT),
        CAST(number AS TEXT),thumb_path,CAST(rating_override AS TEXT),CAST(page_count AS TEXT) FROM files WHERE path=?1",
        [&path],|r|(0..10).map(|n|r.get::<_,String>(n)).collect::<rusqlite::Result<Vec<_>>>())?;
    assert_eq!(values,["책 이름","보관","보관, 새 장르","태그, 새 태그","2","8","4","old.jpg","9","44"]);
    assert!(draft.dirty(&fields));
    draft.save(link,&file,&stamp,&mut fields,(false,&root),&p)?;
    let result=tags::read(&file)?;
    assert_eq!(get(&result,"title"),"미저장 제목");
    assert_eq!(get(&result,"volume"),"17");
    assert_eq!(get(&result,"genre"),"미저장, 새 장르");
    Ok(())
}

#[test]
fn cbz_tags_separate_io_changes_catalog_failure_and_retry_only_the_remainder()->Result<()> {
    use zip::{ZipWriter,write::SimpleFileOptions};
    use std::io::Write;
    let f=sandbox(None)?;
    let temp=tempfile::Builder::new().prefix("bm-cbz-stop-").tempdir()?;
    let dir=temp.path().canonicalize()?;
    let root=f.link.0.source.parent().unwrap().join("rust");
    let files=["a.cbz","b.cbz","c.cbz"].map(|name|dir.join(name));
    for file in &files {
        let mut zip=ZipWriter::new(fs::File::create(file)?);
        zip.start_file("01.jpg",SimpleFileOptions::default())?;
        zip.write_all(b"test")?;
        zip.finish()?;
    }
    f.link.write(|db|{
        db.execute_batch("ALTER TABLE files ADD COLUMN tags;
            CREATE TRIGGER disallow_tags BEFORE UPDATE OF tags ON files WHEN old.title='lock'
            BEGIN SELECT RAISE(ABORT,'locked'); END;")?;
        db.execute("INSERT INTO files(path,title,ext) VALUES(?1,'lock','.cbz')",[key(&files[1])?])?;
        Ok(())
    })?;
    let p=Job::default();
    let input=batch::Input::Add{values:["".into(),"고유".into()],auto:false};
    let scan=||batch::Scan::read(None,&files,false,true,&p);
    let first=scan()?;
    let plan=first.preview(input.clone(),false,&p)?;
    let stopped=Job::default();
    stopped.cancel();
    assert_eq!(plan.apply(&f.link,&root,&stopped)?.skipped,3);
    let plan=first.preview(input.clone(),false,&p)?;
    let before=fs::read(&files[0])?;
    fs::write(&files[0],b"unrelated change")?;
    let result=plan.apply(&f.link,&root,&p)?;
    assert_eq!((result.errors.len(),result.saved.len(),result.skipped),(1,2,0));
    assert!(result.saved[0].db_error.is_some() && result.saved[1].db_error.is_none());
    assert_eq!(fs::read(&files[0])?,b"unrelated change");
    for file in &files[1..] {assert_eq!(get(&tags::read(file)?,"tags"),"고유");}
    fs::write(&files[0],before)?;
    let retry=scan()?.preview(input.clone(),false,&p)?;
    assert_eq!(retry.paths().collect::<Vec<_>>(),[&files[0]]);
    assert_eq!(retry.apply(&f.link,&root,&p)?.saved.len(),1);
    assert_eq!(scan()?.preview(input,false,&p)?.len(),0);
    Ok(())
}

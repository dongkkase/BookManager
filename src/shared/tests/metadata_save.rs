use super::*;
use crate::{import::Identity,publication::{metadata as tags,info::Fields},shared::metadata::Draft,work::Progress as Job};

fn load(db:&Shared,path:&Path)->Result<(Draft,Identity,Fields)> {
    let identity=identity(path)?.unwrap();
    let draft=Draft::load(Some(&db.read()?),path,&identity,tags::read(path)?,Fields::new(),&Job::default())?;
    let data=draft.saved.clone();
    Ok((draft,identity,data))
}

#[test]
fn metadata_database_and_content_identical_text_siblings()->Result<()> { verify(None) }

#[test]
#[ignore="needs an isolated snapshot with the existing schema"]
fn full_schema_edits_touch_only_generated_txt_and_epub_books()->Result<()> {
    let dir=PathBuf::from(std::env::var_os("BM_AUDIT_SNAPSHOT").unwrap());
    verify(Some(&dir))
}

fn verify(snapshot:Option<&Path>)->Result<()> {
    let f=sandbox(snapshot)?;
    let folder=f.link.0.source.parent().unwrap().join("가상 서재");
    fs::create_dir(&folder)?;
    let link=&f.link;
    link.patch(|v|{v["libraries"]=json!([folder]);Ok(())})?;
    if snapshot.is_none() {
        link.write(|tx|{
            tx.execute_batch("CREATE TABLE text_metadata(content_hash TEXT PRIMARY KEY,metadata_json TEXT NOT NULL,
                record_json TEXT NOT NULL,cover_path TEXT NOT NULL DEFAULT '',updated_at TEXT NOT NULL);
                CREATE TABLE text_metadata_paths(path TEXT PRIMARY KEY,content_hash TEXT NOT NULL REFERENCES text_metadata(content_hash));
                ALTER TABLE files ADD COLUMN number;
                ALTER TABLE files ADD COLUMN volume;
                ALTER TABLE files ADD COLUMN publish_date;")?;
            Ok(())
        })?;
    }
    let p=Job::default();
    let first=folder.join("봄 01.txt");
    let second=folder.join("봄 01 사본.txt");
    let third=folder.join("달라진 사본.txt");
    let content=format!("검사 파일 {}",uuid::Uuid::new_v4());
    for path in [&first,&second,&third] {
        fs::write(path,&content)?;
        let (mut draft,stamp,mut fields)=load(link,path)?;
        if path==&first {
            fields.insert("title","봄".into());
            fields.insert("number","0.50".into());
            fields.insert("year","2023".into());
            fields.insert("month","1".into());
        } else {assert_eq!(fields["title"],"봄");}
        let after=draft.save(link,path,&stamp,&mut fields,true,&p)?;
        assert_eq!(after,stamp);
    }
    fs::write(&third,"새 내용")?;
    let (mut draft,stamp,mut fields)=load(link,&first)?;
    fields.insert("title","여름".into());
    draft.save(link,&first,&stamp,&mut fields,false,&p)?;
    assert_eq!(fs::read_to_string(&first)?,content);
    assert_eq!(fs::read_to_string(&second)?,content);
    assert_eq!(fs::read_to_string(&third)?,"새 내용");
    let db=link.read()?;
    let title=|path:&Path|db.query_row("SELECT title FROM files WHERE path=?1",[key(path).unwrap()],|r|r.get::<_,String>(0));
    assert_eq!(title(&second)?,"여름");
    assert_eq!(title(&third)?,"봄");
    let (number,date,hash):(String,String,String)=db.query_row("SELECT json_extract(m.metadata_json,'$.Number'),f.publish_date,p.content_hash
        FROM text_metadata_paths p JOIN text_metadata m USING(content_hash) JOIN files f ON f.path=p.path WHERE p.path=?1",
        [key(&first)?],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    assert_eq!((number.as_str(),date.as_str(),hash.len()),("0.50","2023-01",64));
    assert!(!folder.join("bak").exists());
    assert!(load(link,&third)?.2.is_empty());
    fs::write(&first,"작업 중 수정")?;
    assert!(draft.save(link,&first,&stamp,&mut fields,true,&p).is_err());
    let book=folder.join("단행본.epub");
    fs::copy("examples/books/02 바다를 걷는 시간.epub",&book)?;
    let (mut draft,stamp,mut fields)=load(link,&book)?;
    fields.insert("title","편집 결과".into());
    fields.insert("volume","11.50".into());
    fields.insert("series","단행본".into());
    draft.save(link,&book,&stamp,&mut fields,true,&p)?;
    assert_eq!(title(&book)?,"편집 결과");
    assert_eq!(tags::read(&book)?["volume"],"11.50");
    assert_eq!(fs::read_dir(folder.join("bak"))?.count(),1);
    let (mut draft,stamp,mut fields)=load(link,&book)?;
    let before=fs::read(&book)?;
    link.write(|tx|{
        tx.execute("UPDATE files SET title='직접 변경' WHERE path=?1",[key(&book)?])?;
        Ok(())
    })?;
    fields.insert("title","덮어쓸 수 없음".into());
    assert!(draft.save(link,&book,&stamp,&mut fields,false,&p).is_err());
    assert_eq!(title(&book)?,"직접 변경");
    assert_eq!(fs::read(&book)?,before);
    let (mut draft,stamp,mut fields)=load(link,&book)?;
    fields.insert("title","저장 실패".into());
    link.write(|tx|{
        tx.execute_batch("CREATE TRIGGER reject_metadata BEFORE UPDATE ON files
            BEGIN SELECT RAISE(ABORT, 'fail'); END;")?;
        Ok(())
    })?;
    assert!(draft.save(link,&book,&stamp,&mut fields,false,&p).is_err());
    assert_eq!(fs::read(&book)?,before);
    assert_eq!(title(&book)?,"직접 변경");
    assert_eq!(db.query_row("PRAGMA quick_check",[],|r|r.get::<_,String>(0))?,"ok");
    Ok(())
}

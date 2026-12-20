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
    let profile=&folder.join("profile");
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
        let after=draft.save(link,path,&stamp,&mut fields,(true,profile),&p)?;
        assert_eq!(after,stamp);
    }
    fs::write(&third,"새 내용")?;
    let (mut draft,stamp,mut fields)=load(link,&first)?;
    use crate::publication::artwork::{self,Candidate,Change};
    let png=artwork::encode(image::DynamicImage::new_rgb8(62,92),image::ImageFormat::Png,92)?;
    let image=Candidate::new(&png)?;
    draft.change=Change::Set(image.clone());
    assert!(draft.dirty(&fields));
    fields.insert("title","여름".into());
    draft.save(link,&first,&stamp,&mut fields,(false,profile),&p)?;
    assert_eq!(fs::read_to_string(&first)?,content);
    assert_eq!(fs::read_to_string(&second)?,content);
    assert_eq!(fs::read_to_string(&third)?,"새 내용");
    let db=link.read()?;
    let title=|path:&Path|db.query_row("SELECT title FROM files WHERE path=?1",[key(path).unwrap()],|r|r.get::<_,String>(0));
    assert_eq!(title(&second)?,"여름");
    assert_eq!(title(&third)?,"봄");
    let cover=draft.cover.as_ref().unwrap();
    assert!(cover.starts_with(link.0.source.join("text-thumbnails")));
    assert_eq!(image::guess_format(&fs::read(cover)?)?,image::ImageFormat::WebP);
    assert_eq!(load(link,&second)?.0.cover.as_ref(),Some(cover));
    assert!(load(link,&third)?.0.cover.is_none());
    assert!(!draft.dirty(&fields));
    draft.change=Change::Remove;
    draft.save(link,&first,&stamp,&mut fields,(false,profile),&p)?;
    assert!(load(link,&second)?.0.cover.is_none());
    assert!(load(link,&first)?.0.cover.is_none());
    let (number,date,hash):(String,String,String)=db.query_row("SELECT json_extract(m.metadata_json,'$.Number'),f.publish_date,p.content_hash
        FROM text_metadata_paths p JOIN text_metadata m USING(content_hash) JOIN files f ON f.path=p.path WHERE p.path=?1",
        [key(&first)?],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    assert_eq!((number.as_str(),date.as_str(),hash.len()),("0.50","2023-01",64));
    assert!(!folder.join("bak").exists());
    assert!(load(link,&third)?.2.is_empty());
    fs::write(&first,"작업 중 수정")?;
    assert!(draft.save(link,&first,&stamp,&mut fields,(true,profile),&p).is_err());
    let book=folder.join("단행본.epub");
    fs::copy("examples/books/02 바다를 걷는 시간.epub",&book)?;
    let state=json!({"pageIndex":4,"pageCount":11,"nativeAddedCover":false,"nativeAnchor":[2,456]});
    let mut progress=Progress::begin(link,&book)?.unwrap().0;
    progress.save("epub",&state,0.)?;
    let before_read=Progress::begin(link,&book)?.unwrap().1;
    crate::profile::ensure_private(profile)?;
    let local=Connection::open(profile.join("Reader.sqlite"))?;
    local.execute_batch("PRAGMA journal_mode=WAL;
        CREATE TABLE storage(book TEXT,field TEXT,json TEXT,updated INTEGER,PRIMARY KEY(book,field));")?;
    for (field,item) in [("state",state.clone()),("bookmarks",json!([{"pageIndex":3,"loc":[1,108],"text":"기록"}])),
        ("highlights",json!([{"pageIndex":5,"loc":[3,76],"sourceId":"기존 ID"}]))] {
        local.execute("INSERT INTO storage VALUES(?1,?2,?3,0)",params![snapshot::key(&book).to_str(),field,item.to_string()])?;
    }
    let notes=|field:&str|->Result<Value>{
        let saved:String=local.query_row("SELECT json FROM storage WHERE field=?1",[field],|r|r.get(0))?;
        Ok(serde_json::from_str(&saved)?)
    };
    let (mut draft,stamp,mut fields)=load(link,&book)?;
    draft.change=Change::Set(image.clone());
    fields.insert("title","편집 결과".into());
    fields.insert("volume","11.50".into());
    fields.insert("series","단행본".into());
    draft.save(link,&book,&stamp,&mut fields,(true,profile),&p)?;
    assert_eq!(title(&book)?,"편집 결과");
    let after=Progress::begin(link,&book)?.unwrap().1;
    assert_eq!(after["pageIndex"],5);
    assert_eq!(after["pageCount"],12);
    assert_eq!(after["nativeAnchor"],json!([3,456]));
    assert_eq!(after["updatedAt"],before_read["updatedAt"]);
    assert!((after["locator"]["normalizedPosition"].as_f64().unwrap()-5./11.).abs()<1e-12);
    assert_eq!(notes("state")?["nativeAnchor"],after["nativeAnchor"]);
    assert_eq!(notes("bookmarks")?,json!([{"pageIndex":4,"loc":[2,108],"text":"기록"}]));
    assert_eq!(notes("highlights")?,json!([{"pageIndex":6,"loc":[4,76],"sourceId":"기존 ID"}]));
    assert!(progress.save("epub",&state,0.).is_err());
    let thumb=PathBuf::from(db.query_row("SELECT thumb_path FROM files WHERE path=?1",[key(&book)?],|r|r.get::<_,String>(0))?);
    assert_eq!(image::image_dimensions(thumb)?,image.dimensions());
    let mut zip=zip::ZipArchive::new(fs::File::open(&book)?)?;
    let entry=leaf::epub::declared_cover(&mut zip).unwrap();
    assert!(std::io::read_to_string(&mut zip.by_name("META-INF/container.xml")?)?.contains("rootfile"));
    let mut raw=vec![];
    std::io::Read::read_to_end(&mut zip.by_name(&entry)?,&mut raw)?;
    assert_eq!(raw,png);
    drop(zip);
    assert_eq!(tags::read(&book)?["volume"],"11.50");
    assert_eq!(fs::read_dir(folder.join("bak"))?.count(),1);
    let (mut draft,stamp,mut fields)=load(link,&book)?;
    let before=fs::read(&book)?;
    link.write(|tx|{
        tx.execute("UPDATE files SET title='직접 변경' WHERE path=?1",[key(&book)?])?;
        Ok(())
    })?;
    fields.insert("title","덮어쓸 수 없음".into());
    assert!(draft.save(link,&book,&stamp,&mut fields,(false,profile),&p).is_err());
    assert_eq!(title(&book)?,"직접 변경");
    assert_eq!(fs::read(&book)?,before);
    let (mut draft,stamp,mut fields)=load(link,&book)?;
    fields.insert("title","저장 실패".into());
    draft.change=Change::Set(image.clone());
    let count=|name:&str|fs::read_dir(link.0.source.join(name)).unwrap().count();
    let previous=(count("thumbnails"),count("text-thumbnails"));
    link.write(|tx|{
        tx.execute_batch("CREATE TRIGGER reject_metadata BEFORE UPDATE ON files
            BEGIN SELECT RAISE(ABORT, 'fail'); END;")?;
        Ok(())
    })?;
    assert!(draft.save(link,&book,&stamp,&mut fields,(false,profile),&p).is_err());
    assert_eq!(fs::read(&book)?,before);
    assert_eq!(Progress::begin(link,&book)?.unwrap().1,after);
    assert_eq!(notes("bookmarks")?[0]["loc"],json!([2,108]));
    assert_eq!(title(&book)?,"직접 변경");
    let (mut text,txt_stamp,mut data)=load(link,&second)?;
    text.change=Change::Set(image);
    assert!(text.save(link,&second,&txt_stamp,&mut data,(true,profile),&p).is_err());
    assert!(text.cover.is_none() && text.dirty(&data));
    assert_eq!((count("thumbnails"),count("text-thumbnails")),previous);
    assert_eq!(db.query_row("PRAGMA quick_check",[],|r|r.get::<_,String>(0))?,"ok");
    Ok(())
}

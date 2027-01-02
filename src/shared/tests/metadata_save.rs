use super::*;
use crate::{import::Identity,publication::{metadata as tags,info::Fields},shared::metadata::Draft,work::Progress as Job};

fn load(db:&Shared,path:&Path)->Result<(Draft,Identity,Fields)> {
    let identity=identity(path)?.unwrap();
    let draft=Draft::load(Some(&db.read()?),path,&identity,tags::read(path)?,Fields::new(),&Job::default())?;
    let data=draft.saved.clone();
    Ok((draft,identity,data))
}

#[test]
fn comic_metadata_save_restores_dates_in_the_file_and_live_queue() -> Result<()> {
    use std::io::Write;
    use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

    let f = sandbox(None)?;
    let folder = f.link.0.source.parent().unwrap().join("작업 목록");
    fs::create_dir(&folder)?;
    f.link.patch(|v| { v["libraries"] = json!([folder]); Ok(()) })?;
    let old = "2019-05-04 01:02:03";
    for (name, added) in [("first.cbz", ""), ("empty.zip", "null"), ("updated.cbz", old), ("duplicate.cbz", old), ("lowercase.zip", old)] {
        let path = folder.join(name);
        let mut zip = ZipWriter::new(fs::File::create(&path)?);
        zip.start_file("01.jpg", SimpleFileOptions::default())?;
        zip.write_all(b"unchanged page")?;
        if !added.is_empty() {
            zip.start_file("ComicInfo.xml", SimpleFileOptions::default())?;
            write!(zip, "<ComicInfo><Year>1987</Year>")?;
            if name == "duplicate.cbz" {
                write!(zip, "<ComicZipAddedDate>null</ComicZipAddedDate>\
                    <ComicZipAddedDate>2023-01-02T12:34:56Z</ComicZipAddedDate>\
                    <ComicZipModifiedDate>2024-07-20 03:02:01</ComicZipModifiedDate>")?;
            }
            let tag = if name == "lowercase.zip" { "comiczipaddeddate" } else { "ComicZipAddedDate" };
            write!(zip, "<{tag}>{added}</{tag}>\
                <ComicZipModifiedDate>{old}</ComicZipModifiedDate><Extra>keep</Extra></ComicInfo>")?;
        }
        zip.finish()?;
        let (mut draft, mut stamp, mut fields) = load(&f.link, &path)?;
        if name == "duplicate.cbz" {
            assert_eq!(fields["added"], old);
            assert_eq!(fields["modified"], "2024-07-20 03:02:01");
        }
        let mut first = None;
        for title in ["첫 저장", "다시 저장"] {
            fields.insert("title", title.to_owned());
            stamp = draft.save(&f.link, &path, &stamp, &mut fields, (false, &folder), &Job::default())?;
            let modified = &fields["modified"];
            chrono::NaiveDateTime::parse_from_str(modified, "%Y-%m-%d %H:%M:%S")?;
            assert_ne!(modified, old);
            let expected = first.get_or_insert_with(|| if added == old { old.to_owned() } else { modified.clone() });
            assert_eq!(&fields["added"], expected);
            assert!(!draft.dirty(&fields));
            let loaded = load(&f.link, &path)?.2;
            assert_eq!(loaded["added"], fields["added"]);
            assert_eq!(loaded["modified"], fields["modified"]);
            let mut zip = ZipArchive::new(fs::File::open(&path)?)?;
            let mut xml = String::new();
            std::io::Read::read_to_string(&mut zip.by_name("ComicInfo.xml")?, &mut xml)?;
            assert_eq!(xml.matches("<ComicZipAddedDate>").count(), 1);
            assert_eq!(xml.matches("<ComicZipModifiedDate>").count(), 1);
            if !added.is_empty() {
                assert!(xml.contains("<Year>1987</Year>") && xml.contains("<Extra>keep</Extra>"));
            }
        }
    }
    Ok(())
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
    verify_artwork(link,&folder,profile,&first,&image)?;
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
    link.write(|tx| {
        assert_eq!(tx.execute("UPDATE reading_states SET last_read_at='2024-01-01T00:00:00.000Z',
            updated_at='2024-02-01T00:00:00.000Z' WHERE file_path=?1",[key(&book)?])?,1);
        Ok(())
    })?;
    let before_read=Progress::begin(link,&book)?.unwrap().1;
    assert_eq!(before_read["lastReadAt"],1704067200000_i64);
    assert_eq!(before_read["updatedAt"],1706745600000_i64);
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
    assert_eq!(after["lastReadAt"],before_read["lastReadAt"]);
    assert!(after["updatedAt"].as_i64().unwrap()>before_read["updatedAt"].as_i64().unwrap());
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

fn verify_artwork(link:&Shared,folder:&Path,profile:&Path,txt:&Path,pic:&crate::publication::artwork::Candidate)->Result<()> {
    use crate::shared::metadata::artwork::{Options,Request};
    use crate::reader::storage::access::{Book, Edit};
    use crate::work::container::{Item,Kind,pack};
    let request=|path:&Path,append:bool|->Result<Request>{
        let stamp=identity(path)?.unwrap();
        let draft=Draft::load(Some(&link.read()?),path,&stamp,Fields::new(),Fields::new(),&Job::default())?;
        Ok(Request{path:path.to_owned(),stamp,image:pic.clone(),draft:Box::new(draft),
            options:Options{backup:true,prepend:append,renumber:true}})
    };
    let save=|path:&Path,append|request(path,append)?.save(link,profile,&Job::default());
    let db=link.read()?;
    let text=||->Result<Value>{
        let raw:String=db.query_row("SELECT metadata_json FROM text_metadata JOIN text_metadata_paths USING(content_hash)
            WHERE path=?1",[key(txt)?],|r|r.get(0))?;
        Ok(serde_json::from_str(&raw)?)
    };
    let before=text()?;
    let stamp=identity(txt)?;
    let out=save(txt,false)?;
    assert!(out.backup.is_none() && out.linked.unwrap().is_file());
    assert_eq!(text()?,before);
    assert_eq!(stamp,identity(txt)?);
    let (mut clear,stamp,mut data)=load(link,txt)?;
    clear.change=crate::publication::artwork::Change::Remove;
    clear.save(link,txt,&stamp,&mut data,(false,profile),&Job::default())?;

    let pdf=folder.join("만화.pdf");
    fs::copy("examples/books/01 Coast.pdf",&pdf)?;
    let stamp=identity(&pdf)?.unwrap();
    link.write(|tx|{
        tx.execute("INSERT INTO files(path,title,writer,size,mtime,ext,has_metadata,rating,rating_override)
            VALUES(?1,'표지 원본','그림',?2,?3,'.pdf',1,8,9)",params![key(&pdf)?,stamp.size,stamp.modified_time()])?;
        Ok(())
    })?;
    let result=save(&pdf,false)?;
    let asset=result.linked.unwrap();
    assert!(asset.starts_with(link.0.source.join("thumbnails")) && result.backup.is_none());
    assert_eq!(fs::read(&asset)?,pic.bytes()?);
    assert_eq!(identity(&pdf)?.unwrap(),stamp);
    let pdf_fields=db.query_row("SELECT title,writer,cast(rating as integer),cast(rating_override as integer),cover_override_path FROM files WHERE path=?1",
        [key(&pdf)?],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i32>(2)?,r.get::<_,i32>(3)?,r.get::<_,String>(4)?)))?;
    assert_eq!(pdf_fields,("표지 원본".into(),"그림".into(),8,9,key(&asset)?));

    let temp=tempfile::tempdir()?;
    let dir=temp.path().canonicalize()?;
    let item=dir.join("image.png");
    fs::write(&item,pic.bytes()?)?;
    let items=(0..3).map(|i|Item{name:format!("p{i}.png"),file:Some(item.clone())}).collect::<Vec<_>>();
    let rar=dir.join("comic.cbr");
    let book=dir.join("comic.cbz");
    pack(Kind::Rar,&rar,&items,&[],false,&Job::default())?;
    pack(Kind::Zip,&book,&items,b"keep",false,&Job::default())?;
    let before=identity(&rar)?;
    let original=fs::read(&book)?;
    let stale = request(&book, true)?;
    fs::write(&book, b"changed outside the app")?;
    let error = stale.save(link, profile, &Job::default()).err().unwrap();
    assert_eq!(error.to_string(), crate::interface::tr("편집 중 원본 파일이 변경되었습니다. 파일을 목록에서 제거한 뒤 다시 추가해 주세요."));
    assert_eq!(fs::read(&book)?, b"changed outside the app");
    fs::write(&book, &original)?;

    let reader = crate::profile::open_private(&profile.join(".annotations-lock"))?;
    reader.try_lock_shared()?;
    let open = Book::reading(&book)?;
    let alias = temp.path().join("..").join(temp.path().file_name().unwrap()).join("comic.cbz");
    let second = Book::reading(&alias)?;
    let blocked = save(&book, true).err().unwrap();
    assert_eq!(blocked.to_string(), crate::interface::tr("읽던 위치와 책갈피를 보존하려면 이 책의 뷰어를 닫은 뒤 저장해 주세요."));
    assert!(!dir.join("bak").exists());
    assert!(link.write_linked(Some(profile), |_, _| Ok(())).is_err());
    let converted=save(&rar,true)?;
    assert_ne!(converted.path,book);
    assert!(converted.backup.is_none() && converted.path.exists());
    assert_eq!(Kind::detect(&converted.path)?,Kind::Zip);
    assert_eq!(identity(&rar)?,before);
    assert_eq!(fs::read(&book)?,original);
    drop(open);
    assert!(Edit::cover(profile, &book).is_err());
    drop(second);
    let other = Book::reading(&rar)?;
    let edit = Edit::cover(profile, &book)?;
    assert!(Book::reading(&book).is_err());
    assert!(Book::reading(&alias).is_err());
    assert!(Edit::cover(profile, &book).is_err());
    drop(edit);
    let state=json!({"pageIndex":1,"pageCount":3,"nativeScrollFraction":0.37});
    Progress::begin(link,&book)?.unwrap().0.save("comic",&state,0.)?;
    link.write(|tx|{
        tx.execute_batch("CREATE TRIGGER reject_progress BEFORE UPDATE ON reading_states
           BEGIN SELECT RAISE(ABORT, 'fail'); END;")?;
        Ok(())
    })?;
    assert!(save(&book,true).is_err());
    assert_eq!(fs::read(&book)?,original);
    assert_eq!(Progress::begin(link,&book)?.unwrap().1["pageIndex"],1);
    link.write(|tx|{tx.execute_batch("DROP TRIGGER reject_progress")?;Ok(())})?;
    let saved=save(&book,true)?;
    assert_eq!(fs::read(saved.backup.unwrap())?,original);
    let position=Progress::begin(link,&book)?.unwrap().1;
    assert_eq!(position["pageIndex"],2);
    assert_eq!(position["pageCount"],4);
    assert_eq!(position["locator"]["comicScrollPosition"],json!({"pageIndex":2,"offsetRatio":0.37}));
    drop((other, reader));
    let maintenance = Edit::all(profile)?;
    assert!(save(&book, false).is_err());
    drop(maintenance);
    Ok(())
}

mod cbz_tags;

#[test]
fn cleaner_coordinates_content_hashes_bom_and_backups_with_the_shared_file_row()->Result<()> {
    use crate::cleaner::Source;
    let Fixture{_folder,link,book}=sandbox(None)?;
    let dir=book.parent().unwrap();
    fs::create_dir_all(dir)?;
    let first=dir.join("본문.TXT");
    let other=dir.join("사본.txt");
    let backup=dir.join("본문.bak.txt");
    fs::write(&backup,b"older")?;
    let initial=encoding_rs::EUC_KR.encode("  첫  문장.\r\n").0;
    fs::write(&first,&initial)?;
    fs::write(&other,&initial)?;
    let (source,input)=Source::open(&first)?;
    assert_eq!(input,"  첫  문장.\n");
    link.write(|tx|{
        tx.execute_batch("CREATE TABLE text_metadata(content_hash TEXT PRIMARY KEY,metadata_json TEXT NOT NULL,
            record_json TEXT NOT NULL,cover_path TEXT NOT NULL DEFAULT '',updated_at TEXT NOT NULL);
            CREATE TABLE text_metadata_paths(path TEXT PRIMARY KEY,content_hash TEXT NOT NULL REFERENCES text_metadata(content_hash));")?;
        tx.execute("INSERT INTO text_metadata VALUES(?1,?2,?2,'old-cover','')",params![source.hash,json!({"title":"기록"}).to_string()])?;
        for f in [&first,&other] {
            tx.execute("INSERT INTO files(path,ext,title) VALUES(?1,'.txt','기록')",[key(f)?])?;
            tx.execute("INSERT INTO text_metadata_paths VALUES(?1,?2)",params![key(f)?,source.hash])?;
        }
        Ok(())
    })?;
    let text=ropey::Rope::from_str("첫 문장.\n직접 입력.");
    let cancelled=Job::default();
    cancelled.cancel();
    assert!(source.save(&text,true,&link,&cancelled).is_err());
    assert_eq!(fs::read(&backup)?,b"older");
    let saved=source.save(&text,true,&link,&Job::default())?;
    assert_eq!(saved.backup.as_ref(),Some(&backup));
    assert_eq!(fs::read(saved.rotated.as_ref().unwrap())?,b"older");
    assert_eq!(fs::read(&backup)?,initial.as_ref());
    let edited="\u{feff}첫 문장.\n직접 입력.";
    assert_eq!(fs::read_to_string(&first)?,edited);
    assert!(source.save(&text,true,&link,&Job::default()).is_err());
    let db=link.read()?;
    let reference=|f:&Path|->Result<String>{
        Ok(db.query_row("SELECT content_hash FROM text_metadata_paths WHERE path=?1",[key(f)?],|r|r.get(0))?)
    };
    assert_eq!(reference(&other)?,source.hash);
    assert_eq!(reference(&first)?,saved.source.hash);
    assert_ne!(saved.source.hash,source.hash);
    assert_eq!(db.query_row("SELECT size FROM files WHERE path=?1",[key(&first)?],|r|r.get::<_,u64>(0))?,edited.len() as u64);
    assert_eq!(db.query_row("SELECT count(*) FROM text_metadata WHERE cover_path='old-cover'",[],|r|r.get::<_,u64>(0))?,2);
    let next=saved.source.save(&ropey::Rope::from_str("다음"),false,&link,&Job::default())?;
    assert!(next.backup.is_none() && next.rotated.is_none());
    link.write(|tx|Ok(tx.execute_batch("CREATE TRIGGER refuse BEFORE UPDATE OF size ON files
        BEGIN SELECT RAISE(ABORT,'reject'); END;")?))?;
    assert!(next.source.save(&text,true,&link,&Job::default()).is_err());
    assert_eq!(fs::read_to_string(&first)?,"\u{feff}다음");
    assert_eq!(fs::read(&backup)?,initial.as_ref());
    assert_eq!(reference(&first)?,next.source.hash);
    assert_eq!(fs::read_dir(dir)?.count(),4);
    fs::write(&first,b"changed outside")?;
    assert!(next.source.save(&text,false,&link,&Job::default()).is_err());
    assert_eq!(fs::read(&first)?,b"changed outside");
    Ok(())
}

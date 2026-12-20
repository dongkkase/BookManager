use super::*;
use crate::sharing::{Protocol,Server};
use std::{io::{Read,Write},net::{Ipv4Addr,TcpListener,TcpStream}};

#[test]
fn sharing_config_merges_only_edited_fields()->Result<()> {
    let f=sandbox(None)?;
    let link=&f.link;
    let old=link.sharing_options()?;
    let mut next=old.clone();
    next.ports[0]=8088;
    next.tls=true;
    link.patch(|raw|{raw["language"]=json!("ja");Ok(())})?;
    let saved=link.save_sharing(&old,&next)?;
    assert!(saved.tls);
    assert_eq!(saved.ports[0],8088);
    let source=link.settings()?.value;
    assert_eq!(source["language"],"ja");
    assert_eq!(source["api_keys"]["service"],"kept");
    assert!(source.get("webdav_password").is_none());
    next.ports[0]=8089;
    assert!(link.save_sharing(&old,&next).is_err());
    Ok(())
}

fn request(port:u16,method:&str,path:&str,extra:&str)->Result<Vec<u8>> {
    let mut io=TcpStream::connect((Ipv4Addr::LOCALHOST,port))?;
    io.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(io,"{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{extra}\r\n")?;
    let mut response=Vec::new();
    io.read_to_end(&mut response)?;
    Ok(response)
}

#[test]
#[ignore="binds an isolated loopback port"]
fn dav_lifecycle_auth_browsing_partial_reads_and_root_revocation()->Result<()> {
    use base64::{Engine as _,engine::general_purpose::STANDARD};
    let f=sandbox(None)?;
    let link=f.link;
    let dir=f.book.parent().unwrap();
    fs::create_dir(dir)?;
    fs::write(dir.join("test & 2.txt"),"0123456789")?;
    let old=link.sharing_options()?;
    let mut next=old.clone();
    let busy=TcpListener::bind((Ipv4Addr::LOCALHOST,0))?;
    let port=busy.local_addr()?.port();
    next.ports[2]=port;
    next.username="reader".into();
    next.password=uuid::Uuid::new_v4().to_string();
    let config=link.save_sharing(&old,&next)?;
    link.patch(|raw|{
        raw["library_entries"]=json!([{"path":dir,"alias":"books"}]);
        Ok(())
    })?;
    let (logs,rx)=crossbeam_channel::bounded(32);
    let start=||Server::start(link.clone(),Protocol::Dav,&config,logs.clone());
    assert!(start().is_err());
    drop(busy);
    let server=start()?;
    assert!(server.running());
    assert_eq!(server.url,format!("http://127.0.0.1:{port}/"));
    let auth=format!("Authorization: Basic {}\r\n",STANDARD.encode(format!("reader:{}",next.password)));
    let check=|method:&str,path:&str,extra:&str,code:u16|->Result<String>{
        let data=String::from_utf8(request(port,method,path,extra)?)?;
        ensure!(data.starts_with(&format!("HTTP/1.1 {code} ")),"unexpected status for {method}");
        ensure!(!data.contains(next.password.as_str()) && !data.contains(dir.to_string_lossy().as_ref()));
        Ok(data)
    };
    check("OPTIONS","/","",204)?;
    let prompt=check("PROPFIND","/","",401)?;
    ensure!(prompt.contains("Digest realm") && prompt.contains("Basic realm"));
    check("GET","/","Authorization: Basic Zm9vOmJhcg==\r\n",401)?;
    let body=check("PROPFIND","/books/",&format!("{auth}Depth: 1\r\n"),207)?;
    ensure!(body.contains("test &amp; 2.txt") && body.contains("test%20%26%202.txt"));
    let path="/books/test%20%26%202.txt";
    check("HEAD",path,&auth,200)?;
    check("GET",path,"",401)?;
    ensure!(check("GET",path,&format!("{auth}Range: bytes=2-4\r\n"),206)?.ends_with("234"));
    check("GET",path,&format!("{auth}Range: bytes=100-\r\n"),416)?;
    check("PUT",path,&auth,405)?;
    check("LOCK",path,&auth,200)?;
    check("UNLOCK",path,&auth,204)?;
    check("GET","/books/%2e%2e/file",&auth,404)?;
    check("GET","/books/test%2fpart",&auth,404)?;
    link.patch(|raw|{raw["libraries"]=json!([]);raw["library_entries"]=json!([]);Ok(())})?;
    check("GET",path,&auth,503)?;
    server.stop()?;
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST,port)).is_err());
    let items=rx.try_iter().collect::<Vec<_>>();
    assert!(items.iter().any(|e|e.kind==Protocol::Dav && e.method=="GET" && e.status==206));
    assert_eq!(fs::read(dir.join("test & 2.txt"))?,b"0123456789");
    Ok(())
}

fn encode_path(path:&Path)->String {
    percent_encoding::utf8_percent_encode(&path.to_string_lossy(),percent_encoding::NON_ALPHANUMERIC).to_string()
}

fn add_sample_catalog(f:&Fixture)->Result<PathBuf> {
    let dir=f.book.parent().unwrap();
    let series=dir.join("Series_100% & 1");
    fs::create_dir_all(&series)?;
    fs::write(&f.book,b"demo-book")?;
    fs::write(dir.join("Unindexed.m4b"),b"new")?;
    let cbz=series.join("Serial.cbz");
    let mut zip=zip::ZipWriter::new(fs::File::create(&cbz)?);
    for (name,page) in [("10.png","page-two"),("2.jpg","page-one"),("__MACOSX/1.jpg","hidden")] {
        zip.start_file(name,zip::write::SimpleFileOptions::default())?;
        zip.write_all(page.as_bytes())?;
    }
    zip.finish()?;
    let outside=f.link.0.source.join("private.txt");
    fs::write(&outside,"excluded")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside,series.join("link.txt"))?;
    let thumb=f.link.0.source.join("thumbnails/cover.jpg");
    fs::create_dir(thumb.parent().unwrap())?;
    fs::write(&thumb,b"thumbnail")?;
    f.link.write(|db|{
        db.execute_batch("ALTER TABLE library_folders ADD COLUMN library_path;
            ALTER TABLE files ADD COLUMN summary;
            ALTER TABLE files ADD COLUMN tags;
            ALTER TABLE files ADD COLUMN inker;
            ALTER TABLE files ADD COLUMN colorist;
            ALTER TABLE files ADD COLUMN penciller;
            ALTER TABLE files ADD COLUMN characters;
            ALTER TABLE files ADD COLUMN publish_date;
            INSERT INTO reading_lists VALUES ('c-id','Weekend','weekend','collection','2025-10-01T12:00:00.000Z');")?;
        db.execute("INSERT INTO library_folders VALUES (?1,?1), (?2,?1)",params![key(dir)?,key(&series)?])?;
        db.execute("UPDATE files SET genre='장편',writer='Writer',tags='가',title='A < B & C',thumb_path=?1",[key(&thumb)?])?;
        db.execute("INSERT INTO files(path,title,genre,tags,writer,penciller,publisher,characters,publish_date,summary,page_count)
            VALUES (?1,'Serial','단편','가, 가','Writer','Writer','Books','A | B','2016-01','Volume 1',2)",[key(&cbz)?])?;
        db.execute("INSERT INTO files(path,title,genre) VALUES (?1,'Excluded','비공개')",[key(&outside)?])?;
        db.execute("INSERT INTO reading_states(item_id,file_path,last_read_at,deleted_at) VALUES ('test',?1,'2026-04-15T11:00:00.000Z','')",[key(&cbz)?])?;
        db.execute("INSERT INTO reading_file_activity(path,added_at,updated_at) VALUES (?1,?2,?2)",params![key(&cbz)?,chrono::Utc::now().to_rfc3339()])?;
        for id in ["want-to-read","c-id"] {
            for path in [&f.book,&series,&outside] {
                db.execute("INSERT INTO reading_list_members VALUES (?1,?2,'',?3)",params![id,key(path)?,path.is_dir()])?;
            }
        }
        Ok(())
    })?;
    f.link.patch(|raw|{raw["library_entries"]=json!([{"path":dir,"alias":"Books","group":"Group"}]);Ok(())})?;
    Ok(cbz)
}

#[test]
#[ignore="binds an isolated loopback port"]
fn opds_shares_scoped_feeds_filters_covers_and_archive_pages()->Result<()> {
    let f=sandbox(None)?;
    let cbz=add_sample_catalog(&f)?;
    let link=&f.link;
    let old=link.sharing_options()?;
    let mut next=old.clone();
    let port=TcpListener::bind((Ipv4Addr::LOCALHOST,0))?.local_addr()?.port();
    next.ports[0]=port;
    let config=link.save_sharing(&old,&next)?;
    let (logs,_rx)=crossbeam_channel::bounded(64);
    let server=Server::start(link.clone(),Protocol::Opds,&config,logs)?;
    let send=|method:&str,route:&str,extra:&str,status:u16|->Result<String>{
        let raw=String::from_utf8(request(port,method,route,extra)?)?;
        let (headers,body)=raw.split_once("\r\n\r\n").context("missing response body")?;
        ensure!(headers.starts_with(&format!("HTTP/1.1 {status} ")),"unexpected status {headers:?}");
        ensure!(!body.contains("Excluded") && !body.contains("비공개") && !body.contains("link.txt"));
        Ok(body.into())
    };
    let get=|route:&str|send("GET",route,"",200);
    let root=encode_path(f.book.parent().unwrap());
    let sub=encode_path(cbz.parent().unwrap());
    let book=encode_path(&f.book);
    let file=encode_path(&cbz);
    send("GET","/","",302)?;
    let feed=get("/opds")?;
    roxmltree::Document::parse(&feed)?;
    assert!(feed.contains("Books") && feed.contains("pse:lastReadDate=\"2026-04-15T11:00:00.000Z\""));
    assert!(feed.contains("urn:readive:tag-filter") && feed.contains("list=want-to-read"));
    let xml=get(&format!("/opds?dir={root}"))?;
    roxmltree::Document::parse(&xml)?;
    assert!(xml.contains("Series_100% &amp; 1") && xml.contains("A &lt; B &amp; C") && xml.contains("Unindexed.m4b"));
    assert!(!xml.contains("Serial.cbz"));
    let series=get(&format!("/opds?dir={sub}"))?;
    assert!(series.contains("Volume 1") && series.contains("p5:count=\"2\"") && series.contains("page_num={pageNumber}"));
    for list in ["recent-reading","recent-added","recent-updated","want-to-read","collections","collections&collection=c-id"] {
        let xml=get(&format!("/opds?list={list}"))?;
        roxmltree::Document::parse(&xml)?;
        assert!(xml.contains("2026-04-15T11:00:00.000Z"),"missing reading date on {list}");
        assert!(!xml.contains("urn:readive:tag-filter"));
    }
    send("GET","/opds?list=want-to-read&dir=invalid","",404)?;
    send("GET","/opds?list=collections&collection=missing","",404)?;
    send("GET","/opds","Origin: http://invalid\r\n",403)?;
    let outside=encode_path(&link.0.source.join("private.txt"));
    send("GET",&format!("/download?file={outside}"),"",404)?;
    assert_eq!(get(&format!("/download?file={book}"))?,"demo-book");
    assert_eq!(get(&format!("/thumbnail?file={book}"))?,"thumbnail");
    assert_eq!(get(&format!("/thumbnail?file={file}"))?,"page-one");
    assert_eq!(get(&format!("/page?file={file}&page_num=1"))?,"page-two");
    assert_eq!(get(&format!("/page?file={file}&page=2.jpg"))?,"page-one");
    assert!(get(&format!("/stream?file={file}"))?.contains("Page 2"));
    send("GET",&format!("/page?file={file}&page_num=4"),"",404)?;
    let search=|path:&str,query:Value,status:u16|->Result<Value>{
        let raw=query.to_string();
        let extra=format!("Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{raw}",raw.len());
        Ok(serde_json::from_str(&send("POST",path,&extra,status)?)?)
    };
    let result=search("/opds/tags",json!({}),200)?;
    assert_eq!(result["authors"][0]["count"],2);
    assert_eq!(result["tags"][0]["count"],2);
    assert_eq!(result["years"][0]["id"],"2016");
    let filter=json!({"genres":["단편"],"tags":["가"],"authors":["WRITER"],"characters":["A"],"publishers":["books"],"years":["2016"],"match":"all"});
    let scoped=search(&format!("/opds/tags?dir={sub}"),json!({"filter":filter}),200)?;
    assert_eq!(scoped["authors"][0]["count"],1);
    assert!(scoped["feed"].as_str().unwrap().contains("Serial"));
    search("/opds/tags?list=collections",json!({}),400)?;
    search("/opds/tags",json!({"filter":{"genres":[],"tags":[],"match":"any"}}),400)?;
    server.stop()?;
    Ok(())
}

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

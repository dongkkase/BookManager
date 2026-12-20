//! One bounded HTTPS POST per event. No redirects, cookies, request logging,
//! retries or connection pools. Dropping the future closes the socket.
use super::event::{Event,Record};
#[cfg(test)]
use super::event::Channel;
use std::sync::{Arc,LazyLock};
use tokio::{io::{AsyncReadExt,AsyncWriteExt},net::TcpStream};
use tokio_rustls::{TlsConnector,rustls::{self,ClientConfig,RootCertStore,pki_types::ServerName}};
use url::Url;
use uuid::Uuid;

struct Destination {
    host:String,
    authority:String,
    port:u16,
    path:String,
    public:String,
}

impl Destination {
    fn make(url:&Url,path:String,public:String)->Option<Self>{
        if url.scheme()!="https" || url.query().is_some() || url.fragment().is_some()
            || url.password().is_some() || !path.starts_with('/') || path.starts_with("//")
            || !path.bytes().all(|b|b.is_ascii_alphanumeric() || b"/_-.".contains(&b)){return None;}
        let host=url.host_str()?.to_owned();
        let port=url.port_or_known_default()?;
        let authority=if port==443{host.clone()}else{format!("{host}:{port}")};
        Some(Self{host,authority,port,path,public})
    }

    fn reports(value:&str)->Option<Self>{
        let url=Url::parse(value.trim()).ok()?;
        let key=url.username();
        let (base,project)=url.path().rsplit_once('/')?;
        if project.is_empty() || !project.bytes().all(|b|b.is_ascii_digit()) ||
            !(1..=128).contains(&key.len()) || !key.bytes().all(|b|b.is_ascii_alphanumeric()){return None;}
        Self::make(&url,format!("{base}/api/{project}/envelope/"),url.to_string())
    }

    fn stats(token:&str,host:&str)->Option<Self>{
        if !(8..=256).contains(&token.len()) || token.starts_with("phx_") ||
            !token.bytes().all(|b|b.is_ascii_alphanumeric() || b"_-".contains(&b)){return None;}
        let url=Url::parse(if host.is_empty(){"https://us.i.posthog.com"}else{host}).ok()?;
        if !url.username().is_empty() || url.path()!="/" {return None;}
        Self::make(&url,"/capture/".into(),token.into())
    }

    async fn post(&self,kind:&str,body:&[u8])->Option<()>{
        static TLS:LazyLock<Option<TlsConnector>>=LazyLock::new(||{
            let provider=Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let roots=RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let config=ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().ok()?
                .with_root_certificates(roots).with_no_client_auth();
            Some(TlsConnector::from(Arc::new(config)))
        });
        self.connect(TLS.as_ref()?,kind,body).await
    }

    async fn connect(&self,connector:&TlsConnector,kind:&str,body:&[u8])->Option<()>{
        let server=ServerName::try_from(self.host.clone()).ok()?;
        let socket=TcpStream::connect((self.host.as_str(),self.port)).await.ok()?;
        let mut stream=connector.connect(server,socket).await.ok()?;
        let head=format!("POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.path,self.authority,kind,body.len());
        stream.write_all(head.as_bytes()).await.ok()?;
        stream.write_all(body).await.ok()?;
        stream.flush().await.ok()?;
        let mut status=[0;12];
        stream.read_exact(&mut status).await.ok()?;
        (status.starts_with(b"HTTP/1.") && status[9]==b'2').then_some(())
    }
}

pub(super) struct Routes {
    reports:Option<Destination>,
    stats:Option<Destination>,
    production:bool,
    #[cfg(test)]
    pub capture:Option<tokio::sync::mpsc::UnboundedSender<Observation>>,
}

#[cfg(test)]
pub(super) struct Observation {
    pub channel:Channel,
    pub body:Vec<u8>,
    pub ack:tokio::sync::oneshot::Sender<()>,
}

impl Routes {
    fn from(public:&str,project:&str,host:&str,production:bool)->Self{
        Self{reports:Destination::reports(public),stats:Destination::stats(project,host),production,
            #[cfg(test)] capture:None}
    }

    pub(super) fn configured()->Option<Self>{
        if cfg!(any(test,feature="visual-checks")){return None;}
        let exe=std::env::current_exe().ok()?;
        let production=if cfg!(target_os="macos"){
            exe.parent()?.parent()?.join("Resources/bookmanager-build").is_file()
        }else{
            exe.file_name()?.to_str()?.eq_ignore_ascii_case("BookManager.exe")
        };
        if !production && std::env::var("BOOKMANAGER_TELEMETRY_DEV").as_deref()!=Ok("1"){return None;}
        let value=|key:&str,compiled:Option<&str>|std::env::var(key).ok().filter(|s|!s.trim().is_empty())
            .unwrap_or_else(||compiled.unwrap_or_default().to_owned());
        let routes=Self::from(
            &value("BOOKMANAGER_SENTRY_DSN",option_env!("BOOKMANAGER_SENTRY_DSN")),
            &value("BOOKMANAGER_POSTHOG_TOKEN",option_env!("BOOKMANAGER_POSTHOG_TOKEN")),
            &value("BOOKMANAGER_POSTHOG_HOST",option_env!("BOOKMANAGER_POSTHOG_HOST")),production);
        (routes.reports.is_some() || routes.stats.is_some()).then_some(routes)
    }

    pub(super) fn reports_enabled(&self)->bool{self.reports.is_some()}

    pub(super) fn connected(&self)->[bool;2]{[self.reports.is_some(),self.stats.is_some()]}

    pub(super) async fn send(&self,record:Record,id:Option<Uuid>)->Option<()>{
        let (target,kind,body)=match record.event{
            Event::Error(error)=>{
                let target=self.reports.as_ref()?;
                (target,"application/x-sentry-envelope",error.body(&record,&target.public,self.production))
            }
            Event::Usage(event)=>{
                let target=self.stats.as_ref()?;
                (target,"application/json",event.body(&record,id?,&target.public))
            }
        };
        #[cfg(test)]
        if let Some(capture)=&self.capture{
            let (ack,wait)=tokio::sync::oneshot::channel();
            capture.send(Observation{channel:record.event.channel(),body,ack}).ok()?;
            return wait.await.ok();
        }
        target.post(kind,&body).await
    }

    #[cfg(test)]
    pub(super) fn test()->(Self,tokio::sync::mpsc::UnboundedReceiver<Observation>){
        let (tx,rx)=tokio::sync::mpsc::unbounded_channel();
        let mut routes=Self::from("https://public@example.invalid/team/42","phc_test_only","https://example.invalid",false);
        routes.capture=Some(tx);
        (routes,rx)
    }
}

#[cfg(test)]
#[test]
fn service_settings_do_not_redirect_invalid_regions_or_accept_private_credentials(){
    for invalid in ["http://invalid.test","ftp://invalid.test","!","https://a:b@invalid.test",
        "https://example.invalid/prefix","https://example.invalid/?key","https://example.invalid/#x"]{
        assert!(Destination::stats("phc_test_only",invalid).is_none());
    }
    assert!(Destination::stats("phx_personal","").is_none());
    for invalid in ["http://abc@test.invalid/23","https://test.invalid/11","https://abc:secret@test.invalid/11",
        "https://abc@test.invalid/not-a-project","https://abc@test.invalid/2?x=1","https://abc@test.invalid/2#x"]{
        assert!(Destination::reports(invalid).is_none());
    }
    assert_eq!(Destination::reports("https://abc@test.invalid:8181/base/22").unwrap().path,"/base/api/22/envelope/");
    assert_eq!(Destination::stats("phc_sample","").unwrap().host,"us.i.posthog.com");
    assert!(Routes::configured().is_none());
}

#[cfg(test)]
#[tokio::test]
#[ignore="uses an isolated loopback TLS listener"]
async fn transport_sends_one_https_post_with_no_cookies_and_never_follows_a_redirect()->anyhow::Result<()>{
    use tokio::{io::{AsyncBufReadExt,BufReader},net::TcpListener,time::{timeout,Duration}};
    use tokio_rustls::{TlsAcceptor,rustls::pki_types::PrivatePkcs8KeyDer};
    let generated=rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()])?;
    let cert=generated.cert.der().clone();
    let key=PrivatePkcs8KeyDer::from(generated.signing_key.serialize_der());
    let provider=Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server=rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?.with_no_client_auth().with_single_cert(vec![cert.clone()],key.into())?;
    let mut roots=RootCertStore::empty();
    roots.add(cert)?;
    let client=ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?.with_root_certificates(roots).with_no_client_auth();
    let tls=TlsConnector::from(Arc::new(client));
    let acceptor=TlsAcceptor::from(Arc::new(server));
    let listener=TcpListener::bind("127.0.0.1:0").await?;
    let origin=listener.local_addr()?;
    let target=Destination::stats("phc_mock_only",&format!("https://{origin}")).unwrap();
    for code in [204,302]{
        let serve=async{
            let (incoming,_)=listener.accept().await?;
            let mut stream=BufReader::new(acceptor.accept(incoming).await?);
            let mut head=String::new();
            while !head.ends_with("\r\n\r\n"){
                assert!(stream.read_line(&mut head).await?>0 && head.len()<1024);
            }
            assert_eq!(head,format!("POST /capture/ HTTP/1.1\r\nHost: {origin}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n"));
            let mut body=[0;2];
            stream.read_exact(&mut body).await?;
            assert_eq!(&body,b"{}");
            let answer=format!("HTTP/1.1 {code} Test\r\nLocation: https://{origin}/next-test\r\nContent-Length: 0\r\n\r\n");
            stream.write_all(answer.as_bytes()).await?;
            stream.flush().await?;
            Ok::<(),anyhow::Error>(())
        };
        let send=target.connect(&tls,"application/json",b"{}");
        let (seen,delivered)=timeout(Duration::from_secs(4),async{tokio::join!(serve,send)}).await?;
        seen?;
        assert_eq!(delivered.is_some(),code==204);
    }
    assert!(timeout(Duration::from_millis(90),listener.accept()).await.is_err());
    Ok(())
}

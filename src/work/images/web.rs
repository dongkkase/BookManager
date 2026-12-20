//! Explicit cover requests have their own client. Check the addresses used
//! for the actual TCP connection, including each redirect. Never forward app
//! credentials, cookies or the referring book's path.
use super::*;
use std::net::IpAddr;
use std::sync::OnceLock;
use ureq::{http::Uri,config::Config,unversioned::{
    resolver::{DefaultResolver,ResolvedSocketAddrs,Resolver},
    transport::{DefaultConnector,NextTimeout},
}};
use url::{Host,Url};

#[derive(Debug,Default)]
struct Public(DefaultResolver);

fn public(ip:IpAddr)->bool {
    match ip {
        IpAddr::V4(v)=>!matches!(v.octets(),
            [0|10|127|224..=255,_,_,_] | [100,64..=127,_,_] | [169,254,_,_]
            | [172,16..=31,_,_] | [192,0,0|2,_] | [192,88,99,_] | [192,168,_,_]
            | [198,18|19,_,_] | [198,51,100,_] | [203,0,113,_]),
        IpAddr::V6(v)=>{
            let [a,b,..]=v.segments();
            a>>13==1 && !matches!(a,0x2002) && !(a==0x2001 && (b<0x200 || b==0x0db8))
                && !(a==0x3fff && b<0x1000)
        }
    }
}

impl Resolver for Public {
    fn resolve(&self,uri:&Uri,config:&Config,timeout:NextTimeout)->std::result::Result<ResolvedSocketAddrs,ureq::Error> {
        let addrs=self.0.resolve(uri,config,timeout)?;
        if addrs.is_empty() || addrs.iter().any(|addr|!public(addr.ip())) {return Err(ureq::Error::HostNotFound);}
        Ok(addrs)
    }
}

fn client()->&'static ureq::Agent {
    static CLIENT:OnceLock<ureq::Agent>=OnceLock::new();
    CLIENT.get_or_init(||{
        let config=ureq::Agent::config_builder().proxy(None).max_redirects(0).timeout_global(Some(Duration::from_secs(12)))
            .user_agent("BookManager/0.4 (https://github.com/dongkkase/BookManager)").build();
        ureq::Agent::with_parts(config,DefaultConnector::default(),Public::default())
    })
}

pub fn parse(raw:&str)->Option<Url> {
    let raw=raw.trim();
    if raw.len()>8192 || raw.chars().any(|c|c.is_control() || c.is_whitespace() || c=='\\') {return None;}
    let mut url=Url::parse(raw).ok()?;
    if !matches!(url.scheme(),"http"|"https") || url.port().is_some() || !url.username().is_empty() || url.password().is_some() {return None;}
    let allowed=match url.host()? {
        Host::Ipv4(ip)=>public(ip.into()),
        Host::Ipv6(ip)=>public(ip.into()),
        Host::Domain(s)=>{
            let host=s.trim_end_matches('.');
            host.contains('.') && !host.split('.').any(str::is_empty)
                && !matches!(host.rsplit('.').next()?, "localhost"|"local"|"internal"|"home"|"lan"|"onion")
        }
    };
    url.set_fragment(None);
    allowed.then_some(url)
}

pub fn bytes(value:&str)->Result<Vec<u8>> {
    let mut url=parse(value).context("공개 웹 이미지 주소를 사용하세요.")?;
    let started=Instant::now();
    for _ in 0..=5 {
        ensure!(started.elapsed()<=Duration::from_secs(20),"이미지 응답이 늦어 요청을 중단했습니다.");
        let mut result=client().get(url.as_str()).header("Accept","image/*").call()
            .map_err(|_|anyhow::anyhow!("공개 이미지에 연결할 수 없습니다."))?;
        if result.status().is_redirection() {
            let redirect=result.headers().get("Location").and_then(|v|v.to_str().ok())
                .and_then(|value|url.join(value).ok()).and_then(|next|parse(next.as_str()))
                .filter(|v|url.scheme()!="https" || v.scheme()=="https").context("그림 이동 주소를 확인하세요.")?;
            url=redirect;
            continue;
        }
        ensure!(result.status().is_success(),"이미지 서버 응답을 확인하세요.");
        let data=result.body_mut().with_config().limit(16<<20).read_to_vec()
            .map_err(|_|anyhow::anyhow!("웹 이미지 크기를 확인하세요. 최대 16 MiB까지 가져옵니다."))?;
        ensure!(!artwork::extension(image::guess_format(&data).context("웹 페이지 대신 그림 주소를 복사하세요.")?).is_empty(),
            "지원하지 않는 웹 이미지입니다.");
        return Ok(data);
    }
    anyhow::bail!("이미지 주소 이동 횟수가 너무 많습니다.")
}

pub fn clipboard(text:&str)->Option<Input> {
    let text=text.trim();
    if let Some(url)=parse(text) {return Some(Input::Address(url.to_string()));}
    if text.get(..5).is_some_and(|s|s.eq_ignore_ascii_case("data:")) {
        use base64::{Engine as _,engine::general_purpose::STANDARD};
        let (format,data)=text[5..].split_once(',')?;
        if format.len()>32 || data.len()>(16_usize<<20).div_ceil(3)*4 {return None;}
        let expected=match format.to_ascii_lowercase().as_str() {
            "image/png;base64"=>image::ImageFormat::Png,
            "image/jpeg;base64"=>image::ImageFormat::Jpeg,
            "image/gif;base64"=>image::ImageFormat::Gif,
            "image/webp;base64"=>image::ImageFormat::WebP,
            "image/bmp;base64"=>image::ImageFormat::Bmp,
            _=>return None,
        };
        let bytes=STANDARD.decode(data).ok()?;
        if bytes.len()>16<<20 || image::guess_format(&bytes).ok()!=Some(expected) {return None;}
        return Some(Input::Bytes(bytes));
    }
    if text.len()>128<<10 {return None;}
    if !text.contains('<') {
        let mut list=text.lines().map(str::trim).filter(|s|!s.is_empty() && !s.starts_with('#'));
        let url=parse(list.next()?)?;
        return list.next().is_none().then(||Input::Address(url.to_string()));
    }
    let html=scraper::Html::parse_fragment(text);
    let selector=scraper::Selector::parse("img[src]").ok()?;
    let mut urls=html.select(&selector);
    let value=urls.next()?.attr("src")?;
    if urls.next().is_some() {return None;}
    if value.get(..5).is_some_and(|s|s.eq_ignore_ascii_case("data:")) {return clipboard(value);}
    Some(Input::Address(parse(value)?.to_string()))
}

pub fn origin(value:&str)->Option<String> {
    let mut url=parse(value)?;
    url.set_query(None);
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn clipboard_requires_a_single_public_address_and_rejects_lan_and_local_resources() {
        assert!(clipboard("<b><img src='https://example.org/a.png'></b>").is_some());
        assert!(clipboard("# uri-list\r\nhttps://example.org/photo.jpg\r\n").is_some());
        assert!(clipboard("https://example.org/a\nhttps://example.org/b").is_none());
        assert!(clipboard("data:image/svg+xml;base64,PHN2Zz4=").is_none());
        assert!(clipboard("data:image/png;base64,YQ==").is_none());
        assert!(clipboard("<img src='file:///private/no.jpg'>").is_none());
        assert!(clipboard("<img src='https://localhost/a.png'><img src='https://example.org/b.jpg'>").is_none());
        assert_eq!(origin("https://example.org/img?id=1&token=secret#fragment").as_deref(),Some("https://example.org/img"));
        assert!(clipboard("<img src='https://example.org/a.png'><img src='https://example.org/b.png'>").is_none());
        for host in ["0x7f000001","127.1","127.0.0.1","[::ffff:8.8.8.8]","[::1]","10.0.0.7","169.254.169.254",
            "192.168.1.1","[2001:db8::1]","198.51.100.11","[2002::1]","100.100.10.7","localhost.","app.local","a.home",
            "example.com:1234","user@example.com","hello.internal","192.0.2.255"] {
            assert!(parse(&format!("https://{host}/image")).is_none(),"{host}");
        }
        assert!(parse("https://[2606:4700:4700::1111]/img").is_some());
        assert!(parse("https://example.org/art.png").is_some());
        assert!(parse("file:///a.png").is_none());
    }
}

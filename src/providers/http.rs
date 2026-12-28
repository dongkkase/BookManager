use super::*;
use std::{collections::HashMap,sync::{Mutex,LazyLock},time::{Duration,Instant}};
use url::Url;
use crate::net;

const LIMIT:u64=12<<20;

#[derive(Debug)]
pub(super) struct Missing;
impl std::fmt::Display for Missing {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {f.write_str("요청한 항목을 찾지 못했습니다.")}
}
impl std::error::Error for Missing {}

#[derive(Debug)]
pub(super) struct Unavailable(String);
impl std::fmt::Display for Unavailable {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {f.write_str(&self.0)}
}
impl std::error::Error for Unavailable {}

pub(super) fn form(pairs:&[(&str,&str)])->String {
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs.iter().copied()).finish()
}

pub(super) fn url(base:&str,pairs:&[(&str,&str)])->String {
    if pairs.is_empty() {return base.to_owned();}
    format!("{base}?{}",form(pairs))
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Target {Source(Provider),OpenAi,Gemini,Translate}

impl Target {
    fn valid(self,url:&str)->bool {
        use Provider::*;
        let hosts:&[&str]=match self {
            Self::OpenAi=>&["api.openai.com"],
            Self::Gemini=>&["generativelanguage.googleapis.com"],
            Self::Translate=>&["translate.googleapis.com"],
            Self::Source(p)=>match p {
                Ridi=>&["ridibooks.com"],Munpia=>&["www.munpia.com"],Kmas=>&["www.kmas.or.kr"],
                Yes24=>&["apis.yes24.com"],Google=>&["www.googleapis.com","books.google.com"],
                Anilist=>&["graphql.anilist.co"],MangaBaka=>&["api.mangabaka.org"],Vine=>&["comicvine.gamespot.com"],
                Goodreads=>&["www.goodreads.com"],Hardcover=>&["api.hardcover.app"],OpenLibrary=>&["openlibrary.org"],
                Itunes=>&["itunes.apple.com"],Kobo=>&["www.kobo.com"],Lubimy=>&["lubimyczytac.pl"],
                Ranobe=>&["ranobedb.org"],Amazon=>&["www.amazon.com"],
                Audible|AudNexus=>&["api.audible.com","api.audible.co.uk","api.audible.de","api.audible.fr","api.audible.it",
                    "api.audible.es","api.audible.ca","api.audible.com.au","api.audible.co.jp","api.audible.in","api.audnex.us"],
                Libro=>&["libro.fm"],Library|Unified=>&[],
            },
        };
        net::allowed(url,hosts)
    }

    fn delay(self)->u64 {
        use Provider::*;
        match self {
            Self::Source(Itunes)=>3050,Self::Source(MangaBaka)=>2050,Self::Source(Vine)=>1100,
            Self::Source(OpenLibrary|Hardcover|Ranobe)=>1050,
            Self::Source(Audible|AudNexus|Libro)=>350,
            Self::Source(Goodreads|Kobo|Lubimy|Amazon|Kmas|Ridi)=>300,
            _=>0,
        }
    }
}

pub(super) struct Request {
    pub target:Target,
    pub url:String,
    pub headers:Vec<(Key,String)>,
    pub body:Option<String>,
}

pub(super) trait Fetch:Sync {
    fn fetch(&self,request:&Request,cancel:&AtomicBool)->Result<String>;
}

static LAST:LazyLock<Mutex<HashMap<String,Instant>>>=LazyLock::new(||Mutex::new(HashMap::new()));

fn throttle(target:Target,url:&Url,cancel:&AtomicBool)->Result<()> {
    let interval=Duration::from_millis(target.delay());
    if interval.is_zero() {return Ok(());}
    let mut key=url.host_str().unwrap_or("").to_owned();
    if target==Target::Source(Provider::Vine) {
        let resource=url.path().trim_start_matches("/api/").split('/').next().unwrap_or_default();
        key.push_str(resource);
    }
    loop {
        ensure!(!cancel.load(Ordering::Acquire),"검색을 중단했습니다.");
        let wait={
            let mut times=LAST.lock().unwrap_or_else(|v|v.into_inner());
            let now=Instant::now();
            if let Some(next)=times.get(&key) && *next>now {next.saturating_duration_since(now)}
            else {times.insert(key,now+interval);return Ok(());}
        };
        std::thread::sleep(wait.min(Duration::from_millis(100)));
    }
}

#[derive(Default)]
pub(super) struct Remote {
    kmas_session:Mutex<Option<String>>,
}

// Provider messages can echo the search text, a URL or an API key. Only
// classify the response here and expose fixed messages to the UI.
fn failure(status:u16,google_body:&[u8])->anyhow::Error {
    if let Ok(data)=serde_json::from_slice::<Value>(google_body) {
        let err=&data["error"];
        let reasons=array(&err["details"]).iter().chain(array(&err["errors"])).map(|v|txt(&v["reason"]));
        if reasons.clone().any(|s|matches!(s,"rateLimitExceeded"|"dailyLimitExceeded"|"userRateLimitExceeded"|"quotaExceeded"|"RATE_LIMIT_EXCEEDED")) {
            return anyhow::anyhow!("호출 한도에 도달했습니다. 잠시 뒤 다시 시도하세요.");
        }
        if reasons.clone().any(|s|matches!(s,"API_KEY_INVALID"|"API_KEY_EXPIRED"|"keyInvalid"|"keyExpired"))
            || txt(&err["message"]).to_ascii_lowercase().contains("api key expired") {
            return anyhow::anyhow!("Google Books API 키가 만료되었거나 유효하지 않습니다. 설정에서 키를 갱신하세요.");
        }
    }
    match status {
        401=>anyhow::anyhow!("인증에 실패했습니다. API 키를 확인하세요."),
        403=>anyhow::anyhow!("제공처에서 접근을 허용하지 않았습니다."),
        404=>anyhow::Error::new(Missing),
        429=>anyhow::anyhow!("호출 한도에 도달했습니다. 잠시 뒤 다시 시도하세요."),
        500..=599=>Unavailable(format!("제공처의 서버 오류입니다. 잠시 뒤 다시 시도하세요. (HTTP {status})")).into(),
        _=>anyhow::anyhow!("제공처에서 검색 요청을 처리할 수 없습니다. (HTTP {status})"),
    }
}

fn response_text(bytes:Vec<u8>,content_type:&str)->Result<String> {
    let mime=content_type.split(';').next().unwrap_or_default().trim();
    match String::from_utf8(bytes) {
        Ok(s)=>Ok(s),
        // Truncated characters in unrelated HTML attributes must not discard
        // the entire book page. Structured API responses stay strict.
        Err(e) if mime.eq_ignore_ascii_case("text/html") || mime.eq_ignore_ascii_case("application/xhtml+xml")=>
            Ok(String::from_utf8_lossy(e.as_bytes()).into_owned()),
        Err(_)=>anyhow::bail!("검색 응답의 문자를 읽을 수 없습니다."),
    }
}

impl Fetch for Remote {
    fn fetch(&self,request:&Request,cancel:&AtomicBool)->Result<String> {
        let mut endpoint=Url::parse(&request.url).map_err(|_|anyhow::anyhow!("요청 주소를 확인하세요."))?;
        for _ in 0..=3 {
            ensure!(!cancel.load(Ordering::Acquire),"검색을 중단했습니다.");
            ensure!(request.target.valid(endpoint.as_str()),"등록되지 않은 검색 주소입니다.");
            throttle(request.target,&endpoint,cancel)?;
            let agent=net::agent();
            let reply=if let Some(body)=&request.body {
                let mut op=agent.post(endpoint.as_str());
                if request.target==Target::Source(Provider::Kmas)
                    && let Ok(session)=self.kmas_session.lock() && let Some(cookie)=session.as_ref() {
                    op=op.header("Cookie",cookie);
                }
                for (k,value) in &request.headers {op=op.header(*k,value);}
                op.send(body.as_bytes())
            } else {
                let mut op=agent.get(endpoint.as_str()).config().http_status_as_error(false).build();
                for (k,value) in &request.headers {op=op.header(*k,value);}
                op.call()
            };
            let mut reply=reply.map_err(|e|match e {
                ureq::Error::StatusCode(code)=>failure(code,&[]),
                ureq::Error::Timeout(_)=>anyhow::anyhow!("검색 시간이 초과되었습니다."),
                _=>anyhow::anyhow!("검색 서비스에 연결하지 못했습니다."),
            })?;
            if request.target==Target::Source(Provider::Kmas) && request.body.is_none() {
                for header in reply.headers().get_all("set-cookie") {
                    if let Some(pair)=header.to_str().ok().and_then(|s|s.split(';').next())
                        && pair.starts_with("JSESSIONID=") && pair.len()<=1024 && let Ok(mut slot)=self.kmas_session.lock() {
                        *slot=Some(pair.to_string());
                    }
                }
            }
            if reply.status().is_redirection() {
                ensure!(request.body.is_none() && !matches!(request.target,
                    Target::Source(Provider::Google|Provider::Yes24|Provider::Vine|Provider::Hardcover)|Target::Translate),
                    "인증 또는 입력 내용이 있는 요청은 다른 주소로 전달하지 않습니다.");
                let next=reply.headers().get("location").and_then(|v|v.to_str().ok())
                    .and_then(|path|endpoint.join(path).ok()).context("이동 위치를 확인하지 못했습니다.")?;
                ensure!(next.origin()==endpoint.origin(),"다른 서비스로 이동할 수 없습니다.");
                endpoint=next;
                continue;
            }
            ensure!(!reply.headers().contains_key("x-amzn-waf-action"),"사이트가 자동 요청을 허용하지 않았습니다.");
            if !reply.status().is_success() {
                let code=reply.status().as_u16();
                let body=if matches!(code,400|403) && request.target==Target::Source(Provider::Google) {
                    reply.body_mut().with_config().limit(16<<10).read_to_vec().unwrap_or_default()
                } else {Vec::new()};
                return Err(failure(code,&body));
            }
            let bytes=reply.body_mut().with_config().limit(LIMIT).read_to_vec()
                .map_err(|_|anyhow::anyhow!("검색 응답이 너무 크거나 불완전합니다."))?;
            let mime=reply.headers().get("content-type").and_then(|v|v.to_str().ok()).unwrap_or_default();
            return response_text(bytes,mime);
        }
        anyhow::bail!("이동 경로가 너무 많습니다.")
    }
}

pub(super) struct Client<'a> {
    pub access:&'a Access,
    pub transport:&'a dyn Fetch,
    pub cancel:&'a AtomicBool,
}

impl Client<'_> {
    pub fn active(&self)->Result<()> {
        ensure!(!self.cancel.load(Ordering::Acquire),"검색을 중단했습니다.");
        Ok(())
    }

    pub fn text(&self,target:Target,url:&str,headers:&[(Key,&str)],body:Option<String>)->Result<String> {
        self.active()?;
        ensure!(target.valid(url),"등록되지 않은 검색 주소입니다.");
        let request=Request{target,url:url.to_owned(),headers:headers.iter().map(|(k,v)|(*k,v.to_string())).collect(),body};
        let text=self.transport.fetch(&request,self.cancel)?;
        self.active()?;
        Ok(text)
    }

    pub fn get(&self,provider:Provider,url:&str,headers:&[(Key,&str)])->Result<String> {
        self.text(Target::Source(provider),url,headers,None)
    }

    pub fn json(&self,provider:Provider,url:&str,headers:&[(Key,&str)])->Result<Value> {
        parse(&self.get(provider,url,headers)?)
    }

    pub fn post(&self,target:Target,url:&str,headers:&[(Key,&str)],body:Value)->Result<Value> {
        let mut headers=headers.to_vec();
        headers.push(("Content-Type","application/json"));
        parse(&self.text(target,url,&headers,Some(body.to_string()))?)
    }
}

fn parse(text:&str)->Result<Value> {
    serde_json::from_str(text).map_err(|_|Unavailable("제공처의 응답 형식이 달라졌습니다.".into()).into())
}

#[cfg(test)]
pub(super) mod check {
    use super::*;
    pub struct Mock<F:Fn(&Request)->Result<String>+Sync>(pub F);
    impl<F:Fn(&Request)->Result<String>+Sync> Fetch for Mock<F> {
        fn fetch(&self,request:&Request,_:&AtomicBool)->Result<String> {(self.0)(request)}
    }

    #[test]
    fn broken_html_attribute_does_not_hide_valid_book_metadata() {
        let bytes=b"<div title=\"Kl\xc4\"></div><span>Wied\xc5\xbamin</span>";
        let page=response_text(bytes.to_vec(),"text/html; charset=UTF-8").unwrap();
        assert!(page.contains("<span>Wiedźmin</span>"));
        assert!(response_text(b"{\"title\":\"Kl\xc4\"}".to_vec(),"application/json").is_err());
    }

    #[test]
    fn identifies_expired_keys_and_quota_without_exposing_request_data() {
        let json=br#"{"error":{"message":"API key expired: private-key","details":[{"reason":"API_KEY_INVALID"}]}}"#;
        let message=failure(400,json).to_string();
        assert!(message.contains("Google Books") && !message.contains("private-key"));
        let quota=br#"{"error":{"errors":[{"reason":"dailyLimitExceeded"}]}}"#;
        assert_eq!(failure(403,quota).to_string(),failure(429,&[]).to_string());
        assert!(failure(404,&[]).is::<Missing>());
        assert!(failure(503,b"untrusted").to_string().contains("503"));
    }

    #[test]
    fn restricts_requests_to_the_expected_catalog_origin() {
        let target=Target::Source(Provider::Yes24);
        assert!(target.valid("https://apis.yes24.com/v1/goods/itemList"));
        for v in ["https://www.googleapis.com","http://apis.yes24.com/","https://apis.yes24.com.example.org",
            "https://apis.yes24.com:99","https://apis.yes24.com@example.org"] {
            assert!(!target.valid(v));
        }
    }
}

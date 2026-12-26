//! Only explicit interactions can leave the book. Web targets are kept
//! separate from internal links and never resolved as publication assets.
use super::container;
use regex::Regex;
use std::sync::{Arc,LazyLock};

#[derive(Clone)]
pub(super) enum Target {
    Page(String),
    Site(Arc<str>),
    Toggle(super::Toggle),
    Sound(super::sound::Signal,Option<Box<Target>>),
}

impl Target {
    pub(super) fn resolve(section:&str,href:&str)->Option<Self> {
        if let Some(path)=container::resolve(section,href) {return Some(Self::Page(path));}
        let raw=href.trim();
        if raw.len()>4096 || raw.contains(|c:char|c.is_control() || c=='\\') {return None;}
        let site=url::Url::parse(raw).ok()?;
        if !matches!(site.scheme(),"http"|"https") || !site.has_host() || !site.username().is_empty() || site.password().is_some() {return None;}
        Some(Self::Site(site.as_str().into()))
    }
}

/// Return only a normalized external link. No player or remote content is
/// loaded by the editor or embedded in the exported XHTML.
pub fn video(raw:&str)->Option<String> {
    static YOUTUBE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^[A-Za-z0-9_-]{11}$").unwrap());
    static VIMEO:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^/(?:video/)?([0-9]{1,12})(?:/([a-f0-9]{10}))?/?$").unwrap());
    static TIME:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^(?:([0-9]{1,3})h)?(?:([0-9]{1,3})m)?(?:([0-9]{1,3})s)?$").unwrap());
    if raw.encode_utf16().take(2049).count()>2048 {return None;}
    let s=raw.trim();
    if s.contains(|c:char|c.is_whitespace() || c.is_control() || "<>\"'\\".contains(c)) {return None;}
    let u=url::Url::parse(s).ok()?;
    if !matches!(u.scheme(),"https"|"http") || u.port().is_some() || !u.username().is_empty() || u.password().is_some() {return None;}
    let get=|key:&str|u.query_pairs().find(|(k,_)|k==key).map(|(_,v)|v.into_owned());
    let id=match u.host_str()? {
        "youtu.be"=>u.path().strip_prefix('/')?.to_owned(),
        "youtube.com"|"www.youtube.com"|"m.youtube.com"|"www.youtube-nocookie.com"=>{
            let path=u.path();
            if path=="/watch" {get("v")?}
            else {
                let id=["/embed/","/shorts/","/live/"].iter().find_map(|s|path.strip_prefix(s))?;
                id.strip_suffix('/').unwrap_or(id).to_owned()
            }
        }
        "vimeo.com"|"www.vimeo.com"|"player.vimeo.com"=>{
            let m=VIMEO.captures(u.path())?;
            let hash=m.get(2).map(|s|s.as_str().to_owned()).or_else(||get("h")).unwrap_or_default();
            if !hash.is_empty() && (hash.len()!=10 || !hash.bytes().all(|b|b.is_ascii_hexdigit() && !b.is_ascii_uppercase())) {return None;}
            let url=format!("https://vimeo.com/{}", &m[1]);
            return Some(if hash.is_empty() {url} else {format!("{url}/{hash}")});
        }
        _=>return None,
    };
    if !YOUTUBE.is_match(&id) {return None;}
    let offset=get("start").filter(|s|!s.is_empty()).or_else(||get("t")).unwrap_or_default();
    let start=if offset.len()<=6 && offset.bytes().all(|b|b.is_ascii_digit()) {offset.parse().unwrap_or(0u32)}
        else if let Some(m)=TIME.captures(&offset) {
            let part=|i|m.get(i).and_then(|s|s.as_str().parse::<u32>().ok()).unwrap_or_default();
            part(1)*3600+part(2)*60+part(3)
        } else {0};
    let url=format!("https://www.youtube.com/watch?v={id}");
    Some(if start==0 {url} else {format!("{url}&t={start}")})
}

/// EPUB embeds may omit the scheme. Only normalized links from supported
/// providers may cross from the book or the importer into the native UI.
pub fn embedded_video(source:&str)->Option<String> {
    let s=source.trim();
    if s.starts_with("//") {
        if s.len()>2048 {return None;}
        video(&format!("https:{s}"))
    } else {video(s)}
}

pub(super) fn figure(el:scraper::ElementRef<'_>)->Option<(String,String)> {
    let raw=el.attr("data-media-url").filter(|s|!s.is_empty());
    if raw.is_none() && !el.value().classes().any(|c|c=="external-media") {return None;}
    // Only condense a plain caption and a single matching provider link.
    // Keep mixed prose, pictures and unrelated links in the normal flow.
    let has_prose=|n:scraper::ElementRef<'_>|n.children().any(|c|c.value().as_text().is_some_and(|t|!t.trim().is_empty()));
    if has_prose(el) || el.descendent_elements().take(65).count()>64 {return None;}
    let mut caption=None;
    let mut address=None;
    for child in el.child_elements() {
        if child.value().name()=="figcaption" && caption.is_none() {
            if child.descendent_elements().any(|n|!matches!(n.value().name(),
                "figcaption"|"span"|"b"|"i"|"em"|"strong"|"small"|"u"|"sup"|"sub"|"br")) {return None;}
            caption=Some(child.text().flat_map(str::chars).take(2000).collect::<String>());
            continue;
        }
        if address.is_some() {return None;}
        let link=if child.value().name()=="p" && !has_prose(child) && child.child_elements().count()==1 {
            child.child_elements().next()?
        }else{child};
        if link.value().name()!="a" || link.child_elements().next().is_some() {return None;}
        address=Some(video(link.attr("href")?)?);
    }
    let url=if let Some(raw)=raw {
        let url=video(raw)?;
        if address.is_some_and(|href|href!=url) {return None;}
        url
    }else{address?};
    let title=el.attr("data-title").filter(|s|!s.trim().is_empty())
        .map(|s|s.trim().chars().take(2000).collect()).or(caption).unwrap_or_default();
    Some((url,title))
}

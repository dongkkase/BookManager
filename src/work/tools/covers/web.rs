//! Search results are inert data. Fetch engine previews from known hosts.
//! A high-resolution off-site image is requested only after the user's click.
use super::*;
use crate::work::images::web::parse;
use scraper::{Html,Selector};
use url::Url;
use unicode_normalization::UnicodeNormalization;

pub(super) fn search_title(path: &Path, folder: bool) -> String {
    use std::sync::LazyLock;
    static SUFFIX: LazyLock<regex::Regex> = LazyLock::new(|| {
        let n = r"\d+(?:\.\d+)?";
        let range = r"[-~～–—]";
        let unit = r"[화권회편巻話]";
        let volume = r"(?:vol(?:ume)?\.?|ch(?:apter)?\.?|ep(?:isode)?\.?)";
        let episode = format!(r"[제第]?\s*{n}\s*{unit}(?:\s*{range}\s*[제第]?\s*{n}\s*{unit}?)?");
        let numbers = format!(r"[제第]?\s*{n}\s*{range}\s*{n}\s*{unit}?");
        let english = format!(r"{volume}\s*{n}(?:\s*{range}\s*(?:{volume}\s*)?{n})?");
        regex::Regex::new(&format!(r"(?i)(?P<local>{episode}|{numbers})($|[\s_\])\[(])|(?P<volume>{english})($|[\s_\])\[(])")).unwrap()
    });
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.rsplit('\\').next().unwrap_or_default();
    let stem = if folder { name } else { name.rsplit_once('.').filter(|(_, ext)| !ext.is_empty()).map_or(name, |(base, _)| base) };
    let raw: String = stem.nfc().collect();
    let mut title = raw.trim();
    for m in SUFFIX.captures_iter(title) {
        let mark = m.get(0).unwrap();
        let prefix = &title[..mark.start()];
        if m.name("volume").is_some() && prefix.ends_with(|c: char| c.is_ascii_alphabetic()) { continue; }
        let clean = prefix.trim_end_matches(|c: char| c.is_whitespace() || "_-–—:[(".contains(c));
        if !clean.is_empty() { title = clean; break; }
    }
    title.to_string()
}

pub(super) fn query(raw:&str)->Option<String> {
    let term=raw.trim();
    if term.is_empty() || term.encode_utf16().take(301).count()>300 || term.chars().any(char::is_control) {
        return None;
    }
    Some(term.nfc().collect())
}

#[derive(Clone,Copy,Default,Debug,PartialEq)]
pub(in crate::work::tools) enum Engine {#[default] Google,Bing,Naver}

#[derive(Clone)]
pub(crate) struct Hit {
    pub preview:String,
    pub original:String,
    pub title:String,
}

impl Engine {
    pub fn name(self)->&'static str {
        match self {Self::Google=>"Google",Self::Bing=>"Bing",Self::Naver=>"네이버"}
    }

    pub fn link(self,term:&str,page:usize)->Url {
        let mut url=Url::parse(match self {
            Self::Google=>"https://www.google.com/search?udm=2",
            Self::Bing=>"https://www.bing.com/images/search?form=HDRSC3",
            Self::Naver=>"https://search.naver.com/search.naver?where=image",
        }).unwrap();
        if self==Self::Google {
            let lang=crate::interface::LANGUAGES.get(crate::interface::current()).map_or("ko",|v|v.0);
            url.query_pairs_mut().append_pair("hl",lang);
        }
        let start=page.clamp(1,10000).saturating_sub(1)*20;
        let (query,key,n)=match self {
            Self::Google=>("q","start",start),
            Self::Bing=>("q","first",start+1),
            Self::Naver=>("query","start",start+1),
        };
        url.query_pairs_mut().append_pair(query,term).append_pair(key,&n.to_string());
        url
    }

    fn preview(self,url:&Url)->bool {
        let Some(host)=url.host_str() else {return false;};
        if url.scheme()!="https" {return false;}
        match self {
            Self::Bing=>host.ends_with(".mm.bing.net") || host=="th.bing.com",
            Self::Naver=>host.ends_with(".pstatic.net") || host.ends_with(".naver.net"),
            Self::Google=>host.ends_with(".gstatic.com") || host.ends_with(".googleusercontent.com"),
        }
    }

    pub fn search(self,term:&str,page:usize)->Result<Vec<Hit>> {
        let link=self.link(&query(term).context("검색어는 1~300자로 입력하세요.")?,page);
        let data=crate::net::get(link.as_str(),&[link.host_str().unwrap()],4<<20)?;
        let markup=String::from_utf8_lossy(&data);
        Ok(self.results(&markup))
    }

    fn results(self,markup:&str)->Vec<Hit> {
        let mut items=vec![];
        let html=Html::parse_document(markup);
        let selector=Selector::parse("img").unwrap();
        let mut seen=HashSet::new();
        for img in html.select(&selector).take(512) {
            let anchor=img.ancestors().filter_map(scraper::ElementRef::wrap).find(|a|a.value().name()=="a");
            let data=anchor.and_then(|a|a.attr("m")).filter(|s|s.len()<=32<<10)
                .and_then(|v|serde_json::from_str::<serde_json::Value>(v).ok()).unwrap_or_default();
            let mut urls=["data-src","data-lazy-src","src","data-iurl"].into_iter().filter_map(|k|img.attr(k));
            let thumb=data["turl"].as_str().into_iter().chain(&mut urls).filter_map(parse).find(|u|self.preview(u));
            let Some(thumb)=thumb else {continue;};
            if !seen.insert(thumb.clone()) {continue;}
            let original=data["murl"].as_str().or_else(||img.attr("data-original")).or_else(||img.attr("data-iurl"))
                .and_then(parse).or_else(||{
                    let href=anchor?.attr("href")?;
                    let url=Url::parse("https://www.google.com").ok()?.join(href).ok()?;
                    url.query_pairs().find(|(name,_)|matches!(name.as_ref(),"imgurl"|"mediaurl")).and_then(|(_,value)|parse(&value))
                });
            let mut title=data["t"].as_str().or_else(||img.attr("alt")).unwrap_or("").trim().chars().take(126).collect::<String>();
            if title.is_empty() {title=crate::interface::translated!("{} 이미지 {}",self.name(),items.len()+1);}
            items.push(Hit{original:original.unwrap_or_else(||thumb.clone()).into(),preview:thumb.into(),title});
            if items.len()==60 {break;}
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn web_sessions_share_normalized_queries_and_language_but_not_provider_options() {
        let text=query("  가 & 花 + #/  ").unwrap();
        assert_eq!(text,"가 & 花 + #/");
        for value in ["","  ","a\nb","a\u{7f}b",&"🌊".repeat(151)] {assert!(query(value).is_none());}
        assert!(query(&"🌊".repeat(150)).is_some());
        for (locale,lang) in [(0,"ko"),(1,"en"),(2,"ja")] {
            crate::interface::with_language(locale,||{
                for engine in [Engine::Google,Engine::Bing,Engine::Naver] {
                    let url=engine.link(&text,2);
                    let pairs=url.query_pairs().collect::<HashMap<_,_>>();
                    assert_eq!(pairs[if engine==Engine::Naver {"query"} else {"q"}],text);
                    if engine==Engine::Google {
                        assert_eq!(pairs["hl"],lang);
                        assert_eq!(pairs["udm"],"2");
                    } else {assert!(!pairs.contains_key("hl"));}
                    assert_eq!(url.fragment(),None);
                }
            });
        }
    }

    #[::core::prelude::v1::test]
    fn web_sources_limit_previews_to_the_search_engine_and_ignore_invalid_targets() {
        let raw=r#"<a m='{"turl":"https://tse3.mm.bing.net/cover?aa=1","murl":"https://publisher.org/original","t":"바다"}'><img src="ignored.jpg"></a>
            <img src="http://localhost/data"><img src="https://elsewhere.test/img">
            <a href="/imgres?imgurl=https%3A%2F%2Fexample.org%2Fa.png"><img src="https://encrypted-tbn0.gstatic.com/test"></a>
            <img data-src="https://search.pstatic.net/books" data-original="http://localhost/secret">"#;
        let bing=Engine::Bing.results(raw);
        assert_eq!(bing.len(),1);
        assert_eq!(bing[0].original,"https://publisher.org/original");
        assert_eq!(bing[0].title,"바다");
        assert_eq!(Engine::Google.results(raw)[0].original,"https://example.org/a.png");
        let naver=Engine::Naver.results(raw);
        assert_eq!(naver[0].original,naver[0].preview);
        assert!(Engine::Google.link("title & more",3).as_str().contains("title+%26+more&start=40"));
    }
}

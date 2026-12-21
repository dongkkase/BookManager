//! Only public, inert titles, snippets and profile fields become candidates.
//! If a provider requires interaction, the separate browser button remains usable.
use super::{Profile,Report,plain};
use crate::work;
use anyhow::{Result,Context,ensure};
use regex::Regex;
use scraper::{ElementRef,Html,Selector};
use std::collections::{HashMap,HashSet};
use std::sync::{LazyLock,atomic::{AtomicBool,Ordering}};
use url::Url;

fn text(node:ElementRef<'_>,max:usize)->String {
    let value=node.text().flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ");
    plain(&value,max)
}

fn checked(markup:&str)->Result<Html> {
    ensure!(markup.len()<=4<<20,"페이지 크기를 확인하세요.");
    let html=Html::parse_document(markup);
    let title=html.select(&Selector::parse("title").unwrap()).next().map(|v|text(v,160).to_lowercase()).unwrap_or_default();
    ensure!(!["just a moment","access denied","attention required","captcha","unusual traffic"].iter()
        .any(|s|title.contains(s)) && html.select(&Selector::parse("#challenge-form,#cf-challenge-running,#captcha-form").unwrap())
        .next().is_none(),"브라우저에서 검색을 계속하세요.");
    Ok(html)
}

fn google_results(html:&str,query:&str)->Result<Report> {
    let page=checked(html)?;
    let titles=Selector::parse("a[href] h3").unwrap();
    let snippets=Selector::parse("[data-sncf], .VwiC3b, .snippet, [data-content-feature='1']").unwrap();
    let mut seen=HashSet::new();
    let mut report=Report::default();
    let base=Url::parse("https://www.google.com")?;
    for title in page.select(&titles).take(80) {
        let Some(link)=title.ancestors().filter_map(ElementRef::wrap).find(|e|e.value().name()=="a") else {continue;};
        let Some(href)=link.attr("href").and_then(|s|base.join(s).ok()) else {continue;};
        let target=if href.origin()==base.origin() && href.path()=="/url" {
            href.query_pairs().find(|(k,_)|k=="q" || k=="url").map(|(_,v)|v.into_owned())
        } else if href.origin()!=base.origin() {Some(href.into())} else {None};
        let Some(target)=target.filter(|s|s.len()<=2048 && work::image_origin(s).is_some()) else {continue;};
        let name=text(title,300);
        if name.is_empty() || !seen.insert(target.clone()) {continue;}
        let summary=link.ancestors().filter_map(ElementRef::wrap).take(5)
            .take_while(|e|!matches!(e.value().name(),"body"|"html") && e.attr("id")!=Some("search"))
            .find_map(|container|{
                let mut list=container.select(&snippets);
                let first=list.next()?;
                if list.next().is_some() {return None;}
                Some(text(first,680))
            }).unwrap_or_default();
        let description=plain(&format!("{name}\n{summary}"),1000);
        report.items.push(Profile{provider:"google".into(),id:target.clone(),source_url:target,
            name:query.to_owned(),description,..Default::default()});
        if report.items.len()>=12 {break;}
    }
    Ok(report)
}

fn namu_links(html:&Html,query:&str)->Vec<(String,Url)> {
    let mut links=Vec::new();
    let mut seen=HashSet::new();
    let base=Url::parse("https://namu.wiki/").unwrap();
    let selector=Selector::parse("h4 a[href],a[href^='/w/']").unwrap();
    for item in html.select(&selector).take(180) {
        let Some(mut url)=item.attr("href").and_then(|s|base.join(s).ok()) else {continue;};
        if !crate::net::allowed(url.as_str(),&["namu.wiki"]) {continue;}
        let Some(path)=url.path().strip_prefix("/w/") else {continue;};
        let Ok(name)=percent_encoding::percent_decode_str(path).decode_utf8() else {continue;};
        let name=plain(&name,300);
        if name.is_empty() || name.contains(['/',':','\\']) || !seen.insert(name.clone()) {continue;}
        let primary=item.ancestors().filter_map(ElementRef::wrap).take(3).any(|e|e.value().name()=="h4");
        if !primary && !super::key(&name).contains(&super::key(query)) {continue;}
        url.set_fragment(None);
        url.set_query(None);
        links.push((name,url));
    }
    links.sort_by_key(|(name,_)|{
        if ["작가","만화가","소설가","시인","漫画家","小説家"].iter().any(|v|name.contains(v)) {0}
        else if name==query {1} else {2}
    });
    links.truncate(8);
    links
}

fn namu_detail(html:&Html,title:&str,link:&Url)->Option<Profile> {
    static CLEAN:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\[\d+\]|\(\s*\d+\s*세\s*\)").unwrap());
    static ROLE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\s*\([^()]*\)$").unwrap());
    let meta=|key:&str|html.select(&Selector::parse("meta[property][content]").unwrap())
        .find(|e|e.attr("property")==Some(key)).and_then(|e|e.attr("content"));
    let mut fields=HashMap::new();
    let cells=Selector::parse("th,td").unwrap();
    for row in html.select(&Selector::parse("tr").unwrap()).take(200) {
        let mut fields_in_row=row.select(&cells);
        if let (Some(first),Some(second))=(fields_in_row.next(),fields_in_row.next()) {
            let label=text(first,30);
            if matches!(label.as_str(),"출생"|"본명"|"직업"|"사망"|"대표작") {
                fields.entry(label).or_insert_with(||CLEAN.replace_all(&text(second,500),"").trim().to_owned());
            }
        }
    }
    if !["출생","본명","직업"].iter().any(|&k|fields.contains_key(k)) {return None;}
    let title=plain(meta("og:title").unwrap_or(title).trim_end_matches(" - 나무위키"),300);
    let mut aliases=vec![title.clone()];
    if let Some(other)=fields.remove("본명") {aliases.push(other);}
    let mut overview=false;
    let mut paragraphs=String::new();
    for node in html.select(&Selector::parse("h2,div.wiki-paragraph").unwrap()).take(500) {
        if node.value().name()=="h2" {
            if overview {break;}
            overview=text(node,100).contains("개요") || node.select(&Selector::parse("[id='개요']").unwrap()).next().is_some();
        } else if overview && !node.ancestors().filter_map(ElementRef::wrap).any(|e|e.value().name()=="blockquote") {
            paragraphs.push_str(&text(node,1000));
            paragraphs.push(' ');
            if paragraphs.chars().count()>=1000 {break;}
        }
    }
    let description=plain(if paragraphs.trim().is_empty() {meta("og:description").unwrap_or_default()}else{&paragraphs},1000);
    let photo=meta("og:image").and_then(|s|link.join(s).ok()).filter(|url|super::preview_allowed(url.as_str()))
        .map(String::from).unwrap_or_default();
    Some(Profile{name:ROLE.replace(&title,"").to_string(),alternate_names:aliases,provider:"namuwiki".into(),id:title,
        source_url:link.as_str().into(),birth_date:fields.remove("출생").unwrap_or_default(),
        death_date:fields.remove("사망").unwrap_or_default(),top_work:fields.remove("대표작").unwrap_or_default(),
        description,photo_url:photo,image_source_url:link.as_str().into(),..Default::default()})
}

fn namu_results(query:&str,cancel:&AtomicBool,fetch:&impl Fn(&str)->Result<String>)->Result<Report> {
    let start=super::web("namuwiki",query,false).context("검색 화면을 열 수 없습니다.")?;
    let html=checked(&fetch(&start)?)?;
    let mut report=Report::default();
    for (name,link) in namu_links(&html,query) {
        if cancel.load(Ordering::Relaxed) {break;}
        match fetch(link.as_str()).and_then(|html|checked(&html)) {
            Ok(item)=>if let Some(p)=namu_detail(&item,&name,&link) {report.items.push(p);},
            Err(_)=>{report.failures.push(super::label("namuwiki"));break;}
        }
    }
    Ok(report)
}

pub(super) fn search(source:&str,query:&str,photos:bool,cancel:&AtomicBool)->Result<Report> {
    if source=="namuwiki" {
        return namu_results(query,cancel,&|url|super::fetch(url,cancel));
    }
    if !photos {
        let link=super::web("google",query,false).context("검색 화면을 열 수 없습니다.")?;
        return google_results(&super::fetch(&link,cancel)?,query);
    }
    let mut report=Report::default();
    for hit in work::google_images(query)? {
        let Some(origin)=work::image_origin(&hit.original) else {continue;};
        report.originals.insert(hit.preview.clone(),hit.original);
        report.items.push(Profile{name:hit.title,provider:"google".into(),id:origin.clone(),source_url:origin.clone(),
            image_source_url:origin,photo_url:hit.preview,..Default::default()});
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_keeps_only_public_result_links_and_pairwise_snippets()->Result<()> {
        let html=r#"<div id="search"><div><a href="/url?q=https%3A%2F%2Fexample.org%2Fa"><h3>가람 · 작가</h3></a>
            <div class="snippet">바다를 쓴 작가</div></div>
            <div><a href="https://example.org/b"><h3>나무</h3></a><div data-sncf>두 번째</div></div>
            <a href="https://example.org/a"><h3>반복</h3></a>
            <a href="/url?q=http%3A%2F%2Flocalhost%2F"><h3>private</h3></a>
            <a href="javascript:bad"><h3>active</h3></a></div>"#;
        let mut result=google_results(html,"가람")?;
        result.finish("가람",false);
        assert_eq!(result.items.len(),2);
        let p=&result.items[0];
        assert_eq!(p.name,"가람");
        assert_eq!(p.description,"가람 · 작가\n바다를 쓴 작가");
        assert_eq!(p.source_url,"https://example.org/a");
        assert!(google_results("<title>Access denied</title>","가람").is_err());
        Ok(())
    }

    #[test]
    fn namu_requires_person_fields_and_preserves_partial_matches()->Result<()> {
        let html=r#"<h4><a href="/w/바다">작품</a></h4>
            <h4><a href="https://other.invalid/w/작가">외부</a></h4>
            <h4><a href="/w/바다(작가)">바다</a></h4><h4><a href="/w/바다(작가)#a">반복</a></h4>"#;
        let detail=r#"<meta property="og:title" content="바다(작가)">
            <meta property="og:image" content="//i.namu.wiki/1.webp"><table>
            <tr><th>출생</th><td>1981년 [12] (45세)</td></tr><tr><th>대표작</th><td>모래</td></tr></table>
            <h2>1. 개요</h2><blockquote><div class="wiki-paragraph">인용문</div></blockquote>
            <div class="wiki-paragraph">소설가</div><h2>2. 목록</h2><div class="wiki-paragraph">끝</div>"#;
        let mut report=namu_results("바다",&AtomicBool::new(false),&|url|{
            if url.contains("Search?") {Ok(html.into())}
            else if url.contains('(') {Ok(detail.into())}
            else {anyhow::bail!("offline")}
        })?;
        report.finish("바다",true);
        assert_eq!(report.items.len(),1);
        assert_eq!(report.failures,["나무위키"]);
        let p=&report.items[0];
        assert_eq!(p.name,"바다");
        assert_eq!(p.birth_date,"1981년");
        assert_eq!(p.description,"소설가");
        assert_eq!(p.photo_url,"https://i.namu.wiki/1.webp");
        assert!(namu_detail(&checked("<title>바다</title>")?,"바다",&Url::parse("https://namu.wiki/w/바다")?).is_none());
        assert_eq!(super::super::selected("all",false).len(),9);
        assert_eq!(super::super::selected("automatic",false),["wikidata","wikipedia","openlibrary"]);
        let photo=super::super::selected("all",true);
        assert!(photo.contains(&"naver") && !photo.contains(&"google"));
        Ok(())
    }
}

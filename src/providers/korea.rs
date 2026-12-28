use super::*;
use super::http::{Target,form,url};
use Provider::*;
use std::sync::LazyLock;
use regex::Regex;
use scraper::{Html,Selector,ElementRef};

pub(super) fn page(p:Provider,term:&str,n:usize,c:&Client)->Result<Page> {
    match p {
        Ridi=>ridi(term,n,c),Yes24=>yes(term,n,c),Munpia=>munpia(term,n,c),
        Kmas=>kmas(term,n,c),_=>anyhow::bail!("검색원을 확인하세요."),
    }
}

fn yes(term:&str,n:usize,c:&Client)->Result<Page> {
    let request=url("https://apis.yes24.com/v1/goods/itemList",&[("query",term),("category","BOOK"),
        ("sort","RELATION"),("page",&n.to_string()),("pageSize","20"),("detail","Y")]);
    let data=c.json(Yes24,&request,&[("X-Api-Key",c.access.get("yes24"))])?;
    ensure!(data["success"]==true,"YES24 인증 정보와 요청 한도를 확인하세요.");
    let items=required(&data["data"]["items"])?.iter().take(20).filter_map(|b|{
        let title=html(txt(&b["title"]));
        let id=first(&[&val(&b["itemId"]),txt(&b["isbn13"]),txt(&b["isbn10"]),txt(&b["link"]),&title]).to_owned();
        let mut hit=Hit::identified(Yes24,id,&title)?;
        hit.put("series",&array(&b["series"]).iter().map(|s|html(txt(&s["seriesName"]))).find(|s|!s.is_empty()).unwrap_or(title));
        hit.put("writer",&html(txt(&b["author"])));
        hit.put("publisher",&html(txt(&b["publisher"])));
        hit.put("isbn",&first(&[txt(&b["isbn13"]),txt(&b["isbn10"])]).replace([' ','-'],""));
        let intro=html(txt(&b["contentDetail"]["bookIntroduction"]));
        let summary=html(txt(&b["contentDetail"]["bookSummary"]));
        let text=if intro==summary {intro} else {format!("{intro}\n\n{summary}")};
        hit.put("summary",&text);
        hit.link(txt(&b["link"]));hit.cover(txt(&b["cover"]));
        hit.date(txt(&b["publishDate"]));
        hit.positive("page_count",&b["pages"]);hit.score(&b["starScore"],10.);
        if b["adultYn"]=="Y" {hit.put("age_rating","19세 이상");}
        Some(hit)
    }).collect();
    Ok(Page::new(items,None))
}

fn munpia(term:&str,n:usize,c:&Client)->Result<Page> {
    let endpoint=url("https://www.munpia.com/api/v1/main/search",&[("query",term),("tab","ALL"),("sort","SIMILARITY"),
        ("novelType","ALL"),("finishedOnly","false"),("adultMode","true"),("page",&(n-1).to_string()),("size","20")]);
    let data=c.json(Munpia,&endpoint,&[("Referer","https://www.munpia.com/"),("Accept","application/json")])?;
    ensure!(data["code"]=="M000_00000","문피아 응답을 확인할 수 없습니다.");
    let items=required(&data["result"]["searchNovelTabDtos"])?.iter().take(20).filter_map(|b|{
        let title=html(txt(&b["title"]));
        let mut hit=Hit::identified(Munpia,numeric_id(&b["novelId"])?,&title)?;
        hit.link(&format!("https://www.munpia.com/novel/detail/{}",hit.id));
        hit.put("series",&title);
        for (k,raw) in [("writer","author"),("penciller","illustrator"),("summary","story")] {
            hit.put(k,&html(txt(&b[raw])));
        }
        hit.put("genre",&html(&list(["mainGenre","subGenre"].map(|key|txt(&b[key])).into_iter())));
        hit.put("tags",&html(&names(&b["tag"])));
        if let Ok(count)=val(&b["entryCount"]).parse::<u32>() {hit.put("volume_count",&count.to_string());}
        if let Some(adult)=b["adult"].as_bool() {hit.put("age_rating",if adult {"19세 이상"} else {"전체 이용가"});}
        if let Some(done)=b["finished"].as_bool() {hit.put("notes",if done {"완결"} else {"연재 중"});}
        if let Some(raw)=trusted(Munpia,txt(&b["coverUrl"])) && let Ok(mut link)=url::Url::parse(&raw) {
            if link.host_str().is_some_and(|s|s.starts_with("cdn")) && link.path().starts_with("/v2/files/cover/")
                && link.path().rsplit('/').next().is_some_and(slug) {
                link.set_path(&format!("{}.origin.",link.path()));
                hit.cover(link.as_str());
            }
            hit.cover(&raw);
        }
        Some(hit)
    }).collect();
    Ok(Page::new(items,None))
}

fn ridi(term:&str,n:usize,c:&Client)->Result<Page> {
    if n>10 {return Ok(Page::default());}
    let request=url("https://ridibooks.com/apps/search/search",&[("keyword",term),("adult_exclude","n"),("where","book"),
        ("where","author"),("what","instant"),("size","200"),("site","ridi-store")]);
    let referer=web::search_url(Ridi,term,n,&c.access.policy).context("검색원을 확인하세요.")?;
    let result=c.json(Ridi,&request,&[("Origin","https://ridibooks.com"),("Referer",&referer),("Accept","application/json")]);
    let data=match result {
        Ok(v) if v["book"]["books"].is_array()=>v,
        Ok(v) if !v["error"].is_null()=>anyhow::bail!("제공처의 응답 형식이 달라졌습니다."),
        Err(e) if !e.is::<http::Unavailable>() && !e.is::<http::Missing>()=>return Err(e),
        _=>return ridi_html(&c.get(Ridi,&referer,&[("Accept","text/html")])?),
    };
    let books=required(&data["book"]["books"])?;
    let items=books.iter().skip((n-1)*20).take(20).filter_map(|book|{
        let title=txt(&book["title"]);
        let mut h=Hit::identified(Ridi,numeric_id(&book["b_id"])?,title)?;
        h.put("series",title);
        h.put("writer",&names(&book["author"]));
        h.set("publisher",&book["publisher"]);
        h.link(&format!("https://ridibooks.com/books/{}",h.id));
        h.put("summary",&html(first(&[txt(&book["desc"]),txt(&book["synopsis"])])));
        h.put("genre",&list(["category_name","category_name2"].map(|k|txt(&book[k])).into_iter()));
        h.put("tags",&list(array(&book["tags_info"]).iter().map(|v|txt(&v["tag_name"]))));
        h.positive("volume_count",&book["book_count"]);
        h.score(&book["buyer_rating_score"],5.);
        let age=val(&book["age_limit"]);
        h.put("age_rating",if book["is_adult_only"]==true {"19세 이상"} else {first(&[&age,"전체 이용가"])});
        h.date(first(&[txt(&book["web_title_pub_date"]),txt(&book["publication_date"])]));
        for size in ["xxlarge","xlarge","large"] {h.cover(txt(&book["cover"][size]));}
        h.cover(txt(&book["cover"]));
        Some(h)
    }).collect();
    Ok(Page::new(items,Some(n*20<books.len() && n<10)))
}

fn ridi_html(body:&str)->Result<Page> {
    fn book(link:&str,title:&str)->Option<Hit> {
        let link=link.strip_prefix("https://ridibooks.com").unwrap_or(link);
        let code=link.strip_prefix("/books/")?.split(['?','#']).next()?.trim_end_matches('/');
        let mut h=Hit::identified(Ridi,numeric_id(&json!(code))?,title)?;
        h.put("series",title);
        h.link(&format!("https://ridibooks.com/books/{}",h.id));
        Some(h)
    }
    let doc=web::document(body)?;
    let mut items=Vec::new();
    let mut seen=HashSet::new();
    for script in doc.select(&Selector::parse("script[type='application/ld+json']").unwrap()) {
        let Ok(data)=serde_json::from_str::<Value>(&script.text().collect::<String>()) else {continue;};
        let entries=std::iter::once(&data).chain(array(&data)).chain(array(&data["@graph"]));
        for row in entries.flat_map(|v|std::iter::once(v).chain(array(&v["itemListElement"]))) {
            let b=if row["item"].is_object() {&row["item"]} else {row};
            let link=first(&[txt(&b["url"]),txt(&b["@id"])]);
            let title=html(first(&[txt(&b["name"]),txt(&b["headline"])]));
            let Some(mut h)=book(link,&title) else {continue;};
            if !seen.insert(h.id.clone()) {continue;}
            h.put("writer",&html(&names(&b["author"])));
            h.put("publisher",&html(&names(&b["publisher"])));
            h.put("summary",&html(txt(&b["description"])));
            h.put("isbn",&isbn(&b["isbn"]));
            h.date(txt(&b["datePublished"]));
            h.cover(first(&[txt(&b["image"]),txt(&b["image"][0]),txt(&b["image"]["url"])]));
            items.push(h);
            if items.len()==20 {return Ok(Page::new(items,None));}
        }
    }
    // Read only the book's own link, never a neighbouring card's image or title.
    let image=Selector::parse("img").unwrap();
    for anchor in doc.select(&Selector::parse("a[href^='/books/']").unwrap()) {
        let img=anchor.select(&image).next();
        let text=anchor.text().collect::<Vec<_>>().join(" ");
        let title=first(&[anchor.attr("title").unwrap_or_default(),img.and_then(|el|el.attr("alt")).unwrap_or_default(),
            anchor.attr("aria-label").unwrap_or_default(),&text]);
        let Some(mut h)=book(anchor.attr("href").unwrap_or_default(),title) else {continue;};
        if !seen.insert(h.id.clone()) {continue;}
        if let Some(img)=img {h.cover(img.attr("data-src").or_else(||img.attr("src")).unwrap_or_default());}
        items.push(h);
        if items.len()==20 {break;}
    }
    ensure!(!items.is_empty() || body.contains("검색 결과가 없습니다"),"사이트의 검색 결과 형식이 바뀌었거나 페이지를 읽을 수 없습니다.");
    // The public page already contains only the requested page.
    Ok(Page::new(items,None))
}

fn kmas(term:&str,n:usize,c:&Client)->Result<Page> {
    let params=form(&[("index","distribution"),("pageIndex",&n.to_string()),("recordCountPerPage","10"),
        ("grpField",""),("grpCd",""),("dtlSearch","N"),("sort","$relevance desc"),("before","Y"),("category","1"),
        ("target1","all"),("target2","all"),("target3","all"),("keyword",""),("keyword1",term),("kindOpr1","AND"),
        ("keyword2",""),("kindOpr2","AND"),("keyword3",""),("pusryStartDate",""),("pusryEndDate",""),
        ("pusryStartDateEnd",""),("pusryEndDateEnd",""),("fnshYn","A"),("ageGradCd",""),("pblcateYn","A")]);
    let referer=format!("https://www.kmas.or.kr/search/searchDetail?{params}");
    c.get(Kmas,&referer,&[("Accept-Language","ko-KR,ko;q=0.9")])?;
    let raw=c.text(Target::Source(Kmas),"https://www.kmas.or.kr/search/engin/callDetailApi.ajax",
        &[("Content-Type","application/x-www-form-urlencoded; charset=UTF-8"),("X-Requested-With","XMLHttpRequest"),
            ("Origin","https://www.kmas.or.kr"),("Referer",&referer),("Accept","application/json")],Some(params))?;
    let data:Value=serde_json::from_str(&raw).map_err(|_|anyhow::anyhow!("한국웹툰 검색 응답을 읽지 못했습니다."))?;
    if data["result"]=="fail" && data["resultMsg"]=="검색하신 조건에 해당하는 정보가 없습니다." {return Ok(Page::default());}
    ensure!(data["result"]=="success","한국웹툰 검색을 완료하지 못했습니다.");
    let books=required(&data["allDataObj"]["dataList"])?;
    let mut seen=HashSet::new();
    let items=books.iter().take(10).filter_map(|b|{
        let id=numeric_id(&b["MASTR_ID"])?;
        if val(&b["LIST_SE_CD"])!="1" || !seen.insert(id.clone()) {return None;}
        let title=html(first(&[txt(&b["TITLE_N"]),txt(&b["TITLE"])]));
        let mut h=Hit::identified(Kmas,id,&title)?;
        h.put("series",&title);
        for (key,name) in [("writer","SNTNC_WRITR_NM"),("penciller","PICTR_WRITR_NM"),("genre","MAIN_GENRE_CD_NM"),
            ("isbn","ISBN"),("age_rating","AGE_GRAD_NM")] {h.put(key,&html(txt(&b[name])));}
        h.put("publisher",&html(first(&[txt(&b["PLSCMPN_ID_NM"]),txt(&b["PLTFOM_CD_NM"])])));
        h.put("summary",&html(first(&[txt(&b["OUTLINE_N"]),txt(&b["OUTLINE"])])));
        h.date(&val(&b["PUSRY_BEGIN_DE"]));
        h.link(&format!("https://www.kmas.or.kr/search/detail/{}",h.id));
        let image=val(&b["FILE_IMAGE_ID"]);
        if !image.is_empty() {
            h.cover(&url("https://www.kmas.or.kr/common/file/atchmnflDownload.ajax",&[("fileImageId",&image)]));
        }
        h.put("format","Webtoon");h.put("language","ko");h.put("manga","No");
        h.put("notes",match txt(&b["FNSH_YN"]) {"Y"=>"완결","N"=>"연재 중",_=>""});
        Some(h)
    }).collect();
    let next=val(&data["pageInfo"]["totalRecordCount"]).parse::<usize>().map_or(books.len()==10,|total|n*10<total);
    Ok(Page::new(items,Some(next)))
}

pub(super) fn detail(hit:&mut Hit,c:&Client)->Result<()> {
    ensure!(hit.id.bytes().all(|c|c.is_ascii_digit()) && !hit.id.is_empty(),"도서 식별자를 확인하세요.");
    match hit.provider {
        Ridi=>{
            let body=c.get(Ridi,&format!("https://ridibooks.com/books/{}",hit.id),&[])?;
            ridi_detail(hit,&body);
        }
        Kmas=>{
            let body=c.get(Kmas,&format!("https://www.kmas.or.kr/search/detail/{}",hit.id),&[])?;
            kmas_detail(hit,&body);
        }
        _=>(),
    }
    Ok(())
}

fn ridi_detail(hit:&mut Hit,body:&str) {
    static DATE:LazyLock<Regex>=LazyLock::new(||Regex::new(
        r#"(?i)(?:"datePublished"\s*:\s*"|출간(?:일자?)?\s*[:：]?\s*)(\d{4}\s*[./-]\s*\d{1,2}\s*[./-]\s*\d{1,2})"#).unwrap());
    static POST:LazyLock<Regex>=LazyLock::new(||Regex::new(
        r"(\d{4}\s*[./-]\s*\d{1,2}\s*[./-]\s*\d{1,2}).{0,16}출간").unwrap());
    static ISBN:LazyLock<Regex>=LazyLock::new(||Regex::new(
        r#"(?i)(?:"isbn"\s*:\s*"|ISBN(?:-1[03])?\s*[:：]?\s*)([0-9X][0-9X -]{7,23})"#).unwrap());
    let clean=html(body);
    if let Some(m)=DATE.captures(body).or_else(||DATE.captures(&clean)).or_else(||POST.captures(&clean)) {
        hit.date(&m[1].replace(' ',""));
    }
    if let Some(m)=ISBN.captures(body).or_else(||ISBN.captures(&clean)) {hit.put("isbn",&isbn(&json!(m[1])));}
}

fn kmas_detail(hit:&mut Hit,body:&str) {
    fn field(el:ElementRef<'_>,css:&str)->String {
        el.select(&Selector::parse(css).unwrap()).next().map(|v|html(&v.inner_html())).unwrap_or_default()
    }
    let doc=Html::parse_document(body);
    if let Some(base)=doc.select(&Selector::parse(".detail-basic.with-img").unwrap()).next() {
        for row in base.select(&Selector::parse("dl").unwrap()) {
            let value=field(row,"dd");
            match field(row,"dt").as_str() {
                "글작가"=>hit.put("writer",&value),"그림작가"=>hit.put("penciller",&value),
                "연재매체"=>hit.put("publisher",&value),"대표장르"=>hit.put("genre",&value),
                "연재기간"=>{hit.date(&value);hit.put("notes",&format!("연재기간: {value}"));}
                _=>(),
            }
        }
        for group in doc.select(&Selector::parse(".detail-basic.with-fold").unwrap()) {
            if matches!(field(group,"h3").replace(' ',"").as_str(),"작품줄거리"|"줄거리") {hit.put("summary",&field(group,".detail-con"));}
        }
    }
}

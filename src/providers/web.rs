use super::*;
use super::http::{url,form,Target};
use Provider::*;
use scraper::{ElementRef,Html,Selector};
use url::Url;
use regex::Regex;
use std::sync::LazyLock;

fn origin(p:Provider)->Key {
    match p {
        Goodreads=>"https://www.goodreads.com",Kobo=>"https://www.kobo.com",Lubimy=>"https://lubimyczytac.pl",
        Amazon=>"https://www.amazon.com",_=>"",
    }
}

fn css(s:&str)->Selector {Selector::parse(s).expect("static selector")}

fn text(el:ElementRef<'_>)->String {el.text().flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ")}

fn field(el:ElementRef<'_>,s:&str)->String {el.select(&css(s)).next().map(text).unwrap_or_default()}

fn attr<'a>(el:ElementRef<'a>,s:&str,a:&str)->&'a str {
    el.select(&css(s)).next().and_then(|n|n.attr(a)).unwrap_or_default()
}

fn links(el:ElementRef<'_>,s:&str)->String {
    let values=el.select(&css(s)).take(40).map(text).collect::<Vec<_>>();
    list(values.iter().map(String::as_str))
}

fn validate(p:Provider,route:&str)->Option<(String,String)> {
    static GOOD:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^/book/show/([0-9]+)(?:[.-][^/]+)?/?$").unwrap());
    static LUB:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^/ksiazka/([0-9]+)(?:/[^/]+)?/?$").unwrap());
    static KOBO:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^/[a-z]{2}(?:/[a-z]{2})?/ebook/([^/]+)/?$").unwrap());
    static AMAZON:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^/(?:[^/]+/)?(?:dp|gp/product)/([0-9A-Za-z]{10})(?:/.*)?$").unwrap());
    let base=Url::parse(origin(p)).ok()?;
    let mut link=base.join(route).ok()?;
    if link.origin()!=base.origin() || !link.username().is_empty() || link.password().is_some() {return None;}
    let pattern=match p {Goodreads=>&GOOD,Lubimy=>&LUB,Kobo=>&KOBO,Amazon=>&AMAZON,_=>return None};
    let id=pattern.captures(link.path())?[1].to_owned();
    link.set_query(None);
    link.set_fragment(None);
    if p==Amazon {link.set_path(&format!("/dp/{id}"));}
    Some((id,link.into()))
}

fn document(source:&str)->Result<Html> {
    let body=Html::parse_document(source);
    let lead=field(body.root_element(),"title").to_lowercase();
    ensure!(!["just a moment","captcha","access denied","robot check","request blocked"].iter().any(|v|lead.contains(v))
        && body.select(&css("form[action*=captcha],#challenge-form")).next().is_none(),
        "사이트가 자동 요청을 허용하지 않았습니다.");
    Ok(body)
}

fn entries(p:Provider,body:&str,more:Option<bool>)->Result<Page> {
    let html=document(body)?;
    let root=html.root_element();
    let (container,link,writer,image,size)=match p {
        Goodreads=>("tr[itemtype$='/Book']","a.bookTitle","a.authorName","img.bookCover",20),
        Lubimy=>("div.book-card","a.book-card__title",".book-card__author","img.book-card__cover-image",10),
        Kobo=>("a[data-testid='title'], h2.product-field.title a","","[data-testid='contributors'] a","img",12),
        Amazon=>("div[data-asin][data-component-type='s-search-result'],div.s-result-item[data-asin]",
            "h2 a, a:has(h2), a.a-link-normal[href*='/dp/']","a.a-size-base, .s-title-instructions-style .a-row a","img.s-image",20),
        _=>anyhow::bail!("지원하지 않는 사이트입니다."),
    };
    let mut hits=vec![];
    let mut seen=HashSet::new();
    for el in root.select(&css(container)) {
        if hits.len()==20 {break;}
        let anchor=if link.is_empty() {el} else if let Some(a)=el.select(&css(link)).next() {a} else {continue;};
        let Some((id,url))=anchor.attr("href").and_then(|v|validate(p,v)) else {continue;};
        let title=if p==Amazon {field(el,"h2")} else {text(anchor)};
        let Some(mut h)=Hit::identified(p,id,&title) else {continue;};
        if !seen.insert(h.id.clone()) {continue;}
        h.link(&url);
        h.put("writer",&links(el,writer));
        h.cover(attr(el,image,"src"));
        if p==Amazon {
            let stars=field(el,".a-icon-alt");
            if let Some(value)=stars.split_whitespace().next() {h.score(&json!(value),5.);}
        }
        hits.push(h);
    }
    if hits.is_empty() {
        let content=text(root).to_lowercase();
        ensure!(["no results","of 0 results","niczego nie znaleźliśmy","did not match any products"].iter().any(|s|content.contains(s)),
            "사이트의 검색 결과 형식이 바뀌었거나 페이지를 읽을 수 없습니다.");
    }
    let next_button=root.select(&css(".next_page, .next-page, .s-pagination-next")).next();
    let next=more.unwrap_or_else(||next_button.map_or(hits.len()>=size,|v|!v.value().classes().any(|s|s.contains("disabled"))));
    Ok(Page::new(hits,Some(next)))
}

pub(super) fn page(p:Provider,term:&str,n:usize,c:&Client)->Result<Page> {
    let base=origin(p);
    let number=n.to_string();
    if p==Lubimy && n>1 {
        let body=form(&[("page",&number),("listId","ksiazki"),("phrase",term),("paginatorType","Standard")]);
        let resp=c.text(Target::Source(p),&format!("{base}/searcher/getNextResults/ksiazki"),
            &[("Content-Type","application/x-www-form-urlencoded"),("X-Requested-With","XMLHttpRequest")],Some(body))?;
        let data:Value=serde_json::from_str(&resp).map_err(|_|anyhow::anyhow!("다음 페이지를 불러오지 못했습니다."))?;
        ensure!(data["code"]=="OK","제공처가 다음 페이지를 반환하지 않았습니다.");
        let count=val(&data["data"]["count"]).parse::<usize>().context("검색 결과 수가 올바르지 않습니다.")?;
        if count==0 {return Ok(Page::default());}
        return entries(p,txt(&data["data"]["content"]),Some(n*10<count));
    }
    let request=match p {
        Goodreads=>url(&format!("{base}/search"),&[("q",term),("search_type","books"),("page",&number)]),
        Lubimy=>url(&format!("{base}/szukaj/ksiazki"),&[("phrase",term)]),
        Kobo=>{
            let opts=&c.access.policy.options;
            let mut path=format!("{base}/{}",opts[2]);
            let mut params=vec![("query",term),("fcmedia","Book"),("pageNumber",&number)];
            if opts[3]!="all" {path.push('/');path.push_str(&opts[3]);params.push(("fclanguages",&opts[3]));}
            url(&format!("{path}/search"),&params)
        }
        Amazon=>url(&format!("{base}/s"),&[("k",term),("i","stripbooks"),("page",&number)]),
        _=>anyhow::bail!("검색원을 확인하세요."),
    };
    entries(p,&c.get(p,&request,&[])?,None)
}

pub(super) fn detail(hit:&mut Hit,c:&Client)->Result<()> {
    let (id,endpoint)=validate(hit.provider,&hit.link).context("도서 상세 주소가 올바르지 않습니다.")?;
    ensure!(id==hit.id,"선택한 도서가 변경되었습니다.");
    let body=c.get(hit.provider,&endpoint,&[])?;
    let doc=document(&body)?;
    let root=doc.root_element();
    for tag in root.select(&css("script[type='application/ld+json']")) {
        let Ok(schema)=serde_json::from_str::<Value>(&tag.inner_html()) else {continue;};
        let book=std::iter::once(&schema).chain(array(&schema)).chain(array(&schema["@graph"]))
            .find(|v|matches!(txt(&v["@type"]),"Book"|"Audiobook"|"Product"));
        if let Some(b)=book {
            hit.put("writer",&names(&b["author"]));
            hit.put("publisher",&names(&b["publisher"]["name"]));
            hit.put("summary",&html(txt(&b["description"])));
            hit.set("isbn",&b["isbn"]);hit.positive("page_count",&b["numberOfPages"]);
            hit.put("language",language(txt(&b["inLanguage"])));
            hit.date(txt(&b["datePublished"]));
            hit.put("genre",&names(&b["genre"]));
            hit.cover(first(&[txt(&b["image"]),txt(&b["image"]["url"]),txt(&b["image"][0])]));
            hit.score(&b["aggregateRating"]["ratingValue"],if hit.provider==Lubimy {10.} else {5.});
            break;
        }
    }
    hit.cover(attr(root,"meta[property='og:image']","content"));
    if !hit.fields.contains_key("summary") {hit.put("summary",attr(root,"meta[name='description']","content"));}
    match hit.provider {
        Kobo=>{
            hit.put("writer",&links(root,".visible-contributors a, [data-testid='contributors'] a"));
            hit.put("summary",&field(root,"[data-full-synopsis], [itemprop='description']"));
            hit.put("series",&field(root,".product-sequence-field"));
            hit.put("genre",&list(root.select(&css("meta[property='genre'], meta[property='book:genre']")).filter_map(|v|v.attr("content"))));
            static POSITION:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\d+(?:\.\d+)?").unwrap());
            if let Some(number)=POSITION.find(&field(root,".sequenced-name-prefix")) {hit.put("volume",number.as_str());}
            for row in root.select(&css(".bookitem-secondary-metadata li")) {
                let row=text(row);
                let Some((name,value))=row.split_once(':') else {
                    if !hit.fields.contains_key("publisher") {hit.put("publisher",&row);}
                    continue;
                };
                match name.trim().to_lowercase().as_str() {
                    "publisher"=>hit.put("publisher",value),"pages"=>hit.positive("page_count",&json!(value.trim())),
                    "language"=>hit.put("language",language(value)),
                    "isbn"|"book id"=>hit.put("isbn",&isbn(&json!(value.trim()))),
                    "release date"=>english_date(hit,value),
                    _=>(),
                }
            }
        }
        Goodreads=>goodreads(hit,root),
        Lubimy=>{
            hit.put("series",&field(root,"a[href^='/cykl/']"));
            hit.put("publisher",attr(root,"[data-ga-book-publishers]","data-ga-book-publishers"));
            hit.put("summary",&field(root,".book__description"));
            hit.put("genre",&field(root,"a[href^='/ksiazki/k/'],a[href^='/gatunek/']"));
        }
        Amazon=>{
            hit.put("summary",&field(root,"#bookDescription_feature_div,#productDescription"));
            for row in root.select(&css("#detailBullets_feature_div li, #productDetails_detailBullets_sections1 tr")) {
                let value=text(row).replace(['\u{200e}','\u{200f}'],"");
                let key=field(row,".a-text-bold,th").trim_matches([' ',':','\u{200e}','\u{200f}']).to_lowercase();
                let body=value.split_once(':').map(|s|s.1.trim().to_owned()).unwrap_or_else(||field(row,"td"));
                match key.as_str() {
                    "isbn-13"|"isbn-10"=>hit.put("isbn",&isbn(&json!(body))),
                    "publisher"=>hit.put("publisher",&body),"language"=>hit.put("language",language(&body)),
                    "publication date"=>english_date(hit,&body),
                    "print length"|"paperback"|"hardcover"=>hit.positive("page_count",&json!(body.split_whitespace().next())),
                    _=>(),
                }
            }
        }
        _=>(),
    }
    Ok(())
}

fn english_date(hit:&mut Hit,value:&str) {
    if let Ok(d)=chrono::NaiveDate::parse_from_str(value.trim(),"%B %e, %Y") {hit.date(&d.to_string());}
    else {hit.date(value.trim());}
}

fn goodreads(hit:&mut Hit,root:ElementRef<'_>) {
    let Some(el)=root.select(&css("#__NEXT_DATA__")).next() else {return;};
    let Ok(data)=serde_json::from_str::<Value>(&el.inner_html()) else {return;};
    let Some(state)=data["props"]["pageProps"]["apolloState"].as_object() else {return;};
    let Some(book)=state.values().find(|v|v["__typename"]=="Book" && val(&v["legacyId"])==hit.id) else {return;};
    let details=&book["details"];
    let seq=&book["bookSeries"][0];
    if let Some(series)=state.get(txt(&seq["series"]["__ref"])) {hit.set("series",&series["title"]);}
    hit.set("volume",&seq["userPosition"]);
    hit.put("summary",&html(txt(&book["description"])));
    hit.put("genre",&list(array(&book["bookGenres"]).iter().map(|v|txt(&v["genre"]["name"]))));
    hit.put("isbn",first(&[txt(&details["isbn13"]),txt(&details["isbn"])]));
    hit.set("publisher",&details["publisher"]);
    hit.positive("page_count",&details["numPages"]);
    hit.cover(txt(&book["imageUrl"]));
    if let Some(d)=details["publicationTime"].as_i64().and_then(chrono::DateTime::from_timestamp_millis) {hit.date(&d.date_naive().to_string());}
    let credits=std::iter::once(&book["primaryContributorEdge"]).chain(array(&book["secondaryContributorEdges"]));
    for (key,role) in [("writer","Author"),("translator","Translator"),("penciller","Illustrator")] {
        hit.put(key,&list(credits.clone().filter(|v|v["role"]==role).filter_map(|v|state.get(txt(&v["node"]["__ref"])))
            .map(|v|txt(&v["name"]))));
    }
}

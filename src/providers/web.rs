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
        Amazon=>"https://www.amazon.com",Ridi=>"https://ridibooks.com",_=>"",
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

pub(super) fn document(source:&str)->Result<Html> {
    let body=Html::parse_document(source);
    let lead=field(body.root_element(),"title").to_lowercase();
    ensure!(!["just a moment","captcha","access denied","robot check","request blocked","challenged","attention required"].iter().any(|v|lead.contains(v))
        && body.select(&css("form[action*=captcha],#challenge-form,#challenge-error-text,#captcha,awswaf-captcha")).next().is_none(),
        "사이트가 자동 요청을 허용하지 않았습니다.");
    Ok(body)
}

fn amazon_author(el:ElementRef<'_>)->String {
    for line in el.select(&css(".a-row.a-size-base, .s-title-instructions-style .a-row")) {
        let row=text(line);
        for segment in row.split('|').map(str::trim) {
            if let Some(names)=segment.strip_prefix("by ") {
                return list(names.trim_end_matches("et al.").split(','));
            }
        }
    }
    links(el,"a.a-size-base[href*='/e/'], a.a-size-base[href*='field-author']")
}

fn entries(p:Provider,body:&str,more:Option<bool>)->Result<Page> {
    let html=document(body)?;
    let root=html.root_element();
    let (container,link,writer,image,size)=match p {
        Goodreads=>("tr[itemtype$='/Book'], #search-results-region .Book",
            "a.bookTitle, .Text__title3 a[href*='/book/show/']","a.authorName, .BookAuthors a.ContributorLink","img.bookCover, .Book__cover img",20),
        Lubimy=>("div.book-card","a.book-card__title",".book-card__author","img.book-card__cover-image",10),
        Kobo=>("[data-testid='search-result-widget'], a[data-testid='title'], h2.product-field.title a",
            "a[data-testid='title'], h2.product-field.title a","[data-testid='contributors'] a, [data-testid='authors'] a","img[data-testid='cover'], img",12),
        Amazon=>("div[data-component-type='s-search-result'],div.s-result-item[data-asin]",
            "h2 a, a:has(h2), a[href*='/dp/'], a[href*='/gp/product/']","","img.s-image",20),
        _=>anyhow::bail!("지원하지 않는 사이트입니다."),
    };
    let mut hits=vec![];
    let mut seen=HashSet::new();
    let anchors=css(link);
    for el in root.select(&css(container)) {
        if hits.len()==20 {break;}
        let Some((anchor,id,url))=std::iter::once(el).chain(el.select(&anchors)).find_map(|a|{
            let (id,url)=validate(p,a.attr("href")?)?;
            if p==Amazon && el.attr("data-asin").is_some_and(|asin|asin!=id) {return None;}
            Some((a,id,url))
        }) else {continue;};
        let title=if p==Amazon {field(el,"h2")} else {text(anchor)};
        let Some(mut h)=Hit::identified(p,id,&title) else {continue;};
        if !seen.insert(h.id.clone()) {continue;}
        h.link(&url);
        let author=if p==Amazon {amazon_author(el)} else {links(el,writer)};
        h.put("writer",&author);
        h.cover(attr(el,image,"src"));
        match p {
            Amazon=>{
                static STARS:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)\b([0-5](?:[.,]\d+)?)\s+out of 5 stars?\b").unwrap());
                let stars=field(el,".a-icon-alt");
                if let Some(value)=stars.split_whitespace().next() {h.score(&json!(value),5.);}
                if h.score.is_empty() && let Some(stars)=STARS.captures(&text(el)) {h.score(&json!(&stars[1]),5.);}
                let date=field(el,".a-row.a-size-base .a-color-secondary.a-text-normal");
                h.date(&date);
            }
            Kobo=>{
                h.put("summary",&field(el,"[data-testid='synopsis']"));
                h.put("series",&field(el,"dd[data-testid='series-product-type-and-number'] a"));
                h.date(&field(el,"[data-testid='book-card-pulication-year'],[data-testid='book-card-publication-year']"));
                h.put("language",language(&field(el,"[data-testid='book-card-language-iso']").to_ascii_lowercase()));
                kobo_stats(&mut h,el);
            }
            Goodreads=>{
                h.score(&json!(field(el,".BookStats__rating")),5.);
                let label=field(el,".Text__title4 a");
                if let Some((name,position))=label.trim_end_matches(')').rsplit_once(" (Series #") {
                    h.put("series",name);
                    h.put("volume",position);
                }
            }
            _=>(),
        }
        hits.push(h);
    }
    if hits.is_empty() {
        let content=text(root).to_lowercase();
        ensure!(["no results","of 0 results","niczego nie znaleźliśmy","did not match any products"].iter().any(|s|content.contains(s)),
            "사이트의 검색 결과 형식이 바뀌었거나 페이지를 읽을 수 없습니다.");
    }
    let next_button=root.select(&css(".next_page, .next-page, .s-pagination-next, [data-testid='next-page-button'], .Pagination__button[aria-label='Next']")).next();
    let next=more.unwrap_or_else(||next_button.map_or(hits.len()>=size,|v|v.attr("disabled").is_none()
        && v.attr("aria-disabled")!=Some("true") && !v.value().classes().any(|s|s.contains("disabled"))));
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
        if count==0 || data["data"]["content"].as_str().is_some_and(|s|s.trim().is_empty()) {return Ok(Page::default());}
        return entries(p,txt(&data["data"]["content"]),Some(n*10<count));
    }
    let request=search_url(p,term,n,&c.access.policy).context("검색원을 확인하세요.")?;
    entries(p,&c.get(p,&request,headers(p))?,None)
}

pub(crate) fn search_url(p:Provider,term:&str,n:usize,policy:&Policy)->Option<String> {
    let base=origin(p);
    let number=n.to_string();
    Some(match p {
        Ridi=>url(&format!("{base}/search"),&[("q",term),("adult_exclude","n"),("tab","COMIC"),("page",&number)]),
        Goodreads=>url(&format!("{base}/search"),&[("q",term),("search_type","books"),("page",&number)]),
        Lubimy=>url(&format!("{base}/szukaj/ksiazki"),&[("phrase",term)]),
        Kobo=>{
            let opts=&policy.options;
            let mut path=format!("{base}/{}",opts[2]);
            let mut params=vec![("query",term),("fcmedia","Book"),("pageNumber",&number)];
            if opts[3]!="all" {path.push('/');path.push_str(&opts[3]);params.push(("fclanguages",&opts[3]));}
            url(&format!("{path}/search"),&params)
        }
        Amazon=>{
            let mut pairs=vec![("k",term),("i","stripbooks")];
            if n>1 {pairs.push(("page",&number));}
            url(&format!("{base}/s"),&pairs)
        }
        _=>return None,
    })
}

fn headers(p:Provider)->&'static [(Key,&'static str)] {
    match p {
        Amazon|Goodreads=>&[("Accept","text/html,application/xhtml+xml"),("Accept-Language","en-US,en;q=0.9")],
        Kobo=>&[("Accept","text/html,application/xhtml+xml")],
        _=>&[],
    }
}

fn kobo_stats(hit:&mut Hit,root:ElementRef<'_>) {
    static POSITION:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\d+(?:\.\d+)?").unwrap());
    let label=attr(root,"[data-testid='rating'][aria-label], [data-testid='rating-read-only'][aria-label]","aria-label");
    if let Some(score)=POSITION.find(label).and_then(|v|v.as_str().parse::<f64>().ok()) {
        hit.score(&json!((score*100.).round()/100.),5.);
    }
    let sequence=field(root,"dt[data-testid='series-product-type-and-number'], .sequenced-name-prefix");
    let group=attr(root,"[role='group'][aria-label^='Book ']","aria-label");
    if let Some(number)=POSITION.find(first(&[&sequence,group])) {hit.put("volume",number.as_str());}
}

fn amazon_detail(hit:&mut Hit,root:ElementRef<'_>) {
    let authors=root.select(&css("#bylineInfo .author")).filter_map(|author|{
        let name=text(author);
        let (person,roles)=name.split_once('(')?;
        roles.to_lowercase().contains("author").then(||person.trim_end_matches([',',' ']).to_owned())
    }).collect::<Vec<_>>();
    hit.put("writer",&list(authors.iter().map(String::as_str)));
    let image="#landingImage, #imgBlkFront, #ebooksImgBlkFront";
    hit.cover(attr(root,image,"data-old-hires"));
    if let Ok(images)=serde_json::from_str::<Value>(attr(root,image,"data-a-dynamic-image"))
        && let Some(map)=images.as_object()
        && let Some((url,_))=map.iter().filter(|(url,_)|trusted(Amazon,url).is_some()).max_by_key(|(_,size)|size[0].as_u64()) {
        hit.cover(url);
    }
    hit.cover(attr(root,image,"src"));
    for section in root.select(&css("#bookDescription_feature_div, #productDescription")) {
        // Inline spans may split a word. Keep actual line breaks and omit
        // the expand/collapse controls outside the description.
        let content=section.select(&css(".a-expander-content")).next().unwrap_or(section);
        let description=html(&content.inner_html());
        if !description.is_empty() {
            hit.put("summary",&description);
            break;
        }
    }
    for row in root.select(&css("#detailBullets_feature_div li, #productDetails_detailBullets_sections1 tr")) {
        let value=text(row).replace(['\u{200e}','\u{200f}'],"");
        let key=field(row,".a-text-bold,th").trim_matches([' ',':','\u{200e}','\u{200f}']).to_lowercase();
        let body=value.split_once(':').map(|s|s.1.trim().to_owned()).unwrap_or_else(||field(row,"td"));
        match key.as_str() {
            "isbn-13"=>hit.put("isbn",&isbn(&json!(body))),
            "isbn-10" if get(&hit.fields,"isbn").len()!=13=>hit.put("isbn",&isbn(&json!(body))),
            "publisher"=>hit.put("publisher",&body),"language"=>hit.put("language",language(&body)),
            "publication date"=>hit.date(&body),
            "print length"|"paperback"|"hardcover"=>hit.positive("page_count",&json!(body.split_whitespace().next())),
            _=>(),
        }
    }
}

pub(super) fn detail(hit:&mut Hit,c:&Client)->Result<()> {
    let (id,endpoint)=validate(hit.provider,&hit.link).context("도서 상세 주소가 올바르지 않습니다.")?;
    ensure!(id==hit.id,"선택한 도서가 변경되었습니다.");
    let body=c.get(hit.provider,&endpoint,headers(hit.provider))?;
    let doc=document(&body)?;
    let root=doc.root_element();
    let previews=std::mem::take(&mut hit.covers);
    let mut recognized=false;
    for tag in root.select(&css("script[type='application/ld+json']")) {
        let Ok(schema)=serde_json::from_str::<Value>(&tag.text().collect::<String>()) else {continue;};
        let book=std::iter::once(&schema).chain(array(&schema)).chain(array(&schema["@graph"]))
            .find(|v|std::iter::once(&v["@type"]).chain(array(&v["@type"])).any(|kind|
                matches!(txt(kind),"Book"|"Audiobook") || hit.provider==Amazon && kind=="Product"));
        if let Some(b)=book {
            recognized=true;
            hit.put("writer",&names(&b["author"]));
            hit.put("publisher",&names(&b["publisher"]));
            hit.put("summary",&html(txt(&b["description"])));
            hit.set("isbn",&b["isbn"]);hit.positive("page_count",&b["numberOfPages"]);
            hit.put("language",language(txt(&b["inLanguage"])));
            hit.date(txt(&b["datePublished"]));
            let genre=names(&b["genre"]);
            if !genre.contains("://") {hit.put("genre",&genre);}
            hit.cover(first(&[txt(&b["image"]),txt(&b["image"]["url"]),txt(&b["image"][0])]));
            let rating=&b["aggregateRating"];
            let max=val(&rating["bestRating"]).parse().unwrap_or(if hit.provider==Lubimy {10.} else {5.});
            hit.score(&rating["ratingValue"],max);
            break;
        }
    }
    let marker=match hit.provider {
        Kobo=>"h1.product-field.title, [data-testid='book-metadata-details'], [data-testid='product-detail-book-about-details']",
        Amazon=>"#productTitle, #detailBullets_feature_div, #productDetails_detailBullets_sections1",
        Goodreads=>"[data-testid='bookTitle'], #__NEXT_DATA__",
        Lubimy=>"#container-book, [data-ga-book-publishers]",
        _=>anyhow::bail!("지원하지 않는 사이트입니다."),
    };
    ensure!(recognized || root.select(&css(marker)).next().is_some(),"도서 상세 정보를 찾을 수 없습니다.");
    if !hit.fields.contains_key("summary") {hit.put("summary",attr(root,"meta[name='description']","content"));}
    match hit.provider {
        Kobo=>{
            hit.put("writer",&links(root,".visible-contributors a, [data-testid='contributors'] a, [data-testid='book-metadata-details'] a[href*='/author/']"));
            if let Some(el)=root.select(&css("[data-full-synopsis], [itemprop='description'], [data-testid='rte-description-synopsis']")).next() {
                hit.put("summary",&html(&el.inner_html()));
            }
            hit.put("series",&field(root,".product-sequence-field, [data-testid='book-metadata-details'] a[href*='/series/']"));
            let categories=links(root,"[data-testid='categories-item-details'] a");
            let genres=list(root.select(&css("meta[property='genre'], meta[property='book:genre']")).filter_map(|v|v.attr("content")));
            hit.put("genre",first(&[&categories,&genres]));
            hit.cover(attr(root,"[data-testid='book-metadata-details'] img[data-testid='cover']","src"));
            kobo_stats(hit,root);
            let pages=field(root,"[data-testid='book-details-stat-Book'] > div > span");
            let pages=if pages.is_empty() {
                field(root,"[data-testid='book-details-stat-Book'], #about-this-book-widget .book-stats .column")
            } else {pages};
            hit.positive("page_count",&json!(pages.split_whitespace().next().unwrap_or_default().replace(',',"")));
            for row in root.select(&css(".bookitem-secondary-metadata li, [data-testid='product-detail-book-about-details'] li")) {
                let row=text(row);
                let Some((name,value))=row.split_once(':') else {
                    if !hit.fields.contains_key("publisher") {hit.put("publisher",&row);}
                    continue;
                };
                match name.trim().to_lowercase().as_str() {
                    "publisher"=>hit.put("publisher",value),"pages"=>hit.positive("page_count",&json!(value.trim())),
                    "imprint"=>hit.put("imprint",value),
                    "language"=>hit.put("language",language(value)),
                    "isbn"|"book id"=>hit.put("isbn",&isbn(&json!(value.trim()))),
                    "release date"=>hit.date(value),
                    _=>(),
                }
            }
        }
        Goodreads=>goodreads(hit,root),
        Lubimy=>{
            static VOLUME:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)\s*\(tom\s+([^)]+)\)\s*$").unwrap());
            let series=field(root,"a[href^='/cykl/']");
            if let Some(m)=VOLUME.captures(&series) {hit.put("volume",&m[1]);}
            hit.put("series",&VOLUME.replace(&series,""));
            hit.put("publisher",attr(root,"[data-ga-book-publishers]","data-ga-book-publishers"));
            if let Some(el)=root.select(&css(".book__description")).next() {
                hit.put("summary",&html(&el.inner_html()));
            }
            hit.put("genre",first(&[attr(root,"[data-ga-book-category]","data-ga-book-category"),
                &field(root,"a[href^='/ksiazki/k/'],a[href^='/gatunek/']")]));
        }
        Amazon=>amazon_detail(hit,root),
        _=>(),
    }
    hit.cover(attr(root,"meta[property='og:image']","content"));
    for image in previews {hit.cover(&image);}
    Ok(())
}

fn goodreads(hit:&mut Hit,root:ElementRef<'_>) {
    if let Some(el)=root.select(&css("[data-testid='description'] [data-testid='contentContainer']")).next() {
        hit.put("summary",&html(&el.inner_html()));
    }
    hit.put("genre",&links(root,"[data-testid='genresList'] a"));
    let pages=field(root,"[data-testid='pagesFormat']");
    hit.positive("page_count",&json!(pages.split_whitespace().next()));
    let Some(el)=root.select(&css("#__NEXT_DATA__")).next() else {return;};
    let Ok(data)=serde_json::from_str::<Value>(&el.text().collect::<String>()) else {return;};
    let Some(state)=data["props"]["pageProps"]["apolloState"].as_object() else {return;};
    let Some(book)=state.values().find(|v|v["__typename"]=="Book" && val(&v["legacyId"])==hit.id) else {return;};
    let details=&book["details"];
    hit.put("language",language(txt(&details["language"]["name"])));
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
    for (key,role) in [("writer","Author"),("translator","Translator"),("penciller","Illustrator"),("editor","Editor")] {
        hit.put(key,&list(credits.clone().filter(|v|v["role"]==role).filter_map(|v|state.get(txt(&v["node"]["__ref"])))
            .map(|v|txt(&v["name"]))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::http::{Request,check::Mock};

    #[test]
    fn kobo_desktop_and_mobile_cards_share_one_book_and_use_scoped_details()->Result<()> {
        let source=r#"<div data-testid="search-result-widget">
            <a data-testid="title" href="/us/en/ebook/sea">Sea</a>
            <a data-testid="title" href="/us/en/ebook/sea">Sea</a>
            <dd data-testid="authors"><a>Author</a></dd><img data-testid="cover" src="https://cdn.kobo.com/s.jpg">
            <dt data-testid="series-product-type-and-number">Book 1</dt>
            <dd data-testid="series-product-type-and-number"><a>Coast</a></dd>
            <div data-testid="rating" aria-label="Rated 4.529 out of 5 stars"></div>
            <div data-testid="book-card-language-iso">EN</div></div>
            <button data-testid="next-page-button">Next</button>"#;
        let mut page=entries(Kobo,source,None)?;
        assert!(page.next && page.items.len()==1);
        let mut h=page.items.pop().unwrap();
        assert_eq!(h.fields["writer"],"Author");
        assert_eq!(h.fields["series"],"Coast");
        assert_eq!(h.fields["language"],"en");
        assert_eq!(h.fields["rating"],"9.1");
        let fetch=Mock(|_:&Request|Ok(r#"<main>
            <div data-testid="book-metadata-details">
                <a href="/us/en/author/sea">Author</a><img data-testid="cover" src="https://cdn.kobo.com/l.jpg">
            </div>
            <div data-testid="rte-description-synopsis"><p>Original</p><p>Synopsis</p></div>
            <div data-testid="book-details-stat-Book"><svg><title>Book</title></svg><div><span>1,620</span><p>Pages</p></div></div>
            <ul data-testid="product-detail-book-about-details">
                <li>Release date: <span>Aug 26, 2003</span></li><li>Publisher: <span>Press</span></li>
                <li>ISBN: <span>9781101658055</span></li></ul>
            <a href="/us/en/author/other">Unrelated</a></main>"#.into()));
        let access=Access::read(&Value::Null);
        detail(&mut h,&Client{access:&access,transport:&fetch,cancel:&AtomicBool::new(false)})?;
        assert_eq!((&*h.fields["isbn"],&*h.fields["page_count"],&*h.fields["publisher"]),("9781101658055","1620","Press"));
        assert_eq!((&*h.fields["writer"],&*h.fields["volume"],&*h.fields["year"]),("Author","1","2003"));
        assert_eq!(h.fields["summary"],"Original\nSynopsis");
        assert_eq!(h.covers,["https://cdn.kobo.com/l.jpg","https://cdn.kobo.com/s.jpg"]);
        Ok(())
    }

    #[test]
    fn parses_goodreads_cards_and_ignores_unrelated_book_links()->Result<()> {
        let source=r#"<div id="search-results-region"><div class="Book">
            <div class="Book__cover"><img src="https://m.media-amazon.com/s.jpg"></div>
            <span class="Text__title4"><a>Sky (Series #2)</a></span>
            <span class="Text__title3"><a href="/book/show/53">Rain</a></span>
            <span class="BookAuthors"><a class="ContributorLink">Kim</a></span>
            <span class="BookStats__rating">4.25</span>
        </div><a class="Pagination__button" aria-label="Next"></a></div>
        <a href="/book/show/54">Not a result</a>"#;
        let page=entries(Goodreads,source,None)?;
        assert!(page.next && page.items.len()==1);
        let f=&page.items[0].fields;
        assert_eq!((&*f["title"],&*f["series"],&*f["volume"],&*f["writer"],&*f["rating"]),("Rain","Sky","2","Kim","8.5"));
        Ok(())
    }

    #[test]
    fn goodreads_details_stay_with_the_selected_book_and_keep_credit_roles()->Result<()> {
        let state=json!({"props":{"pageProps":{"apolloState":{
            "other":{"__typename":"Book","legacyId":50,"description":"Unrelated"},
            "book":{"__typename":"Book","legacyId":51,"description":"First<br>Second",
                "primaryContributorEdge":{"role":"Author","node":{"__ref":"writer"}},
                "secondaryContributorEdges":[{"role":"Editor","node":{"__ref":"editor"}}],
                "details":{"isbn13":"9780306406157","numPages":304}},
            "writer":{"name":"Lee"},"editor":{"name":"Kim"}
        }}}});
        let access=Access::read(&Value::Null);
        let fetch=Mock(|_:&Request|Ok(format!(r#"<script id="__NEXT_DATA__">{state}</script>"#)));
        let c=Client{access:&access,cancel:&AtomicBool::new(false),transport:&fetch};
        let mut h=Hit::identified(Goodreads,"51".into(),"Sea").unwrap();
        h.link("https://www.goodreads.com/book/show/51");
        detail(&mut h,&c)?;
        let draft=h.edits(Media::Comic,"Sea",&access.policy,true);
        assert_eq!((&*draft["writer"],&*draft["editor"],&*draft["summary"]),("Lee","Kim","First\nSecond"));
        assert_eq!((&*draft["isbn"],&*draft["page_count"]),("9780306406157","304"));
        Ok(())
    }

    #[test]
    fn amazon_description_keeps_inline_words_and_excludes_the_expand_button() {
        let mut hit=Hit::new(Amazon,"Rain");
        let doc=Html::parse_document(r#"<div id="bookDescription_feature_div">
            <div class="a-expander-content"><p>In the <i>rai</i>n, <b>again</b>.<br>다음 줄</p><p>끝.</p></div>
            <a class="a-expander-header"><span class="a-expander-prompt">Read more</span></a>
            </div>"#);
        amazon_detail(&mut hit,doc.root_element());
        assert_eq!(hit.fields["summary"],"In the rain, again.\n다음 줄\n끝.");
        let doc=Html::parse_document(r#"<div id="productDescription">한<span>글</span> 소개</div>"#);
        amazon_detail(&mut hit,doc.root_element());
        assert_eq!(hit.fields["summary"],"한글 소개");
    }

    #[test]
    fn amazon_uses_the_matching_product_and_skips_format_and_series_links()->Result<()> {
        let original=r#"<div data-component-type="s-search-result"><a href="/dp/B000000001"></a><h2><span>Example</span></h2><span>4.5 out of 5 stars</span>"#;
        let page=entries(Amazon,original,None)?;
        assert_eq!(page.items[0].id,"B000000001");
        assert_eq!(page.items[0].fields["rating"],"9");
        let source=r#"<div data-asin="B0TEST1234" data-component-type="s-search-result">
            <a class="a-link-normal" href="/dp/B000123456">Other</a>
            <a href="/Rain/dp/B0TEST1234/ref=sr"><h2><span>Rain</span></h2></a>
            <div class="a-row a-size-base"><a>Book 1 of 2</a> | <span>by</span>
                <span>Kim</span><span>,</span><span>Lee</span><span>, et al.</span> | May 6, 2001</div>
            <a class="a-size-base">Paperback</a></div>"#;
        let p=entries(Amazon,source,None)?;
        assert_eq!(p.items[0].link,"https://www.amazon.com/dp/B0TEST1234");
        assert_eq!(p.items[0].fields["writer"],"Kim, Lee");
        Ok(())
    }

    #[test]
    fn manual_search_opens_only_public_catalogs_and_encodes_the_original_query() {
        let policy=Policy::read(&json!({"api_keys":{"google":"fixture","hardcover":"fixture"}}));
        for source in ALL {
            let query="달 & 별?page=4#01";
            let link=search_url(source,query,1,&policy);
            assert_eq!(link.is_some(),matches!(source,Ridi|Goodreads|Kobo|Lubimy|Amazon));
            if let Some(link)=link {
                assert!(!link.contains("fixture"));
                let url=Url::parse(&link).unwrap();
                assert_eq!(url.origin(),Url::parse(origin(source)).unwrap().origin());
                assert!(url.query_pairs().any(|(_,value)|value==query));
            }
        }
    }
}

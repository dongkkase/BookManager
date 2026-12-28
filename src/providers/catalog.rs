use super::*;
use super::http::{url,Target};
use Provider::*;
use regex::Regex;
use std::sync::LazyLock;

pub(super) fn page(p:Provider,term:&str,media:Media,page:usize,c:&Client)->Result<Page> {
    match p {
        OpenLibrary=>open_library(term,page,c),Itunes=>itunes(term,media,page,c),
        Hardcover=>hardcover(term,page,c),Ranobe=>ranobe(term,media,page,c),
        MangaBaka=>mangabaka(term,media,page,c),Google=>google(term,page,c),
        _=>anyhow::bail!("지원하지 않는 서지 서비스입니다."),
    }
}

fn open_library(term:&str,n:usize,c:&Client)->Result<Page> {
    let fields="key,title,author_name,cover_i,first_publish_year,subject,ratings_average,editions,editions.key,editions.title,editions.publisher,editions.isbn,editions.language,editions.cover_i,editions.publish_date";
    let endpoint=url("https://openlibrary.org/search.json",&[("q",term),("page",&n.to_string()),("limit","20"),("fields",fields)]);
    let data=c.json(OpenLibrary,&endpoint,&[])?;
    let id=|s:&str,end|s.strip_prefix("OL").and_then(|s|s.strip_suffix(end)).is_some_and(|s|!s.is_empty() && s.bytes().all(|v|v.is_ascii_digit()));
    let items=required(&data["docs"])?.iter().take(20).filter_map(|book|{
        let key=txt(&book["key"]).trim_start_matches("/works/");
        if !id(key,'W') {return None;}
        let edition=&book["editions"]["docs"][0];
        let code=txt(&edition["key"]).strip_prefix("/books/").filter(|s|id(s,'M'));
        let mut h=Hit::identified(OpenLibrary,code.unwrap_or(key).into(),first(&[txt(&edition["title"]),txt(&book["title"])]))?;
        h.link(&format!("https://openlibrary.org/{}/{}",if code.is_some() {"books"} else {"works"},h.id));
        h.put("writer",&names(&book["author_name"]));
        h.put("publisher",&names(&edition["publisher"]));
        h.put("isbn",&isbn(&edition["isbn"]));
        h.put("language",language(txt(&edition["language"][0])));
        if let Some(cover)=numeric_id(&edition["cover_i"]).or_else(||numeric_id(&book["cover_i"])) {
            h.cover(&format!("https://covers.openlibrary.org/b/id/{cover}-L.jpg"));
        }
        let subjects=list(array(&book["subject"]).iter().take(10).map(txt));
        h.put("genre",&subjects);
        h.put("tags",&subjects);
        h.date(first(&[txt(&edition["publish_date"][0]),txt(&edition["publish_date"]),&val(&book["first_publish_year"])]));
        h.score(&book["ratings_average"],5.);
        Some(h)
    }).collect();
    Ok(Page::new(items,data["numFound"].as_u64().map(|total|total>n as u64*20)))
}

fn itunes(term:&str,media:Media,n:usize,c:&Client)->Result<Page> {
    if n>1 {return Ok(Page::default());}
    let opts=&c.access.policy.options;
    let audio=media==Media::Audio;
    let kind=if audio {"audiobook"} else {"ebook"};
    let endpoint=url("https://itunes.apple.com/search",&[("term",term),("country",&opts[0]),("media",kind),("entity",kind),("limit","20")]);
    let data=c.json(Itunes,&endpoint,&[])?;
    let items=required(&data["results"])?.iter().take(20).filter_map(|row|{
        if row[if audio {"wrapperType"} else {"kind"}]!=kind {return None;}
        let group=if audio {"collection"} else {"track"};
        let title=txt(&row[&format!("{group}Name")]);
        let mut h=Hit::identified(Itunes,numeric_id(&row[&format!("{group}Id")])?,title)?;
        if audio {h.put("album",title);}
        h.link(txt(&row[&format!("{group}ViewUrl")]));
        h.set("writer",&row["artistName"]);
        h.put("summary",&html(txt(&row["description"])));
        let genre=list(array(&row["genres"]).iter().map(txt).filter(|s|*s!="Books"));
        for key in ["genre","tags"] {h.put(key,first(&[&genre,txt(&row["primaryGenreName"])]));}
        let cover=first(&[txt(&row["artworkUrl100"]),txt(&row["artworkUrl60"])]);
        if opts[1]!="standard" {
            static SIZE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)/\d+x\d+(?:bb)?(?:-\d+)?\.(jpg|png)(\?|$)").unwrap());
            h.cover(&SIZE.replace(cover,"/1200x1200bb.$1$2"));
        }
        h.cover(cover);
        h.date(txt(&row["releaseDate"]));
        h.score(&row["averageUserRating"],5.);
        Some(h)
    }).collect();
    Ok(Page::new(items,Some(false)))
}

fn hardcover(term:&str,n:usize,c:&Client)->Result<Page> {
    let auth=format!("Bearer {}",c.access.get("hardcover"));
    let query=r#"query BookManagerSearch($q:String!, $page:Int!) { search(query:$q, query_type:"Book", page:$page, per_page:20) { error results } }"#;
    let data=c.post(Target::Source(Hardcover),"https://api.hardcover.app/v1/graphql",&[("Authorization",&auth)],
        json!({"query":query,"variables":{"q":term,"page":n}}))?;
    let errors=array(&data["errors"]).iter().chain([&data["error"],&data["data"]["search"]["error"]])
        .filter(|v|!matches!(v,Value::Null|Value::Bool(false)) && v.as_str().is_none_or(|s|!s.trim().is_empty()))
        .map(|v|v.to_string().to_ascii_lowercase()).collect::<Vec<_>>();
    if !errors.is_empty() {
        let reason=errors.join(" ");
        if ["too many","throttl","rate limit","rate_limit"].iter().any(|v|reason.contains(v)) {anyhow::bail!("호출 한도에 도달했습니다.");}
        if ["token","auth","denied","forbidden","invalid key","scope"].iter().any(|v|reason.contains(v)) {anyhow::bail!("인증에 실패했습니다.");}
        anyhow::bail!("Hardcover 요청에 실패했습니다.");
    }
    let raw=&data["data"]["search"]["results"];
    let decoded:Value;
    let result=if let Some(s)=raw.as_str() {
        decoded=serde_json::from_str(s).map_err(|_|anyhow::anyhow!("Hardcover 응답을 읽지 못했습니다."))?;
        &decoded
    } else {raw};
    let items=required(&result["hits"])?.iter().take(20).filter_map(|entry|{
        let b=&entry["document"];
        let mut h=Hit::identified(Hardcover,numeric_id(&b["id"])?,txt(&b["title"]))?;
        let key=txt(&b["slug"]);
        h.link(&format!("https://hardcover.app/books/{}",if slug(key) {key} else {&h.id}));
        h.set("series",&b["series_names"][0]);
        if h.fields.contains_key("series") {
            let v=val(&b["featured_series_position"]);
            if let Ok(n)=v.parse::<f64>() && n>0. && n.is_finite() {h.put("volume",&n.to_string());}
        }
        h.put("writer",&names(&b["author_names"]));
        h.put("summary",&html(txt(&b["description"])));
        h.put("isbn",&isbn(&b["isbns"]));
        h.cover(txt(&b["image"]["url"]));
        h.put("genre",&names(&b["genres"]));h.put("tags",&names(&b["tags"]));
        h.positive("page_count",&b["pages"]);
        h.date(&val(&b["release_year"]));h.score(&b["rating"],5.);
        Some(h)
    }).collect();
    Ok(Page::new(items,result["found"].as_u64().map(|v|v>n as u64*20)))
}

fn ranobe(term:&str,media:Media,n:usize,c:&Client)->Result<Page> {
    let page=n.to_string();
    let mut params=vec![("q",term),("page",&page),("limit","20"),("sort","Relevance desc")];
    if media==Media::Audio {params.push(("rf","audio"));}
    let data=c.json(Ranobe,&url("https://ranobedb.org/api/v0/releases",&params),&[])?;
    let total=data["totalPages"].as_u64();
    if total.is_some_and(|total|n as u64>total) || data["currentPage"].as_u64().is_some_and(|v|v!=n as u64) {
        return Ok(Page::default());
    }
    let items=required(&data["releases"])?.iter().take(20).filter_map(|b|{
        if b["hidden"]==true {return None;}
        let mut h=Hit::identified(Ranobe,numeric_id(&b["id"])?,txt(&b["title"]))?;
        h.link(&format!("https://ranobedb.org/release/{}",h.id));
        h.put("summary",&html(txt(&b["description"])));
        h.put("isbn",&isbn(&b["isbn13"]));
        h.positive("page_count",&b["pages"]);
        let file=txt(&b["image"]["filename"]);
        if let Some((stem,ext))=file.rsplit_once('.') && slug(stem) && matches!(ext,"jpg"|"jpeg"|"png"|"webp"|"avif") {
            h.cover(&format!("https://images.ranobedb.org/{file}"));
        }
        h.put("language",language(txt(&b["lang"])));
        h.date(first(&[txt(&b["release_date_parsed"]),&val(&b["release_date"])]));
        Some(h)
    }).collect();
    Ok(Page::new(items,total.map(|v|v>n as u64)))
}

fn google(term:&str,n:usize,c:&Client)->Result<Page> {
    let endpoint=url("https://www.googleapis.com/books/v1/volumes",&[("q",term),("startIndex",&((n-1)*20).to_string()),
        ("maxResults","20"),("key",c.access.get("google"))]);
    let data=c.json(Google,&endpoint,&[])?;
    ensure!(data["error"].is_null(),"Google Books 검색을 처리하지 못했습니다. 키와 한도를 확인하세요.");
    if data["totalItems"]==0 {return Ok(Page::default());}
    let items=required(&data["items"])?.iter().take(20).filter_map(|book|{
        let b=&book["volumeInfo"];
        let mut h=Hit::identified(Google,val(&book["id"]),txt(&b["title"]))?;
        h.set("series",&b["title"]);h.put("writer",&names(&b["authors"]));
        h.set("publisher",&b["publisher"]);h.put("isbn",&isbn(&b["industryIdentifiers"]));
        h.put("summary",&html(txt(&b["description"])));
        h.link(txt(&b["infoLink"]));
        if h.link.is_empty() && slug(&h.id) {h.link(&format!("https://books.google.com/books?id={}",h.id));}
        for key in ["extraLarge","large","medium","thumbnail","smallThumbnail"] {h.cover(txt(&b["imageLinks"][key]));}
        for key in ["genre","tags"] {h.put(key,&names(&b["categories"]));}
        h.score(&b["averageRating"],5.);h.date(txt(&b["publishedDate"]));
        h.set("language",&b["language"]);h.positive("page_count",&b["pageCount"]);
        Some(h)
    }).collect();
    Ok(Page::new(items,data["totalItems"].as_u64().map(|v|v>n as u64*20)))
}

// Some volumes expose a rating only in the public book page. Fetch it on
// selection, using the volume ID and never the API key or a response URL.
pub(super) fn google_rating(hit:&mut Hit,c:&Client)->Result<()> {
    use scraper::{Html,Selector};
    static STAR:LazyLock<Selector>=LazyLock::new(||Selector::parse(r#"[itemprop~="starRating" i]"#).unwrap());
    static VALUE:LazyLock<Selector>=LazyLock::new(||Selector::parse(r#"[itemprop~="ratingValue" i]"#).unwrap());
    static RATING:LazyLock<Regex>=LazyLock::new(||Regex::new(
        r"(?i)(?:^|\s)([0-5](?:[.,]\d+)?)\s*(?:/\s*5|out\s+of\s+5|stars?\b|점|개|$)").unwrap());
    if !slug(&hit.id) || !get(&hit.fields,"rating").is_empty() {return Ok(());}
    let endpoint=url("https://books.google.com/books",&[("id",&hit.id)]);
    let body=c.get(Google,&endpoint,&[])?;
    let page=Html::parse_document(&body);
    for star in page.select(&STAR) {
        for el in star.select(&VALUE).chain(std::iter::once(star)) {
            let text=el.text().collect::<Vec<_>>().join(" ");
            for s in [el.attr("content"),el.attr("value"),el.attr("aria-label"),el.attr("title"),Some(text.as_str())].into_iter().flatten() {
                let value=s.rsplit("만점에").next().unwrap_or_default().trim();
                if let Some(m)=RATING.captures(value) {
                    hit.score(&json!(&m[1]),5.);
                    if !hit.score.is_empty() {return Ok(());}
                }
            }
        }
    }
    Ok(())
}

fn mangabaka(term:&str,media:Media,n:usize,c:&Client)->Result<Page> {
    if n>600 || media==Media::Audio {return Ok(Page::default());}
    let kinds:&[&str]=if media==Media::Comic {&["manga","manhwa","manhua","oel","other"]} else {&["novel"]};
    let page=n.to_string();
    let mut params=vec![("q",term),("page",&page),("limit","20"),("sort_by","relevance_desc")];
    for kind in kinds {params.push(("type",kind));}
    let data=c.json(MangaBaka,&url("https://api.mangabaka.org/v1/series/search",&params),&[])?;
    ensure!(data["status"]!=429,"MangaBaka 호출 한도에 도달했습니다.");
    let pagination=&data["pagination"];
    ensure!(data["status"]==200 && pagination["page"]==n && pagination["limit"]==20
        && pagination.get("next").is_some_and(|v|v.is_null() || v.is_string()),"MangaBaka 페이지 응답이 올바르지 않습니다.");
    let lang=if term.chars().any(|c|matches!(c,'가'..='힣')) {"ko"}
        else if term.chars().any(|c|matches!(c,'\u{3040}'..='\u{30ff}')) {"ja"} else {"en"};
    let items=required(&data["data"])?.iter().take(20).filter_map(|b|{
        if b["state"]!="active" || !kinds.contains(&txt(&b["type"])) {return None;}
        let titles=array(&b["titles"]);
        let mut title="";
        for l in [lang,"en","ja-Latn",txt(&b["original_language"])] {
            let choices=titles.iter().filter(|s|s["language"]==l && !txt(&s["title"]).is_empty());
            if let Some(value)=choices.clone().find(|s|s["is_primary"]==true).or_else(||choices.into_iter().next()) {
                title=txt(&value["title"]);break;
            }
        }
        let title=first(&[title,txt(&b["title"]),txt(&b["romanized_title"]),txt(&b["native_title"]),txt(&b["titles"][0]["title"])]);
        let mut h=Hit::identified(MangaBaka,numeric_id(&b["id"])?,title)?;
        h.put("series",title);
        h.aliases=titles.iter().take(24).map(|v|plain(txt(&v["title"]),2048)).collect();
        h.link(txt(&b["canonical_url"]));
        if h.link.is_empty() {h.link(&format!("https://mangabaka.org/{}",h.id));}
        h.put("writer",&names(&b["authors"]));h.put("penciller",&names(&b["artists"]));
        h.put("publisher",&list(array(&b["publishers"]).iter().filter(|p|p["type"]=="Original").map(|p|txt(&p["name"]))));
        h.put("summary",&html(txt(&b["description"])));
        h.cover(&txt(&b["cover"]["url_template"]).replace("{width}","960").replace("{format}","jpg"));
        h.cover(txt(&b["cover"]["x350"]["x2"]));h.cover(txt(&b["cover"]["raw"]["url"]));
        for (k,genre) in [("genre",true),("tags",false)] {
            let value=if let Some(tags)=b["tags_v2"].as_array() {
                list(tags.iter().filter(|t|(t["is_genre"]==true)==genre).map(|t|txt(&t["name"])))
            } else {names(&b[if genre {"genres"} else {"tags"}])};
            h.put(k,&value);
        }
        let date=txt(&b["published"]["start_date"]);
        if b["published"]["start_date_is_estimated"]==true {h.date(date.get(..4).unwrap_or_default());}
        else {h.date(first(&[date,&val(&b["year"])]));}
        h.positive("volume_count",&b["final_volume"]);
        h.score(&b["rating"],100.);
        Some(h)
    }).collect();
    Ok(Page::new(items,Some(n<600 && !txt(&pagination["next"]).is_empty())))
}

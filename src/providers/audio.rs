use super::*;
use super::http::url;
use Provider::*;

fn domain(region:&str)->&str {
    match region {"us"=>"com","uk"=>"co.uk","jp"=>"co.jp","au"=>"com.au",_=>region}
}

fn asin(text:&str)->bool {text.len()==10 && text.bytes().all(|c|c.is_ascii_alphanumeric())}

fn detail(p:Provider,id:&str,data:&Value,region:&str)->Option<Hit> {
    let mut hit=Hit::identified(p,id.to_owned(),&html(txt(&data["title"])))?;
    hit.link(&format!("https://www.audible.{}/pd/{id}",domain(region)));
    hit.put("album",&hit.title.clone());
    hit.put("writer",&names(&data["authors"]));
    hit.put("narrator",&names(&data["narrators"]));
    if p==Audible {
        hit.put("publisher",&html(txt(&data["publisher_name"])));
        hit.put("summary",&html(first(&[txt(&data["publisher_summary"]),txt(&data["merchandising_summary"])])));
        hit.put("series",&html(txt(&data["series"][0]["title"])));
        hit.set("volume",&data["series"][0]["sequence"]);
        hit.date(txt(&data["release_date"]));
        hit.put("tags",&names(&data["thesaurus_subject_keywords"]));
        hit.score(&data["rating"]["overall_distribution"]["average_rating"],5.);
        if let Some(map)=data["product_images"].as_object() {
            let mut urls=map.iter().collect::<Vec<_>>();
            urls.sort_by_key(|(n,_)|std::cmp::Reverse(n.parse::<u32>().unwrap_or_default()));
            for (_,link) in urls {hit.cover(txt(link));}
        }
    } else {
        hit.put("publisher",&html(txt(&data["publisherName"])));
        hit.put("summary",&html(first(&[txt(&data["summary"]),txt(&data["description"])])));
        hit.set("series",&data["seriesPrimary"]["name"]);
        hit.set("volume",&data["seriesPrimary"]["position"]);
        hit.set("isbn",&data["isbn"]);
        hit.cover(txt(&data["image"]));
        hit.date(txt(&data["releaseDate"]));
        for (k,genre) in [("genre",true),("tags",false)] {
            hit.put(k,&list(array(&data["genres"]).iter().filter(|entry|(entry["type"]=="genre")==genre).map(|v|txt(&v["name"]))));
        }
        hit.score(&data["rating"],5.);
    }
    Some(hit)
}

pub(super) fn page(p:Provider,term:&str,n:usize,c:&Client)->Result<Page> {
    if p==Libro {return libro(term,n,c);}
    let region=&c.access.policy.options[4];
    let direct=asin(term) && term[..1].eq_ignore_ascii_case("B") && term.as_bytes()[1].is_ascii_digit();
    if direct && n!=1 {return Ok(Page::default());}
    let mut items=vec![];
    let mut ids=vec![];
    let mut seen=HashSet::new();
    let mut next=false;
    if direct && p==AudNexus {ids.push(term.to_ascii_uppercase());}
    else {
        let mut base=format!("https://api.audible.{}/1.0/catalog/products",domain(region));
        let offset=(n-1).to_string();
        let mut params=vec![("response_groups","contributors,product_desc,product_attrs,media,rating,series"),("image_sizes","500,1024")];
        if direct {base.push('/');base.push_str(&term.to_ascii_uppercase());}
        else {params.extend([("keywords",term),("num_results","20"),("page",&offset),("products_sort_by","Relevance"),("content_type","Product")]);}
        let data=c.json(p,&url(&base,&params),&[])?;
        let books=if direct {std::slice::from_ref(data.get("product").context("오디오북 정보가 없습니다.")?)}
            else {required(&data["products"])?};
        next=!direct && data["total_results"].as_u64().map_or(books.len()>=20,|total|n as u64*20<total);
        for data in books.iter().take(20) {
            let id=txt(&data["asin"]);
            if !asin(id) || !seen.insert(id.to_owned()) {continue;}
            if p==AudNexus {ids.push(id.to_owned());}
            else if let Some(hit)=detail(p,id,data,region) {items.push(hit);}
        }
    }
    for id in ids {
        let url=url(&format!("https://api.audnex.us/books/{id}"),&[("region",region)]);
        match c.json(p,&url,&[]) {
            Ok(data)=>{
                ensure!(txt(&data["asin"]).eq_ignore_ascii_case(&id),"요청한 오디오북과 상세 정보가 일치하지 않습니다.");
                items.push(detail(p,&id,&data,region).context("오디오북 상세 정보가 없습니다.")?);
            }
            Err(e) if e.is::<http::Missing>()=>continue,
            Err(e)=>return Err(e),
        }
    }
    Ok(Page::new(items,Some(next)))
}

fn libro(term:&str,n:usize,c:&Client)->Result<Page> {
    let endpoint=url("https://libro.fm/api/v12/explore/search",&[("q",term),("page",&n.to_string()),("searchby","all")]);
    let data=c.json(Libro,&endpoint,&[])?;
    let results=&data["audiobook_collection"];
    let rows=required(&results["audiobooks"])?;
    let mut seen=HashSet::new();
    let items=rows.iter().take(24).filter_map(|v|{
        let isbn=val(&v["isbn"]);
        if isbn.len()!=13 || !isbn.bytes().all(|c|c.is_ascii_digit()) || !seen.insert(isbn.clone()) {return None;}
        let title=html(txt(&v["title"]));
        let mut h=Hit::identified(Libro,isbn.clone(),&title)?;
        h.link(&format!("https://libro.fm/audiobooks/{isbn}"));
        h.put("album",&title);h.put("isbn",&isbn);h.put("writer",&names(&v["authors"]));
        h.put("narrator",&names(&v["audiobook_info"]["narrators"]));
        let cover=txt(&v["cover_url"]);
        if cover.starts_with('/') && !cover.starts_with("//") {h.cover(&format!("https://libro.fm{cover}"));}
        else {h.cover(cover);}
        Some(h)
    }).collect();
    Ok(Page::new(items,Some(results["total_pages"].as_u64().map_or(rows.len()>=24,|v|v>n as u64))))
}

use super::*;
use super::http::{Target,url};
use Provider::*;

pub(super) fn page(p:Provider,term:&str,n:usize,c:&Client)->Result<Page> {
    if p==Anilist {return anime(term,n,c);}
    let offset=(n-1)*10;
    let data=vine(c,"search",&[("resources","volume"),("query",term),("limit","10"),("offset",&offset.to_string()),
        ("page",&n.to_string()),("field_list",&format!("{VOLUME_FIELDS},resource_type"))])?;
    let results=required(&data["results"])?;
    let mut items=results.iter().filter(|v|v["resource_type"].is_null() || v["resource_type"]=="volume")
        .take(10).filter_map(volume).collect::<Vec<_>>();
    let missing=items.iter().filter(|h|h.covers.is_empty()).map(|h|h.id.as_str()).collect::<Vec<_>>().join("|");
    if !missing.is_empty() && let Ok(covers)=vine(c,"volumes",&[("filter",&format!("id:{missing}")),("field_list","id,image")]) {
        for item in array(&covers["results"]) {
            if let Some(h)=items.iter_mut().find(|v|v.id==val(&item["id"])) {pictures(h,&item["image"]);}
        }
    }
    let next=data["number_of_total_results"].as_u64().map_or(results.len()>=10,|t|t>(offset+results.len()) as u64 && !results.is_empty());
    Ok(Page::new(items,Some(next)))
}

fn anime(term:&str,n:usize,c:&Client)->Result<Page> {
    let query=r#"query BookManager($q:String!, $page:Int!) {
        Page(page:$page, perPage:20) {
            pageInfo { hasNextPage }
            media(type:MANGA,search:$q) {
                id title { english romaji native } synonyms description(asHtml:false)
                coverImage { extraLarge large } genres tags { name } volumes chapters averageScore
                startDate { year month day } staff { edges { role node { name { full } } } } siteUrl
            }
        }
    }"#;
    let data=c.post(Target::Source(Anilist),"https://graphql.anilist.co",&[],json!({"query":query,"variables":{"q":term,"page":n}}))?;
    ensure!(array(&data["errors"]).is_empty(),"AniList 요청을 처리하지 못했습니다.");
    let page=&data["data"]["Page"];
    let items=required(&page["media"])?.iter().take(20).filter_map(|b|{
        let titles=["english","romaji","native"].map(|k|txt(&b["title"][k]));
        let title=first(&titles);
        let mut h=Hit::identified(Anilist,numeric_id(&b["id"])?,title)?;
        h.put("series",title);
        h.aliases=titles.into_iter().filter(|v|!v.is_empty()).map(str::to_string).collect();
        h.aliases(&b["synonyms"]);
        for (key,roles) in [("writer",["story","writer"]),("penciller",["art","illustrator"])] {
            let values=array(&b["staff"]["edges"]).iter().filter(|v|roles.iter().any(|role|txt(&v["role"]).to_lowercase().contains(role)))
                .map(|v|txt(&v["node"]["name"]["full"]));
            h.put(key,&list(values));
        }
        h.put("genre",&names(&b["genres"]));
        h.put("tags",&names(&b["tags"]));h.put("summary",&html(txt(&b["description"])));
        h.positive("volume_count",if b["volumes"].is_null() {&b["chapters"]} else {&b["volumes"]});
        h.score(&b["averageScore"],100.);
        for k in ["year","month","day"] {h.positive(k,&b["startDate"][k]);}
        h.cover(txt(&b["coverImage"]["extraLarge"]));h.cover(txt(&b["coverImage"]["large"]));
        h.link(txt(&b["siteUrl"]));
        Some(h)
    }).collect();
    Ok(Page::new(items,page["pageInfo"]["hasNextPage"].as_bool()))
}

const VOLUME_FIELDS:&str="id,name,aliases,deck,description,image,publisher,start_year,count_of_issues,site_detail_url,first_issue";

fn vine(c:&Client,resource:&str,args:&[(&str,&str)])->Result<Value> {
    let mut params=vec![("api_key",c.access.get("vine")),("format","json")];
    params.extend_from_slice(args);
    let endpoint=url(&format!("https://comicvine.gamespot.com/api/{resource}/"),&params);
    let data=c.json(Vine,&endpoint,&[("Accept","application/json")])?;
    let code=val(&data["status_code"]);
    ensure!(code!="100","Comic Vine API 키를 확인하세요.");
    let error=txt(&data["error"]).to_lowercase();
    ensure!(code!="107" && !error.contains("rate limit") && !error.contains("too many"),"Comic Vine 호출 한도에 도달했습니다.");
    ensure!(code=="1","Comic Vine에서 요청을 처리하지 못했습니다.");
    Ok(data)
}

fn pictures(h:&mut Hit,image:&Value) {
    for field in ["original_url","super_url","screen_large_url","screen_url","medium_url","small_url"] {
        let raw=txt(&image[field]);
        if raw.is_empty() || raw.contains("6373148-blank.png") {continue;}
        let Ok(url)=url::Url::parse(raw) else {continue;};
        if url.host_str().is_some_and(|v|v.starts_with("comicvine") && v.ends_with(".cbsistatic.com"))
            && url.path().starts_with("/uploads/") {
            h.cover(&format!("https://comicvine.gamespot.com/a{}",url.path()));
        } else {h.cover(raw);}
    }
}

fn credits(h:&mut Hit,people:&Value,first_issue:bool) {
    for (k,roles) in [("writer",&["writer","story","script"][..]),
        ("penciller",&["artist","art","penciller","penciler","illustrator","illustration"][..])] {
        if h.fields.contains_key(k) {continue;}
        let people=list(array(people).iter().filter(|p|txt(&p["role"]).split([',',';','/'])
            .any(|role|roles.contains(&role.trim().to_lowercase().as_str()))).map(|p|txt(&p["name"])));
        if !people.is_empty() {
            h.put(k,&people);
            if first_issue {h.credits=true;}
        }
    }
}

fn volume(item:&Value)->Option<Hit> {
    let title=html(txt(&item["name"]));
    let mut h=Hit::identified(Vine,numeric_id(&item["id"])?,&title)?;
    h.put("series",&title);
    h.issue=numeric_id(&item["first_issue"]["id"]).unwrap_or_default();
    h.aliases=txt(&item["aliases"]).lines().take(24).map(|v|plain(v,2048)).collect();
    h.put("publisher",&html(txt(&item["publisher"]["name"])));
    h.put("summary",&html(first(&[txt(&item["description"]),txt(&item["deck"])])));
    h.date(&val(&item["start_year"]));
    h.positive("volume_count",&item["count_of_issues"]);
    h.link(txt(&item["site_detail_url"]));
    if h.link.is_empty() {h.link(&format!("https://comicvine.gamespot.com/volume/4050-{}/",h.id));}
    pictures(&mut h,&item["image"]);
    let group=|key:&str,alt:&str|if array(&item[key]).is_empty() {&item[alt]} else {&item[key]};
    credits(&mut h,group("person_credits","people"),false);
    h.put("characters",&names(group("character_credits","characters")));
    Some(h)
}

pub(super) fn detail(hit:&mut Hit,c:&Client)->Result<()> {
    ensure!(hit.provider==Vine && numeric_id(&json!(hit.id)).is_some(),"Comic Vine ID를 확인하세요.");
    let details=vine(c,&format!("volume/4050-{}",hit.id),
        &[("field_list",&format!("{VOLUME_FIELDS},person_credits,character_credits,people,characters"))])?;
    let fresh=volume(&details["results"]).context("시리즈 세부 정보가 없습니다.")?;
    ensure!(fresh.id==hit.id,"검색한 시리즈와 상세 정보가 일치하지 않습니다.");
    hit.fields.extend(fresh.fields);
    if !fresh.covers.is_empty() {hit.covers=fresh.covers;}
    if !fresh.issue.is_empty() {hit.issue=fresh.issue;}
    if !hit.issue.is_empty() && hit.issue.bytes().all(|c|c.is_ascii_digit())
        && (!hit.fields.contains_key("writer") || !hit.fields.contains_key("penciller")) {
        let data=vine(c,&format!("issue/4000-{}",hit.issue),&[("field_list","id,volume,issue_number,person_credits")])?;
        let issue=&data["results"];
        ensure!(val(&issue["id"])==hit.issue && val(&issue["volume"]["id"])==hit.id,
            "첫 권과 시리즈 식별자가 일치하지 않습니다.");
        credits(hit,&issue["person_credits"],true);
    }
    Ok(())
}

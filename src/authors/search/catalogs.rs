use super::*;
use scraper::{Html,Selector,ElementRef};

const ASSOCIATION:&str="https://docs.google.com/spreadsheets/d/10IYjP6cEZlQIHQqQoFWIbwgA2zs9fC2vqvgbUpE1jow/gviz/tq?tqx=out:json&sheet=%EC%A0%84%EC%B2%B4%ED%9A%8C%EC%9B%90";

fn selector(css:&str)->Selector {Selector::parse(css).expect("author selector")}
fn content(item:ElementRef<'_>)->String {
    plain(&item.text().flat_map(str::split_whitespace).collect::<Vec<_>>().join(" "),1000)
}
pub(super) fn visible(raw:&str)->String {content(Html::parse_fragment(raw).root_element())}

fn field(item:ElementRef<'_>,css:&str)->String {
    item.select(&selector(css)).next().map(content).unwrap_or_default()
}

fn picture(node:ElementRef<'_>,source:&str)->String {
    node.select(&selector("img")).filter_map(|el|{
        let src=el.attr("src").or_else(||el.attr("data-src"))?;
        let url=Url::parse(source).ok()?.join(src).ok()?;
        net::allowed(url.as_str(),PHOTOS).then(||url.to_string())
    }).next().unwrap_or_default()
}

fn bookstores(data:&str,kyobo:bool)->Result<Vec<Profile>> {
    let mut rows=vec![];
    if kyobo {
        let result:Value=serde_json::from_str(data)?;
        let list=result["data"]["writerList"].as_array().context("작가 목록을 읽지 못했습니다.")?;
        for entry in list.iter().take(20) {
            let info=&entry["writerInfo"];
            let id=text(&info["chrcCode"]);
            let name=text(&info["chrcName"]);
            if id.len()!=10 || !id.bytes().all(|b|b.is_ascii_digit()) || name.is_empty() {continue;}
            let alternate=text(&info["chrcEnsnName"]);
            rows.push(Profile {
                provider:"kyobo".into(),id:format!("kyobo:{id}"),name,description:visible(&text(&info["chrcIntcCntt"])),
                alternate_names:(!alternate.is_empty()).then_some(alternate).into_iter().collect(),
                source_url:format!("https://store.kyobobook.co.kr/person/detail/{id}"),birth_date:text(&info["chrcBrdy"]),
                ..Default::default()
            });
        }
    } else {
        let doc=Html::parse_document(data);
        let root=Url::parse("https://www.aladin.co.kr")?;
        for row in doc.select(&selector(".newbg_authorbox")).take(20) {
            for anchor in row.select(&selector("a[href]")) {
                let name=field(anchor,"strong");
                let Ok(url)=root.join(anchor.attr("href").unwrap_or_default()) else {continue;};
                if name.is_empty() || url.origin()!=root.origin() || url.path()!="/author/wauthor_overview.aspx" {continue;}
                let Some(id)=url.query_pairs().find_map(|(k,v)| (k=="AuthorSearch").then(||v.to_string())) else {continue;};
                let Some(id)=id.strip_prefix('@') else {continue;};
                if id.is_empty() || id.len()>15 || !id.bytes().all(|b|b.is_ascii_digit()) {continue;}
                let source_url=format!("https://www.aladin.co.kr/author/wauthor_overview.aspx?AuthorSearch=@{id}");
                rows.push(Profile {name,provider:"aladin".into(),id:format!("aladin:{id}"),photo_url:picture(row,&source_url),
                    source_url,..Default::default()});
                break;
            }
        }
        ensure!(!rows.is_empty() || data.contains("검색결과") || data.contains("검색 결과"),"작가 검색 페이지가 변경됐습니다.");
    }
    Ok(rows)
}

fn cartoon(data:&str,query:&str)->Result<Vec<Profile>> {
    let start=data.find('{').context("회원 목록을 확인할 수 없습니다.")?;
    let end=data.rfind('}').filter(|&v|v>=start).context("회원 목록이 잘렸습니다.")?;
    let doc:Value=serde_json::from_str(&data[start..=end])?;
    let table=&doc["table"];
    let columns=table["cols"].as_array().context("회원 목록 열을 찾지 못했습니다.")?;
    let name_col=columns.iter().position(|v|v["label"]=="이름").context("이름 열이 없습니다.")?;
    let work_col=columns.iter().position(|v|v["label"]=="대표작");
    let mut rows=vec![];
    let needle=key(query);
    for row in table["rows"].as_array().into_iter().flatten() {
        let name=text(&row["c"][name_col]["v"]);
        if !key(&name).contains(&needle) {continue;}
        let work=work_col.map(|i|text(&row["c"][i]["v"])).unwrap_or_default();
        rows.push(Profile {provider:"cartoon".into(),id:format!("cartoon:{name}"),name,top_work:work,
            source_url:"https://www.cartoon.or.kr/all-member".into(),..Default::default()});
        if rows.len()>=15 {break;}
    }
    Ok(rows)
}

fn comics(data:&str)->Result<Vec<Profile>> {
    let mut results=Vec::new();
    let doc=Html::parse_document(data);
    ensure!(doc.select(&selector(".board-grid")).next().is_some(),"작가 목록을 읽지 못했습니다.");
    let id_pattern=regex::Regex::new(r#"fnWritrDetail\(\s*['"](\d{10})['"]"#)?;
    for link in doc.select(&selector(".board-grid a")).take(20) {
        let name=field(link,"strong");
        let Some(id)=link.value().attrs().find_map(|(_,v)|id_pattern.captures(v).map(|c|c[1].to_owned())) else {continue;};
        let source_url=format!("https://www.kmas.or.kr/archive/writrList/detail/{id}");
        let top_work=field(link,".exp");
        results.push(Profile {provider:"kmas".into(),name,id:format!("kmas:{id}"),top_work,
            photo_url:picture(link,&source_url),source_url,..Default::default()});
    }
    Ok(results)
}

fn hydrate(p:&mut Profile,body:&str) {
    let doc=Html::parse_document(body);
    let root=doc.root_element();
    let mut image=picture(root,&p.source_url);
    if !image.is_empty() && p.provider=="kyobo" {
        let id=p.id.trim_start_matches("kyobo:");
        if !image.contains(&format!("/dtl/author/{id}.")) {image.clear();}
    }
    if p.provider=="aladin" && !image.contains(&format!("/Author/Photo/{}/",p.id.trim_start_matches("aladin:"))) {image.clear();}
    if !image.is_empty() {p.photo_url=image;}
    if p.provider=="kmas" {
        p.description=field(root,"#contents");
        for item in root.select(&selector(".vd-basic-con li")) {
            let spans=item.select(&selector("span")).map(content).collect::<Vec<_>>();
            if spans.len()>=2 && spans[0]=="출생" {p.birth_date=spans[1].clone();}
        }
    }
    for script in root.select(&selector("script[type='application/ld+json']")) {
        let Ok(data)=serde_json::from_str::<Value>(&script.inner_html()) else {continue;};
        let Some(person)=std::iter::once(&data).chain(data.as_array().into_iter().flatten())
            .chain(data["@graph"].as_array().into_iter().flatten()).find(|item|item["@type"]=="Person") else {continue;};
        if key(&text(&person["name"]))!=key(&p.name) {continue;}
        let birth=text(&person["birthDate"]);
        let description=text(&person["description"]);
        if !birth.is_empty() {p.birth_date=birth;}
        if !description.is_empty() {p.description=visible(&description);}
        p.works=person["owns"].as_array().into_iter().flatten().filter(|item|item["@type"]=="Book")
            .take(8).map(|item|text(&item["name"])).collect();
        if let Some(first)=p.works.first() {p.top_work=first.clone();}
        break;
    }
    if !p.photo_url.is_empty() {p.image_source_url=p.source_url.clone();}
}

pub(super) fn profiles(source:&str,query:&str,fetch:impl Fn(&str)->Result<String>)->Result<Vec<Profile>> {
    let mut rows=match source {
        "cartoon"=>return cartoon(&fetch(ASSOCIATION)?,query),
        "aladin"=>bookstores(&fetch(&query_url("https://www.aladin.co.kr/author/search/wauthor_search_name.aspx",
            &[("SearchWord",query)]))?,false)?,
        "kyobo"=>bookstores(&fetch(&query_url("https://store.kyobobook.co.kr/api/gw/store/author/search?page=1&per=20&searchCode=001&sort=new",
            &[("searchText",query)]))?,true)?,
        "kmas"=>comics(&fetch(&query_url("https://www.kmas.or.kr/archive/writrList",&[("searchWritrNm",query)]))?)?,
        _=>anyhow::bail!("지원하지 않는 검색 서비스입니다."),
    };
    let wanted=key(query);
    rows.sort_by_key(|p|key(&p.name)!=wanted);
    rows.truncate(10);
    for row in rows.iter_mut().take(3) {
        if let Ok(body)=fetch(&row.source_url) {hydrate(row,&body);}
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_responses_keep_names_titles_and_source_ids()->Result<()> {
        let book=bookstores(r#"{"data":{"writerList":[{"writerInfo":{"chrcCode":"0123456789","chrcName":"하나","chrcIntcCntt":"<p>소개</p>"}}]}}"#,true)?;
        assert_eq!(book[0].description,"소개");
        let author=bookstores(r#"<div class="newbg_authorbox"><a href="/author/wauthor_overview.aspx?AuthorSearch=@123"><strong>A</strong></a></div>"#,false)?;
        assert_eq!(author[0].id,"aladin:123");
        let member=cartoon(r#"google.visualization.Query.setResponse({"table":{"cols":[{"label":"이름"},{"label":"대표작"}],"rows":[{"c":[{"v":"한나"},{"v":"첫 작품"}]}]}});"#,"한")?;
        assert_eq!(member[0].top_work,"첫 작품");
        let group=comics(r#"<div class="board-grid"><a onclick="fnWritrDetail('0000000111')"><strong>그림</strong><span class="exp">하늘</span></a></div>"#)?;
        assert_eq!(group[0].top_work,"하늘");
        Ok(())
    }
}

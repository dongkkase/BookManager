//! Naver images use the legacy library's existing API credentials. Never
//! send a key to an image host or follow redirects with these headers.
use super::{Profile,Report,query_url,plain};
use crate::{net,providers::Access,shared::Shared,work};
use anyhow::{Result,ensure,Context};
use serde_json::Value;
use std::sync::atomic::{AtomicBool,Ordering};

const LIMIT:usize=20;
const ENDPOINT:&str="https://naverapihub.apigw.ntruss.com/search/v1/image";

fn request(access:&Access,query:&str,start:usize)->Result<Value> {
    let id=access.get("naver_client_id");
    let secret=access.get("naver_client_secret");
    ensure!([id,secret].into_iter().all(|v|(1..=1024).contains(&v.len()) && v.bytes().all(|b|b.is_ascii_graphic())),
        "네이버 검색 키를 확인하세요.");
    let addr=query_url(ENDPOINT,&[("query",query),("start",&start.to_string()),("display","20"),("sort","sim")]);
    let mut response=net::agent().get(&addr).header("X-NCP-APIGW-API-KEY-ID",id)
        .header("X-NCP-APIGW-API-KEY",secret).call()
        .map_err(|_|anyhow::anyhow!("네이버 이미지 검색에 실패했습니다."))?;
    ensure!(response.status().is_success(),"네이버 이미지 검색에 실패했습니다.");
    let data=response.body_mut().with_config().limit(1<<20).read_to_vec()?;
    Ok(serde_json::from_slice(&data)?)
}

fn page(data:&Value,start:usize)->Result<Report> {
    let rows=data["items"].as_array().context("네이버 검색 결과를 확인할 수 없습니다.")?;
    let mut report=Report::default();
    for row in rows.iter().take(LIMIT) {
        let Some(original)=row["link"].as_str().filter(|s|s.len()<=2048) else {continue;};
        let Some(preview)=row["thumbnail"].as_str().filter(|s|s.len()<=8192) else {continue;};
        let Some(origin)=work::image_origin(original) else {continue;};
        let raw=row["title"].as_str().unwrap_or_default();
        let title=scraper::Html::parse_fragment(raw).root_element().text().collect::<String>();
        let name=plain(&title,300);
        let name=if name.is_empty() {"네이버 이미지".to_owned()} else {name};
        let profile=Profile{name,provider:"naver".into(),id:origin.clone(),source_url:origin.clone(),
            image_source_url:origin,photo_url:preview.to_owned(),..Default::default()};
        report.originals.insert(preview.to_owned(),original.to_owned());
        report.items.push(profile);
    }
    let next=start+LIMIT;
    if rows.len()>=LIMIT && next<=1000 && data["total"].as_u64().is_some_and(|v|v>=next as u64) {
        report.next=Some(next);
    }
    Ok(report)
}

pub(super) fn photos(link:Option<&Shared>,query:&str,start:usize,cancel:&AtomicBool)->Result<Report> {
    ensure!((1..=1000).contains(&start) && !cancel.load(Ordering::Acquire),"검색을 취소했습니다.");
    let Some(access)=link.map(Shared::provider_access).transpose()? else {return Ok(Report::missing_key());};
    if access.get("naver_client_id").is_empty() || access.get("naver_client_secret").is_empty() {
        return Ok(Report::missing_key());
    }
    let data=request(&access,query,start)?;
    ensure!(!cancel.load(Ordering::Acquire),"검색을 취소했습니다.");
    page(&data,start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn naver_start_is_one_based_and_uses_raw_page_count()->Result<()> {
        let mut rows=(0..20).map(|i|json!({"title":"<b>바다</b> &amp; 하늘",
            "link":format!("https://example.org/full/{i}?signed=temporary"),
            "thumbnail":format!("https://search.pstatic.net/preview/{i}")})).collect::<Vec<_>>();
        rows[3]["link"]=json!("http://localhost/private");
        rows[7]["thumbnail"]=json!("https://other.example/bad");
        let mut report=page(&json!({"items":rows,"total":21}),1)?;
        report.finish("바다",true);
        assert_eq!(report.next,Some(21));
        assert_eq!(report.items.len(),18);
        assert_eq!(report.items[0].name,"바다 & 하늘");
        assert_eq!(report.items[0].source_url,"https://example.org/full/0");
        assert!(report.originals[&report.items[0].photo_url].contains("signed="));
        assert_eq!(page(&json!({"items":rows,"total":40}),21)?.next,None);
        assert_eq!(page(&json!({"items":rows,"total":1111}),981)?.next,None);
        let cancel=AtomicBool::new(false);
        assert!(photos(None,"샘플",1,&cancel)?.missing_key);
        assert!(request(&Access::read(&json!({})),"샘플",1).is_err());
        assert!(photos(None,"샘플",1001,&cancel).is_err());
        Ok(())
    }
}

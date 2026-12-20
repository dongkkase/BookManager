use super::*;
use std::collections::HashMap;

const WIKI:&str="https://www.wikidata.org/w/api.php?format=json&formatversion=2&maxlag=5";

fn local_name(area:&Value)->String {
    ["ko","ja","en"].iter().map(|&k|text(&area[k]["value"])).find(|s|!s.is_empty()).unwrap_or_default()
}

fn claims<'a>(entity:&'a Value,property:&str)->impl Iterator<Item=&'a Value> {
    entity["claims"][property].as_array().into_iter().flatten().filter(|row|row["rank"]!="deprecated")
        .map(|row|&row["mainsnak"]["datavalue"]["value"])
}

fn date(value:Option<&Value>)->String {
    let Some(v)=value else {return String::new();};
    let date=text(&v["time"]);
    let date=date.trim_start_matches('+').split('T').next().unwrap_or_default();
    let length=match v["precision"].as_u64() { Some(11..)=>10,Some(10)=>7,Some(9)=>4,_=>0 };
    date.get(..length).unwrap_or_default().to_owned()
}

fn identifier(id:&str)->bool {
    id.strip_prefix('Q').is_some_and(|n|!n.is_empty() && n.len()<=15 && n.bytes().all(|b|b.is_ascii_digit()))
}

fn lookup_entities(ids:&[String],fetch:&impl Fn(&str)->Result<String>,full:bool)->Result<Value> {
    if ids.is_empty() {return Ok(Value::Null);}
    let props=if full {"labels|aliases|descriptions|claims"} else {"labels"};
    let url=query_url(WIKI,&[("action","wbgetentities"),("ids",&ids.join("|")),("languages","ko|ja|en"),("props",props)]);
    let mut data:Value=serde_json::from_str(&fetch(&url)?)?;
    ensure!(data["entities"].is_object(),"인물 정보를 읽지 못했습니다.");
    Ok(data["entities"].take())
}

fn images(files:Vec<String>,fetch:&impl Fn(&str)->Result<String>)->Result<HashMap<String,Value>> {
    let mut photos=HashMap::new();
    if files.is_empty() {return Ok(photos);}
    let titles=files.into_iter().map(|n|format!("File:{n}")).collect::<Vec<_>>().join("|");
    let url=query_url("https://commons.wikimedia.org/w/api.php?format=json&formatversion=2&maxlag=5",
        &[("action","query"),("titles",&titles),("prop","imageinfo"),("iiprop","url|mime|extmetadata"),
            ("iiurlwidth","480"),("iiurlheight","640"),("iiextmetadatafilter","Artist|LicenseShortName")]);
    let response:Value=serde_json::from_str(&fetch(&url)?)?;
    for item in response["query"]["pages"].as_array().into_iter().flatten() {
        let name=text(&item["title"]).trim_start_matches("File:").replace('_'," ");
        let info=&item["imageinfo"][0];
        if net::allowed(&text(&info["thumburl"]),PHOTOS) {photos.insert(name,info.clone());}
    }
    Ok(photos)
}

pub(super) fn profiles(source:&str,query:&str,fetch:impl Fn(&str)->Result<String>)->Result<Vec<Profile>> {
    let mut ids=Vec::new();
    let mut articles=HashMap::new();
    if source=="wikidata" {
        let url=query_url(WIKI,&[("action","wbsearchentities"),("search",query),("language","ko"),("uselang","ko"),
            ("type","item"),("limit","8")]);
        let data:Value=serde_json::from_str(&fetch(&url)?)?;
        let items=data["search"].as_array().context("검색 응답을 확인할 수 없습니다.")?;
        ids.extend(items.iter().take(8).map(|v|text(&v["id"])).filter(|id|identifier(id)));
    } else {
        let language=if query.is_ascii() {"en"} else if query.chars().any(|c|matches!(c,'ぁ'..='ヿ')) {"ja"} else {"ko"};
        let url=query_url(&format!("https://{language}.wikipedia.org/w/api.php?format=json&formatversion=2&maxlag=5"),
            &[("action","query"),("generator","search"),("gsrsearch",query),("gsrnamespace","0"),("gsrlimit","8"),
                ("prop","pageprops"),("ppprop","wikibase_item|disambiguation")]);
        let data:Value=serde_json::from_str(&fetch(&url)?)?;
        ensure!(data.get("error").is_none(),"백과사전 응답 오류");
        for row in data["query"]["pages"].as_array().into_iter().flatten().take(8) {
            let id=text(&row["pageprops"]["wikibase_item"]);
            let Some(page)=row["pageid"].as_u64() else {continue;};
            if !identifier(&id) || row["pageprops"].get("disambiguation").is_some() {continue;}
            articles.insert(id.clone(),format!("https://{language}.wikipedia.org/?curid={page}"));
            ids.push(id);
        }
    }
    let entities=lookup_entities(&ids,&fetch,true)?;
    let people=ids.iter().map(|id|&entities[id]).filter(|item|claims(item,"P31").any(|v|v["id"]=="Q5")).collect::<Vec<_>>();
    let titles=people.iter().flat_map(|entity|claims(entity,"P800").take(6)).map(|v|text(&v["id"])).filter(|s|identifier(s))
        .take(40).collect::<Vec<_>>();
    let works=lookup_entities(&titles,&fetch,false).unwrap_or_default();
    let file=|entity:&Value|claims(entity,"P18").next().map(text).filter(|s|!s.is_empty()&&!s.contains('|')&&s.len()<300);
    let photos=images(people.iter().filter_map(|e|file(e)).collect(),&fetch).unwrap_or_default();
    let mut profiles=Vec::new();
    for entity in people {
        let name=local_name(&entity["labels"]);
        let id=text(&entity["id"]);
        if name.is_empty() || !identifier(&id) {continue;}
        let mut aliases=vec![];
        for lang in ["ko","ja","en"] {
            for v in std::iter::once(&entity["labels"][lang]).chain(entity["aliases"][lang].as_array().into_iter().flatten()).take(12) {
                let alias=text(&v["value"]);
                if !alias.is_empty() && alias!=name && !aliases.contains(&alias) {aliases.push(alias);}
            }
        }
        let works=claims(entity,"P800").take(6).map(|claim|local_name(&works[text(&claim["id"])]["labels"]))
            .filter(|s|!s.is_empty()).collect::<Vec<_>>();
        static WRITER:std::sync::LazyLock<regex::Regex>=std::sync::LazyLock::new(||regex::Regex::new(
            r"(?i)\b(writer|author|novelist|poet|mangaka|cartoonist|illustrator|essayist|journalist|playwright|historian|philosopher|comics? artist)\b|작가|소설가|시인|만화가|저술가|수필가|삽화가|漫画家|作家|小説家|著作家|詩人|翻訳家|イラストレーター").unwrap());
        let verified=claims(entity,"P106").any(|o|matches!(o["id"].as_str(),Some("Q36180"|"Q49757"|"Q4853732"|"Q644687"|"Q715301")))
            || ["ko","ja","en"].iter().any(|&lang|WRITER.is_match(&text(&entity["descriptions"][lang]["value"])));
        let mut profile=Profile {
            name,alternate_names:aliases,provider:source.into(),entity_id:id.clone(),id:id.clone(),
            source_url:articles.remove(&id).unwrap_or_else(||format!("https://www.wikidata.org/wiki/{id}")),
            description:local_name(&entity["descriptions"]),verified:Some(verified),
            birth_date:date(claims(entity,"P569").next()),death_date:date(claims(entity,"P570").next()),
            top_work:works.first().cloned().unwrap_or_default(),works,..Default::default()
        };
        if let Some(name)=file(entity) && let Some(image)=photos.get(&name.replace('_'," ")) {
            profile.photo_url=text(&image["thumburl"]);
            profile.image_source_url=text(&image["descriptionurl"]);
            profile.image_license=text(&image["extmetadata"]["LicenseShortName"]["value"]);
            profile.image_artist=super::catalogs::visible(&text(&image["extmetadata"]["Artist"]["value"]));
        }
        profiles.push(profile);
    }
    Ok(profiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_only_with_partial_dates_and_a_failed_image_request()->Result<()> {
        let results=profiles("wikidata","test",|url| {
            if url.contains("wbsearchentities") {return Ok(r#"{"search":[{"id":"Q1"},{"id":"Q2"}]}"#.into());}
            if url.contains("commons.") {anyhow::bail!("offline");}
            Ok(r#"{"entities":{"Q1":{"id":"Q1","labels":{"en":{"value":"Alex"}},"claims":{
                "P31":[{"mainsnak":{"datavalue":{"value":{"id":"Q5"}}}}],
                "P569":[{"mainsnak":{"datavalue":{"value":{"time":"+1981-01-01T00:00:00Z","precision":9}}}}],
                "P18":[{"mainsnak":{"datavalue":{"value":"work.png"}}}],
                "P106":[{"mainsnak":{"datavalue":{"value":{"id":"Q36180"}}}}]}},"Q2":{"id":"Q2"}}}"#.into())
        })?;
        assert_eq!(results.len(),1);
        assert_eq!(results[0].birth_date,"1981");
        assert_eq!(results[0].verified,Some(true));
        assert!(results[0].photo_url.is_empty());
        Ok(())
    }
}

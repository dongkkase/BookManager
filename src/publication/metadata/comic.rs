use super::*;
use std::collections::{BTreeMap,HashSet};
use roxmltree::Document;

mod legacy;
pub(crate) use legacy::{convert,legacy_zip};

pub const AGES:[&str;15]=["Unknown","Adults Only 18+","Early Childhood","Everyone","Everyone 10+",
    "G","Kids to Adults","M","MA15+","Mature 17+","PG","R18+","Rating Pending","Teen","X18+"];

pub fn age(value:&str)->&str {
    let input=value.trim();
    if let Some(v)=AGES.iter().find(|v|v.eq_ignore_ascii_case(input)) {return v;}
    let id=input.to_ascii_lowercase().split_whitespace().collect::<String>();
    match id.trim_end_matches("이용가").trim_end_matches("이상").trim_end_matches(['세','+']) {
        "allages"|"전체"|"전체연령가"|"0"=>"Everyone",
        "kids/children"=>"Kids to Adults",
        "youngadult/teen"|"12"=>"Teen",
        "olderteen/mature"|"17"=>"Mature 17+",
        "10"=>"Everyone 10+","15"=>"MA15+",
        "adult/matureaudiences"|"18"|"19"|"청소년이용불가"=>"Adults Only 18+",
        _=>input,
    }
}

fn rating(text:&str)->Option<f64> {
    let text=text.trim();
    if text.contains(['e','E']) {return None;}
    text.parse::<f64>().ok().filter(|n|(0.0..=10.).contains(n))
}

pub fn to_stars(text:&str)->Result<String> {
    if text.trim().is_empty() {return Ok(String::new());}
    let number=rating(text).context("커뮤니티 평점은 0~10 사이의 값이어야 합니다.")?;
    Ok(((number*5.+f64::EPSILON*10.).round()/10.).to_string())
}

pub fn from_stars(text:&str)->String {
    let Some(n)=rating(text) else {return text.to_owned();};
    let score=if n<=5. {n*2.} else {n};
    ((score*100.).round()/100.).to_string()
}

pub fn member<'a>(names:impl Iterator<Item=&'a str>)->Result<Option<String>> {
    let mut selected:[Option<String>;3]=[None,None,None];
    let mut duplicate=false;
    for name in names {
        let base=name.rsplit(['/','\\']).next().unwrap_or_default();
        let Some(i)=["ComicInfo.xml","ComicBook.xml","CoMet.xml"].iter().position(|k|base.eq_ignore_ascii_case(k)) else {continue;};
        if i==0 && selected[0].is_some() {duplicate=true;}
        if selected[i].is_none() || name==base {selected[i]=Some(name.to_string());}
    }
    ensure!(!duplicate,"ComicInfo.xml 항목이 여러 개입니다.");
    Ok(selected.into_iter().flatten().next())
}

fn known(name:&str)->Option<Key> {
    Media::Comic.keys().chain(["added","modified"]).find(|&k|Media::Comic.legacy(k).eq_ignore_ascii_case(name))
}

fn comet(name:&str)->Option<Key> {
    match name {
        "issue"=>Some("number"),"description"=>Some("summary"),"pages"=>Some("page_count"),"language"=>Some("language"),
        "rating"=>Some("age_rating"),"character"=>Some("characters"),"coverdesigner"=>Some("cover_artist"),
        "identifier"=>Some("isbn"),"readingdirection"=>Some("manga"),"date"=>Some("publish_date"),
        "title"|"series"|"volume"|"publisher"|"format"|"genre"|"writer"|"penciller"|"inker"|"colorist"|"letterer"|"editor"=>known(name),
        _=>None,
    }
}

pub fn parse(xml:&str)->Result<Fields> {
    let doc=Document::parse(xml)?;
    let root=doc.root_element();
    let name=root.tag_name().name().to_ascii_lowercase();
    ensure!(matches!(name.as_str(),"comicinfo"|"comicbook"|"comet"),"지원하지 않는 만화 정보 XML입니다.");
    let other=name=="comet";
    let mut seen=HashSet::new();
    let mut fields=Fields::new();
    for node in root.children().filter(|n|n.is_element() && n.tag_name().namespace()==root.tag_name().namespace()) {
        let tag=node.tag_name().name().to_ascii_lowercase();
        let Some(k)=(if other {comet(&tag)} else if name=="comicbook" && tag=="isbn" {Some("isbn")} else {known(&tag)}) else {continue;};
        let repeated=other && matches!(k,"genre"|"characters"|"writer"|"penciller"|"inker"|"colorist"|"letterer"|"cover_artist"|"editor");
        ensure!(seen.insert(tag.clone()) || repeated,"중복된 만화 정보 항목입니다. {tag}");
        let text=node.descendants().filter(|n|n.is_text()).filter_map(|n|n.text()).collect::<String>();
        let text=text.trim();
        let value=match k {
            "rating"=>{
                if name=="comicbook" && !text.is_empty() {
                    ensure!(rating(text).is_some_and(|n|n<=5.),"ComicBook 평점은 0~5 사이여야 합니다.");
                }
                from_stars(text)
            }
            "age_rating"=>age(text).to_owned(),
            "publish_date"=>{legacy::date(&mut fields,text)?;continue;}
            "manga" if other=>match text.to_ascii_lowercase().as_str() {
                "rtl"=>"YesAndRightToLeft".into(),"ltr"=>"No".into(),_=>continue,
            },
            "isbn" if other=>{
                let Some(value)=legacy::identifier(text) else {continue;};
                value
            }
            _=>text.to_owned(),
        };
        if let Some(old)=fields.get_mut(k) {
            if name=="comicbook" && k=="isbn" {
                if !value.is_empty() && (tag=="gtin" || old.is_empty()) {*old=value;}
                continue;
            }
            ensure!(repeated,"중복된 만화 정보 항목입니다. {tag}");
            if !value.is_empty() {
                if !old.is_empty() {old.push_str(", ");}
                old.push_str(&value);
            }
        } else {fields.insert(k,value);}
    }
    let date=publish_date(&fields);
    if !date.is_empty() {fields.insert("publish_date",date);}
    Ok(fields)
}

fn normalize(key:Key,value:&str)->Result<String> {
    let text=value.trim();
    if text.is_empty() {return Ok(String::new());}
    Ok(match key {
        "rating"=>to_stars(text)?,
        "age_rating"=>age(text).to_string(),
        "volume"|"volume_count"|"alternate_count"|"year"|"month"|"day"|"page_count"=>
            text.parse::<i32>().with_context(||format!("{}에 정수를 입력하세요.",Media::Comic.label(key)))?.to_string(),
        "manga"|"black_white"=>{
            let choices:&[&str]=if key=="manga" {&["Unknown","Yes","No","YesAndRightToLeft","Webtoon"]}
                else {&["Unknown","Yes","No"]};
            choices.iter().find(|v|v.eq_ignore_ascii_case(text)).context("읽기 방향과 흑백 값을 확인하세요.")?.to_string()
        }
        _=>text.to_string(),
    })
}

const ORDER:&[Key]=&["title","series","number","volume_count","volume","alternate_series","alternate_number",
    "alternate_count","summary","notes","year","month","day","writer","penciller","inker","colorist",
    "letterer","cover_artist","editor","translator","publisher","imprint","genre","tags","web","page_count",
    "language","format","black_white","manga","characters","teams","locations","scan_info","story_arc",
    "story_arc_number","series_group","age_rating","pages","rating","main_character","review","isbn"];

pub fn change(xml:&str,patch:&Fields)->Result<String> {
    let doc=Document::parse(xml)?;
    let root=doc.root_element();
    ensure!(root.tag_name().name().eq_ignore_ascii_case("ComicInfo"),"ComicInfo.xml 형식을 확인하세요.");
    let mut present=BTreeMap::new();
    let mut extra=Vec::new();
    for node in root.children() {
        let raw=&xml[node.range()];
        if node.is_element() && node.tag_name().namespace()==root.tag_name().namespace() {
            let name=node.tag_name().name();
            let key=if name.eq_ignore_ascii_case("Pages") {Some("pages")} else {known(name)};
            if let Some(k)=key && !matches!(k,"added"|"modified") {
                ensure!(present.insert(k,node).is_none(),"ComicInfo.xml에 중복된 {name} 항목이 있습니다.");
                continue;
            }
        }
        if !raw.trim().is_empty() {extra.push(raw);}
    }
    let mut body=String::new();
    let prefix=markup::prefix(root);
    let mut changed=HashSet::new();
    for &k in ORDER {
        if k!="pages" && let Some(value)=patch.get(k) {
            let value=normalize(k,value)?;
            changed.insert(k);
            if value.is_empty() {continue;}
            let name=Media::Comic.legacy(k);
            let attrs=present.get(k).map(|node|
                node.attributes().map(|a|format!(" {}",&xml[a.range()])).collect::<String>()).unwrap_or_default();
            let escaped=xml_text(&value)?;
            body.push_str(&format!("\n    <{prefix}{name}{attrs}>{escaped}</{prefix}{name}>"));
        } else if let Some(node)=present.get(k) {
            body.push_str("\n    ");
            body.push_str(&xml[node.range()]);
        }
    }
    for raw in extra {body.push_str("\n    ");body.push_str(raw);}
    body.push('\n');
    let updated=markup::insert(xml,root,root.children().map(|n|n.range()).collect(),&body)?;
    ensure!(updated.len() as u64<=packed::MAX_XML,"ComicInfo.xml이 너무 큽니다.");
    let verify=parse(&updated)?;
    for key in changed {
        let expected=normalize(key,get(patch,key))?;
        let expected=if key=="rating" {from_stars(&expected)} else {expected};
        ensure!(get(&verify,key)==expected,"저장 후 {} 값이 다릅니다.",Media::Comic.label(key));
    }
    Ok(updated)
}

pub fn write(path:&Path,dest:&Path,fields:&Fields)->Result<()> {
    if matches!(extension(path).as_str(),"7z"|"cb7") {
        return crate::publication::seven::revise(path,dest,true,|old|change(old,fields));
    }
    let mut zip=ZipArchive::new(File::open(path)?)?;
    let name=markup::comic_name(zip.file_names())?;
    let old=if let Some(name)=&name {packed::read_text(&mut zip,name)?} else {legacy_zip(&mut zip)?};
    let text=change(&old,fields)?;
    drop(zip);
    packed::replace_comic(path,dest,name.as_deref(),text.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_point_ratings_roundtrip_through_the_five_star_xml_scale()->Result<()> {
        for i in 0..=10 {
            let stars=to_stars(&i.to_string())?;
            assert_eq!(stars.parse::<f64>()?,i as f64/2.);
            assert_eq!(from_stars(&stars),i.to_string());
        }
        assert_eq!(from_stars("9"),"9");
        assert_eq!(to_stars("8.5")?,"4.3");
        assert!(to_stars("11").is_err());
        Ok(())
    }

    #[test]
    fn metadata_updates_keep_page_lists_extensions_and_unknown_age_ratings()->Result<()> {
        let old=r#"<ComicInfo xmlns:b="urn:bm"><b:Title>x</b:Title><Title lang="ko">old</Title><GTIN>123</GTIN><AgeRating>custom</AgeRating><Pages><Page Image="0"/></Pages><!--ok--></ComicInfo>"#;
        let text=change(old,&[("title","비 & 바다".into()),("rating","3".into()),("isbn","".into())].into())?;
        assert!(text.contains(r#"<Title lang="ko">비 &amp; 바다</Title>"#));
        assert!(text.contains(r#"<Page Image="0"/>"#));
        assert!(text.contains("<b:Title>x</b:Title>") && text.contains("<!--ok-->"));
        let fields=parse(&text)?;
        assert_eq!(fields["age_rating"],"custom");
        assert_eq!(fields["rating"],"3");
        assert!(!fields.contains_key("isbn"));
        assert!(change(old,&[("volume","1.5".into())].into()).is_err());
        assert!(change("<ComicInfo><Title/><title/></ComicInfo>",&Fields::new()).is_err());
        Ok(())
    }

    #[test]
    fn comet_age_and_directions_do_not_become_personal_ratings()->Result<()> {
        let data=parse("<comet><rating>전체 이용가</rating><writer>가</writer><writer>나</writer><readingDirection>rtl</readingDirection><date>2024-08</date></comet>")?;
        assert_eq!(data["age_rating"],"Everyone");
        assert_eq!(data["writer"],"가, 나");
        assert_eq!(data["publish_date"],"2024-08");
        assert_eq!(data["manga"],"YesAndRightToLeft");
        assert!(!data.contains_key("rating"));
        Ok(())
    }
}

use super::*;
use roxmltree::{Document,Node};
use std::collections::{BTreeMap,HashSet};

const DC:&str="http://purl.org/dc/elements/1.1/";

fn package<'a>(doc:&'a Document<'_>)->Result<Node<'a,'a>> {
    doc.root_element().children().find(|n|n.is_element() && n.tag_name().name()=="metadata")
        .context("EPUB 서지 정보가 없습니다.")
}

fn text(node:Node<'_,'_>)->String {
    if let Some(value)=node.attribute("content") {return value.trim().to_string();}
    node.descendants().filter(|n|n.is_text()).filter_map(|n|n.text()).collect::<String>().trim().to_string()
}

fn property(n:Node<'_,'_>)->String {
    n.attribute("property").or_else(||n.attribute("name")).unwrap_or_default().to_ascii_lowercase()
}

fn isbn(value:&str)->Option<String> {
    let lower=value.to_ascii_lowercase();
    let number=if lower.starts_with("urn:isbn:") {&value[9..]} else if lower.starts_with("isbn:") {&value[5..]} else {value};
    let plain=number.replace([' ','-'],"");
    let digits=plain.trim_end_matches(['x','X']);
    (matches!(plain.len(),10|13) && digits.chars().all(|c|c.is_ascii_digit()) && digits.len()+1>=plain.len()
        || number.len()<value.len()).then(||number.trim().to_string())
}

fn attribute<'a>(node:Node<'a,'_>,local:&str)->Option<&'a str> {
    node.attributes().find(|a|a.name()==local).map(|a|a.value())
}

#[derive(Default)]
struct Refs {
    roles:BTreeMap<String,String>,
    collections:BTreeMap<String,String>,
}

impl Refs {
    fn read(root:Node<'_,'_>)->Self {
        let mut result=Self::default();
        for node in root.children().filter(|n|n.is_element() && n.tag_name().name()=="meta") {
            let Some(id)=node.attribute("refines").and_then(|v|v.strip_prefix('#')) else {continue;};
            match property(node).as_str() {
                "role"=>{result.roles.insert(id.to_string(),text(node).to_ascii_lowercase());}
                "collection-type"=>{result.collections.insert(id.to_string(),text(node).to_ascii_lowercase());}
                _=>{}
            }
        }
        result
    }

    fn key(&self,n:Node<'_,'_>)->Option<Key> {
        let id=n.attribute("id").unwrap_or("");
        if n.tag_name().name()=="meta" {
            let target=n.attribute("refines").unwrap_or("").trim_start_matches('#');
            let series=|id:&str|self.collections.get(id).is_none_or(|v|v=="series");
            return Some(match property(n).as_str() {
                "calibre:series"|"series"=>"series",
                "belongs-to-collection" if series(id)=>"series",
                "calibre:series_index"|"series_index"|"series-index"=>"volume",
                "group-position" if series(target)=>"volume",
                "schema:ratingvalue"|"calibre:rating"|"rating"|"communityrating"|"community-rating"=>"rating",
                "dcterms:modified"=>"modified",
                _=>return None,
            });
        }
        if n.tag_name().namespace().is_some_and(|ns|ns!=DC && ns!="http://www.idpf.org/2007/opf") {return None;}
        Some(match n.tag_name().name() {
            "title"=>"title","description"=>"summary","publisher"=>"publisher","language"=>"language",
            "subject"=>"genre","date"=>"publish_date","rights"=>"rights",
            "identifier" if isbn(&text(n)).is_some() || attribute(n,"scheme").is_some_and(|s|s.eq_ignore_ascii_case("isbn"))=>"isbn",
            "creator"|"contributor"=>{
                let role=attribute(n,"role").or_else(||self.roles.get(id).map(String::as_str)).unwrap_or_default().to_ascii_lowercase();
                if matches!(role.as_str(),"trl"|"translator") {"translator"}
                else if n.tag_name().name()=="creator" {"writer"} else {return None;}
            }
            _=>return None,
        })
    }
}

fn append(list:&mut Vec<String>,value:String) {
    if !value.is_empty() && !list.iter().any(|v|v.eq_ignore_ascii_case(&value)) {list.push(value);}
}

pub fn parse(xml:&str)->Result<Fields> {
    parse_fields(xml, false)
}

pub(crate) fn parse_fields(xml: &str, display: bool) -> Result<Fields> {
    document_fields(&Document::parse(xml)?, display)
}

pub(in crate::publication) fn document_fields(doc: &Document<'_>, display: bool) -> Result<Fields> {
    let root=package(doc)?;
    let refs=Refs::read(root);
    let mut data=Fields::new();
    let mut subjects=vec![];
    let mut writers=vec![];
    let mut translators=vec![];
    for n in root.children().filter(Node::is_element) {
        let Some(k)=refs.key(n) else {continue;};
        let v=text(n);
        if v.is_empty() {continue;}
        match k {
            "genre"=>append(&mut subjects,v),
            "writer"=>append(&mut writers,v),
            "translator"=>append(&mut translators,v),
            "isbn"=>{data.entry(k).or_insert_with(||isbn(&v).unwrap_or(v));}
            "series"|"volume" if matches!(property(n).as_str(),"belongs-to-collection"|"group-position")=>{data.insert(k,v);}
            _=>{data.entry(k).or_insert(v);}
        }
    }
    // The shelf shows the package identifier when there is no ISBN. A UUID
    // must never be passed to the editor as a writable ISBN.
    if display && !data.contains_key("isbn") {
        let primary = doc.root_element().attribute("unique-identifier");
        let mut identifiers = root.children().filter(|n| n.is_element() && n.tag_name().name() == "identifier");
        let first = identifiers.clone().next();
        if let Some(n) = primary.and_then(|id| identifiers.find(|n| n.attribute("id") == Some(id))).or(first) {
            data.insert("identifier", text(n));
        }
    }
    if !subjects.is_empty() {
        data.insert("genre",subjects.remove(0));
        if !subjects.is_empty() {data.insert("tags",subjects.join(", "));}
    }
    if !writers.is_empty() {data.insert("writer",writers.join(", "));}
    if !translators.is_empty() {data.insert("translator",translators.join(", "));}
    if let Some(d)=data.get("publish_date").cloned() {split_date(&mut data,&d);}
    Ok(data)
}

fn dc(name:&str,v:&str,attrs:&str)->Result<String> {
    if v.trim().is_empty() {return Ok(String::new());}
    Ok(format!("\n    <dc:{name} xmlns:dc=\"{DC}\"{attrs}>{}</dc:{name}>",xml_text(v.trim())?))
}

fn sequence(values:impl Iterator<Item=String>)->Vec<String> {
    let mut result=vec![];
    for value in values {
        for v in value.split([',',';','\n']) {append(&mut result,v.trim().to_string());}
    }
    result
}

fn change(xml:&str,fields:&Fields,patch:&Fields)->Result<String> {
    let doc=Document::parse(xml)?;
    let meta=package(&doc)?;
    let package_id=doc.root_element().attribute("unique-identifier").unwrap_or("");
    let refs=Refs::read(meta);
    let mut managed=patch.keys().copied().collect::<HashSet<_>>();
    managed.insert("modified");
    if managed.contains("tags") {managed.insert("genre");}
    if managed.contains("series") || managed.contains("volume") {managed.extend(["series","volume"]);}
    if ["year","month","day"].iter().any(|k|managed.contains(k)) {managed.insert("publish_date");}
    let mut removed=HashSet::new();
    let mut ranges=vec![];
    let mut replace_id=false;
    for n in meta.children().filter(Node::is_element) {
        let Some(key)=refs.key(n) else {continue;};
        if !managed.contains(key) {continue;}
        if let Some(id)=n.attribute("id") {
            if key=="isbn" && id==package_id {replace_id=true;}
            removed.insert(id);
        }
        ranges.push(n.range());
    }
    for n in meta.children().filter(Node::is_element) {
        if n.attribute("refines").and_then(|s|s.strip_prefix('#')).is_some_and(|id|removed.contains(id))
            && refs.key(n).is_none_or(|key|!managed.contains(key)) {ranges.push(n.range());}
    }
    let prefix=markup::prefix(meta);
    let tag=format!("{prefix}meta");
    let date=chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let mut body=format!("\n    <{tag} property=\"dcterms:modified\">{date}</{tag}>");
    for (k,name) in [("title","title"),("publisher","publisher"),("language","language"),("summary","description")] {
        if !managed.contains(k) {continue;}
        let mut value=get(fields,k);
        if value.trim().is_empty() && k=="title" {value=get(fields,"series");if value.trim().is_empty() {value="Untitled";}}
        if value.trim().is_empty() && k=="language" {value="ko";}
        body.push_str(&dc(name,value,"")?);
    }
    if managed.contains("publish_date") {body.push_str(&dc("date",&publish_date(fields),"")?);}
    for (k,name) in [("genre","subject"),("writer","creator")] {
        if managed.contains(k) {
            let keys=if k=="genre" {&["genre","tags"][..]} else {&["writer"][..]};
            for value in sequence(keys.iter().map(|k|get(fields,k).to_string())) {body.push_str(&dc(name,&value,"")?);}
        }
    }
    if managed.contains("isbn") {
        let value=get(fields,"isbn").trim();
        let attrs=if replace_id {format!(" id=\"{}\"",xml_text(package_id)?)} else {String::new()};
        if value.is_empty() && replace_id {
            body.push_str(&dc("identifier",&format!("urn:uuid:{}",uuid::Uuid::new_v4()),&attrs)?);
        } else if !value.is_empty() {
            let v=isbn(value).unwrap_or_else(||value.to_string());
            body.push_str(&dc("identifier",&format!("urn:isbn:{v}"),&attrs)?);
        }
    }
    if managed.contains("rating") && !get(fields,"rating").trim().is_empty() {
        body.push_str(&format!("\n    <{tag} name=\"calibre:rating\" content=\"{}\"/>",xml_text(get(fields,"rating"))?));
    }
    if managed.contains("series") {
        let series=xml_text(get(fields,"series").trim())?;
        let n=xml_text(get(fields,"volume").trim())?;
        if doc.root_element().attribute("version").is_some_and(|v|v.starts_with('3')) && !series.is_empty() {
            let id=format!("bm-series-{}",uuid::Uuid::new_v4().simple());
            body.push_str(&format!("\n    <{tag} property=\"belongs-to-collection\" id=\"{id}\">{series}</{tag}>"));
            body.push_str(&format!("\n    <{tag} refines=\"#{id}\" property=\"collection-type\">series</{tag}>"));
            if !n.is_empty() {body.push_str(&format!("\n    <{tag} refines=\"#{id}\" property=\"group-position\">{n}</{tag}>"));}
        } else {
            if !series.is_empty() {body.push_str(&format!("\n    <{tag} name=\"calibre:series\" content=\"{series}\"/>"));}
            if !n.is_empty() {body.push_str(&format!("\n    <{tag} name=\"calibre:series_index\" content=\"{n}\"/>"));}
        }
    }
    body.push('\n');
    let output=markup::insert(xml,meta,ranges,&body)?;
    ensure!(output.len() as u64<=packed::MAX_XML,"EPUB 메타데이터가 너무 큽니다.");
    let after=parse(&output)?;
    ensure!(get(&after,"modified")==date,"EPUB 수정 날짜가 저장되지 않았습니다.");
    Ok(output)
}

pub fn write(path:&Path,dest:&Path,fields:&Fields,patch:&Fields,cover:Option<&crate::publication::artwork::Candidate>)->Result<Option<crate::publication::artwork::Adjustment>> {
    let mut zip=ZipArchive::new(File::open(path)?)?;
    ensure!(!zip.file_names().any(|v|v.eq_ignore_ascii_case("META-INF/signatures.xml")
        || patch.contains_key("isbn") && v.eq_ignore_ascii_case("META-INF/encryption.xml")),
        "서명 또는 암호화 정보가 있는 EPUB의 해당 항목은 변경할 수 없습니다.");
    let name=markup::package(&mut zip)?;
    let old=packed::read_text(&mut zip,&name)?;
    let data=change(&old,fields,patch)?;
    if let Some(image)=cover {
        use crate::publication::artwork::epub;
        let plan=epub::plan(&mut zip,&name,&data,image,false)?;
        drop(zip);
        packed::replace(path,dest,plan.updates)?;
        epub::verify(dest,&plan.image)?;
        return Ok(Some(plan.mapping));
    }
    drop(zip);
    packed::replace(path,dest,[(name,data.into_bytes())].into())?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_identifier_only_fills_the_read_only_display() -> Result<()> {
        let xml = r#"<package unique-identifier="book"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
            <dc:identifier>urn:test:first</dc:identifier><dc:identifier id="book">urn:test:coast</dc:identifier>
            </metadata></package>"#;
        assert_eq!(parse_fields(xml, true)?["identifier"], "urn:test:coast");
        let edit = parse(xml)?;
        assert!(!edit.contains_key("identifier") && !edit.contains_key("isbn"));
        let real = xml.replace("</metadata>", "<dc:identifier>urn:isbn:9781234567897</dc:identifier></metadata>");
        let actual = parse_fields(&real, true)?;
        assert_eq!(actual["isbn"], "9781234567897");
        assert!(!actual.contains_key("identifier"));
        Ok(())
    }

    #[test]
    fn namespaced_epub_keeps_credits_cover_uuid_and_other_collections()->Result<()> {
        let src=r##"<p:package xmlns:p="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
        <p:metadata xmlns:d="http://purl.org/dc/elements/1.1/"><d:identifier id="uid">urn:uuid:a</d:identifier>
        <d:creator id="tr">번역</d:creator><p:meta property="role" refines="#tr">trl</p:meta><d:creator>글</d:creator>
        <p:meta name="cover" content="img"/><d:title>전</d:title><d:subject>장르</d:subject><d:subject>주제</d:subject>
        <p:meta property="belongs-to-collection" id="set">기획전</p:meta><p:meta refines="#set" property="collection-type">set</p:meta>
        </p:metadata><p:manifest/><p:spine/></p:package>"##;
        let old=parse(src)?;
        assert_eq!(old["writer"],"글");
        assert_eq!(old["translator"],"번역");
        assert_eq!(old["genre"],"장르");
        assert_eq!(old["tags"],"주제");
        let edits:Fields=[("title","새 & 책".into()),("series","시리즈".into()),("volume","1.50".into()),
            ("writer","첫째, 둘째".into()),("isbn","9780000000001".into())].into();
        let mut next=old;
        next.extend(edits.clone());
        let xml=change(src,&next,&edits)?;
        let result=parse(&xml)?;
        for (k,v) in next {assert_eq!(get(&result,k),v);}
        for v in ["기획전","urn:uuid:a","content=\"img\"","<p:manifest/><p:spine/>"] {assert!(xml.contains(v));}
        Ok(())
    }
}

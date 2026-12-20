use super::*;
use crate::publication::pdf;
use lopdf::{Dictionary,Object,Document,text_string};
use roxmltree::{Document as Xml,Node};
use std::collections::HashSet;

const DC:&str="http://purl.org/dc/elements/1.1/";
const RDF:&str="http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XMP:&str="http://ns.adobe.com/xap/1.0/";
const RIGHTS:&str="http://ns.adobe.com/xap/1.0/rights/";
const PDF:&str="http://ns.adobe.com/pdf/1.3/";

const NAMES:&[(Key,Key,Key,Key)]=&[
    ("title",DC,"title","Alt"),("writer",DC,"creator","Seq"),("summary",DC,"description","Alt"),
    ("genre",DC,"subject","Bag"),("publisher",DC,"publisher","Bag"),("isbn",DC,"identifier",""),
    ("language",DC,"language","Bag"),("rights",DC,"rights","Alt"),("publish_date",DC,"date","Seq"),
    ("rating",XMP,"Rating",""),("creator",XMP,"CreatorTool",""),("pdf_creation",XMP,"CreateDate",""),
    ("pdf_modified",XMP,"ModifyDate",""),("pdf_metadata",XMP,"MetadataDate",""),
    ("producer",PDF,"Producer",""),("trapped",PDF,"Trapped",""),("keywords",PDF,"Keywords",""),
    ("rights",RIGHTS,"UsageTerms",""),("web",RIGHTS,"WebStatement",""),
];

fn key(ns:Option<&str>,name:&str)->Option<Key> {
    NAMES.iter().find(|(_,space,tag,_)|Some(*space)==ns && name==*tag).map(|v|v.0)
}

fn values(node:Node<'_,'_>)->Vec<String> {
    let mut list=vec![];
    for n in node.descendants().filter(|n|n.has_tag_name((RDF,"li"))) {
        if let Some(s)=n.text().map(str::trim).filter(|s|!s.is_empty()) {
            if n.attributes().any(|a|a.name()=="lang" && a.value()=="x-default") {return vec![s.into()];}
            list.push(s.to_string());
        }
    }
    if list.is_empty() && let Some(text)=node.text().map(str::trim).filter(|v|!v.is_empty()) {list.push(text.to_string());}
    list
}

fn parse(text:&str)->Result<Fields> {
    let doc=Xml::parse(text)?;
    let mut fields=Fields::new();
    for n in doc.descendants().filter(|n|n.has_tag_name((RDF,"Description"))) {
        for attr in n.attributes() {
            if let Some(k)=key(attr.namespace(),attr.name()) {info::set(&mut fields,k,attr.value());}
        }
        for entry in n.children().filter(Node::is_element) {
            let name=entry.tag_name();
            let Some(k)=key(name.namespace(),name.name()) else {continue;};
            let list=values(entry);
            if k=="genre" && list.len()>1 {
                info::set(&mut fields,k,&list[0]);
                info::set(&mut fields,"tags",&list[1..].join(", "));
            } else {info::set(&mut fields,k,&list.join(", "));}
        }
    }
    if let Some(date)=fields.get("publish_date").cloned() {split_date(&mut fields,&date);}
    Ok(fields)
}

fn split(text:&str)->impl Iterator<Item=&str> {text.split([',',';','\n']).map(str::trim).filter(|v|!v.is_empty())}

pub fn read(path:&Path)->Result<Fields> {
    let mut fields=Fields::new();
    info::supplement(path,&mut fields)?;
    if let Some(summary)=fields.get("subject").cloned() {fields.insert("summary",summary);}
    if let Some(keywords)=fields.remove("tags") {
        let mut words=split(&keywords);
        if let Some(value)=words.next() {fields.insert("genre",value.to_string());}
        let tags=words.collect::<Vec<_>>().join(", ");
        if !tags.is_empty() {fields.insert("tags",tags);}
    }
    if path.metadata()?.len()<=128<<20 {
        let document=Document::load(path)?;
        if let Ok(text)=pdf::xmp(&document) && let Ok(data)=parse(&text) {fields.extend(data);}
    }
    Ok(fields)
}

fn dictionary(doc:&Document,values:&Fields,keys:&HashSet<Key>)->Result<Dictionary> {
    let mut info=match doc.trailer.get(b"Info") {
        Ok(Object::Reference(id))=>doc.get_dictionary(*id)?.clone(),
        Ok(v)=>v.as_dict()?.clone(),
        Err(_)=>Dictionary::new(),
    };
    for (k,name) in [("title","Title"),("writer","Author"),("summary","Subject"),("keywords","Keywords"),
        ("creator","Creator"),("producer","Producer"),("trapped","Trapped"),("pdf_creation","CreationDate"),("pdf_modified","ModDate")] {
        if !keys.contains(k) {continue;}
        let text=get(values,k).trim();
        if text.is_empty() {info.remove(name.as_bytes());continue;}
        let value=if k=="trapped" {
            ensure!(matches!(text,"Unknown"|"True"|"False"),"트래핑 값을 확인하세요.");
            Object::Name(text.as_bytes().to_vec())
        } else if matches!(k,"pdf_creation"|"pdf_modified") {
            let digits=text.chars().filter(char::is_ascii_digit).take(14).collect::<String>();
            ensure!(digits.len()>=4,"문서 날짜를 확인하세요.");
            let formatted=chrono::DateTime::parse_from_rfc3339(text).ok()
                .map(|v|v.to_utc().format("D:%Y%m%d%H%M%SZ").to_string()).unwrap_or_else(||format!("D:{digits}"));
            Object::string_literal(formatted)
        } else {text_string(text)};
        info.set(name,value);
    }
    Ok(info)
}

fn change(old:&str,fields:&Fields,keys:&HashSet<Key>)->Result<String> {
    let doc=Xml::parse(old)?;
    let root=doc.descendants().find(|n|n.has_tag_name((RDF,"RDF"))).context("기존 PDF의 XMP 정보를 보존할 수 없습니다.")?;
    let touched=|space,name|key(space,name).is_some_and(|k|keys.contains(k));
    let mut clear=vec![];
    for n in root.children().filter(|n|n.has_tag_name((RDF,"Description"))) {
        for attr in n.attributes() {
            if touched(attr.namespace(),attr.name()) {clear.push(attr.range());}
        }
        for child in n.children().filter(Node::is_element) {
            if touched(child.tag_name().namespace(),child.tag_name().name()) {clear.push(child.range());}
        }
    }
    let mut body=format!(r#"<rdf:Description rdf:about="" xmlns:rdf="{RDF}" xmlns:dc="{DC}" xmlns:xmp="{XMP}" xmlns:pdf="{PDF}" xmlns:xmpRights="{RIGHTS}">"#);
    for &(k,ns,name,kind) in NAMES {
        let raw=if k=="genre" {get(fields,"keywords")} else {get(fields,k)};
        if !keys.contains(k) || raw.trim().is_empty() {continue;}
        let prefix=match ns {DC=>"dc",PDF=>"pdf",RIGHTS=>"xmpRights",_=>"xmp"};
        let tag=format!("{prefix}:{name}");
        body.push_str(&format!("<{tag}>"));
        if kind.is_empty() {body.push_str(&xml_text(raw)?);}
        else {
            body.push_str(&format!("<rdf:{kind}>"));
            if kind=="Alt" {body.push_str(&format!("<rdf:li xml:lang=\"x-default\">{}</rdf:li>",xml_text(raw)?));}
            else {for v in split(raw) {body.push_str(&format!("<rdf:li>{}</rdf:li>",xml_text(v)?));}}
            body.push_str(&format!("</rdf:{kind}>"));
        }
        body.push_str(&format!("</{tag}>"));
    }
    body.push_str("</rdf:Description>");
    markup::insert(old,root,clear,&body)
}

pub fn write(path:&Path,dest:&Path,fields:&Fields,patch:&Fields)->Result<()> {
    let mut fields=fields.clone();
    let mut keys=patch.keys().copied().collect::<HashSet<_>>();
    let now=chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    for k in ["pdf_metadata","pdf_modified"] {
        fields.insert(k,now.clone());
        keys.insert(k);
    }
    if keys.contains("genre") || keys.contains("tags") {
        let mut seen=HashSet::new();
        let words=["genre","tags"].into_iter().flat_map(|k|split(get(&fields,k)))
            .filter(|s|seen.insert(s.to_lowercase())).collect::<Vec<_>>().join(", ");
        fields.insert("keywords",words);
        keys.extend(["genre","keywords"]);
    }
    if ["year","month","day"].iter().any(|k|keys.contains(k)) {
        fields.insert("publish_date",publish_date(&fields));
        keys.insert("publish_date");
    }
    pdf::revise(path,dest,|doc,old|Ok((change(old,&fields,&keys)?,Some(dictionary(doc,&fields,&keys)?))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_save_keeps_pages_and_reopens_the_information_dictionary_and_xmp()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let source=Path::new("examples/books/01 Coast.pdf");
        let next=tmp.path().join("out.pdf");
        let after=tmp.path().join("next.pdf");
        let fields=[("title","첫 책 & 두 번째".into()),("writer","가, 나".into()),("genre","사진".into()),("tags","바다, 겨울".into()),
            ("year","2020".into()),("month","3".into()),("language","ko".into()),("rights","수정 금지".into()),
            ("rating","9".into()),("trapped","False".into())].into();
        write(source,&next,&fields,&fields)?;
        let values=read(&next)?;
        for key in fields.keys() {assert_eq!(values[key],fields[key],"{key}");}
        assert!(values.contains_key("pdf_metadata"));
        assert_eq!(Document::load_metadata(&next)?.title.as_deref(),Some(fields["title"].as_str()));
        let clear=[("title","".into()),("rating","".into())].into();
        write(&next,&after,&clear,&clear)?;
        let result=read(&after)?;
        assert_eq!(get(&result,"title"),"");
        assert_eq!(result["rights"],"수정 금지");
        assert_eq!(get(&result,"rating"),"");
        assert!(std::fs::read(&after)?.starts_with(&std::fs::read(source)?));
        Ok(())
    }
}

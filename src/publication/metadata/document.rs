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
    load(path, true)
}

pub(in crate::publication) fn catalogue(path: &Path) -> Result<Fields> {
    load(path, false)
}

// Reuse the cross-reference table already opened by the cover worker.
pub(in crate::publication) fn shelf_fields(pdf: &leaf::pdf::Pdf) -> Fields {
    let mut fields = Fields::new();
    let info = pdf.metadata();
    for (key, raw) in [("title", &info.title), ("writer", &info.author), ("tags", &info.keywords)] {
        if let Some(bytes) = raw.as_deref().filter(|bytes| bytes.len() <= 65536)
            && let Ok(value) = lopdf::decode_text_string(&Object::string_literal(bytes))
        {
            info::set(&mut fields, key, &value);
        }
    }
    keywords(&mut fields);
    if let Some(xmp) = leaf::pdf::catalog_xmp(pdf, super::packed::MAX_XML as usize)
        && let Ok(data) = parse(&xmp) {
        fields.extend(data);
    }
    fields
}

fn keywords(fields: &mut Fields) {
    if let Some(keywords)=fields.remove("tags") {
        let mut words=split(&keywords);
        if let Some(value)=words.next() {fields.insert("genre",value.to_string());}
        let tags=words.collect::<Vec<_>>().join(", ");
        if !tags.is_empty() {fields.insert("tags",tags);}
    }
}

fn load(path: &Path, editing: bool) -> Result<Fields> {
    let mut fields=Fields::new();
    let file=leaf::book_file::open(path)?;
    if file.metadata()?.len()>leaf::preview_bytes::MAX {return Ok(fields);}
    let bytes=leaf::preview_bytes::read(file)?;
    info::pdf(bytes.as_ref(),&mut fields)?;
    if let Some(summary)=fields.get("subject").cloned() {fields.insert("summary",summary);}
    keywords(&mut fields);
    // Some read-only PDFs have a usable Info dictionary but cannot be
    // edited incrementally. Keep those fields available to the catalogue.
    match pdf::structure(bytes.as_ref()) {
        Ok(document) => {
            if let Ok(text) = pdf::xmp(&document) && let Ok(data) = parse(&text) { fields.extend(data); }
        }
        Err(error) if editing => return Err(error),
        Err(_) => {}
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
    fn large_pdf_preserves_every_original_byte_first_page_and_page_tree()->Result<()> {
        use std::{fs::File,io::{Read,Seek,SeekFrom,Write}};
        // The second page has a large, uncompressed image. Do not allocate a
        // matching bitmap or decode that image for the first-page preview.
        let tmp=tempfile::tempdir()?;
        let source=tmp.path().join("images.pdf");
        let dest=tmp.path().join("after.pdf");
        let mut f=File::create(&source)?;
        writeln!(f,"%PDF-1.6")?;
        let mut offsets=Vec::new();
        for body in [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 320 460] >>",
            "<< /Type /Page /Parent 2 0 R /Resources << >> /Contents 5 0 R >>",
            "<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Photo 7 0 R >> >> /Contents 6 0 R >>",
        ] {
            offsets.push(f.stream_position()?);
            writeln!(f,"{} 0 obj\n{body}\nendobj",offsets.len())?;
        }
        for text in ["0 0.4 1 rg 4 4 150 220 re f","q 320 0 0 460 0 0 cm /Photo Do Q"] {
            offsets.push(f.stream_position()?);
            writeln!(f,"{} 0 obj\n<< /Length {} >>\nstream\n{text}\nendstream\nendobj",offsets.len(),text.len())?;
        }
        offsets.push(f.stream_position()?);
        let image_len=8192*16640;
        writeln!(f,"7 0 obj\n<< /Type /XObject /Subtype /Image /Width 8192 /Height 16640 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {image_len} >>\nstream")?;
        f.seek(SeekFrom::Current(image_len))?;
        writeln!(f,"\nendstream\nendobj")?;
        let xref=f.stream_position()?;
        writeln!(f,"xref\n0 8\n0000000000 65535 f ")?;
        for offset in offsets {writeln!(f,"{offset:010} 00000 n ")?;}
        writeln!(f,"trailer\n<< /Root 1 0 R /Size 8 >>\nstartxref\n{xref}\n%%EOF")?;
        drop(f);
        let len=source.metadata()?.len();
        assert!(len>128<<20 && super::super::supported(&source,len).is_none());
        let thumb=crate::art::local_cover(&source).unwrap();
        assert_eq!(read(&source)?["page_count"],"2");
        let fields=[("title","두 번째 그림".into()),("writer","홍길동".into()),("rating","8".into())].into();
        write(&source,&dest,&fields,&fields)?;
        let after=read(&dest)?;
        for k in fields.keys() {assert_eq!(after[k],fields[k]);}
        assert_eq!(after["page_count"],"2");
        assert!(dest.metadata()?.len()>len && dest.metadata()?.len()<len+65536);
        let next=crate::art::local_cover(&dest).unwrap();
        assert!(thumb.as_bytes(0).unwrap()==next.as_bytes(0).unwrap());
        let mut original=File::open(&source)?;
        let mut updated=File::open(&dest)?;
        let (mut a,mut b)=(vec![0;1<<16],vec![0;1<<16]);
        loop {
            let size=original.read(&mut a)?;
            if size==0 {break;}
            updated.read_exact(&mut b[..size])?;
            assert!(a[..size]==b[..size]);
        }
        Ok(())
    }

    #[test]
    fn refuses_signed_and_permission_restricted_files_before_creating_output()->Result<()> {
        let temp=tempfile::tempdir()?;
        let path=temp.path().join("protected.pdf");
        let output=temp.path().join("updated.pdf");
        for mode in ["Perms","Sig","ByteRange"] {
            let mut doc=Document::load("examples/books/01 Coast.pdf")?;
            let guard=if mode=="ByteRange" {lopdf::dictionary!{"ByteRange"=>Object::Array(vec![])}}
                else {lopdf::dictionary!{"Type"=>"Sig"}};
            let id=doc.add_object(guard);
            doc.catalog_mut()?.set(if mode=="Perms" {"Perms"} else {"AcroForm"},id);
            doc.save(&path)?;
            let err=pdf::rate(&path,&output,5).unwrap_err();
            assert!(err.to_string().contains("암호화·서명"),"{err}");
            assert!(!output.exists());
        }
        Ok(())
    }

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
        let mut scanned = Fields::new();
        info::scan(&next, &mut scanned)?;
        for key in ["rating", "title", "writer", "genre", "tags", "language", "rights"] {
            assert_eq!(scanned[key], fields[key], "{key}");
        }
        assert_eq!(scanned["notes"], fields["rights"]);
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

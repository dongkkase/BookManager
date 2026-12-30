use super::*;
use crate::publication::{markup,metadata::{Media,xml_text}};
use roxmltree::{Document,Node};

const KEYS:[&str;6]=["series","volume","number","volume_count","genre","tags"];

fn read<'a>(doc:&'a Document<'a>)->Result<BTreeMap<&'static str,Node<'a,'a>>> {
    let root=doc.root_element();
    ensure!(root.tag_name().name().eq_ignore_ascii_case("ComicInfo"),"ComicInfo.xml의 최상위 요소가 올바르지 않습니다.");
    let mut nodes=BTreeMap::new();
    for node in root.children().filter(|n|n.is_element()) {
        let name=node.tag_name();
        let Some(key)=KEYS.into_iter().find(|&k|name.name().eq_ignore_ascii_case(Media::Comic.legacy(k))) else {continue;};
        if name.namespace()!=root.tag_name().namespace() {continue;}
        ensure!(nodes.insert(key,node).is_none() && node.children().all(|n|n.is_text()),
            "ComicInfo.xml에 중복되거나 복잡한 {} 항목이 있습니다.",name.name());
    }
    Ok(nodes)
}

pub(super) fn fields(text:&str)->Result<Fields> {
    ensure!(text.len() as u64<=META && !text.contains("<!DOCTYPE") && !text.contains("<!ENTITY"),
        "ComicInfo.xml은 외부 선언이 없는 2 MiB 이하의 UTF-8 파일이어야 합니다.");
    if let Some(xml)=text.trim_start_matches('\u{feff}').strip_prefix("<?xml ")
        && let Some((declaration,_))=xml.split_once("?>")
        && let Some((_,encoding))=declaration.split_once("encoding") {
        let clean=encoding.trim_start_matches([' ','\t','\n','\r','=']).to_ascii_lowercase();
        ensure!(clean.starts_with("\"utf-8\"") || clean.starts_with("'utf-8'"),"UTF-8 XML만 지원합니다.");
    }
    let doc=Document::parse(text)?;
    let mut fields=Fields::new();
    for (key,node) in read(&doc)? {
        let value=node.children().filter_map(|n|n.text()).collect::<String>();
        fields.insert(key,value.trim().to_string());
    }
    Ok(fields)
}

// Retain all unedited spans, including extensions, whitespace and page descriptions.
pub(super) fn updated(text:&str,changes:&Fields)->Result<String> {
    let doc=Document::parse(text)?;
    let root=doc.root_element();
    let nodes=read(&doc)?;
    let mut edits=Vec::new();
    let mut extra=String::new();
    ensure!(changes.keys().all(|key| KEYS[1..].contains(key)), "장르·태그·권·화·전체 권수만 수정할 수 있습니다.");
    // New elements follow the same order as the legacy number and tag edits.
    for &key in &KEYS[1..] {
        let Some(value) = changes.get(key) else { continue; };
        let escaped=xml_text(value)?;
        if let Some(node)=nodes.get(key) {
            let range=node.range();
            if value.is_empty() {
                edits.push((range,String::new()));
                continue;
            }
            let raw=&text[range.clone()];
            let next=if let Some(start)=raw.strip_suffix("/>") {
                let tag=raw[1..].split([' ','\n','\r','\t','/']).next().context(BAD)?;
                format!("{start}>{escaped}</{tag}>")
            } else if let Some(i)=raw.rfind("</") {
                let open=raw[..i].char_indices().scan(None,|quote,ch|{
                    if Some(ch.1)==*quote {*quote=None;}
                    else if quote.is_none() && matches!(ch.1,'"'|'\'') {*quote=Some(ch.1);}
                    Some((ch,quote.is_none()))
                }).find(|((_,c),outside)|*outside && *c=='>').context(BAD)?.0.0;
                format!("{}{escaped}{}",&raw[..=open],&raw[i..])
            } else {bail!("ComicInfo.xml 요소의 범위를 확인할 수 없습니다.")};
            edits.push((range,next));
        } else if !value.is_empty() {
            let prefix=markup::prefix(root);
            let name=Media::Comic.legacy(key);
            extra.push_str(&format!("<{prefix}{name}>{escaped}</{prefix}{name}>"));
        }
    }
    let mut output=if extra.is_empty() {text.to_string()} else {markup::insert(text,root,vec![],&extra)?};
    edits.sort_by_key(|v|v.0.start);
    for (range,value) in edits.into_iter().rev() {output.replace_range(range,&value);}
    let checked=fields(&output)?;
    for (key,value) in changes {
        ensure!(get(&checked,key)==value,"저장할 {} 값을 다시 읽을 수 없습니다.",Media::Comic.label(key));
    }
    Ok(output)
}

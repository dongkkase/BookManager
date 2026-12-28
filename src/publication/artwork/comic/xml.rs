//! ComicInfo stores page indexes in reading order, not ZIP order. Preserve
//! extension attributes, comments and page labels while moving the cover.
use super::*;
use crate::publication::markup::prefix;
use roxmltree::{Document,Node};
use std::{collections::HashSet,ops::Range};

type Patch=(Range<usize>,String);

fn name(node:Node<'_,'_>,s:&str)->bool {
    node.is_element() && node.tag_name().name().eq_ignore_ascii_case(s)
}

fn text(s:&str)->String {
    s.replace('&',"&amp;").replace('"',"&quot;").replace('\'',"&apos;").replace('<',"&lt;").replace('>',"&gt;")
}

fn child<'a>(node:Node<'a,'a>,s:&str)->Result<Option<Node<'a,'a>>> {
    let mut children=node.children().filter(|&v|name(v,s) && v.tag_name().namespace()==node.tag_name().namespace());
    let first=children.next();
    ensure!(children.next().is_none(),"ComicInfo.xml에 {s} 항목이 여러 개입니다.");
    Ok(first)
}

fn opening(xml:&str,node:Node<'_,'_>)->Result<usize> {
    let raw=&xml[node.range()];
    let end=raw.find([' ','\t','\n','\r','>','/']).context("잘못된 XML 태그입니다.")?;
    Ok(node.range().start+end)
}

struct Edit<'a> {
    positions: &'a [Option<usize>],
    cover_size: Option<usize>,
    declared: Option<usize>,
}

fn entry(xml:&str,node:Node<'_,'_>,edit:&Edit,seen:&mut HashSet<usize>,changes:&mut Vec<Patch>)->Result<bool> {
    let mut attrs=std::collections::HashMap::new();
    for attr in node.attributes().filter(|a|a.namespace().is_none()) {
        ensure!(attrs.insert(attr.name().to_ascii_lowercase(),attr).is_none(),"페이지 속성이 중복됩니다.");
    }
    let raw=attrs.get("image").context("만화 페이지 번호가 없습니다.")?.value();
    ensure!(!raw.is_empty() && raw.bytes().all(|b|b.is_ascii_digit()),"만화 페이지 번호를 확인하세요.");
    let previous=raw.parse::<usize>()?;
    ensure!(seen.insert(previous),"만화 페이지 번호가 중복되었습니다.");
    let index = match edit.positions.get(previous) {
        Some(Some(next)) => *next,
        Some(None) => {
            // A known deletion only removes the corresponding Page element.
            changes.push((node.range(), String::new()));
            return Ok(false);
        }
        None if edit.declared.is_some_and(|count| previous < count) => {
            // Older renamers kept the pre-deletion count and labels. Retain
            // the unassignable record verbatim outside the live page list.
            let old = &xml[node.range()];
            ensure!(!old.contains("--"), "기존 페이지 정보를 안전하게 보관할 수 없습니다.");
            changes.push((node.range(), format!("<!-- {old} -->")));
            return Ok(false);
        }
        None => anyhow::bail!("만화 페이지 번호가 범위를 벗어납니다."),
    };
    let mut insert=String::new();
    let mut set=|key:&str,value:Option<String>|{
        if let Some(old)=attrs.get(&key.to_ascii_lowercase()) {
            match value {
                Some(v) if old.value()!=v=>changes.push((old.range_value(),text(&v))),
                None=>changes.push((old.range(),String::new())),
                _=>()
            }
        } else if let Some(v)=value {insert+=&format!(" {key}=\"{}\"",text(&v));}
    };
    set("Image",Some(index.to_string()));
    if let Some(size) = edit.cover_size && index == 0 {
        set("Type",Some("FrontCover".into()));
        set("ImageSize",Some(size.to_string()));
        set("ImageWidth",None);
        set("ImageHeight",None);
    } else if edit.cover_size.is_some() && let Some(old)=attrs.get("type") {
        let mut parts=old.value().split([',',' ','\t','\n']).filter(|v|!v.is_empty()).collect::<Vec<_>>();
        if parts.iter().any(|v|v.eq_ignore_ascii_case("FrontCover")) {
            parts.retain(|v|!v.eq_ignore_ascii_case("FrontCover"));
            set("Type",(!parts.is_empty()).then(||parts.join(", ")));
        }
    }
    if !insert.is_empty() {
        let at=opening(xml,node)?;
        changes.push((at..at,insert));
    }
    Ok(index==0)
}

fn append(xml:&str,node:Node<'_,'_>,value:String)->Result<Patch> {
    let range=node.range();
    let raw=&xml[range.clone()];
    if raw.ends_with("/>") {
        Ok((range.end-2..range.end,format!(">{value}</{}{}>",prefix(node),node.tag_name().name())))
    } else {
        let at=range.start+raw.rfind("</").context("ComicInfo.xml 닫는 태그가 없습니다.")?;
        Ok((at..at,value))
    }
}

pub(super) fn update(xml:&str,mapping:&Map,size:usize)->Result<Vec<u8>> {
    let positions = mapping.pages.iter().copied().map(Some).collect::<Vec<_>>();
    rewrite(xml, &positions, mapping.total, Some(size))
}

pub(crate) fn remap(xml: &str, positions: &[Option<usize>], total: usize) -> Result<Vec<u8>> {
    rewrite(xml, positions, total, None)
}

fn rewrite(xml: &str, positions: &[Option<usize>], total: usize, cover_size: Option<usize>) -> Result<Vec<u8>> {
    let doc=Document::parse(xml)?;
    let root=doc.root_element();
    ensure!(name(root,"ComicInfo"),"만화 정보 형식이 올바르지 않습니다.");
    let pages=child(root,"Pages")?;
    let count=child(root,"PageCount")?;
    // A rename must not introduce metadata into a record that never
    // described its pages. The catalogue can count the images directly.
    if cover_size.is_none() && pages.is_none() && count.is_none() {
        return Ok(xml.as_bytes().to_vec());
    }
    let declared = count.and_then(|n| n.text()).and_then(|value| value.trim().parse().ok());
    let edit = Edit { positions, cover_size, declared };
    let mut changes=Vec::new();
    let mut seen=HashSet::new();
    let mut has_cover=false;
    if let Some(list)=pages {
        for page in list.children().filter(|v|name(*v,"Page") && v.tag_name().namespace()==root.tag_name().namespace()) {
            has_cover|=entry(xml,page,&edit,&mut seen,&mut changes)?;
        }
    }
    let mut extra=String::new();
    let p=prefix(root);
    if !has_cover && let Some(size) = cover_size {
        let q=prefix(pages.unwrap_or(root));
        let cover=format!(r#"<{q}Page Image="0" Type="FrontCover" ImageSize="{size}"/>"#);
        if let Some(list)=pages {changes.push(append(xml,list,cover)?);}
        else {extra+=&format!("<{p}Pages>{cover}</{p}Pages>");}
    }
    if let Some(node)=count {
        ensure!(node.children().all(|v|v.is_text()),"ComicInfo.xml 쪽수 태그를 확인하세요.");
        let raw=&xml[node.range()];
        if raw.ends_with("/>") {changes.push(append(xml,node,total.to_string())?);}
        else {
            let end=node.range().start+raw.rfind("</").context("쪽수 태그가 손상되었습니다.")?;
            let start=node.first_child().map_or(end,|v|v.range().start);
            changes.push((start..end,total.to_string()));
        }
    } else {extra+=&format!("<{p}PageCount>{total}</{p}PageCount>");}
    if !extra.is_empty() {changes.push(append(xml,root,extra)?);}
    changes.sort_by_key(|(r,_)|(r.start,r.end));
    let mut result=xml.to_string();
    let mut limit=xml.len();
    for (range,value) in changes.into_iter().rev() {
        ensure!(range.end<=limit && xml.get(range.clone()).is_some(),"페이지 정보의 수정 범위가 겹칩니다.");
        limit=range.start;
        result.replace_range(range,&value);
    }
    Document::parse(&result)?;
    Ok(result.into_bytes())
}

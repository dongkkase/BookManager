use super::packed::read_text;
use anyhow::{Context, Result, ensure};
use roxmltree::{Document, Node};
use std::{fs::File, ops::Range};
use zip::ZipArchive;

const XMP: &str = "http://ns.adobe.com/xap/1.0/";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const EMPTY_XMP: &str = r##"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"></rdf:RDF></x:xmpmeta>"##;
pub const EMPTY_COMIC: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ComicInfo></ComicInfo>";

pub fn package(zip: &mut ZipArchive<File>) -> Result<String> {
    let container = read_text(zip, "META-INF/container.xml")?;
    let doc = Document::parse(&container)?;
    let path = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "rootfile")
        .and_then(|n| n.attribute("full-path")).context("EPUB의 OPF 경로가 없습니다.")?;
    ensure!(zip.index_for_name(path).is_some(), "EPUB의 OPF 항목을 찾지 못했습니다.");
    Ok(path.to_owned())
}

pub fn comic_name<'a>(names: impl Iterator<Item = &'a str>) -> Result<Option<String>> {
    let mut matches = names.filter(|s| s.rsplit(['/', '\\']).next().is_some_and(|n|n.eq_ignore_ascii_case("ComicInfo.xml")));
    let name = matches.next();
    ensure!(matches.next().is_none(), "ComicInfo.xml 항목이 여러 개입니다.");
    Ok(name.map(str::to_owned))
}

pub fn insert(xml: &str, target: Node<'_, '_>, mut remove: Vec<Range<usize>>, add: &str) -> Result<String> {
    let span = target.range();
    let raw = &xml[span.clone()];
    let mut text = xml.to_owned();
    if raw.ends_with("/>") {
        let name = raw[1..].split(['/', ' ', '\n','\t','\r']).next().unwrap_or_default();
        text.replace_range(span.end-2..span.end, &format!(">{add}</{name}>"));
    } else {
        let closing = span.start + raw.rfind("</").context("XML 닫는 태그가 없습니다.")?;
        text.insert_str(closing, add);
    }
    remove.sort_by_key(|r|r.start);
    let mut end = span.end;
    for range in remove.into_iter().rev() {
        ensure!(span.start < range.start && range.end <= end, "XML 태그가 겹칩니다.");
        end = range.start;
        text.replace_range(range, "");
    }
    Document::parse(&text).context("수정한 메타데이터를 다시 읽을 수 없습니다.")?;
    Ok(text)
}

pub fn prefix(node: Node<'_, '_>) -> String {
    node.tag_name().namespace().and_then(|ns|node.lookup_prefix(ns))
        .map_or(String::new(), |prefix|format!("{prefix}:"))
}

pub fn epub_rating(xml: &str, score: u8) -> Result<String> {
    let doc = Document::parse(xml)?;
    let meta = doc.root_element().children().find(|n| n.is_element() && n.tag_name().name()=="metadata")
        .context("EPUB 메타데이터가 없습니다.")?;
    let remove = meta.children().filter(|n| n.is_element() && n.tag_name().name()=="meta"
        && n.attribute("property").or_else(||n.attribute("name")).is_some_and(|name| matches!(
            name.to_ascii_lowercase().as_str(), "schema:ratingvalue"|"calibre:rating"|"rating"|"communityrating"|"community-rating"
        ))).map(|n|n.range()).collect();
    insert(xml, meta, remove, &format!("\n<{}meta name=\"calibre:rating\" content=\"{score}\"/>\n",prefix(meta)))
}

pub fn comic_rating(xml: &str, score: u8) -> Result<String> {
    let doc = Document::parse(xml)?;
    let root = doc.root_element();
    ensure!(root.tag_name().name().eq_ignore_ascii_case("ComicInfo"), "ComicInfo.xml 형식이 아닙니다.");
    let remove = root.children().filter(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("CommunityRating"))
        .map(|n|n.range()).collect();
    let p = prefix(root);
    let score=super::metadata::comic::to_stars(&score.to_string())?;
    insert(xml, root, remove, &format!("\n<{p}CommunityRating>{score}</{p}CommunityRating>\n"))
}

pub fn pdf_rating(xml: &str, score: u8) -> Result<String> {
    let doc = Document::parse(xml)?;
    let rdf = doc.descendants().find(|n|n.has_tag_name((RDF,"RDF"))).context("PDF의 XMP 정보를 보존할 수 없습니다.")?;
    let mut remove = Vec::new();
    for n in rdf.descendants().filter(Node::is_element) {
        if n.has_tag_name((XMP,"Rating")) { remove.push(n.range()); continue; }
        if let Some(attr) = n.attribute_node((XMP,"Rating")) { remove.push(attr.range()); }
    }
    insert(xml, rdf, remove, &format!(
        r#"<rdf:Description xmlns:rdf="{RDF}" rdf:about="" xmlns:xmp="{XMP}"><xmp:Rating>{score}</xmp:Rating></rdf:Description>"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_only_edits_preserve_namespaces_descriptions_and_custom_fields() -> Result<()> {
        let opf = r#"<p:package xmlns:p="urn:opf"><p:metadata><p:meta name="rating" content="3"/><p:meta property="schema:ratingValue">5</p:meta><p:meta name="custom" content="새벽 &amp; 아침"/></p:metadata><p:spine/></p:package>"#;
        let text = epub_rating(opf,7)?;
        assert_eq!(text.matches("rating").count(),1);
        assert!(text.contains(r#"<p:meta name="calibre:rating" content="7"/>"#));
        assert!(text.contains("새벽 &amp; 아침"));
        let text = comic_rating("<ComicInfo/>", 10)?;
        let text = comic_rating(&text, 1)?;
        assert_eq!(text.matches("<CommunityRating>").count(),1);
        assert!(text.contains(">0.5<"));
        let pdf = EMPTY_XMP.replace("</rdf:RDF>", &format!(
            r#"<rdf:Description xmlns:v="{XMP}" v:Rating="1" v:CreatorTool="X"><v:Rating>5</v:Rating></rdf:Description></rdf:RDF>"#
        ));
        let text = pdf_rating(&pdf, 4)?;
        assert!(!text.contains("v:Rating"));
        assert!(text.contains("v:CreatorTool=\"X\""));
        assert!(text.contains("<xmp:Rating>4</xmp:Rating>"));
        Ok(())
    }
}

use super::*;

pub(super) const CONTAINER:&str=r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/package.opf" media-type="application/oebps-package+xml" /></rootfiles></container>"#;
const XML:&str=r#"<?xml version="1.0" encoding="UTF-8"?>"#;
const MIME:&str="application/xhtml+xml";

pub(super) fn package(p:&Project,modified:&str)->Result<String> {
    let title=xml(p.meta("title"));
    let language=xml(p.meta("language"));
    let identifier=xml(p.meta("identifier"));
    let cover=string(&p.cover,"mode");
    let mut out=format!(r#"{XML}<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book-id" xml:lang="{language}"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book-id">{identifier}</dc:identifier><dc:title>{title}</dc:title><dc:language>{language}</dc:language><meta property="dcterms:modified">{modified}</meta>"#);
    for (field,tag) in [("author","creator"),("publisher","publisher"),("description","description"),("rights","rights")] {
        let v=p.meta(field);
        if !v.is_empty() {write!(out,"<dc:{tag}>{}</dc:{tag}>",xml(v))?;}
    }
    let date=p.meta("date");
    if date.len()==10 && chrono::NaiveDate::parse_from_str(date,"%Y-%m-%d").is_ok() {write!(out,"<dc:date>{date}</dc:date>")?;}
    let isbn=p.meta("isbn").trim();
    if !isbn.is_empty() {write!(out,"<dc:identifier>urn:isbn:{}</dc:identifier>",xml(isbn))?;}
    write!(out,r#"</metadata><manifest><item id="nav" href="nav.xhtml" media-type="{MIME}" properties="nav" /><item id="css" href="styles/book.css" media-type="text/css" />"#)?;
    for ch in p.chapters.iter().filter(|ch|!ch.css.is_empty()) {
        write!(out,r#"<item id="css-{0}" href="styles/{0}.css" media-type="text/css" />"#,ch.id)?;
    }
    for ch in &p.chapters {write!(out,r#"<item id="{0}" href="text/{0}.xhtml" media-type="{MIME}" />"#,ch.id)?;}
    let prop=r#" properties="cover-image""#;
    for a in &p.assets {
        let extra=if cover=="image" && a.id==string(&p.cover,"assetId") {prop} else {""};
        write!(out,r#"<item id="{}" href="assets/{}" media-type="{}"{extra} />"#,a.id,a.filename(),a.mime)?;
    }
    if cover!="none" {write!(out,r#"<item id="cover-page" href="cover.xhtml" media-type="{MIME}" />"#)?;}
    if cover=="design" {write!(out,r#"<item id="cover-image" href="cover.svg" media-type="image/svg+xml"{prop} />"#)?;}
    out.push_str("</manifest><spine>");
    if cover!="none" {out.push_str(r#"<itemref idref="cover-page" />"#);}
    for ch in &p.chapters {write!(out,r#"<itemref idref="{}" />"#,ch.id)?;}
    out.push_str("</spine></package>");
    Ok(out)
}

fn subheadings(ch:&Chapter,toc:&mut String)->Result<()> {
    let title=body_title(ch);
    let mut open=vec![];
    let mut long=false;
    ch.content.visit(&mut |n|{
        if long || n.kind!="heading" || n.attr("id").is_empty() || title.is_some_and(|h|std::ptr::eq(h,n)) {return;}
        let label=plain(n);
        if label.trim().is_empty() {return;}
        let next=n.attrs["level"].as_u64().unwrap_or(1);
        let mut sibling=false;
        while open.last().is_some_and(|prev|*prev>=next) {
            if sibling {toc.push_str("</ol>");}
            toc.push_str("</li>");
            open.pop();
            sibling=true;
        }
        if !sibling {toc.push_str("<ol>");}
        let _=write!(toc,r#"<li><a href="text/{}.xhtml#{}">{}</a>"#,ch.id,n.attr("id"),xml(&label));
        open.push(next);
        long=toc.len()>32<<20;
    });
    ensure!(!long,"목차가 32 MiB를 넘습니다.");
    for _ in open {toc.push_str("</li></ol>");}
    Ok(())
}

pub(super) fn nav(p:&Project)->Result<String> {
    let language=xml(p.meta("language"));
    let title=xml(p.meta("title"));
    let mut out=format!(r#"{XML}<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="{language}" xml:lang="{language}"><head><title>{title}</title></head><body><nav epub:type="toc" id="toc"><h1>{title}</h1><ol>"#);
    for ch in p.chapters.iter().filter(|ch|ch.in_toc) {
        write!(out,r#"<li><a href="text/{}.xhtml">{}</a>"#,ch.id,xml(fallback(&ch.toc_title,&ch.title)))?;
        subheadings(ch,&mut out)?;
        out.push_str("</li>");
    }
    out.push_str(r#"</ol></nav><nav epub:type="landmarks"><h2>Landmarks</h2><ol>"#);
    if p.cover["mode"]!="none" {out.push_str(r#"<li><a epub:type="cover" href="cover.xhtml">Cover</a></li>"#);}
    let first=&p.chapters[0];
    write!(out,r#"<li><a epub:type="bodymatter" href="text/{}.xhtml">{}</a></li></ol></nav></body></html>"#,first.id,xml(&first.title))?;
    Ok(out)
}

pub(super) fn svg(p:&Project)->Result<String> {
    let color=string(&p.cover,"color");
    let bg=string(&p.cover,"background");
    let mut out=format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="1800" viewBox="0 0 1200 1800"><rect width="1200" height="1800" fill="{bg}" /><path d="M120 190H1080M120 1560H1080" stroke="{color}" stroke-width="2" /><g fill="{color}" font-family="serif"><text x="120" y="330" font-size="28" letter-spacing="6">{}</text>"#,xml(p.meta("publisher")));
    for (i,line) in p.meta("title").chars().take(112).collect::<Vec<_>>().chunks(14).enumerate() {
        write!(out,r#"<text x="120" y="{}" font-size="64">{}</text>"#,560+i*100,xml(&line.iter().collect::<String>()))?;
    }
    write!(out,r#"<text x="120" y="1430" font-size="30">{}</text><text x="120" y="1660" font-size="36">{}</text></g></svg>"#,
        xml(string(&p.cover,"subtitle")),xml(p.meta("author")))?;
    Ok(out)
}

impl Edition<'_> {
    pub(super) fn cover(&self)->Result<String> {
        let p=self.project;
        let href=if p.cover["mode"]=="image" {format!("assets/{}",self.asset(&p.cover)?.filename())} else {"cover.svg".to_string()};
        let lang=xml(p.meta("language"));
        let title=xml(p.meta("title"));
        Ok(format!(r#"{XML}<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" lang="{lang}" xml:lang="{lang}"><head><title>{title}</title><style>body{{margin:0;text-align:center;}}img{{max-width:100%;max-height:100vh;}}</style></head><body><img src="{href}" alt="{title}" /></body></html>"#))
    }
}

use super::*;
use scraper::ElementRef;

fn write_escaped(out:&mut String,s:&str) {
    for ch in s.chars() {
        match ch {
            '&'=>out.push_str("&amp;"),'<'=>out.push_str("&lt;"),'>'=>out.push_str("&gt;"),'"'=>out.push_str("&quot;"),
            '\n'|'\t'=>out.push(ch),
            _ if !ch.is_control()=>out.push(ch),
            _=>{}
        }
    }
}

fn contents(node:ElementRef<'_>,out:&mut String,depth:u8)->Result<()> {
    ensure!(depth<=40,"붙여넣을 서식의 중첩 단계가 너무 깊습니다.");
    for child in node.children() {
        if let Some(text)=child.value().as_text() {write_escaped(out,text);continue;}
        let Some(el)=ElementRef::wrap(child) else {continue;};
        if el.attr("hidden").is_some() {continue;}
        let tag=match el.value().name() {
            "script"|"style"|"noscript"|"iframe"|"object"|"input"|"select"|"button"|"form"|"video"|"audio"|
            "svg"|"img"|"math"|"template"|"canvas"|"embed"|"head"=>continue,
            n @ ("div"|"p"|"strong"|"b"|"em"|"i"|"code"|"del"|"strike"|"s"|"u"|"a"|"sup"|"sub"|"pre"|
                "h1"|"h2"|"h3"|"h4"|"h5"|"h6"|"ul"|"li"|"ol"|"blockquote"|"hr"|"br"|"table"|"thead"|"tr"|"th"|"tbody"|"td")=>n,
            _=>"span",
        };
        out.push('<');out.push_str(tag);
        for name in ["style","href","start","colspan","rowspan"] {
            if let Some(v)=el.attr(name).filter(|v|v.len()<=4096) {
                if name=="href" && !(tag=="a" && validation::link(v) && !v.starts_with("epub:")) {continue;}
                out.push(' ');out.push_str(name);out.push_str("=\"");
                write_escaped(out,v);
                out.push('"');
            }
        }
        out.push('>');
        contents(el,out,depth+1)?;
        out.push_str("</");out.push_str(tag);out.push('>');
        ensure!(out.len()<=4<<20,"붙여넣을 서식이 너무 큽니다.");
    }
    Ok(())
}

/// Parse clipboard HTML offline. Do not resolve CSS, load media, extract
/// custom IDs, or accept private project links from arbitrary applications.
pub(in crate::writer) fn pasted_html(s:&str)->Result<Arc<Node>> {
    ensure!(s.len()<=1<<20,"붙여넣을 HTML이 1 MiB를 넘습니다.");
    let fragment=s.split_once("<!--StartFragment-->").and_then(|(_,r)|r.split_once("<!--EndFragment-->")).map_or(s,|(html,_)|html);
    let html=scraper::Html::parse_fragment(fragment);
    let mut xml=String::from("<body>");
    contents(html.root_element(),&mut xml,0)?;
    xml.push_str("</body>");
    let doc=parse(&xml)?;
    let (root,_)=markup::convert(doc.root_element(),"",&HashMap::new(),&mut Report::default())?;
    let mut chapter=Chapter::new("");
    chapter.content=root.clone();
    chapter.validate()?;
    ensure!(root.has_content(),"붙여넣을 텍스트가 없습니다.");
    Ok(root)
}

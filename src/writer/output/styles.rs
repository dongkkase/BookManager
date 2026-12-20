use super::*;

pub(super) fn book(p:&Project)->String {
    let s=&p.style;
    let mut value=p.assets.iter().filter(|a|a.kind=="font").map(|a|
        format!("@font-face{{font-family:font-{};src:url(\"../assets/{}\");}}",a.id,a.filename())).collect::<Vec<_>>().join("\n");
    let color=string(s,"color");
    let background=string(s,"background");
    let font=string(s,"font");
    let accent=string(s,"accent");
    let size=number(s,"fontSize",16.)/16.;
    let height=number(s,"lineHeight",1.8);
    let gap=number(s,"paragraphGap",1.);
    let indent=number(s,"indent",0.);
    let heading=number(s,"headingScale",1.8);
    let minor=(heading*0.8).max(1.2);
    value.push_str(&format!("
html{{color:{color};background:{background};font-family:{font};}}
body{{margin:0;padding:1.6em;font-size:{size}em;line-height:{height};overflow-wrap:break-word;}}
p{{margin:0 0 {gap}em;text-indent:{indent}em;}}
h1,h2,h3,h4,h5,h6{{color:{accent};line-height:1.35;margin:1.3em 0 .65em;break-after:avoid;}}
h1{{font-size:{heading}em;}}h2{{font-size:{minor}em;}}h3{{font-size:1.15em;}}
h4{{font-size:1.05em;}}h5{{font-size:1em;}}h6{{font-size:.9em;}}
.chapter-title{{margin-top:0;padding-bottom:.65em;border-bottom:1px solid {accent};}}
a{{color:{accent};}}blockquote{{margin:1em 0;padding:.6em 1em;border-left:3px solid {accent};}}blockquote p{{margin:0;}}
"));
    value.push_str(include_str!("book.css"));
    value.push_str(&p.common_css);
    value.push('\n');
    value
}

pub(super) fn inline(a:&Value)->String {
    let mut css=vec![];
    for (field,key) in [("color","color"),("backgroundColor","background-color"),("fontFamily","font-family")] {
        if let Some(v)=a[field].as_str() {css.push(format!("{key}:{v}"));}
    }
    if let Some(n)=string(a,"fontSize").strip_suffix("px").and_then(|s|s.parse::<usize>().ok()) {
        css.push(format!("font-size:{}rem",n as f64/16.));
    }
    css.join(";")
}

fn format_css(v:&Value,css:&mut Vec<String>) {
    if let Some(name)=v["font"].as_str().filter(|s|*s!="inherit") {css.push(format!("font-family:{name}"));}
    if let Some(n)=v["fontSize"].as_f64() {css.push(format!("font-size:{}rem",n/16.));}
    if let Some(b)=v["bold"].as_bool() {css.push(format!("font-weight:{}",if b {700} else {400}));}
    if let Some(b)=v["italic"].as_bool() {css.push(format!("font-style:{}",if b {"italic"} else {"normal"}));}
    if let Some(c)=v["color"].as_str() {css.push(format!("color:{c}"));}
    if let Some(c)=v["backgroundColor"].as_str() {css.push(format!("background-color:{c}"));}
    if let Some(n)=v["lineHeight"].as_f64() {css.push(format!("line-height:{n}"));}
    if let Some(n)=v["spaceBefore"].as_f64() {css.push(format!("margin-top:{n}em"));}
    if let Some(n)=v["spaceAfter"].as_f64() {css.push(format!("margin-bottom:{n}em"));}
}

pub(super) fn attrs(node:&Node)->String {
    let a=&node.attrs;
    let mut css=vec![];
    let mut attrs=String::new();
    if matches!(node.kind.as_str(),"paragraph"|"heading") {
        let indent=a["firstLineIndent"].as_f64();
        let margin=number(a,"indentLevel",0.)*2.+(-indent.unwrap_or_default()).max(0.);
        if margin>0. {css.push(format!("margin-left:{margin}em"));}
        if let Some(indent)=indent {css.push(format!("text-indent:{indent}em"));}
        format_css(&a["paragraphFormat"],&mut css);
    }
    if let Some(align)=a["textAlign"].as_str() {css.push(format!("text-align:{align}"));}
    if matches!(node.kind.as_str(),"tableCell"|"tableHeader") {
        if let Some(c)=a["backgroundColor"].as_str() {css.push(format!("background-color:{c}"));}
        if let Some(align)=a["verticalAlign"].as_str() {css.push(format!("vertical-align:{align}"));}
        if let Some(pad)=a["cellPadding"].as_f64() {css.push(format!("padding:{}rem",pad/16.));}
    }
    if !css.is_empty() {attrs=format!(" style=\"{}\"",attribute(&css.join(";")));}
    match node.kind.as_str() {
        "orderedList"=>attrs.push_str(&format!(" start=\"{}\"",number(a,"start",1.))),
        "tableCell"|"tableHeader"=>attrs.push_str(&format!(" colspan=\"{}\" rowspan=\"{}\"",number(a,"colspan",1.),number(a,"rowspan",1.))),
        "column"|"columns"=>attrs.push_str(&format!(" class=\"{}\"",node.kind)),
        "paragraph"|"heading"=>{
            if let Some(name)=a["blockStyle"].as_str() {attrs.push_str(&format!(" class=\"bm-style-{name}\""));}
            if !a["paragraphFormat"].is_null() {
                attrs.push_str(&format!(" data-paragraph-format=\"{}\"",attribute(&a["paragraphFormat"].to_string())));
            }
        }
        _=>{}
    }
    attrs
}

pub(super) fn columns(n:&Node)->String {
    let mut widths=vec![];
    if let Some(row)=n.content.first() {
        for cell in &row.content {
            for i in 0..cell.attrs["colspan"].as_u64().unwrap_or(1) as usize {
                widths.push(cell.attrs["colwidth"][i].as_f64().filter(|n|*n>0.).unwrap_or(100.));
            }
        }
    }
    let sum=widths.iter().sum::<f64>();
    let mut html="<colgroup>".to_string();
    for width in widths {let _=write!(html,"<col style=\"width:{:.4}%\" />",width/sum*100.);}
    html.push_str("</colgroup>");
    html
}

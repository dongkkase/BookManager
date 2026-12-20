use super::*;

pub(super) fn property<'a>(el:El<'a,'_>,name:&str)->&'a str {
    el.get("style").rsplit(';').filter_map(|v|v.split_once(':'))
        .find(|(k,_)|k.trim().eq_ignore_ascii_case(name)).map_or("",|(_,v)|v.trim())
}

pub(super) fn color(raw:&str)->Option<String> {
    let s=raw.trim();
    if let Some(hex)=s.strip_prefix('#').filter(|h|h.bytes().all(|v|v.is_ascii_hexdigit())) {
        return match hex.len() {
            3=>Some(format!("#{}",hex.chars().flat_map(|ch|[ch,ch]).collect::<String>())),
            6=>Some(s.to_owned()),_=>None,
        };
    }
    let rgb=s.strip_prefix("rgb(")?.strip_suffix(')')?;
    let parts=rgb.split(',').map(|s|s.trim().parse::<u8>().ok()).collect::<Option<Vec<_>>>()?;
    let [r,g,b]=parts.as_slice() else {return None;};
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

pub(super) fn marks(el:El<'_,'_>,inherited:&[Mark])->Vec<Mark> {
    let mut marks=inherited.to_vec();
    let mut add=|kind:&str|if !kind.is_empty() && !marks.iter().any(|m|m.kind==kind) {marks.push(Mark::new(kind,Value::Null));};
    add(match el.name().as_str() {
        "b"|"strong"=>"bold","i"|"em"=>"italic","u"=>"underline","s"|"del"|"strike"=>"strike",
        "sup"=>"superscript","sub"=>"subscript","code"=>"code",_=>"",
    });
    if matches!(property(el,"font-weight"),"bold"|"600"|"700"|"800"|"900") {add("bold");}
    if matches!(property(el,"font-style"),"italic"|"oblique") {add("italic");}
    let line=property(el,"text-decoration");
    if line.contains("underline") {add("underline");}
    if line.contains("line-through") {add("strike");}
    let mut attrs=marks.iter().find(|m|m.kind=="textStyle").map_or_else(||json!({}),|m|m.attrs.clone());
    for (key,name) in [("color","color"),("backgroundColor","background-color")] {
        if let Some(value)=color(property(el,name)) {attrs[key]=json!(value);}
    }
    let family=property(el,"font-family");
    if matches!(family,"serif"|"sans-serif"|"monospace") {attrs["fontFamily"]=json!(family);}
    let font=property(el,"font-size");
    let size=font.strip_suffix("px").and_then(|s|s.parse::<f32>().ok())
        .or_else(||font.strip_suffix("rem").and_then(|s|s.parse::<f32>().ok()).map(|n|n*16.));
    if let Some(n)=size.map(f32::round).filter(|n|(10.0..=72.0).contains(n)) {attrs["fontSize"]=json!(format!("{n}px"));}
    if attrs.as_object().is_some_and(|a|!a.is_empty()) {
        marks.retain(|m|m.kind!="textStyle");
        marks.push(Mark::new("textStyle",attrs));
    }
    if el.is("a") && !el.get("href").is_empty() {
        let href=el.get("href");
        marks.retain(|m|m.kind!="link");
        marks.push(Mark::new("link",json!({"href":if href.len()<=4096 {href} else {""}})));
    }
    marks
}

fn dim(el:El<'_,'_>,key:&str)->Option<(f64,&'static str)> {
    let decl=property(el,key);
    let raw=if decl.is_empty() {el.get(key).trim()} else {decl};
    let (num,unit)=if let Some(value)=raw.strip_suffix('%') {(value,"%")} else {(raw.strip_suffix("px").unwrap_or(raw),"px")};
    let size=num.parse::<f64>().ok()?;
    if size.is_finite() && size>0. {Some((size,unit))} else {None}
}

pub(super) fn image_size(el:El<'_,'_>,dims:Option<(u32,u32)>)->(f64,&'static str) {
    let mut value=None;
    let parents=el.ancestors().filter(|n|n.is_element() && !n.is("html")).collect::<Vec<_>>();
    for node in parents.into_iter().rev() {
        if node==el && node.is("image") && value.is_some() {continue;}
        if let Some(width)=dim(node,"width") {
            value=Some(if let (Some((n,unit)),"%")=(value,width.1) {(n*width.0/100.,unit)} else {width});
        }
    }
    if value.is_none() && let Some((w,h))=dims {
        let ratio=f64::from(w)/f64::from(h.max(1));
        let width=if let Some((px,"px"))=dim(el,"height") {px*ratio} else {f64::from(w)};
        value=Some((width,"px"));
    }
    let (n,unit)=value.unwrap_or((100.,"%"));
    ((n*100.).round().clamp(100.,if unit=="%" {10000.} else {819200.})/100.,unit)
}

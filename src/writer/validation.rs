use super::*;
use regex::Regex;

pub(crate) const DIVIDERS:[&str;12]=["solid","heavy","double","dashed","dotted","short","shortDouble","dots","stars","diamonds","asterism","flourish"];
pub(crate) const BLOCKS:[&str;6]=["lead","subtitle","note","warning","quotation","signature"];
pub(crate) const INLINE:[&str;4]=["emphasis","muted","keyboard","small"];
pub(crate) const MARKERS:[&str;6]=["yellowMarker","greenMarker","pinkMarker","blueMarker","redPen","greenPen"];

pub(crate) fn valid_id(id:&str)->bool {
    id.len()<=80 && id.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && id.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-' || b==b'_')
}
pub(super) fn plain(s:&str,limit:usize)->bool {
    s.encode_utf16().take(limit+1).count()<=limit && !s.chars().any(|c|matches!(c,'\0'..='\x08'|'\x0b'|'\x0c'|'\x0e'..='\x1f'|'\u{fffe}'|'\u{ffff}'))
}
fn string(v:&Value,limit:usize)->bool {v.as_str().is_some_and(|s|plain(s,limit))}
fn nonempty(v:&Value,limit:usize)->bool {v.as_str().is_some_and(|s|!s.trim().is_empty() && plain(s,limit))}
fn one(v:&Value,values:&[&str])->bool {v.as_str().is_some_and(|s|values.contains(&s))}
fn range(v:&Value,a:f64,b:f64)->bool {v.as_f64().is_some_and(|x|(a..=b).contains(&x))}
fn int(v:&Value,a:i64,b:i64)->bool {v.as_i64().is_some_and(|x|(a..=b).contains(&x))}

pub(crate) fn color(v:&Value)->bool {
    v.as_str().is_some_and(|s|s.len()==7 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit))
}
fn font(v:&Value)->bool {
    static FONT:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)^(serif|sans-serif|monospace|font-a_[a-z0-9_-]+)$").unwrap());
    v.as_str().is_some_and(|s|FONT.is_match(s))
}

pub(crate) fn link(s:&str)->bool {
    static INTERNAL:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)^epub:c_[a-z0-9_-]+(#[a-z][a-z0-9_-]*)?$").unwrap());
    !s.contains(|c:char|c.is_whitespace() || c.is_control() || "<>\"'\\".contains(c)) &&
        (INTERNAL.is_match(s) || url::Url::parse(s).is_ok_and(|u|match u.scheme() {
            "http"|"https"=>u.has_host() && s.contains("://"),
            "mailto"=>!u.path().is_empty(),
            _=>false,
        }))
}

pub(crate) fn paragraph_format(a:&Value)->bool {
    let Some(obj)=a.as_object() else {return false;};
    let Some(id)=a["id"].as_str().and_then(|s|s.strip_prefix("pf_")) else {return false;};
    if id.len()!=36 || Uuid::parse_str(id).is_err() || !nonempty(&a["name"],80) {return false;}
    obj.iter().all(|(k,v)|match k.as_str() {
        "id"=>true,
        "name"|"description"=>string(v,240) && !v.as_str().unwrap_or_default().contains(char::is_control),
        "base"=>one(v,&["paragraph","heading1","heading2","heading3","heading4","heading5","heading6"]),
        "font"=>one(v,&["inherit","serif","sans-serif","monospace"]),
        "color"|"backgroundColor"=>v.is_null() || color(v),
        "fontSize"=>v.is_null() || int(v,10,72),
        "bold"|"italic"=>v.is_null() || v.is_boolean(),
        "lineHeight"=>v.is_null() || range(v,1.,3.),
        "spaceBefore"|"spaceAfter"=>v.is_null() || range(v,0.,5.),
        "firstLineIndent"=>v.is_null() || range(v,-3.,3.),
        "alignment"=>v.is_null() || one(v,&["left","center","right","justify"]),
        "indentLevel"=>int(v,0,8),
        _=>false,
    })
}

pub(super) fn dictionary(v:&Value)->bool {
    let Some(rows)=v["dictionary"].as_array() else {return false;};
    let mut ids=HashSet::new();
    let mut sources=HashSet::new();
    rows.len()<=500 && rows.iter().all(|r|{
        let id=r["id"].as_str().unwrap_or_default();
        valid_id(id) && ids.insert(id) && nonempty(&r["source"],200)
            && sources.insert(r["source"].as_str()) && nonempty(&r["replacement"],2000)
    })
}

fn audio(a:&Value,mark:bool)->bool {
    a["assetId"].as_str().is_some_and(valid_id) && one(&a["kind"],&["effect","background"])
        && a["loop"].is_boolean() && (a["controls"].is_boolean() || !mark && a["controls"].is_null())
        && (range(&a["volume"],0.,1.) || !mark && a["volume"].is_null())
        && (string(&a["title"],2000) || !mark && a["title"].is_null())
}

pub(super) fn mark_valid(m:&Mark)->bool {
    let a=&m.attrs;
    match m.kind.as_str() {
        "bold"|"italic"|"underline"|"strike"|"code"|"superscript"|"subscript"=>true,
        "link"=>a["href"].as_str().is_some_and(link),
        "audioRange"=>audio(a,true) && a["id"].as_str().is_some_and(valid_id),
        "tts"=>a["id"].as_str().is_some_and(valid_id) && one(&a["mode"],&["read","replace","skip"])
            && if a["mode"]=="replace" {nonempty(&a["text"],2000)} else {a["text"].is_null() || string(&a["text"],2000)},
        "inlineStyle"=>one(&a["preset"],&INLINE),
        "highlight"=>one(&a["preset"],&MARKERS),
        "textStyle"=>["color","backgroundColor"].iter().all(|k|a[k].is_null() || color(&a[k]))
            && (a["fontFamily"].is_null() || font(&a["fontFamily"]))
            && (a["fontSize"].is_null() || a["fontSize"].as_str().and_then(|s|s.strip_suffix("px"))
                .is_some_and(|s|s.len()==2 && s.parse::<u8>().is_ok_and(|n|(10..=72).contains(&n)))),
        _=>false,
    }
}

fn attributes(n:&Node)->bool {
    let k=n.kind.as_str();
    let a=&n.attrs;
    if !a.is_null() && !a.is_object() {return false;}
    if !a["id"].is_null() && !a["id"].as_str().is_some_and(valid_id) {return false;}
    if !a["dividerStyle"].is_null() && (k!="horizontalRule" || !one(&a["dividerStyle"],&DIVIDERS)) {return false;}
    if !a["textAlign"].is_null() && !one(&a["textAlign"],&["left","center","right","justify"]) {return false;}
    for name in ["indentLevel","firstLineIndent","blockStyle","paragraphFormat"] {
        let v=&a[name];
        if v.is_null() {continue;}
        if !matches!(k,"paragraph"|"heading") {return false;}
        if !match name {
            "indentLevel"=>int(v,0,8),"firstLineIndent"=>range(v,-3.,3.),"blockStyle"=>one(v,&BLOCKS),
            _=>paragraph_format(v),
        } {return false;}
    }
    match k {
        "text"=>!n.text.is_empty() && plain(&n.text,2<<20),
        "heading"=>int(&a["level"],1,6),
        "orderedList"=>a["start"].is_null() || int(&a["start"],1,100000),
        "listItem"=>n.content.first().is_some_and(|c|c.kind=="paragraph"),
        "columns"=>matches!(n.content.len(),2|3),
        "footnote"=>a["id"].as_str().is_some_and(valid_id) && (a["text"].is_null() || string(&a["text"],20000)),
        "media"=>a["url"].as_str().and_then(media::video).is_some() && (a["title"].is_null() || string(&a["title"],2000)),
        "audio"=>audio(a,false),
        "image"=>a["assetId"].as_str().is_some_and(valid_id) && ["alt","caption"].iter().all(|k|a[k].is_null() || string(&a[k],2000))
            && (a["widthUnit"].is_null() || one(&a["widthUnit"],&["%","px"]))
            && range(&a["width"],1.,if a["widthUnit"]=="px" {8192.} else {100.})
            && one(&a["align"],&["left","center","right"])
            && (a["textWrap"].is_null() || one(&a["textWrap"],&["none","left","right"]))
            && (a["decorative"].is_null() || a["decorative"].is_boolean()),
        "tableCell"|"tableHeader"=>(a["backgroundColor"].is_null() || color(&a["backgroundColor"]))
            && (a["verticalAlign"].is_null() || one(&a["verticalAlign"],&["top","middle","bottom"]))
            && (a["cellPadding"].is_null() || range(&a["cellPadding"],0.,32.))
            && ["colspan","rowspan"].iter().all(|k|a[k].is_null() || int(&a[k],1,100))
            && (a["colwidth"].is_null() || a["colwidth"].as_array().is_some_and(|arr|arr.iter().all(|v|range(v,0.,10000.)))),
        _=>true,
    }
}

fn child(parent:&str,node:&Node)->bool {
    match parent {
        "doc"|"blockquote"|"tableHeader"|"tableCell"|"column"|"listItem"=>node.block(),
        "bulletList"|"orderedList"=>node.kind=="listItem",
        "paragraph"|"heading"=>node.inline(),
        "codeBlock"=>node.kind=="text",
        "table"=>node.kind=="tableRow",
        "tableRow"=>matches!(node.kind.as_str(),"tableCell"|"tableHeader"),
        "columns"=>node.kind=="column",
        _=>false,
    }
}

fn validate_node<'a>(n:&'a Node,depth:usize,count:&mut usize,ranges:&mut HashMap<&'a str,&'a Value>)->Result<()> {
    *count+=1;
    ensure!(*count<=MAX_NODES && depth<=40,"본문이 너무 크거나 중첩 단계가 너무 깊습니다.");
    ensure!(attributes(n) && (n.kind=="text" || n.text.is_empty()),"본문 속성을 확인하세요. {}",n.kind);
    if matches!(n.kind.as_str(),"doc"|"listItem"|"bulletList"|"orderedList"|"table"|"tableRow"|"tableCell"|"tableHeader"|"column"|"blockquote") {
        ensure!(!n.content.is_empty(),"{} 안에 본문이 필요합니다.",n.kind);
    }
    let mut spoken=false;
    let mut sound=false;
    for m in &n.marks {
        ensure!(mark_valid(m) && (m.attrs.is_null() || m.attrs.is_object()),"본문 서식을 확인하세요. {}",m.kind);
        if matches!(m.kind.as_str(),"tts"|"audioRange") {
            ensure!(matches!(n.kind.as_str(),"text"|"hardBreak"),"낭독 범위에 문자가 필요합니다.");
            if m.kind=="tts" {ensure!(!spoken,"낭독 범위가 겹칩니다.");spoken=true;}
            else {
                ensure!(!sound,"오디오 범위가 겹칩니다.");
                sound=true;
                let id=m.attrs["id"].as_str().unwrap_or_default();
                if let Some(old)=ranges.insert(id,&m.attrs) {ensure!(old==&m.attrs,"오디오 범위의 설정이 다릅니다.");}
            }
        }
    }
    for c in &n.content {
        ensure!(child(&n.kind,c),"{} 안에 {} 요소를 넣을 수 없습니다.",n.kind,c.kind);
        validate_node(c,depth+1,count,ranges)?;
    }
    Ok(())
}

impl Chapter {
    pub fn validate(&self)->Result<usize> {
        ensure!(valid_id(&self.id) && self.id.starts_with("c_") && self.content.kind=="doc"
            && plain(&self.css,100000) && plain(&self.title,2000) && plain(&self.toc_title,2000),"장 정보를 확인하세요.");
        let mut count=0;
        validate_node(&self.content,0,&mut count,&mut HashMap::new())?;
        Ok(count)
    }
}

impl Project {
    pub fn validate(&self)->Result<()> {
        self.validate_by(|chapter|chapter.validate())
    }
    pub fn validate_by(&self,mut inspect:impl FnMut(&Arc<Chapter>)->Result<usize>)->Result<()> {
        ensure!(self.is_supported(),"지원하지 않는 프로젝트 버전입니다.");
        ensure!(valid_id(&self.id) && self.revision<=9_007_199_254_740_991,"프로젝트 ID와 버전을 확인하세요.");
        ensure!((1..=CHAPTERS).contains(&self.chapters.len()) && self.assets.len()<=1000,"최대 2,000장과 자료 1,000개까지 보관할 수 있습니다.");
        for key in ["title","author","language","publisher","date","description","rights","isbn","identifier"] {
            ensure!(string(&self.metadata[key],if key=="description" {20000} else {2000}),"책 정보를 확인하세요. {key}");
        }
        let s=&self.style;
        ensure!(font(&s["font"]) && ["color","accent","background"].iter().all(|key|color(&s[key])),"본문 서체와 색상을 확인하세요.");
        for (k,a,b) in [("fontSize",10.,32.),("lineHeight",1.,3.),("paragraphGap",0.,3.),("indent",0.,3.),("headingScale",1.,3.)] {
            ensure!(range(&s[k],a,b),"본문 서식을 확인하세요. {k}");
        }
        let cover=&self.cover;
        ensure!(one(&cover["mode"],&["none","design","image"]) && color(&cover["color"]) && color(&cover["background"])
            && string(&cover["assetId"],80) && string(&cover["subtitle"],300),"표지 설정을 확인하세요.");
        ensure!(self.tts.is_null() || dictionary(&self.tts),"발음 사전의 중복과 입력 길이를 확인하세요.");
        ensure!(plain(&self.common_css,100000),"공통 CSS를 확인하세요.");
        let mut ids=HashSet::new();
        let mut bytes=0;
        for a in &self.assets {
            ensure!(a.id.starts_with("a_") && valid_id(&a.id) && ids.insert(&a.id) && plain(&a.name,2000)
                && (1..=SINGLE).contains(&a.size) && media::kind(&a.extension)==Some((&a.kind,&a.mime)),"자료 정보를 확인하세요.");
            bytes+=a.size;
        }
        ensure!(bytes<=ASSETS,"전체 자료가 128 MiB를 넘습니다.");
        let mut nodes=0;
        for chapter in &self.chapters {
            ensure!(ids.insert(&chapter.id),"중복된 장 ID가 있습니다.");
            nodes+=inspect(chapter)?;
            ensure!(nodes<=MAX_NODES,"문서의 요소 수가 너무 많습니다.");
        }
        Ok(())
    }
}

//! The subset of Markdown supported by the existing release screen. Never
//! evaluate HTML. Only a standalone image and exact screen headings are active.
use crate::work::Tab;
use regex::{Captures,Regex};
use std::{ops::Range,sync::LazyLock};
use url::Url;

static INLINE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\[([^\]]+)\]\((https?://[^)\s]+)\)|\*\*([^*]+)\*\*|`([^`]+)`").unwrap());
static BULLET:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^([ \t]*)([-*]|\d+\.)[ \t]+(.+)$").unwrap());
static IMAGE:LazyLock<Regex>=LazyLock::new(||Regex::new(r#"(?i)^!\[([^\]]*)\]\(\s*(https://[^\s)]+)(?:\s+(?:"[^"]*"|'[^']*'))?\s*\)$"#).unwrap());
static TAG:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)^<img\b([^<>]*)/?\s*>$").unwrap());
static ATTRIBUTE:LazyLock<Regex>=LazyLock::new(||Regex::new(r#"(?i)(?:^|\s+)(src|alt|width|height)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'<>]+))"#).unwrap());
static ENTITY:LazyLock<Regex>=LazyLock::new(||Regex::new(r"&(#(?:[xX][\da-fA-F]{1,8}|\d{1,8})|amp|quot|apos|lt|gt|nbsp);").unwrap());

fn decode(text:&str)->String {
    ENTITY.replace_all(text,|caps:&Captures<'_>|{
        let c=match &caps[1] {
            "amp"=>Some('&'),"quot"=>Some('"'),"apos"=>Some('\''),"gt"=>Some('>'),"lt"=>Some('<'),"nbsp"=>Some(' '),
            n if n.starts_with("#x") || n.starts_with("#X")=>u32::from_str_radix(&n[2..],16).ok().and_then(char::from_u32),
            n=>n[1..].parse().ok().and_then(char::from_u32),
        };
        c.filter(|v|!v.is_control()).map_or_else(||caps[0].to_string(),|c|c.to_string())
    }).into_owned()
}

pub(super) fn web(text:&str)->Option<Url>{
    if text.len()>8192 || text.chars().any(|c|c.is_control() || c.is_whitespace() || c=='\\') {return None;}
    let url=Url::parse(text).ok()?;
    (matches!(url.scheme(),"http"|"https") && url.host_str().is_some() && url.port().is_none()
        && url.username().is_empty() && url.password().is_none()).then_some(url)
}

pub(super) fn image_source(text:&str)->bool {
    let Some(url)=web(text) else{return false;};
    if url.scheme()!="https"{return false;}
    match url.host_str(){
        Some("github.com")=>url.path().strip_prefix("/user-attachments/assets/").is_some_and(|tail|{
            let name=tail.strip_suffix('/').unwrap_or(tail);
            !name.is_empty() && name.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-')
        }),
        Some("user-images.githubusercontent.com"|"private-user-images.githubusercontent.com"|
            "secured-user-images.githubusercontent.com")=>url.path()!="/",
        _=>false,
    }
}

#[derive(Debug,Clone,Default)]
pub(super) struct Illustration {
    pub src:String,
    pub alt:String,
    pub width:Option<u32>,
    pub height:Option<u32>,
}

fn image(line:&str)->Option<Illustration>{
    let mut photo=Illustration::default();
    if let Some(tag)=TAG.captures(line) {
        for attr in ATTRIBUTE.captures_iter(&tag[1]){
            let value=decode(attr.get(2).or_else(||attr.get(3)).or_else(||attr.get(4))?.as_str());
            let dimension=||value.parse::<u32>().ok().filter(|v|(1..=4096).contains(v));
            match attr[1].to_ascii_lowercase().as_str(){
                "src"=>photo.src=value,
                "alt"=>photo.alt=value,
                "width"=>photo.width=dimension(),
                "height"=>photo.height=dimension(),
                _=>{}
            }
        }
    } else {
        let result=IMAGE.captures(line)?;
        photo.alt=decode(&result[1]);
        photo.src=decode(&result[2]);
    }
    photo.alt=photo.alt.chars().take(500).collect();
    image_source(&photo.src).then_some(photo)
}

#[derive(Clone,Debug)]
pub(super) enum Style {Strong,Code,Link(String)}

#[derive(Clone,Debug,Default)]
pub(super) struct Rich {
    pub text:String,
    pub marks:Vec<(Range<usize>,Style)>,
}

fn rich(text:&str)->Rich{
    let mut result=Rich::default();
    let mut end=0;
    for cap in INLINE.captures_iter(text).take(256){
        let Some(entire)=cap.get(0) else{continue;};
        let (label,style)=if let Some(link)=cap.get(2) {
            let Some(dest)=web(&decode(link.as_str())) else {continue;};
            (&cap[1],Style::Link(dest.into()))
        } else if let Some(label)=cap.get(3){(label.as_str(),Style::Strong)}
        else {(&cap[4],Style::Code)};
        result.text.push_str(&text[end..entire.start()]);
        let start=result.text.len();
        result.text.push_str(label);
        result.marks.push((start..result.text.len(),style));
        end=entire.end();
    }
    result.text.push_str(&text[end..]);
    result
}

#[derive(Clone,Debug)]
pub(super) enum Block {
    Heading(usize,Rich),
    Text(Rich),
    Item(usize,String,Rich),
    Code(String),
    Image(Illustration),
}

#[derive(Clone,Debug,Default)]
pub(super) struct Article {
    pub blocks:Vec<Block>,
    pub destinations:Vec<Tab>,
    pub clipped:bool,
}

fn destination(caption:&Rich)->Option<Tab>{
    match caption.marks.as_slice() {
        []=>{}
        [(range,Style::Strong)] if *range==(0..caption.text.len())=>{}
        _=>return None,
    }
    Some(match caption.text.trim(){
        "폴더"=>Tab::Folder,
        "압축 파일 구조 정리(평탄화)"=>Tab::Organizer,
        "내부 파일명 변경"=>Tab::Renamer,
        "메타데이터 관리"=>Tab::Metadata,
        "공유 서버"=>Tab::Sharing,
        _=>return None,
    })
}

fn paragraph(rows:&mut Vec<&str>,out:&mut Article) {
    if rows.is_empty(){return;}
    out.blocks.push(Block::Text(rich(&rows.join("\n"))));
    rows.clear();
}

pub(super) fn parse(text:&str)->Article {
    let mut out=Article::default();
    let mut para=Vec::new();
    let mut indent=Vec::new();
    let mut code=None::<Vec<&str>>;
    let body=text.replace("\r\n","\n").replace('\r',"\n");
    for line in body.split('\n') {
        if out.blocks.len()>=768 {out.clipped=true;break;}
        if line.starts_with("```"){
            paragraph(&mut para,&mut out);
            indent.clear();
            if let Some(lines)=code.take(){out.blocks.push(Block::Code(lines.join("\n")));}
            else {code=Some(vec![]);}
            continue;
        }
        if let Some(lines)=&mut code {lines.push(line);continue;}
        if let Some(found)=BULLET.captures(line) {
            paragraph(&mut para,&mut out);
            let depth=found[1].bytes().fold(0,|x,b|if b==b'\t'{x+(4-x%4)}else{x+1});
            while indent.last().is_some_and(|&n|n>depth){indent.pop();}
            if indent.last()!=Some(&depth) {indent.push(depth);}
            let marker=if found[2].ends_with('.') {found[2].chars().take(12).collect()}else{"•".to_string()};
            out.blocks.push(Block::Item((indent.len()-1).min(8),marker,rich(&found[3])));
            continue;
        }
        indent.clear();
        let level=line.bytes().take_while(|&b|b==b'#').count();
        if (1..=3).contains(&level) && line[level..].starts_with(char::is_whitespace)
            && !line[level..].trim().is_empty() {
            paragraph(&mut para,&mut out);
            let caption=rich(line[level..].trim());
            if let Some(tab)=destination(&caption) && !out.destinations.contains(&tab){out.destinations.push(tab);}
            out.blocks.push(Block::Heading(level,caption));
        } else if let Some(photo)=image(line.trim()) {
            paragraph(&mut para,&mut out);
            out.blocks.push(Block::Image(photo));
        } else if line.trim().is_empty() {paragraph(&mut para,&mut out);}
        else {para.push(line);}
    }
    paragraph(&mut para,&mut out);
    if let Some(lines)=code {out.blocks.push(Block::Code(lines.join("\n")));}
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_plain_or_bold_headings_offer_safe_navigation(){
        let a=parse("## **메타데이터 관리**\r\n- 첫째\n\t- 둘째\n\t  1. [설명](https://example.org)\n\n# 폴더\n### 폴더\n# [공유 서버](https://example.org)\n## `내부 파일명 변경`\n## 압축 파일 구조 정리(평탄화) 파일 삭제\n```\n# 공유 서버\n```");
        assert_eq!(a.destinations,[Tab::Metadata,Tab::Folder]);
        assert!(matches!(&a.blocks[3],Block::Item(2,m,t) if m=="1." && matches!(&t.marks[0].1,Style::Link(_))));
        assert!(matches!(a.blocks.last(),Some(Block::Code(v)) if v=="# 공유 서버"));
        let rich=rich("책 **제목** `코드` [링크](https://example.org) [파일](file:///secret)");
        assert_eq!(rich.marks.len(),3);
        assert_eq!(&rich.text[rich.marks[0].0.clone()],"제목");
        assert!(rich.text.ends_with("[파일](file:///secret)"));
    }

    #[test]
    fn images_only_load_from_github_attachments_and_dedicated_cdns(){
        let img=image(r#"<img width="700" height="9999" alt="화면 &amp; &#xBD81;" src="https://github.com/user-attachments/assets/0fde-7b/" />"#).unwrap();
        assert_eq!((&*img.alt,img.width,img.height),("화면 & 북",Some(700),None));
        assert!(image("![그림](https://user-images.githubusercontent.com/a/b '제목')").is_some());
        for p in ["file:///etc","javascript:alert()","data:text/plain,1","http://github.com/user-attachments/assets/12",
            "https://github.com/user-attachments/assets/other/name","https://user-images.githubusercontent.com.example.org/image",
            "https://user-images.githubusercontent.com:3000/a","https://id@user-images.githubusercontent.com/x",
            "https://github.com/other?path=/user-attachments/assets/v1","https://github.com/user-attachments/assets/%2e%2e"]{
            assert!(!image_source(p),"{p}");
        }
    }
}

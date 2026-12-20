use super::*;

const LIMIT:usize=96<<20;

struct Body<'a> {
    edition:&'a Edition<'a>,
    tags:Tags,
    notes:Vec<(String,String)>,
    playing:HashSet<String>,
}

fn text(n:&Node)->Result<String> {
    if n.kind=="hardBreak" {return Ok("<br />".into());}
    ensure!(n.marks.len()<=128,"글자 서식이 지나치게 중첩됐습니다.");
    let mut value=xml(&n.text);
    for m in &n.marks {
        let a=&m.attrs;
        let tag=match m.kind.as_str() {
            "bold"=>"strong","italic"=>"em","underline"=>"u","strike"=>"s","code"=>"code",
            "superscript"=>"sup","subscript"=>"sub",
            "inlineStyle"|"highlight"=>{
                let (tag,style)=if m.kind=="highlight" {("mark","highlight")} else {("span","style")};
                value=format!("<{tag} class=\"bm-{style}-{}\">{value}</{tag}>",string(a,"preset"));
                continue;
            }
            "link"=>{
                let href=string(a,"href");
                let url=if href.get(..5).is_some_and(|s|s.eq_ignore_ascii_case("epub:")) {
                    let (target,fragment)=href[5..].split_once('#').unwrap_or((&href[5..],""));
                    if fragment.is_empty() {format!("{target}.xhtml")} else {format!("{target}.xhtml#{fragment}")}
                } else {href.to_string()};
                value=format!("<a href=\"{}\">{value}</a>",attribute(&url));
                continue;
            }
            "textStyle"=>{
                let css=styles::inline(a);
                if !css.is_empty() {value=format!("<span style=\"{}\">{value}</span>",attribute(&css));}
                continue;
            }
            _=>continue,
        };
        value=format!("<{tag}>{value}</{tag}>");
    }
    Ok(value)
}

fn sound(a:&Value,asset:&Asset,range:bool)->String {
    let controls=a["controls"]!=false;
    let display=if controls {" controls=\"controls\""} else if range {" hidden=\"hidden\""} else {""};
    let repeat=if a["loop"]==true {" loop=\"loop\""} else {""};
    let linked=if range {format!(" data-bookmanager-audio-range=\"{}\"",string(a,"id"))} else {String::new()};
    let title=fallback(string(a,"title"),&asset.name);
    let volume=number(a,"volume",1.);
    format!("<audio{display} preload=\"none\"{repeat}{linked} data-bookmanager-audio-controls=\"{controls}\" data-bookmanager-audio-volume=\"{volume}\" data-bookmanager-audio-kind=\"{}\" title=\"{}\" src=\"../assets/{}\">{}</audio>",
        string(a,"kind"),attribute(title),asset.filename(),xml(title))
}

fn divider(n:&Node,id:&str)->String {
    let kind=n.attr("dividerStyle");
    if kind.is_empty() {return format!("<hr{id} />");}
    let class=format!(" class=\"bm-divider bm-divider-{kind}\"");
    let symbol=match kind {
        "dots"=>"● ● ●","stars"=>"✦ ✦ ✦","diamonds"=>"◆ ◇ ◆","asterism"=>"⁂","flourish"=>"❦",
        _=>return format!("<hr{id}{class} />"),
    };
    format!("<div{id}{class} role=\"separator\"><span aria-hidden=\"true\">{symbol}</span></div>")
}

impl Body<'_> {
    fn inline(&mut self,n:&Node)->Result<String> {
        let mut value=text(n)?;
        if let Some(m)=n.marks.iter().find(|v|v.kind=="tts") {
            let mode=string(&m.attrs,"mode");
            let id=string(&m.attrs,"id");
            let replacement=if mode=="replace" {format!(" data-bm-tts-text=\"{}\"",attribute(string(&m.attrs,"text")))} else {String::new()};
            value=format!("<span data-bm-tts=\"{mode}\" data-bm-tts-id=\"{id}\"{replacement}>{value}</span>");
        }
        if let Some(m)=n.marks.iter().find(|v|v.kind=="audioRange") {
            let id=string(&m.attrs,"id");
            let player=if self.playing.insert(id.into()) {sound(&m.attrs,self.edition.asset(&m.attrs)?,true)} else {String::new()};
            value=format!("{player}<span data-bookmanager-audio-range=\"{id}\">{value}</span>");
        }
        Ok(value)
    }

    fn field(&mut self,text:&str)->Result<String> {
        let node=self.edition.dictionary.field(text,&mut self.tags)?;
        let mut value=String::new();
        for inline in &node.content {value.push_str(&self.inline(inline)?);}
        Ok(value)
    }

    fn picture(&mut self,n:&Node,id:&str)->Result<String> {
        let a=&n.attrs;
        let image=self.edition.asset(a)?;
        let width=number(a,"width",100.);
        let unit=fallback(n.attr("widthUnit"),"%");
        let (data,css)=match n.attr("textWrap") {
            "left"=>(" data-text-wrap=\"left\"","float:right;margin:0 0 .75em 1.2em"),
            "right"=>(" data-text-wrap=\"right\"","float:left;margin:0 1.2em .75em 0"),
            _=>("",match n.attr("align") {"center"=>"margin:0 auto","right"=>"margin:0 0 0 auto",_=>"margin:0 auto 0 0"}),
        };
        let (alt,role)=if a["decorative"]==true {("", " role=\"presentation\"")} else {(n.attr("alt"),"")};
        let caption=if n.attr("caption").is_empty() {String::new()} else {format!("<figcaption>{}</figcaption>",self.field(n.attr("caption"))?)};
        Ok(format!("<figure{id}{data} style=\"width:{width}{unit};{css};max-width:100%\"><img src=\"../assets/{}\" alt=\"{}\"{role} />{caption}</figure>",image.filename(),attribute(alt)))
    }

    fn node(&mut self,n:&Node,out:&mut String)->Result<()> {
        let anchor=n.attr("id");
        let id=if anchor.is_empty() {String::new()} else {format!(" id=\"{anchor}\"")};
        let tag=match n.kind.as_str() {
            "doc"=>"","paragraph"=>"p",
            "heading"=>["h1","h2","h3","h4","h5","h6"][n.attrs["level"].as_u64().unwrap_or(1) as usize-1],
            "blockquote"=>"blockquote","bulletList"=>"ul","orderedList"=>"ol","listItem"=>"li",
            "table"=>"table","tableRow"=>"tr","tableCell"=>"td","tableHeader"=>"th","columns"|"column"=>"div","codeBlock"=>"pre",
            "text"|"hardBreak"=>{out.push_str(&self.inline(n)?);return Ok(());}
            "footnote"=>{
                self.notes.push((anchor.into(),n.attr("text").into()));
                write!(out,"<sup><a{id} epub:type=\"noteref\" role=\"doc-noteref\" href=\"#note-{anchor}\">{}</a></sup>",self.notes.len())?;
                return Ok(());
            }
            "horizontalRule"=>{out.push_str(&divider(n,&id));return Ok(());}
            "image"=>{out.push_str(&self.picture(n,&id)?);return Ok(());}
            "media"=>{
                let url=video(n.attr("url")).context("영상 링크를 확인하세요.")?;
                let provider=if url.starts_with("https://vimeo.com/") {"Vimeo"} else {"YouTube"};
                let url=xml(&url);
                let caption=xml(fallback(n.attr("title"),provider));
                write!(out,"<figure{id} class=\"external-media\"><figcaption>{caption}</figcaption><p><a href=\"{url}\">{provider} · {url}</a></p></figure>")?;
                return Ok(());
            }
            "audio"=>{
                let a=&n.attrs;
                let asset=self.edition.asset(a)?;
                let controls=a["controls"]!=false;
                let caption=if controls {format!("<figcaption>{}</figcaption>",self.field(fallback(n.attr("title"),&asset.name))?)} else {String::new()};
                write!(out,"<figure{id} class=\"audio {}\" data-bookmanager-audio-controls=\"{controls}\">{caption}{}</figure>",
                    n.attr("kind"),sound(a,asset,false))?;
                return Ok(());
            }
            _=>bail!("알 수 없는 본문 요소입니다."),
        };
        if !tag.is_empty() {write!(out,"<{tag}{id}{}>",styles::attrs(n))?;}
        match tag {
            "table"=>{out.push_str(&styles::columns(n));out.push_str("<tbody>");}
            "pre"=>out.push_str("<code>"),
            "p" if n.content.is_empty()=>out.push_str("<br />"),
            _=>{}
        }
        for child in &n.content {
            self.node(child,out)?;
            ensure!(out.len()<=LIMIT,"생성한 장이 96 MiB를 넘습니다. 장을 나눠 주세요.");
        }
        if tag=="table" {out.push_str("</tbody>");}
        if tag=="pre" {out.push_str("</code>");}
        if !tag.is_empty() {write!(out,"</{tag}>")?;}
        Ok(())
    }
}

impl Edition<'_> {
    pub(super) fn chapter(&self,ch:&Chapter)->Result<String> {
        let language=self.project.meta("language");
        let locale=attribute(language);
        let mut links="<link rel=\"stylesheet\" type=\"text/css\" href=\"../styles/book.css\" />".to_string();
        if !ch.css.is_empty() {write!(links,"<link rel=\"stylesheet\" type=\"text/css\" href=\"../styles/{}.css\" />",ch.id)?;}
        let mut page=format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{locale}\" xml:lang=\"{locale}\"><head><meta charset=\"utf-8\" /><title>{}</title>{links}</head><body>",xml(&ch.title));
        let mut view=Body{edition:self,tags:Tags::default(),notes:vec![],playing:HashSet::new()};
        view.tags.reserve(&ch.content);
        let doc=self.dictionary.annotate(&ch.content,&mut view.tags)?;
        let mut content=String::new();
        view.node(&doc,&mut content)?;
        if !view.notes.is_empty() {
            let label=if language.starts_with("ko") {"각주"} else {"Footnotes"};
            write!(content,"<section class=\"footnotes\" aria-label=\"{label}\">")?;
            for (i,(id,note)) in std::mem::take(&mut view.notes).into_iter().enumerate() {
                if i>0 {content.push('\n');}
                write!(content,"<aside id=\"note-{id}\" epub:type=\"footnote\" role=\"doc-footnote\"><p><a href=\"#{id}\" role=\"doc-backlink\">{} ↩</a> {}</p></aside>",i+1,view.field(&note)?)?;
                ensure!(content.len()<=LIMIT,"각주가 너무 많습니다. 장을 나눠 주세요.");
            }
            content.push_str("</section>");
        }
        if body_title(ch).is_none() {writeln!(page,"<h1 class=\"chapter-title\">{}</h1>",view.field(&ch.title)?)?;}
        page.push_str(&content);
        page.push_str("</body></html>");
        Ok(page)
    }
}

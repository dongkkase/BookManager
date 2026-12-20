//! Reuse the native EPUB package loader for spine order, embedded fonts,
//! navigation, covers and ZIP resource resolution. The browser builds its
//! own sanitized, sandboxed document from the chapter markup.
use super::{catalog,format,wire::{self,Query,Reply}};
use anyhow::{Context,Result,ensure};
use leaf::epub::{Publication,resolve};
use scraper::{Html,Selector};
use serde_json::{Value,json};
use std::{collections::{HashMap,HashSet},fs::File,io::{self,Read},path::Path,sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

const MAX_BOOK:u64=256<<20;
const MAX_RESULT:usize=96<<20;
const MAX_RESOURCE:u64=96<<20;

fn mime(path:&str)->Option<&'static str> {
    let p=Path::new(path);
    catalog::image_mime(p).or_else(||format(p).filter(|k|k.kind=="audio").map(|k|k.mime)).or_else(||{
        match catalog::ext(p).as_str() {
            "svg"=>Some("image/svg+xml"),"apng"=>Some("image/apng"),"ttf"=>Some("font/ttf"),"otf"=>Some("font/otf"),
            "woff"=>Some("font/woff"),"woff2"=>Some("font/woff2"),"eot"=>Some("application/vnd.ms-fontobject"),_=>None,
        }
    })
}

pub(super) fn asset(req:&Query,file:File,key:&str)->Result<Reply> {
    ensure!(key.len()<=4096 && !key.contains(['\\',':','\0']) && key.split('/').all(|s|!matches!(s,""|"."|"..")));
    let mime=mime(key).context("리소스 형식")?;
    let mut zip=zip::ZipArchive::new(file)?;
    ensure!(zip.len()<=32_768);
    let file=zip.index_for_name(key).or_else(||zip.file_names().position(|n|n.replace('\\',"/").trim_start_matches("./").trim_start_matches('/').nfc().eq(key.nfc()))).context("리소스")?;
    let item=zip.by_index(file)?;
    let len=item.size();
    ensure!(item.is_file() && !item.is_symlink() && len<=MAX_RESOURCE && item.compressed_size()<=MAX_RESOURCE);
    let mut result=if wire::header(req,"range").is_some() || len>8<<20 {
        let mut stage=tempfile::tempfile()?;
        ensure!(io::copy(&mut item.take(len+1),&mut stage)?==len);
        wire::file(req,Path::new(key),stage,mime,false)
    }else{
        let mut bytes=Vec::new();
        item.take(len+1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64==len);
        wire::reply(200,mime,bytes)
    };
    if mime=="image/svg+xml" {
        wire::set(&mut result,"content-security-policy","sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:");
    }
    wire::set(&mut result,"cache-control","private, max-age=3600");
    Ok(result)
}

fn href(id:&str,name:&str)->String {
    format!("/api/viewer/epub-asset/{id}?asset={}",wire::encode(name))
}

fn resource(book:&Publication,id:&str,path:&str,raw:&str,map:&mut Value)->Option<String> {
    let real=book.archive.picture(path,raw)?;
    mime(&real)?;
    let url=href(id,&real);
    map[&real]=json!(url);
    if let Some(target)=resolve(path,raw) {
        let target=target.split('#').next().unwrap_or_default();
        if target!=real && mime(target).is_some() {map[target]=json!(url);}
    }
    Some(url)
}

fn css(book:&Publication,id:&str,base:&str,style:&str,resources:&mut Value)->String {
    static URL:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(r#"(?i)url\(\s*['"]?([^'")]+)['"]?\s*\)"#).unwrap());
    URL.replace_all(style,|cap:&regex::Captures<'_>|{
        let src=cap[1].trim();
        if src.starts_with('#') || src.starts_with("data:") {return cap[0].to_owned();}
        let target=resource(book,id,base,src,resources).unwrap_or_else(||"about:blank".into());
        format!("url(\"{target}\")")
    }).into_owned()
}

fn viewport(doc:&Html)->Value {
    static META:LazyLock<Selector>=LazyLock::new(||Selector::parse("meta[name=viewport][content]").unwrap());
    if let Some(v)=doc.select(&META).next().and_then(|el|el.attr("content")) {
        let mut width=None;
        let mut height=None;
        for pair in v.split([',',';']) {
            let Some((key,raw))=pair.trim().split_once('=') else{continue;};
            let Some(value)=raw.trim().parse::<f64>().ok().filter(|n|*n>0. && *n<=100_000.) else{continue;};
            match key.trim() {"width"=>width=Some(value),"height"=>height=Some(value),_=>{}}
        }
        if let (Some(width),Some(height))=(width,height) {return json!({"width":width,"height":height});}
    }
    Value::Null
}

fn chapter(book:&Publication,id:&str,index:usize,title:&str,fixed:bool)->Result<Value> {
    static RES:LazyLock<Selector>=LazyLock::new(||Selector::parse("link[href],style,[src],[href],[style],image").unwrap());
    static PARTS:LazyLock<Selector>=LazyLock::new(||Selector::parse("body h1,body h2,body h3,body h4,body p,body li,body pre,body td,body img,body image,body audio").unwrap());
    static TITLE:LazyLock<Selector>=LazyLock::new(||Selector::parse("title,h1,h2").unwrap());
    static BODY:LazyLock<Selector>=LazyLock::new(||Selector::parse("body").unwrap());
    let section=&book.spine[index];
    let path=&section.path;
    let dom=Html::parse_document(&section.html);
    let mut resources=json!({});
    let mut links=HashSet::new();
    let mut styles=String::new();
    for element in dom.select(&RES) {
        if element.value().name()=="link" {
            if let Some(url)=element.attr("href") && let Some(real)=book.archive.picture(path,url) {
                links.insert(real);
            }
        }else{
            for (name,raw) in element.value().attrs() {
                if matches!(name,"href"|"src"|"xlink:href") {resource(book,id,path,raw,&mut resources);}
                if name=="style" {css(book,id,path,raw,&mut resources);}
            }
            if element.value().name()=="style" {css(book,id,path,&element.text().collect::<String>(),&mut resources);}
        }
    }
    for (style_path,sheet) in &book.styles {
        if links.contains(style_path) {
            styles.push_str(&css(book,id,style_path,sheet,&mut resources));
            styles.push('\n');
            ensure!(styles.len()<=12<<20);
        }
    }
    let mut blocks=Vec::new();
    let mut text=String::new();
    let mut tracks=Vec::new();
    for node in dom.select(&PARTS) {
        let kind=node.value().name();
        if matches!(kind,"img"|"image") {
            if let Some(raw)=node.attr("src").or_else(||node.attr("href"))
                && let Some(src)=resource(book,id,path,raw,&mut resources) {
                blocks.push(json!({"type":"image","src":src,"alt":node.attr("alt").unwrap_or_default(),"name":raw}));
            }
        }else if kind=="audio" {
            let mut sources=vec![];
            for source in node.attr("src").into_iter().chain(node.children().filter_map(scraper::ElementRef::wrap).filter_map(|n|n.attr("src"))) {
                if let Some(src)=resource(book,id,path,source,&mut resources) {
                    sources.push(json!({"src":src,"name":source,"type":mime(source)}));
                }
            }
            if !sources.is_empty() {
                tracks.push(json!({"id":format!("audio-{index}-{}",tracks.len()),"sources":sources,
                    "title":node.attr("title").unwrap_or("오디오"),"loop":node.attr("loop").is_some()}));
            }
        }else{
            if matches!(kind,"li"|"td") && node.select(&PARTS).next().is_some() {continue;}
            let value=node.text().collect::<String>();
            let value=value.trim();
            if value.is_empty() {continue;}
            if !text.is_empty() {text.push_str("\n\n");}
            text.push_str(value);
            blocks.push(json!({"type":"text","text":value}));
        }
        ensure!(blocks.len()<=100_000 && text.len()<=16<<20);
    }
    if text.is_empty() && let Some(body)=dom.select(&BODY).next() {
        let raw=body.text().collect::<String>();
        text=raw.trim().to_owned();
        if !text.is_empty() {blocks.push(json!({"type":"text","text":text}));}
    }
    let title=if !title.is_empty() {title.to_owned()}else{
        dom.select(&TITLE).map(|n|n.text().collect::<String>()).find(|s|!s.trim().is_empty())
            .unwrap_or_else(||catalog::name(Path::new(path)))
    };
    let layout=if fixed || index==0 && book.added_cover {"pre-paginated"}else{"reflowable"};
    Ok(json!({"name":path,"title":title,"text":text,"chapterIndex":index,"audioTracks":tracks,"blocks":blocks,
        "originalOnly":blocks.is_empty() && tracks.is_empty(),"original":{"html":section.html.as_ref(),"resourceUrls":resources,
            "stylesheet":styles,"layout":layout,"viewport":viewport(&dom)}}))
}

pub(super) fn document(file:File,id:&str)->Result<Value> {
    let len=file.metadata()?.len();
    ensure!(len>0 && len<=MAX_BOOK);
    let mut bytes=Vec::new();
    file.take(len+1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==len);
    let mut book=Publication::new(bytes.into())?;
    let opf=book.archive.names().find(|s|s.to_ascii_lowercase().ends_with(".opf")).map(str::to_owned);
    let mut metadata=json!({});
    let mut fixed=false;
    if let Some(key)=opf && let Ok(text)=book.archive.string(&key) && let Ok(xml)=roxmltree::Document::parse(&text) {
        for element in xml.descendants().filter(|n|n.is_element()) {
            let name=element.tag_name().name();
            let text=element.text().unwrap_or_default().trim();
            if name=="meta" && element.attribute("property")==Some("rendition:layout") {fixed=text=="pre-paginated";}
            if matches!(name,"title"|"creator"|"language"|"publisher"|"description"|"identifier") && metadata[name].is_null() {
                metadata[name]=json!(text);
            }
        }
    }
    let by_name=book.spine.iter().enumerate().map(|(i,s)|(s.path.as_str(),i)).collect::<HashMap<_,_>>();
    let mut toc=Vec::new();
    let mut titles=HashMap::new();
    for (key,title,depth) in &book.toc {
        let (name,anchor)=key.split_once('#').unwrap_or((key,""));
        if let Some(i)=by_name.get(name) {
            titles.entry(*i).or_insert(title.as_str());
            toc.push(json!({"id":format!("epub-toc-{}",toc.len()),"title":title,"entryName":name,
                "anchor":anchor,"chapterIndex":i,"depth":depth}));
        }
    }
    let mut chapters=Vec::new();
    let mut total=0_usize;
    for index in 0..book.spine.len() {
        let item=chapter(&book,id,index,titles.get(&index).copied().unwrap_or(""),fixed)?;
        total=total.saturating_add(serde_json::to_vec(&item)?.len());
        ensure!(total<=MAX_RESULT);
        chapters.push(item);
    }
    if toc.is_empty() {
        toc=chapters.iter().enumerate().map(|(i,chapter)|json!({"id":format!("epub-chapter-{i}"),
            "title":chapter["title"],"entryName":chapter["name"],"anchor":"","chapterIndex":i})).collect();
    }
    let mut result=json!({"metadata":metadata,"fonts":[],"stylesheet":""});
    result["chapters"]=Value::Array(chapters);
    result["toc"]=Value::Array(toc);
    Ok(result)
}

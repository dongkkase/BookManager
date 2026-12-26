use super::*;

struct Reader<'a> {
    source:&'a str,
    assets:&'a HashMap<String,AssetInfo>,
    report:&'a mut Report,
    anchors:HashMap<String,String>,
    budget:usize,
}

struct Paragraph<'a,'i> {
    blocks:Vec<Arc<Node>>,
    runs:Vec<Arc<Node>>,
    anchors:Vec<&'a str>,
    owner:El<'a,'i>,
}

fn block(el:El<'_,'_>)->bool {
    matches!(el.name().as_str(),"p"|"div"|"section"|"article"|"header"|"footer"|"main"|"nav"|"aside"|
        "h1"|"h2"|"h3"|"h4"|"h5"|"h6"|"blockquote"|"ul"|"ol"|"pre"|"hr"|"table"|"figure"|"img"|"audio"|
        "svg"|"video"|"dl")
}
fn section(el:El<'_,'_>)->bool {matches!(el.name().as_str(),"p"|"h1"|"h2"|"h3"|"h4"|"h5"|"h6")}

pub(super) fn convert(body:El<'_,'_>,source:&str,assets:&HashMap<String,AssetInfo>,report:&mut Report)
    ->Result<(Arc<Node>,HashMap<String,String>)> {
    let mut reader=Reader{source,assets,report,anchors:HashMap::new(),budget:128<<20};
    let blocks=reader.flow(body,&style::marks(body,&[]))?;
    let mut doc=Node::doc(blocks);
    reader.register(body.get("id"),&mut Arc::make_mut(&mut doc).content[0]);
    Ok((doc,reader.anchors))
}

// Only the provider link and plain caption survive import. A mixed figure
// with prose, images or unrelated links stays in the regular conversion path.
fn movie(n:El<'_,'_>)->Option<Arc<Node>> {
    let (url,title)=if n.is("figure") {
        let source=n.get("data-media-url");
        if source.is_empty() && !n.get("class").split_ascii_whitespace().any(|s|s=="external-media") {return None;}
        let mut caption=None;
        let mut address=None;
        let has_prose=|e:El<'_,'_>|e.children().any(|c|c.is_text() && c.text().is_some_and(|s|!s.trim().is_empty()));
        if has_prose(n) {return None;}
        for child in n.children().filter(El::is_element) {
            if child.is("figcaption") && caption.is_none() {
                if child.descendants().filter(El::is_element).any(|v|![
                    "figcaption","span","b","i","em","strong","small","u","sup","sub","br",
                ].iter().any(|name|v.is(name))) {return None;}
                caption=Some(child.words());
                continue;
            }
            if address.is_some() {return None;}
            let link=if child.is("p") && !has_prose(child) && child.children().filter(El::is_element).count()==1 {
                child.children().find(El::is_element)?
            } else {child};
            if !link.is("a") || link.children().any(|c|c.is_element()) {return None;}
            address=Some(video(link.get("href"))?);
        }
        let url=if source.is_empty() {address?} else {
            let url=video(source)?;
            if address.is_some_and(|href|href!=url) {return None;}
            url
        };
        let title=if n.get("data-title").trim().is_empty() {caption.unwrap_or_default()} else {n.get("data-title").to_owned()};
        (url,title)
    } else {
        let raw=if n.get("src").trim().is_empty() {n.get("data")}else{n.get("src")};
        (leaf::epub::embedded_video(raw)?,n.get("title").to_owned())
    };
    Some(Node::leaf("media",json!({"url":url,"title":limited(title.trim(),2000)})))
}

impl Reader<'_> {
    fn warn(&mut self,kind:Notice) {self.report.warn(kind,self.source);}

    fn register(&mut self,id:&str,n:&mut Arc<Node>) {
        if id.is_empty() || self.anchors.contains_key(id) {return;}
        if n.attr("id").is_empty() {Arc::make_mut(n).attrs["id"]=json!(uid("n"));}
        self.anchors.insert(id.to_owned(),n.attr("id").into());
    }

    fn flush(&mut self,p:&mut Paragraph<'_,'_>,force:bool) {
        let n=p.runs.iter().take_while(|n|n.kind=="text" && n.text.trim_matches(' ').is_empty()).count();
        p.runs.drain(0..n);
        while p.runs.last().is_some_and(|n|n.kind=="text" && n.text.trim_matches(' ').is_empty()) {p.runs.pop();}
        if let Some(n)=p.runs.first_mut() && n.text.starts_with(' ') {Arc::make_mut(n).text=n.text.trim_start_matches(' ').into();}
        if let Some(n)=p.runs.last_mut() && n.text.ends_with(' ') {Arc::make_mut(n).text=n.text.trim_end_matches(' ').into();}
        if p.runs.is_empty() && !force && p.anchors.is_empty() {return;}
        let level=p.owner.name().strip_prefix('h').and_then(|v|v.parse::<u8>().ok()).filter(|n|(1..=6).contains(n));
        let mut attrs=json!({});
        if let Some(n)=level {attrs["level"]=json!(n);}
        let css=style::property(p.owner,"text-align");
        let align=if css.is_empty() {p.owner.get("align")} else {css};
        if matches!(align,"left"|"center"|"right"|"justify") {attrs["textAlign"]=json!(align);}
        let mut block=Node::group(if level.is_some() {"heading"} else {"paragraph"},attrs,std::mem::take(&mut p.runs));
        for id in p.anchors.drain(..) {self.register(id,&mut block);}
        p.blocks.push(block);
    }

    fn flow(&mut self,el:El<'_,'_>,marks:&[Mark])->Result<Vec<Arc<Node>>> {
        let mut p=Paragraph{blocks:vec![],runs:vec![],anchors:vec![],owner:el};
        for child in el.children() {self.visit(&mut p,child,marks)?;}
        let force=section(el) && p.blocks.is_empty();
        self.flush(&mut p,force);
        Ok(p.blocks)
    }

    fn visit<'a,'i>(&mut self,p:&mut Paragraph<'a,'i>,n:El<'a,'i>,marks:&[Mark])->Result<()> {
        static SPACE:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(r"[\t\r\n ]+").unwrap());
        if n.is_text() {
            let text=SPACE.replace_all(n.text().unwrap_or_default()," ");
            let bytes=text.len()+marks.iter().map(|m|128+m.attrs["href"].as_str().map_or(0,str::len)).sum::<usize>();
            self.budget=self.budget.checked_sub(bytes).context("본문 서식 데이터가 너무 많습니다.")?;
            if !text.is_empty() {p.runs.push(Node::run(text.into_owned(),marks.to_vec()));}
            return Ok(());
        }
        if !n.is_element() {return Ok(());}
        let name=n.name();
        if matches!(name.as_str(),"iframe"|"object"|"embed"|"figure") && let Some(mut video)=movie(n) {
            self.flush(p,false);
            self.register(n.get("id"),&mut video);
            p.blocks.push(video);
            return Ok(());
        }
        if matches!(name.as_str(),"script"|"style"|"link"|"iframe"|"object"|"embed"|"form"|"input"|"button") {
            self.warn(if n.is("style") || n.is("link") {Notice::Style} else {Notice::Structure});
            return Ok(());
        }
        if !n.get("data-bm-tts").is_empty() || !n.get("data-bookmanager-audio-range").is_empty()
            || n.get("type").contains("note") || matches!(name.as_str(),"ruby"|"math") {self.warn(Notice::Structure);}
        if block(n) {
            self.flush(p,false);
            p.blocks.append(&mut self.section(n,marks)?);
        } else {
            if !n.get("id").is_empty() {p.anchors.push(n.get("id"));}
            if n.is("a") && !n.get("name").is_empty() {p.anchors.push(n.get("name"));}
            if n.is("br") {p.runs.push(Node::leaf("hardBreak",Value::Null));return Ok(());}
            let next=style::marks(n,marks);
            for child in n.children() {self.visit(p,child,&next)?;}
        }
        Ok(())
    }

    fn embed(&mut self,el:El<'_,'_>,parent:El<'_,'_>)->Arc<Node> {
        let sound=el.is("audio");
        let kind=if sound {"audio"} else {"image"};
        let mut href=el.get("src");
        if href.is_empty() {href=el.get("href");}
        if href.is_empty() && sound && let Some(v)=el.children().find(|n|n.is("source")) {href=v.get("src");}
        let asset=reference(self.source,href).and_then(|(path,_)|self.assets.get(&path)).filter(|a|a.kind==kind);
        let Some(asset)=asset else {
            self.warn(Notice::Media);
            let alt=el.get(if sound {"title"} else {"alt"});
            return if !alt.is_empty() {Node::paragraph(&limited(alt,2000))}
                else {Node::paragraph(&format!("[{}]",limited(if href.is_empty() {kind} else {href},2000)))};
        };
        let attrs=if sound {
            let volume=el.get("data-bookmanager-audio-volume").parse::<f32>().ok().filter(|v|v.is_finite()).unwrap_or(1.).clamp(0.,1.);
            let title=if el.get("title").is_empty() {&asset.label} else {el.get("title")};
            json!({"assetId":asset.id,"title":limited(title,2000),"kind":if el.get("data-bookmanager-audio-kind")=="background" {"background"} else {"effect"},
                "loop":el.has_attribute("loop"),"controls":el.get("data-bookmanager-audio-controls")!="false","volume":volume})
        } else {
            let caption=parent.children().find(|v|v.is("figcaption")).map(|n|limited(&n.words(),2000)).unwrap_or_default();
            let (width,unit)=style::image_size(el,asset.dims);
            json!({"assetId":asset.id,"alt":limited(el.get("alt"),2000),"caption":caption,"width":width,"widthUnit":unit,
                "align":"center","decorative":el.get("role")=="presentation"})
        };
        let mut node=Node::leaf(kind,attrs);
        self.register(el.get("id"),&mut node);
        node
    }

    fn table(&mut self,el:El<'_,'_>,marks:&[Mark])->Result<Vec<Arc<Node>>> {
        let mut result=vec![];
        if let Some(caption)=el.children().find(|n|n.is("caption")) {result.push(Node::paragraph(&caption.words()));}
        let mut rows=vec![];
        for row in el.descendants().filter(|n|n.is("tr") && n.ancestors().find(|v|v.is("table"))==Some(el)) {
            let mut cells=vec![];
            for cell in row.children().filter(|v|v.is("th") || v.is("td")) {
                let span=|k:&str|cell.get(k).parse::<usize>().unwrap_or(1).clamp(1,100);
                let mut attrs=json!({"colspan":span("colspan"),"rowspan":span("rowspan")});
                if let Some(bg)=style::color(style::property(cell,"background-color")) {attrs["backgroundColor"]=json!(bg);}
                let vertical=style::property(cell,"vertical-align");
                if matches!(vertical,"top"|"middle"|"bottom") {attrs["verticalAlign"]=json!(vertical);}
                let mut body=self.flow(cell,marks)?;
                if body.is_empty() {body.push(Node::paragraph(""));}
                let mut c=Node::group(if cell.is("th") {"tableHeader"} else {"tableCell"},attrs,body);
                self.register(cell.get("id"),&mut c);
                cells.push(c);
            }
            if !cells.is_empty() {rows.push(Node::group("tableRow",Value::Null,cells));}
        }
        result.push(if rows.is_empty() {Node::paragraph("")} else {Node::group("table",Value::Null,rows)});
        Ok(result)
    }

    fn list(&mut self,el:El<'_,'_>,marks:&[Mark])->Result<Arc<Node>> {
        let mut items=vec![];
        for li in el.children().filter(|n|n.is("li")) {
            let mut parts=self.flow(li,marks)?;
            if !parts.first().is_some_and(|n|n.kind=="paragraph") {parts.insert(0,Node::paragraph(""));}
            let mut n=Node::group("listItem",Value::Null,parts);
            self.register(li.get("id"),&mut n);
            items.push(n);
        }
        if items.is_empty() {return Ok(Node::paragraph(""));}
        let start=el.get("start").parse::<u32>().ok().filter(|s|(1..=100000).contains(s)).unwrap_or(1);
        Ok(if el.is("ol") {Node::group("orderedList",json!({"start":start}),items)} else {Node::group("bulletList",Value::Null,items)})
    }

    fn section(&mut self,el:El<'_,'_>,inherited:&[Mark])->Result<Vec<Arc<Node>>> {
        let marks=style::marks(el,inherited);
        let mut out=match el.name().as_str() {
            "img"|"audio"=>vec![self.embed(el,el)],
            "svg"=>{
                if let Some(image)=el.descendants().find(|n|n.is("image")) {vec![self.embed(image,el)]}
                else {self.warn(Notice::Media);vec![Node::paragraph("[SVG]")]}
            }
            "figure" if el.children().filter(El::is_element).all(|n|n.is("img") || n.is("audio") || n.is("figcaption"))
                && el.children().filter(|n|n.is("img") || n.is("audio")).count()==1=>{
                let item=el.children().find(|n|n.is("img") || n.is("audio")).context("자료를 찾을 수 없습니다.")?;
                vec![self.embed(item,el)]
            }
            "video"=>{self.warn(Notice::Media);vec![Node::paragraph(if el.get("title").is_empty() {"[video]"} else {el.get("title")})]}
            "hr"=>vec![Node::leaf("horizontalRule",Value::Null)],
            "pre"=>{
                let raw=el.descendants().filter(|v|v.is_text()).filter_map(|v|v.text()).collect::<String>();
                let content=if raw.is_empty() {vec![]} else {vec![Node::run(raw,vec![])]};
                vec![Node::group("codeBlock",Value::Null,content)]
            }
            "ul"|"ol"=>vec![self.list(el,&marks)?],
            "table"=>self.table(el,&marks)?,
            "blockquote"=>{
                let mut content=self.flow(el,&marks)?;
                if content.is_empty() {content.push(Node::paragraph(""));}
                vec![Node::group("blockquote",Value::Null,content)]
            }
            _=>self.flow(el,&marks)?,
        };
        if !el.get("id").is_empty() {
            if out.is_empty() {out.push(Node::paragraph(""));}
            self.register(el.get("id"),&mut out[0]);
        }
        Ok(out)
    }
}

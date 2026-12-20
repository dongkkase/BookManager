use super::*;

fn metadata(project:&mut Project,meta:El<'_,'_>,key:&str,path:&Path) {
    let value=|name:&str|meta.children().filter(|n|n.is(name)).map(|n|n.words()).filter(|v|!v.is_empty()).collect::<Vec<_>>().join(", ");
    for (k,tag) in [("title","title"),("author","creator"),("publisher","publisher"),("description","description"),("rights","rights")] {
        let mut text=value(tag);
        if k=="title" && text.is_empty() {text=path.file_stem().map(|s|s.to_string_lossy().into_owned()).unwrap_or_default();}
        if !text.is_empty() {project.metadata[k]=json!(limited(&text,if k=="description" {20000} else {2000}));}
    }
    if let Some(code)=meta.children().find(|n|n.is("language")).map(|n|n.words()).filter(|s|!s.is_empty()) {
        project.metadata["language"]=json!(limited(&code,2000));
    }
    let ids=meta.children().filter(|n|n.is("identifier"));
    let selected=ids.clone().find(|n|n.get("id")==key).map(|n|n.words()).unwrap_or_else(||value("identifier"));
    if !selected.is_empty() {project.metadata["identifier"]=json!(limited(&selected,2000));}
    if let Some(code)=ids.clone().find(|n|n.get("scheme").eq_ignore_ascii_case("isbn")
        || n.words().to_ascii_lowercase().starts_with("urn:isbn:")).map(|n|n.words()) {
        let isbn=if code.to_ascii_lowercase().starts_with("urn:isbn:") {&code[9..]} else {&code};
        project.metadata["isbn"]=json!(limited(isbn,2000));
    }
    if let Some(date)=value("date").get(..10) && chrono::NaiveDate::parse_from_str(date,"%Y-%m-%d").is_ok() {
        project.metadata["date"]=json!(date);
    }
}

fn asset(item:&Item,source:&mut Source,book:&mut Book,targets:&mut Targets,report:&mut Report)->Result<()> {
    let file=&item.path;
    let kind=&item.mime;
    if kind=="text/css" {report.warn(Notice::Style,if file.is_empty() {&item.id} else {file});return Ok(());}
    if !["image/","audio/","font/","application/vnd.ms-opentype","application/font-","application/x-font-","video/"]
        .into_iter().any(|s|kind.starts_with(s)) || targets.assets.contains_key(file) {return Ok(());}
    let name=file.rsplit('/').next().unwrap_or_default();
    let ext=extension(Path::new(name));
    if ext!="jpeg" && media::kind(&ext).is_none() {
        report.warn(Notice::Media,if file.is_empty() {&item.id} else {file});
        return Ok(());
    }
    if !source.names.contains_key(file) {report.warn(Notice::Missing,file);return Ok(());}
    let data=source.data(file,SINGLE as u64)?;
    let label=limited(name,2000);
    let Ok(id)=book.add(&label,data) else {
        ensure!(book.project.assets.len()<1000 &&
            book.project.assets.iter().map(|a|a.size).sum::<usize>()+source.archive.entries[source.names[file]].size as usize<=ASSETS,
            "가져오는 자료가 1,000개 또는 128 MiB를 넘습니다.");
        report.warn(Notice::Media,file);
        return Ok(());
    };
    let entry=book.project.asset(&id).context("자료 등록에 실패했습니다.")?;
    let dims=if entry.kind=="image" {
        image::ImageReader::new(std::io::Cursor::new(&book.resources[&id])).with_guessed_format()?.into_dimensions().ok()
    } else {None};
    targets.assets.insert(file.clone(),AssetInfo{id,label,kind:entry.kind.clone(),dims});
    Ok(())
}

fn navigation(source:&mut Source,items:&[Item],ncx:&str,report:&mut Report)->Result<HashMap<String,String>> {
    let nav=items.iter().find(|item|item.flag("nav") && !item.path.is_empty());
    let toc=items.iter().find(|item|item.id==ncx).or_else(||items.iter().find(|item|item.mime=="application/x-dtbncx+xml"));
    let mut titles=HashMap::new();
    let Some(toc)=nav.or(toc) else {return Ok(titles);};
    if !source.names.contains_key(&toc.path) {report.warn(Notice::Missing,&toc.id);return Ok(titles);}
    let raw=source.xml(&toc.path)?;
    let xml=parse(&raw)?;
    let mut insert=|href:&str,title:String|{
        if !title.is_empty() && let Some((path,_))=reference(&toc.path,href) {
            titles.entry(path).or_insert_with(||limited(&title,2000));
        }
    };
    if nav.is_some() {
        if let Some(list)=xml.descendants().find(|n|n.is("nav") &&
            (n.get("type").split_whitespace().any(|v|v=="toc") || n.get("role")=="doc-toc")) {
            for link in list.descendants().filter(|n|n.is("a")) {insert(link.get("href"),link.words());}
        }
    } else {
        for point in xml.descendants().filter(|n|n.is("navPoint")) {
            if let Some(href)=point.children().find(|n|n.is("content"))
                && let Some(label)=point.children().find(|n|n.is("navLabel")) {insert(href.get("src"),label.words());}
        }
    }
    Ok(titles)
}

pub(super) fn read(source:&mut Source,book:&mut Book,targets:&mut Targets,report:&mut Report,path:&Path,p:&Progress)
    ->Result<(Vec<String>,HashMap<String,String>)> {
    let raw=source.xml("META-INF/container.xml")?;
    let xml=parse(&raw)?;
    let mut roots=xml.descendants().filter(|v|v.is("rootfile"));
    let root=roots.clone().find(|v|v.get("media-type")=="application/oebps-package+xml").or_else(||roots.next())
        .context("EPUB 패키지가 없습니다.")?;
    let (package,_)=reference("",root.get("full-path")).context("올바르지 않은 패키지 위치입니다.")?;
    let raw=source.xml(&package)?;
    let xml=parse(&raw)?;
    let opf=xml.root_element();
    ensure!(opf.is("package"),"EPUB 패키지 형식을 확인하세요.");
    let node=|tag:&str|opf.children().find(|n|n.is(tag)).context("EPUB 패키지에 필수 항목이 없습니다.");
    let meta=node("metadata")?;
    let manifest=node("manifest")?;
    let order=node("spine")?;
    metadata(&mut book.project,meta,opf.get("unique-identifier"),path);
    let mut used=HashSet::new();
    let mut items=vec![];
    for entry in manifest.children().filter(|v|v.is("item")) {
        let id=entry.get("id");
        ensure!(!id.is_empty() && used.insert(id) && items.len()<10000,"자료 ID가 중복되거나 목록이 너무 큽니다.");
        let path=reference(&package,entry.get("href")).map(|v|v.0).unwrap_or_default();
        items.push(Item{id:id.into(),path,mime:entry.get("media-type").into(),properties:entry.get("properties").into()});
    }
    let by_id:HashMap<_,_>=items.iter().map(|item|(item.id.as_str(),item)).collect();
    for (i,item) in items.iter().enumerate() {
        check(&||p.stopped())?;
        p.mark("자료 가져오기",&item.path,i,items.len());
        asset(item,source,book,targets,report)?;
    }
    let id=meta.children().find(|v|v.is("meta") && v.get("name")=="cover").map(|v|v.get("content"));
    if let Some(item)=items.iter().find(|v|v.flag("cover-image")).or_else(||by_id.get(id?).copied())
        && let Some(asset)=targets.assets.get(&item.path).filter(|v|v.kind=="image") {
        book.project.cover["mode"]=json!("image");
        book.project.cover["assetId"]=json!(asset.id);
    }
    let titles=navigation(source,&items,order.get("toc"),report)?;
    let mut seen=HashSet::new();
    let mut spine=vec![];
    for ref_node in order.children().filter(|v|v.is("itemref")) {
        let item=by_id.get(ref_node.get("idref")).context("장에 해당하는 본문이 없습니다.")?;
        ensure!(!item.path.is_empty() && matches!(item.mime.as_str(),"application/xhtml+xml"|"text/html"),
            "편집할 수 없는 본문 형식입니다.");
        ensure!(spine.len()<CHAPTERS && seen.insert(&item.path),"장이 중복되거나 2,000장을 넘습니다.");
        spine.push(item.path.clone());
    }
    ensure!(!spine.is_empty(),"편집할 장이 없습니다.");
    Ok((spine,titles))
}

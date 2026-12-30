//! Only edit the declared cover and its links. A guessed first illustration
//! can be displayed, but must never be the target of an overwrite.
use super::*;
use crate::publication::{packed,markup};
use roxmltree::{Document,Node};
use std::{collections::{BTreeMap,HashSet},fs::File,ops::Range};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

type Updates=BTreeMap<String,Vec<u8>>;

fn named(n:Node<'_,'_>,name:&str)->bool {n.is_element() && n.tag_name().name()==name}

fn property(n:Node<'_,'_>,name:&str)->bool {
    n.attribute("properties").unwrap_or("").split_whitespace().any(|p|p==name)
}

fn clean(key:&str)->bool {
    let trimmed=key.strip_suffix('/').unwrap_or(key);
    !trimmed.is_empty() && !trimmed.contains(['\\',':']) && !trimmed.chars().any(char::is_control)
        && trimmed.split('/').all(|v|!matches!(v,""|"."|".."))
}

fn path(base:&str,href:&str)->Result<String> {
    let raw=href.split(['#','?']).next().unwrap_or_default();
    let escaped=percent_encoding::percent_decode_str(raw).decode_utf8()?;
    ensure!(!escaped.is_empty() && !escaped.starts_with('/') && !escaped.contains(['\\',':'])
        && !escaped.chars().any(char::is_control),"EPUB의 이미지 또는 문서 경로를 확인하세요.");
    leaf::epub::resolve(base,raw).filter(|s|clean(s)).context("EPUB 안의 경로를 확인하세요.")
}

fn href(base:&str,key:&str)->String {
    let mut from=base.split('/').collect::<Vec<_>>();
    from.pop();
    let to=key.split('/').collect::<Vec<_>>();
    let common=from.iter().zip(to.iter().take(to.len()-1)).take_while(|(a,b)|a==b).count();
    let mut items=vec!["..".to_owned();from.len()-common];
    items.extend(to[common..].iter().map(|v|url::form_urlencoded::byte_serialize(v.as_bytes()).collect::<String>().replace('+',"%20")));
    items.join("/")
}

fn validate(zip:&mut ZipArchive<File>)->Result<HashSet<String>> {
    ensure!(zip.len()<=32768,"EPUB 내부 항목이 너무 많습니다.");
    let mut names=HashSet::new();
    let mut encryption=None;
    for i in 0..zip.len() {
        let entry=zip.by_index(i)?;
        let name=entry.name();
        ensure!(!entry.is_symlink() && !entry.encrypted() && clean(name),"EPUB 내부 경로·암호화 여부를 확인하세요.");
        let key=percent_encoding::percent_decode_str(name).decode_utf8()?.nfc().collect::<String>().to_lowercase();
        ensure!(clean(&key) && names.insert(key.clone()),"EPUB에 중복되거나 안전하지 않은 항목이 있습니다.");
        ensure!(key!="meta-inf/signatures.xml","서명된 EPUB은 변경하지 않습니다.");
        if key=="meta-inf/encryption.xml" {encryption=Some(name.to_string());}
    }
    // A font-only entry is carried through byte-for-byte. No encrypted asset
    // is decrypted, re-encoded or assigned a new resource identifier.
    if let Some(name)=encryption {
        let info=packed::read_text(zip,&name)?;
        let doc=Document::parse(&info)?;
        let mut fonts=0;
        for node in doc.descendants().filter(|v|named(*v,"EncryptedData")) {
            let methods=node.descendants().filter(|n|named(*n,"EncryptionMethod")).collect::<Vec<_>>();
            let sources=node.descendants().filter(|n|named(*n,"CipherReference")).collect::<Vec<_>>();
            ensure!(methods.len()==1 && sources.len()==1 && matches!(methods[0].attribute("Algorithm"),
                Some("http://www.idpf.org/2008/embedding"|"http://ns.adobe.com/pdf/enc#RC")),"암호화된 EPUB은 변경하지 않습니다.");
            let key=path("",sources[0].attribute("URI").unwrap_or(""))?;
            ensure!(matches!(super::super::extension(Path::new(&key)).as_str(),"ttf"|"otf"|"ttc"|"woff"|"woff2")
                && zip.index_for_name(&key).is_some(),"EPUB 글꼴 선언을 확인하세요.");
            fonts+=1;
        }
        ensure!(fonts>0,"EPUB의 보호 정보를 확인할 수 없습니다.");
    }
    Ok(names)
}

fn unique(used:&HashSet<String>,stem:&str,ext:&str)->Result<String> {
    for i in 0..10000 {
        // The legacy writer starts duplicate manifest IDs at 2 and filenames at 1.
        let suffix = if i == 0 { String::new() } else if ext.is_empty() { format!("-{}", i + 1) } else { format!("-{i}") };
        let value=format!("{stem}{suffix}{ext}");
        if !used.contains(&value.to_lowercase()) {return Ok(value);}
    }
    anyhow::bail!("EPUB 내부에 새 이름을 만들 수 없습니다.")
}

fn page_document(text: &str) -> Result<Document<'_>> {
    // Keep byte offsets for nav edits. Only the bare HTML declaration is needed.
    let allow_dtd = text.split_once("<!DOCTYPE").is_some_and(|(_, tail)| {
        tail.split_once('>').is_some_and(|(kind, rest)| kind.trim() == "html" && !rest.contains("<!DOCTYPE"))
    });
    Ok(Document::parse_with_options(text, roxmltree::ParsingOptions { allow_dtd, ..Default::default() })?)
}

fn apply(text:&str,mut patches:Vec<(Range<usize>,String)>)->Result<String> {
    patches.sort_by_key(|(r,_)|(r.start,r.end));
    let mut limit=text.len();
    let mut result=text.to_owned();
    for (range,value) in patches.into_iter().rev() {
        ensure!(range.end<=limit && text.get(range.clone()).is_some(),"EPUB 표지 연결이 겹칩니다.");
        limit=range.start;
        result.replace_range(range,&value);
    }
    page_document(&result).context("수정된 EPUB 연결을 확인할 수 없습니다.")?;
    Ok(result)
}

fn cover_tag(node:Node<'_,'_>)->bool {
    node.attributes().any(|a|a.name()=="type" && a.value().split_whitespace().any(|v|v.eq_ignore_ascii_case("cover")))
}

fn link_nav(zip:&mut ZipArchive<File>,entry:&str,page:&str,updates:&mut Updates)->Result<()> {
    let old=packed::read_text(zip,entry)?;
    let doc=page_document(&old)?;
    let target=href(entry,page);
    let mut patches=vec![];
    for anchor in doc.descendants().filter(|v|named(*v,"a") && cover_tag(*v)) {
        if let Some(attr)=anchor.attribute_node("href") && attr.value()!=target {
            patches.push((attr.range_value(),target.clone()));
        }
    }
    if !patches.is_empty() {updates.insert(entry.into(),apply(&old,patches)?.into_bytes());}
    Ok(())
}

fn page_xml(page:&str,picture:&str)->Vec<u8> {
    format!(r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml">
<head>
    <title>Cover</title>
</head>
<body style="margin: 0; padding: 0; text-align: center;">
    <img src="{}" alt="Cover" style="max-width: 100%; height: auto;" />
</body>
</html>
"#,href(page,picture)).into_bytes()
}

fn only_cover(text:&str)->bool {
    let Ok(doc)=page_document(text) else {return false;};
    let Some(body)=doc.descendants().find(|v|named(*v,"body")) else {return false;};
    body.descendants().filter(|v|named(*v,"img") || named(*v,"image")).count()==1 &&
        !body.descendants().any(|v|v.is_text() && v.text().is_some_and(|s|!s.trim().is_empty())
            || v.is_element() && matches!(v.tag_name().name(),"script"|"video"|"audio"|"object"|"iframe"|"canvas"|"math"))
}

fn one<'a>(root:Node<'a,'a>,name:&str)->Result<Node<'a,'a>> {
    let mut nodes=root.children().filter(|n|named(*n,name));
    let first=nodes.next().context("EPUB 필수 요소를 찾을 수 없습니다.")?;
    ensure!(nodes.next().is_none(),"EPUB 필수 요소가 중복되었습니다.");
    Ok(first)
}

fn escape(s:&str)->String {
    s.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;")
}

fn add(text:&str,node:Node<'_,'_>,content:&str,first:bool)->Result<(Range<usize>,String)> {
    let range=node.range();
    let raw=&text[range.clone()];
    let name=format!("{}{}",markup::prefix(node),node.tag_name().name());
    if raw.ends_with("/>") {
        Ok((range.end-2..range.end,format!(">{content}</{name}>")))
    } else {
        let end=range.start+raw.rfind("</").context("닫는 태그를 확인하세요.")?;
        let at=if first {node.first_child().map(|v|v.range().start).unwrap_or(end)} else {end};
        Ok((at..at,content.to_string()))
    }
}

fn image_id<'a>(root:Node<'a,'a>)->Option<&'a str> {
    let declared=root.descendants().find(|n|named(*n,"meta") && n.attribute("name")==Some("cover"))
        .and_then(|v|v.attribute("content"));
    root.descendants().filter(|n|named(*n,"item") && n.attribute("media-type").is_some_and(|v|v.starts_with("image/")))
        .filter(|n|property(*n,"cover-image") || declared.is_some() && declared==n.attribute("id"))
        .min_by_key(|n|declared!=n.attribute("id")).and_then(|n|n.attribute("id"))
}

fn referenced(text:&str,page:&str,image:&str)->bool {
    let Ok(doc)=page_document(text) else {return false;};
    doc.descendants().filter(|n|named(*n,"img") || named(*n,"image")).any(|n|{
        n.attributes().any(|a|matches!(a.name(),"src"|"href") && path(page,a.value()).is_ok_and(|v|v==image))
    })
}

struct Section {
    id:String,
    entry:String,
    mapping:Adjustment,
}

fn section(zip:&mut ZipArchive<File>,opf:&str,root:Node<'_,'_>,old:Option<&str>,add:bool)->Result<Section> {
    let guide=root.descendants().filter(|v|named(*v,"reference") && cover_tag(*v))
        .find_map(|v|v.attribute("href")).map(|name|path(opf,name)).transpose()?;
    let spine=one(root,"spine")?;
    let refs=spine.children().filter(|v|named(*v,"itemref")).filter_map(|n|n.attribute("idref")).collect::<Vec<_>>();
    let first=refs.first().copied();
    let all=refs.iter().copied().collect::<HashSet<_>>();
    let mut virtual_cover=old.is_some();
    let mut measured=0;
    let mut candidate=None;
    for item in one(root,"manifest")?.children().filter(|v|named(*v,"item")) {
        let id=item.attribute("id").unwrap_or_default();
        if !matches!(item.attribute("media-type"),Some("application/xhtml+xml"|"text/html")) || id.is_empty() {continue;}
        let name=path(opf,item.attribute("href").unwrap_or(""))?;
        let listed=all.contains(id);
        let cover_name=|value:&str|matches!(value.to_ascii_lowercase().replace(['-','_'],"").as_str(),
            "cover"|"frontcover"|"coverpage"|"bookmanagercover");
        let hint=guide.as_ref()==Some(&name) || cover_name(id)
            || Path::new(&name).file_stem().and_then(|v|v.to_str()).is_some_and(cover_name);
        if !hint && first!=Some(id) && !(virtual_cover && listed) {continue;}
        if measured>24<<20 && !hint {virtual_cover=false;continue;}
        if zip.index_for_name(&name).is_none() {continue;}
        let content=packed::read_text(zip,&name)?;
        measured+=content.len();
        let has_old=old.is_some_and(|img|referenced(&content,&name,img));
        if listed && has_old {virtual_cover=false;}
        if !add && !property(item,"nav") && (hint || has_old && first==Some(id)) && only_cover(&content)
            && (candidate.is_none() || guide.as_ref()==Some(&name)) {
            let mut previous=refs.iter().enumerate().filter(|(_,v)|**v==id).map(|(i,_)|i);
            let previous_section=previous.next();
            if previous.next().is_some() {continue;}
            candidate=Some(Section{id:id.to_owned(),entry:name,mapping:Adjustment{
                page_offset:(first==Some(id)).then_some(0),previous_section,
            }});
        }
    }
    let page_offset=(measured<=24<<20).then_some(usize::from(!virtual_cover));
    if let Some(mut s)=candidate {
        if s.mapping.previous_section.is_none() {s.mapping.page_offset=page_offset;}
        return Ok(s);
    }
    Ok(Section{id:String::new(),entry:String::new(),mapping:Adjustment{page_offset,previous_section:None}})
}

pub(crate) struct Plan {
    pub updates:Updates,
    pub mapping:Adjustment,
    pub image:String,
}

pub(crate) fn plan(zip:&mut ZipArchive<File>,opf:&str,text:&str,cover:&Candidate,prepend:bool)->Result<Plan> {
    let names=validate(zip)?;
    let doc=Document::parse(text)?;
    let root=doc.root_element();
    ensure!(named(root,"package") && !doc.descendants().any(|n|named(n,"Signature")),"EPUB 패키지 또는 서명을 확인하세요.");
    let meta=one(root,"metadata")?;
    let manifest=one(root,"manifest")?;
    let spine=one(root,"spine")?;
    let mut ids=HashSet::new();
    let declared=image_id(root);
    let mut previous=None;
    let mut selected = None;
    let mut nav=Vec::new();
    let mut patches=vec![];
    for item in root.descendants().filter(|v|named(*v,"item") || named(*v,"reference")) {
        let target=path(opf,item.attribute("href").context("EPUB 내부 경로가 없습니다.")?)?;
        if named(item,"reference") {continue;}
        let id=item.attribute("id").context("목록에 식별자가 없습니다.")?;
        ensure!(!id.is_empty() && ids.insert(id.to_lowercase()),"EPUB 내부 식별자가 중복됩니다.");
        if Some(id)==declared && zip.index_for_name(&target).is_some() {previous=Some(target.clone());}
        if !prepend && cover.entry() == Some(&target) && matches!(cover.format(), ImageFormat::Png | ImageFormat::Jpeg)
            && item.attribute("media-type") == Some(cover.format().to_mime_type()) {
            selected = Some((target.clone(), id.to_owned()));
        }
        if property(item,"nav") {nav.push(target);}
    }
    let mut page=section(zip,opf,root,previous.as_deref(),prepend)?;
    let base=opf.rsplit_once('/').map_or("",|(dir,_)|&opf[..dir.len()+1]);
    let format=if cover.format()==ImageFormat::Png {ImageFormat::Png} else {ImageFormat::Jpeg};
    let data=cover.render(format)?;
    ensure!(data.len()<=16<<20,"EPUB 표지는 16 MiB 이하여야 합니다.");
    // An explicitly selected illustration remains a body image. Repoint the
    // manifest and cover page without replacing either image's original bytes.
    let existing = selected.is_some();
    let reuse=previous.as_ref().filter(|name|cover.entry().is_none() && !prepend && ImageFormat::from_path(name).ok()==Some(format));
    let (picture,picture_id) = if let Some((entry, id)) = selected {
        let image = zip.by_name(&entry)?;
        ensure!(image.size() == data.len() as u64, "선택한 EPUB 내부 이미지가 변경되었습니다.");
        let mut bytes = Vec::new();
        image.take(data.len() as u64 + 1).read_to_end(&mut bytes)?;
        ensure!(bytes == data, "선택한 EPUB 내부 이미지가 변경되었습니다.");
        (entry, id)
    } else if let Some(old)=reuse {
        (old.clone(),declared.context("기존 표지 ID가 없습니다.")?.to_string())
    } else {
        (unique(&names,&format!("{base}images/bookmanager-cover"),&format!(".{}",extension(format)))?,
            unique(&ids,"cover-image","")?)
    };
    ids.insert(picture_id.to_lowercase());
    let mut inserted=String::new();
    let prefix=markup::prefix(manifest);
    if !existing && reuse.is_none() {
        inserted+=&format!(r#"<{prefix}item id="{}" href="{}" media-type="{}" properties="cover-image"/>"#,
            escape(&picture_id),href(opf,&picture),format.to_mime_type());
    }
    if page.entry.is_empty() {
        page.id=unique(&ids,"bookmanager-cover-page","")?;
        page.entry=unique(&names,&format!("{base}bookmanager-cover"),".xhtml")?;
        inserted+=&format!(r#"<{prefix}item id="{}" href="{}" media-type="application/xhtml+xml"/>"#,escape(&page.id),href(opf,&page.entry));
    }
    if !inserted.is_empty() {patches.push(add(text,manifest,&inserted,false)?);}
    for item in manifest.children().filter(|v|named(*v,"item")) {
        let selected=item.attribute("id")==Some(&picture_id);
        if selected==property(item,"cover-image") {continue;}
        if let Some(attr)=item.attribute_node("properties") {
            let mut props=attr.value().split_whitespace().filter(|s|*s!="cover-image").collect::<Vec<_>>();
            if selected {props.push("cover-image");}
            if props.is_empty() {patches.push((attr.range(),String::new()));}
            else {patches.push((attr.range_value(),escape(&props.join(" "))));}
        } else if selected {
            let at=item.attribute_node("id").context("표지 ID가 없습니다.")?.range().start;
            patches.push((at..at,"properties=\"cover-image\" ".into()));
        }
    }
    for n in meta.children().filter(|v|named(*v,"meta") && v.attribute("name").is_some_and(|s|s.eq_ignore_ascii_case("cover"))) {
        patches.push((n.range(),String::new()));
    }
    patches.push(add(text,meta,&format!(r#"<{}meta name="cover" content="{}"/>"#,markup::prefix(meta),escape(&picture_id)),false)?);
    for item in spine.children().filter(|n|named(*n,"itemref") && n.attribute("idref")==Some(&page.id)) {
        patches.push((item.range(),String::new()));
    }
    patches.push(add(text,spine,&format!(r#"<{}itemref idref="{}" linear="yes"/>"#,markup::prefix(spine),escape(&page.id)),true)?);
    let page_href=href(opf,&page.entry);
    if let Some(guide)=root.children().find(|n|named(*n,"guide")) {
        let mut seen=false;
        for n in guide.children().filter(|v|named(*v,"reference") && cover_tag(*v)) {
            let attr=n.attribute_node("href").context("표지 참조 경로를 확인하세요.")?;
            patches.push((attr.range_value(),page_href.clone()));
            seen=true;
        }
        if !seen {
            patches.push(add(text,guide,&format!(r#"<{}reference type="cover" title="Cover" href="{page_href}"/>"#,markup::prefix(guide)),false)?);
        }
    } else {
        let p = markup::prefix(root);
        let at = spine.range().end;
        patches.push((at..at, format!(r#"<{p}guide><{p}reference type="cover" title="Cover" href="{page_href}"/></{p}guide>"#)));
    }
    let new=apply(text,patches)?;
    let mut updates=Updates::new();
    for item in nav {link_nav(zip,&item,&page.entry,&mut updates)?;}
    updates.insert(opf.to_owned(),new.into_bytes());
    updates.insert(page.entry.clone(),page_xml(&page.entry,&picture));
    if !existing { updates.insert(picture.clone(),data); }
    Ok(Plan{updates,mapping:page.mapping,image:picture})
}

pub fn write(source:&Path,dest:&Path,cover:&Candidate,prepend:bool)->Result<Adjustment> {
    let mut zip=ZipArchive::new(File::open(source)?)?;
    let opf=markup::package(&mut zip)?;
    let xml=packed::read_text(&mut zip,&opf)?;
    let task=plan(&mut zip,&opf,&xml,cover,prepend)?;
    drop(zip);
    packed::replace(source,dest,task.updates)?;
    verify(dest,&task.image)?;
    Ok(task.mapping)
}

pub fn verify(dest:&Path,picture:&str)->Result<()> {
    let mut zip=ZipArchive::new(File::open(dest)?)?;
    ensure!(leaf::epub::declared_cover(&mut zip).as_deref()==Some(picture),"저장한 EPUB의 표지 연결을 확인할 수 없습니다.");
    let opf=markup::package(&mut zip)?;
    let xml=packed::read_text(&mut zip,&opf)?;
    let doc=Document::parse(&xml)?;
    let first=one(doc.root_element(),"spine")?.children().find(|v|named(*v,"itemref"))
        .and_then(|v|v.attribute("idref")).context("EPUB 표지 페이지가 없습니다.")?;
    let page=doc.descendants().find(|v|named(*v,"item") && v.attribute("id")==Some(first))
        .and_then(|v|v.attribute("href")).context("EPUB 표지 페이지를 찾을 수 없습니다.")?;
    let key=path(&opf,page)?;
    ensure!(referenced(&packed::read_text(&mut zip,&key)?,&key,picture),"EPUB 첫 페이지와 표지의 연결이 다릅니다.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter,write::SimpleFileOptions};

    fn make(folder:&Path,xml:&str,extra:&[(&str,&str)])->Result<ZipArchive<File>> {
        let file=folder.join("test.epub");
        let mut zip=ZipWriter::new(File::create(&file)?);
        let standard=[
            ("mimetype","application/epub+zip"),
            ("META-INF/container.xml",r#"<container><rootfiles><rootfile full-path="OPS/package.opf" /></rootfiles></container>"#),
            ("OPS/package.opf",xml),
            ("OPS/art/old cover.jpg","unchanged"),
            ("OPS/text/dust.xhtml",r#"<html><body><img src="../art/old%20cover.jpg"/></body></html>"#),
            ("OPS/nav.xhtml",r#"<nav xmlns:epub="epub"><a epub:type="cover" href="old.xhtml">Cover</a></nav>"#),
            ("OPS/body.xhtml","<html><body><p>본문</p></body></html>"),
        ];
        for (name,body) in standard.into_iter().chain(extra.iter().copied()) {
            zip.start_file(name,SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored))?;
            zip.write_all(body.as_bytes())?;
        }
        zip.finish()?;
        Ok(ZipArchive::new(File::open(file)?)?)
    }

    const OPF:&str=r#"<package version="2.0"><metadata><meta name="cover" content="old"/></metadata><manifest>
        <item id="old" href="art/old%20cover.jpg" media-type="image/jpeg" properties="custom cover-image"/>
        <item id="dust" href="text/dust.xhtml" media-type="application/xhtml+xml"/>
        <item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
        <item id="b" href="body.xhtml" media-type="application/xhtml+xml"/></manifest>
        <spine><itemref idref="dust" linear="no"/><itemref idref="b"/></spine>
        <guide><reference type="cover" href="text/dust.xhtml"/></guide></package>"#;

    #[test]
    fn selected_epub_image_preserves_the_original_cover_and_illustration() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let opf = OPF.replace("</manifest>", r#"<item id="illustration" href="art/inside.png" media-type="image/png"/></manifest>"#);
        let bytes = include_bytes!("../../../assets/app.png");
        let original = dir.path().join("test.epub");
        let dest = dir.path().join("cover.epub");
        let entry = "OPS/art/inside.png";
        drop(make(dir.path(), &opf, &[])?);
        let mut file = ZipWriter::new_append(File::options().read(true).write(true).open(&original)?)?;
        file.start_file(entry, SimpleFileOptions::default())?;
        file.write_all(bytes)?;
        file.finish()?;
        let candidate = Candidate::from_entry(bytes, entry)?;
        write(&original, &dest, &candidate, false)?;
        let mut zip = ZipArchive::new(File::open(&dest)?)?;
        verify(&dest, entry)?;
        let xml = packed::read_text(&mut zip, "OPS/package.opf")?;
        assert!(xml.contains(r#"name="cover" content="illustration""#));
        assert_eq!(packed::read_text(&mut zip, "OPS/art/old cover.jpg")?, "unchanged");
        let mut output = Vec::new();
        zip.by_name(entry)?.read_to_end(&mut output)?;
        assert_eq!(output, bytes);
        assert!(!zip.file_names().any(|name| name.contains("bookmanager-cover.png")));
        Ok(())
    }

    #[test]
    fn preserve_noncover_images_and_repair_relative_paths_nav_and_guide()->Result<()> {
        let dir=tempfile::tempdir()?;
        let mut zip=make(dir.path(),OPF,&[])?;
        let candidate=Candidate::new(include_bytes!("../../../assets/app.png"))?;
        let changes=plan(&mut zip,"OPS/package.opf",OPF,&candidate,false)?;
        assert_eq!(changes.mapping,Adjustment{page_offset:Some(0),previous_section:Some(0)});
        assert!(!changes.updates.contains_key("OPS/art/old cover.jpg"));
        let opf=std::str::from_utf8(&changes.updates["OPS/package.opf"])?;
        let manifest = Document::parse(opf)?;
        assert_eq!(manifest.descendants().filter(|n| named(*n, "item") && property(*n, "cover-image")).count(), 1);
        assert!(opf.contains("properties=\"custom\"") && opf.contains("idref=\"dust\" linear=\"yes\""));
        assert!(std::str::from_utf8(&changes.updates["OPS/nav.xhtml"])?.contains("href=\"text/dust.xhtml\""));
        assert!(std::str::from_utf8(&changes.updates["OPS/text/dust.xhtml"])?.contains("../images/bookmanager-cover.png"));
        let output=dir.path().join("result.epub");
        packed::replace(&dir.path().join("test.epub"),&output,changes.updates)?;
        verify(&output,&changes.image)?;
        let mut saved=ZipArchive::new(File::open(output)?)?;
        assert_eq!(packed::read_text(&mut saved,"OPS/art/old cover.jpg")?,"unchanged");
        let again=plan(&mut saved,"OPS/package.opf",opf_from(&dir.path().join("result.epub"))?.as_str(),&candidate,false)?;
        assert_eq!(again.image,changes.image);
        assert_eq!(again.mapping,changes.mapping);
        let extra=plan(&mut zip,"OPS/package.opf",OPF,&candidate,true)?;
        assert_eq!(extra.mapping,Adjustment{page_offset:Some(1),previous_section:None});
        assert!(!extra.updates.contains_key("OPS/text/dust.xhtml"));
        Ok(())
    }

    fn opf_from(path:&Path)->Result<String> {
        packed::read_text(&mut ZipArchive::new(File::open(path)?)?,"OPS/package.opf")
    }

    #[test]
    fn epub3_replace_keeps_a_legacy_cover_page_and_links_the_missing_guide() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let xml = OPF.replace("version=\"2.0\"", "version=\"3.0\"")
            .replace("text/dust.xhtml", "text/cover.xhtml")
            .replace("<guide><reference type=\"cover\" href=\"text/cover.xhtml\"/></guide>", "<bindings/>");
        let page = "<?xml version=\"1.0\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><img src=\"../art/old%20cover.jpg\" alt=\"Cover\"/></body></html>";
        let mut zip = make(dir.path(), &xml, &[("OPS/text/cover.xhtml", page)])?;
        let candidate = Candidate::new(include_bytes!("../../../assets/app.png"))?;
        let changes = plan(&mut zip, "OPS/package.opf", &xml, &candidate, false)?;
        assert_eq!(changes.mapping, Adjustment { page_offset: Some(0), previous_section: Some(0) });
        let opf = std::str::from_utf8(&changes.updates["OPS/package.opf"])?;
        let doc = Document::parse(opf)?;
        let guide = one(doc.root_element(), "guide")?;
        assert_eq!(guide.prev_sibling_element().unwrap().tag_name().name(), "spine");
        let link = one(guide, "reference")?;
        assert!(cover_tag(link));
        assert_eq!(link.attribute("href"), Some("text/cover.xhtml"));
        assert!(opf.contains(r#"name="cover" content="cover-image""#));
        assert!(!opf.contains("bookmanager-cover.xhtml"));
        let updated = std::str::from_utf8(&changes.updates["OPS/text/cover.xhtml"])?;
        assert!(only_cover(updated) && updated.contains("height: auto;"));
        assert!(!only_cover(r#"<!DOCTYPE html [<!ENTITY name "ignored">]><html><body><img/></body></html>"#));
        let output = dir.path().join("replaced.epub");
        packed::replace(&dir.path().join("test.epub"), &output, changes.updates)?;
        verify(&output, &changes.image)?;
        let mut reopened = ZipArchive::new(File::open(&output)?)?;
        let next = plan(&mut reopened, "OPS/package.opf", &opf_from(&output)?, &candidate, false)?;
        assert_eq!(next.mapping, changes.mapping);
        assert_eq!(next.image, changes.image);
        Ok(())
    }

    #[test]
    fn do_not_count_a_virtual_cover_twice_or_treat_a_story_image_as_a_cover()->Result<()> {
        let dir=tempfile::tempdir()?;
        let xml=OPF.replace(r#"<itemref idref="dust" linear="no"/>"#,"").replace("type=\"cover\"","type=\"other\"");
        let mut zip=make(dir.path(),&xml,&[])?;
        let candidate=Candidate::new(include_bytes!("../../../assets/app.png"))?;
        let change=plan(&mut zip,"OPS/package.opf",&xml,&candidate,false)?;
        assert_eq!(change.mapping,Adjustment{page_offset:Some(0),previous_section:None});
        assert!(!change.updates.contains_key("OPS/text/dust.xhtml"));
        let xml=OPF.replace("dust","discover").replace("type=\"cover\"","type=\"other\"")
            .replace("name=\"cover\"","name=\"other\"").replace("custom cover-image","custom");
        let mut zip=make(dir.path(),&xml,&[("OPS/text/discover.xhtml","<html><body><img src='illustration.jpg'/></body></html>")])?;
        let change=plan(&mut zip,"OPS/package.opf",&xml,&candidate,false)?;
        assert_eq!(change.mapping,Adjustment{page_offset:Some(1),previous_section:None});
        assert!(!change.updates.contains_key("OPS/text/discover.xhtml"));
        Ok(())
    }

    #[test]
    fn reject_ambiguous_protected_or_escaping_resources()->Result<()> {
        let dir=tempfile::tempdir()?;
        let candidate=Candidate::new(include_bytes!("../../../assets/app.png"))?;
        for file in ["META-INF/signatures.xml","META-INF/encryption.xml","OPS/ART/old%20cover.jpg","OPS/%2e%2e/dust"] {
            let mut zip=make(dir.path(),OPF,&[(file,"<blocked/>")])?;
            assert!(plan(&mut zip,"OPS/package.opf",OPF,&candidate,false).is_err(),"{file}");
        }
        let mut zip=make(dir.path(),OPF,&[])?;
        let xml=OPF.replace("body.xhtml","%2E%2E/%2E%2e/body.xhtml");
        assert!(plan(&mut zip,"OPS/package.opf",&xml,&candidate,false).is_err());
        Ok(())
    }
}

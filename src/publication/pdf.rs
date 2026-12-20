use super::{markup, packed::MAX_XML};
use anyhow::{Context, Result, ensure};
use lopdf::{Document, IncrementalDocument, Object, Stream, dictionary};
use std::path::Path;

pub(super) fn xmp(doc: &Document) -> Result<String> {
    let catalog = doc.catalog()?;
    if !catalog.has(b"Metadata") { return Ok(markup::EMPTY_XMP.to_owned()); }
    let id = catalog.get(b"Metadata")?.as_reference()?;
    let stream = doc.get_object(id)?.as_stream()?;
    let text = stream.get_plain_content_with_limit(MAX_XML as usize)?;
    ensure!(text.len() <= MAX_XML as usize, "PDF 메타데이터가 너무 큽니다.");
    Ok(String::from_utf8(text)?)
}

fn protected(dict:&lopdf::Dictionary)->bool {
    dict.has(b"ByteRange") || dict.has_type(b"Sig") || dict.has_type(b"DocTimeStamp")
        || dict.get(b"FT").and_then(Object::as_name).is_ok_and(|s|s==b"Sig")
}

// Incremental saves preserve the original bytes. Only the catalog, page
// tree, signatures, metadata and the objects containing them are required.
// Do not retain image and page-content streams while preparing the update.
fn metadata_object(id:lopdf::ObjectId,obj:&mut Object)->Option<(lopdf::ObjectId,Object)> {
    if let Object::Stream(stream)=obj {
        let d=&stream.dict;
        if !d.has_type(b"ObjStm") && !d.has_type(b"Metadata") && !d.has_type(b"XRef")
            && !d.get(b"Subtype").and_then(Object::as_name).is_ok_and(|t|t==b"XML") && !protected(d) {
            return None;
        }
    }
    Some((id,obj.clone()))
}

pub(super) fn structure(bytes:&[u8])->Result<Document> {
    let options=if bytes.len()>leaf::preview_bytes::SMALL as usize {
        lopdf::LoadOptions::with_filter(metadata_object)
    } else {lopdf::LoadOptions::default()};
    Document::load_mem_with_options(bytes,options).context("PDF 구조를 확인하지 못했습니다.")
}

fn writable(doc:&Document)->Result<()> {
    ensure!(!doc.is_encrypted() && doc.encryption_state.is_none() && !doc.catalog()?.has(b"Perms")
        && !doc.objects.values().any(|o|match o {
            Object::Dictionary(d)=>protected(d),
            Object::Stream(s)=>protected(&s.dict),
            _=>false,
        }),
        "암호화·서명된 PDF는 변경하지 않습니다.");
    Ok(())
}

// Some generators write %EOF. Only trust the offset if a second parse can
// follow the original table without reconstruction and agrees on every page.
// The corrected marker is used for parsing only and never enters the output.
fn table_offset(bytes:&[u8])->Option<usize> {
    let tail=&bytes[bytes.len().saturating_sub(1024)..];
    let lines=tail.trim_ascii_end().strip_suffix(b"%EOF")?.trim_ascii_end();
    let at=lines.windows(9).rposition(|part|part==b"startxref")?;
    let offset=std::str::from_utf8(lines[at+9..].trim_ascii()).ok()?.parse::<usize>().ok()?;
    bytes.get(offset..)?.starts_with(b"xref").then_some(offset)
}

fn incremental(file:std::fs::File,info:&std::fs::Metadata)->Result<IncrementalDocument> {
    use std::io::Read;
    let len=info.len();
    let mut bytes=Vec::new();
    bytes.try_reserve_exact(len as usize+48).context("PDF 저장에 필요한 메모리가 부족합니다.")?;
    file.take(len).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==len,"저장 중에 PDF가 변경되었습니다.");
    let mut doc=structure(&bytes)?;
    writable(&doc)?;
    if doc.xref_start==0 && let Some(offset)=table_offset(&bytes) {
        bytes.extend_from_slice(format!("\nstartxref\n{offset}\n%%EOF\n").as_bytes());
        let parsed=structure(&bytes)?;
        bytes.truncate(len as usize);
        writable(&parsed)?;
        ensure!(parsed.xref_start==offset && parsed.xref_recovery.is_none()
            && parsed.get_pages()==doc.get_pages() && parsed.trailer.get(b"Root")?==doc.trailer.get(b"Root")?,
            "PDF 페이지 색인을 확인하지 못했습니다.");
        doc=parsed;
    }
    ensure!(doc.xref_start!=0,"손상된 PDF 색인을 먼저 복구하세요.");
    Ok(IncrementalDocument::create_from(bytes,doc))
}

pub fn rate(path: &Path, dest: &Path, score: u8) -> Result<()> {
    revise(path,dest,|_,old|Ok((markup::pdf_rating(old,score)?,None)))
}

pub(super) fn revise(path:&Path,dest:&Path,change:impl FnOnce(&Document,&str)->Result<(String,Option<lopdf::Dictionary>)>)->Result<()> {
    static LARGE:std::sync::Mutex<()>=std::sync::Mutex::new(());
    ensure!(path!=dest,"PDF 원본과 저장할 파일이 같습니다.");
    let file=leaf::book_file::open(path)?;
    let info=file.metadata()?;
    ensure!(info.is_file() && (1..=leaf::preview_bytes::MAX).contains(&info.len()),"PDF는 1 GiB까지 기록합니다.");
    // The writer owns the original bytes until its incremental section is complete.
    let _large=(info.len()>leaf::preview_bytes::SMALL).then(||LARGE.lock().unwrap_or_else(|e|e.into_inner()));
    let mut update=incremental(file,&info)?;
    let doc=update.get_prev_documents();
    let root = doc.trailer.get(b"Root")?.as_reference()?;
    let pages = doc.get_pages();
    ensure!(!pages.is_empty(), "PDF 페이지를 확인하지 못했습니다.");
    let (text,info)=change(doc,&xmp(doc)?)?;
    ensure!(text.len() as u64<=MAX_XML,"PDF 메타데이터가 너무 큽니다.");
    if let Some(info)=info {
        let id=update.new_document.add_object(info);
        update.new_document.trailer.set("Info",id);
    }
    update.opt_clone_object_to_new_document(root)?;
    let stream = Stream::new(dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        text.as_bytes().to_owned()).with_compression(false);
    let id = update.new_document.add_object(stream);
    update.new_document.get_object_mut(root)?.as_dict_mut()?.set("Metadata",id);
    update.save(dest)?;
    drop(update);
    let bytes=leaf::preview_bytes::read(std::fs::File::open(dest)?)?;
    let check=structure(bytes.as_ref())?;
    ensure!(xmp(&check)? == text && check.get_pages() == pages, "저장한 PDF의 페이지 또는 메타데이터가 일치하지 않습니다.");
    Ok(())
}

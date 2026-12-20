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

pub fn rate(path: &Path, dest: &Path, score: u8) -> Result<()> {
    revise(path,dest,|_,old|Ok((markup::pdf_rating(old,score)?,None)))
}

pub(super) fn revise(path:&Path,dest:&Path,change:impl FnOnce(&Document,&str)->Result<(String,Option<lopdf::Dictionary>)>)->Result<()> {
    ensure!(path.metadata()?.len() <= 128 << 20, "대형 PDF는 메모리를 보호하기 위해 DB에만 저장합니다.");
    let mut update = IncrementalDocument::load(path).context("PDF 구조를 확인하지 못했습니다.")?;
    let doc = update.get_prev_documents();
    ensure!(!doc.is_encrypted() && doc.encryption_state.is_none() && !doc.catalog()?.has(b"Perms")
        && !doc.objects.values().filter_map(|o|o.as_dict().ok()).any(|d| d.has(b"ByteRange")
            || d.get(b"FT").and_then(Object::as_name).is_ok_and(|s|s == b"Sig")),
        "암호화·서명된 PDF는 변경하지 않습니다.");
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
    let check = Document::load(dest)?;
    ensure!(xmp(&check)? == text && check.get_pages() == pages, "저장한 PDF의 페이지 또는 메타데이터가 일치하지 않습니다.");
    Ok(())
}

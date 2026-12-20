use super::*;

#[test]
fn sanitized_paste_renders_marks_without_external_fetches()->Result<()> {
    let text=r#"<html><!--StartFragment--><p><script>hidden</script><strong style="color:rgb(1, 10, 255);background-color:#def;font-size:19px">안녕</strong><img src="file:///nowhere"><a href="file:///private/">한글</a></p><a href="https://example.invalid">링크</a><!--EndFragment--></html>"#;
    let fragment=incoming::pasted_html(text)?;
    let data=serde_json::to_string(&fragment)?;
    assert_eq!(fragment.flatten(),"안녕한글링크");
    for item in ["#010aff","#ddeeff","19px","bold","https://example.invalid"] {assert!(data.contains(item));}
    for item in ["file://","hidden","script","nowhere"] {assert!(!data.contains(item));}
    Ok(())
}

#[test]
fn clipboard_splits_inline_text_rekeys_group_marks_and_preserves_internal_anchors()->Result<()> {
    let book=Book::new("blank","ko");
    let tts=Mark::new("tts",json!({"mode":"skip","id":"tts_keep"}));
    let link=Mark::new("link",json!({"href":"epub:c_book#ref"}));
    let n=Node::group("paragraph",json!({"id":"ref"}),vec![
        Node::run("봄날",vec![tts.clone()]),Node::run("바람",vec![tts,link])]);
    let root=Node::doc(vec![n]);
    let raw=Fragment::copy("c_book",&Flow::new(&root),&root,3..12).unwrap();
    let part=Fragment::read(Some(&raw),"날바람").unwrap();
    let doc=part.prepare(&book,"c_next")?;
    let id=doc.content[0].attr("id");
    assert_ne!(id,"ref");
    let nodes=&doc.content[0].content;
    assert_ne!(nodes[0].marks[0].attrs["id"],"tts_keep");
    assert_eq!(nodes[0].marks,nodes[1].marks[..1]);
    assert_eq!(nodes[1].marks[1].attrs["href"],format!("epub:c_next#{id}"));
    let mut dst=Node::doc(vec![Node::paragraph("가나다")]);
    let range=Flow::new(&dst).replace_fragment(&mut dst,3..6,&doc,true)?;
    assert_eq!(dst.flatten(),"가날바람다");
    assert_eq!(range,12..12);
    Ok(())
}

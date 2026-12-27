use super::*;

#[test]
fn inner_and_external_links_notes_and_heading_ids()->Result<()> {
    let mut p=Project::new("essay","ko");
    Arc::make_mut(&mut p.chapters[1]).content=Node::doc(vec![Node::group("heading",json!({"level":3}),vec![Node::run("본문",vec![])])]);
    let address=p.heading_target(1,&[0])?;
    let original=p.chapters[1].id.clone();
    let mut d=Node::doc(vec![Node::paragraph("여기서 시작")]);
    let link=Flow::new(&d).link(&mut d,0..6,&address,"")?;
    let span=Flow::new(&d).footnote(&mut d,link,Some("각주 내용"))?;
    let flow=Flow::new(&d);
    let id=flow.note(6).unwrap().0.attr("id").to_owned();
    assert_eq!(flow.marked(0,"link").unwrap().0.attrs["href"],address);
    flow.footnote(&mut d,span,Some("수정"))?;
    let flow=Flow::new(&d);
    let note=flow.note(6).unwrap();
    assert_eq!(note.0.attr("text"),"수정");
    assert_eq!(note.0.attr("id"),id);
    Arc::make_mut(&mut p.chapters[0]).content=d.clone();
    p.relocate(1,2)?;
    let copy=p.duplicate_chapter(0)?;
    assert_ne!(Flow::new(&p.chapters[copy].content).note(6).unwrap().0.attr("id"),id);
    assert_eq!(p.chapters[p.chapter(&original).unwrap()].content.content[0].attr("id"),address.split_once('#').unwrap().1);
    flow.footnote(&mut d,6..6,None)?;
    Flow::new(&d).link(&mut d,3..3,"","")?;
    assert_eq!(d.flatten(),"여기서 시작");
    assert!(Flow::new(&d).marked(3,"link").is_none());
    for bad in ["javascript:void(0)","bookmanager://private","file:///nowhere","/local","data:x","https://test.invalid/ a"] {
        assert!(Flow::new(&d).link(&mut d,3..3,bad,"").is_err());
    }
    p.validate()?;
    Ok(())
}

#[test]
fn moving_a_divider_and_columns_keeps_original_nodes()->Result<()> {
    let mut d=Node::doc(vec![Node::paragraph("갑"),Node::paragraph("을"),Node::paragraph("병")]);
    let cursor=Flow::new(&d).columns(&mut d,0..8,2)?;
    let cols=d.content[0].clone();
    assert_eq!(cols.kind,"columns");
    assert_eq!(cols.content[0].flatten(),"갑");
    assert_eq!(cols.content[1].flatten(),"을");
    let pos=Flow::new(&d).change_element(&mut d,cursor.start,Change::Move(true))?;
    assert!(Arc::ptr_eq(&d.content[1],&cols));
    assert!(Flow::new(&d).change_element(&mut d,pos.start,Change::Drop{over:pos.start+4,after:true}).is_err());
    let pos=Flow::new(&d).change_element(&mut d,pos.start,Change::Drop{over:0,after:false})?;
    Flow::new(&d).change_element(&mut d,pos.start,Change::Expand)?;
    assert_eq!(d.flatten(),"갑을병");
    let mut line=Flow::new(&d).change_element(&mut d,4,Change::Separator(0))?;
    let id=d.content[1].attr("id").to_owned();
    for (i,name) in DIVIDERS.iter().enumerate() {
        line=Flow::new(&d).change_element(&mut d,line.start,Change::Separator(i))?;
        assert_eq!(d.content[1].attr("dividerStyle"),*name);
    }
    let moved=Flow::new(&d).change_element(&mut d,line.start,Change::Move(true))?;
    assert_eq!(d.content[2].attr("id"),id);
    Flow::new(&d).change_element(&mut d,moved.start,Change::Remove)?;
    assert_eq!(d.flatten(),"갑을병");
    Ok(())
}

#[test]
fn consecutive_notes_keep_their_text_and_do_not_overlap() -> Result<()> {
    let mut root = Node::doc(vec![Node::paragraph("")]);
    let first = Flow::new(&root).footnote(&mut root, 0..0, Some("첫 각주"))?;
    let second = Flow::new(&root).footnote(&mut root, first.end..first.end, Some(""))?;
    assert_eq!(first.end, second.start);
    let flow = Flow::new(&root);
    assert!(flow.note(second.end).is_none());
    assert_eq!(flow.note(second.start).unwrap().0.attr("text"), "");
    flow.footnote(&mut root, second.clone(), Some(" 두 줄\n각주 "))?;
    let flow = Flow::new(&root);
    assert_eq!(flow.note(first.start).unwrap().0.attr("text"), "첫 각주");
    assert_eq!(flow.note(second.start).unwrap().0.attr("text"), " 두 줄\n각주 ");
    flow.footnote(&mut root, second, None)?;
    assert_eq!(Flow::new(&root).note(first.start).unwrap().0.attr("text"), "첫 각주");
    Ok(())
}

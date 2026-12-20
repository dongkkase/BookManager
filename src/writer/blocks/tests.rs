use super::*;

fn change(doc:&mut Arc<Node>,r:Range<usize>,action:Block)->Result<Range<usize>> {
    let mut next=r;
    Flow::new(doc).block(doc,&mut next,action)?;
    let mut project=Project::new("blank","ko");
    Arc::make_mut(&mut project.chapters[0]).content=doc.clone();
    project.validate()?;
    Ok(next)
}

#[test]
fn whole_line_boundaries_quotes_and_nested_lists()->Result<()> {
    let mut d=Node::doc(vec![Node::paragraph("가"),Node::paragraph("나"),Node::paragraph("다"),Node::paragraph("라")]);
    let original=d.clone();
    change(&mut d,0..8,Block::Tab(false))?;
    assert_eq!(d.content[1].attrs["indentLevel"],1);
    assert!(d.content[2].attrs["indentLevel"].is_null());
    change(&mut d,0..8,Block::First(Some(-1)))?;
    change(&mut d,0..8,Block::Tab(true))?;
    assert_eq!(d.content[0].attrs["firstLineIndent"],-1);
    change(&mut d,0..8,Block::Clear)?;
    change(&mut d,0..8,Block::Quote)?;
    assert_eq!(d.content[0].kind,"blockquote");
    change(&mut d,0..8,Block::Quote)?;
    change(&mut d,0..15,Block::List(true))?;
    change(&mut d,4..12,Block::Tab(false))?;
    let inner=d.at(&[0,0,1]).unwrap();
    assert_eq!(inner.kind,"orderedList");
    assert_eq!(inner.content.len(),2);
    change(&mut d,4..4,Block::Tab(true))?;
    assert_eq!(d.at(&[0,1,1,0]).unwrap().flatten(),"다");
    change(&mut d,8..8,Block::Tab(true))?;
    change(&mut d,4..4,Block::Tab(true))?;
    assert_eq!(d.at(&[2]).unwrap().attrs["start"],3);
    assert_eq!(Flow::new(&d).text,Flow::new(&original).text);
    Ok(())
}

#[test]
fn enter_in_list_preserves_marks_and_following_sublist()->Result<()> {
    let b=Node::group("paragraph",json!({"id":"para"}),vec![Node::run("가나",vec![Mark::new("italic",Value::Null)])]);
    let mut d=Node::doc(vec![b,Node::paragraph("끝")]);
    change(&mut d,0..10,Block::List(false))?;
    change(&mut d,7..7,Block::Tab(false))?;
    let flow=Flow::new(&d);
    flow.apply_text(&mut d,3..3,"\n",None)?;
    assert_eq!(Flow::new(&d).text,"가\n나\n끝");
    assert_ne!(d.at(&[0,0,0]).unwrap().attr("id"),d.at(&[0,1,0]).unwrap().attr("id"));
    assert_eq!(d.at(&[0,1,0,0]).unwrap().marks[0].kind,"italic");
    assert_eq!(d.at(&[0,1,1]).unwrap().kind,"bulletList");
    Ok(())
}

#[test]
fn code_indents_unicode_lines_without_including_the_next_line()->Result<()> {
    let n=Node::group("paragraph",Value::Null,vec![Node::run("왼쪽",vec![]),Node::leaf("hardBreak",Value::Null),
        Node::run("right",vec![]),Node::leaf("hardBreak",Value::Null),Node::run("끝",vec![])]);
    let mut d=Node::doc(vec![n]);
    change(&mut d,0..0,Block::Code)?;
    let next=change(&mut d,3..13,Block::Tab(false))?;
    assert_eq!(next,7..21);
    assert_eq!(d.flatten(),"    왼쪽\n    right\n끝");
    assert_eq!(change(&mut d,next,Block::Tab(true))?,3..13);
    change(&mut d,0..0,Block::Code)?;
    assert_eq!(d.at(&[0,1]).unwrap().kind,"hardBreak");
    Ok(())
}

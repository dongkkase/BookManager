use super::*;

fn grid(table:&Arc<Node>)->Result<Grid> {
    let mut chapter=Chapter::new("시험");
    chapter.content=Node::doc(vec![table.clone()]);
    chapter.validate()?;
    Grid::read(table)
}

#[test]
fn rectangular_merge_across_headers_then_add_delete_and_split()->Result<()> {
    for (h,w) in [(0,1),(31,20),(2,0),(30,21)] {assert!(create(h,w,true).is_err());}
    let mut table=create(4,3,true)?;
    for row in 0..2 {
        for col in 0..2 {
            Node::edit(&mut table,&[row,col])?.content=vec![Node::paragraph(&format!("{row}{col}"))];
        }
    }
    let cells=grid(&table)?;
    let selected=cells.extent((1,1),(0,0))?;
    let (node,_,_)=cells.change(selected,Action::Merge)?;
    let g=grid(&node)?;
    assert_eq!(g.cells.len(),9);
    assert_eq!(g.locate(1,1).unwrap().node.flatten(),"00011011");
    let (node,_,_)=g.change(Rect::one(0,2),Action::Insert{column:false,after:true})?;
    let g=grid(&node)?;
    assert_eq!(g.locate(2,0).unwrap().h,3);
    assert_eq!(g.rows,5);
    let (node,_,_)=g.change(Rect::one(3,0),Action::Insert{column:true,after:true})?;
    let g=grid(&node)?;
    assert_eq!(g.locate(1,2).unwrap().w,3);
    let (node,_,_)=g.change(Rect::one(3,0),Action::Delete{column:true})?;
    let (node,_,_)=grid(&node)?.change(Rect::one(0,2),Action::Delete{column:false})?;
    let g=grid(&node)?;
    let area=g.extent((0,0),(0,0))?;
    assert_eq!(area,selected);
    let (node,_,_)=g.change(area,Action::Split)?;
    let g=grid(&node)?;
    assert_eq!((g.columns,g.rows,g.cells.len()),(3,4,12));
    assert_eq!(node.flatten(),"00011011");
    Ok(())
}

#[test]
fn tab_uses_cell_origins_and_only_appends_at_the_end()->Result<()> {
    let mut root=Node::doc(vec![create(4,3,false)?]);
    let first=Flow::new(&root);
    assert_eq!(first.table(&root,&(0..0))?.tab(&mut root,&first,true)?,None);
    let mut at=0;
    for _ in 0..12 {
        let flow=Flow::new(&root);
        let current=flow.table(&root,&(at..at))?;
        at=current.tab(&mut root,&flow,false)?.unwrap();
    }
    let flow=Flow::new(&root);
    let sel=flow.table(&root,&(at..at))?;
    assert_eq!(sel.grid.rows,5);
    assert_eq!(sel.area,Rect::one(4,0));
    let at=sel.change(&mut root,&flow,Action::Remove)?;
    assert_eq!(at,0);
    assert_eq!(root.content[0].kind,"paragraph");
    Ok(())
}

#[test]
fn styles_widths_header_and_bad_rectangles()->Result<()> {
    let table=create(3,3,true)?;
    let (n,_,_)=grid(&table)?.change(Rect::one(0,0),Action::Width(1,170))?;
    let range=Rect{top:1,left:0,bottom:2,right:1};
    let (n,_,_)=grid(&n)?.change(range,Action::Style{background:Some("#ab0012".into()),align:"bottom",padding:14})?;
    let (n,_,_)=grid(&n)?.change(range,Action::Header)?;
    let g=grid(&n)?;
    assert_eq!(g.widths,vec![0,170,0]);
    let cell=g.locate(2,1).unwrap();
    assert_eq!(cell.node.kind,"tableHeader");
    assert_eq!(cell.node.attrs["cellPadding"],14);
    assert_eq!(cell.node.attr("verticalAlign"),"bottom");
    assert_eq!(cell.node.attr("backgroundColor"),"#ab0012");
    assert!(g.change(Rect{top:1,left:1,bottom:2,right:3},Action::Merge).is_err());
    let mut bad=n;
    Node::edit(&mut bad,&[1,0])?.attrs["rowspan"]=json!(9);
    assert!(Grid::read(&bad).is_err());
    Ok(())
}

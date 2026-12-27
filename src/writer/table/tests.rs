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
    let mut doc = Node::doc(vec![n]);
    let flow = Flow::new(&doc);
    let selection = Selection { path: vec![0], area: range, grid: grid(&doc.content[0])? };
    let positions = selection.text_range(&flow)?;
    assert_eq!(flow.table(&doc, &positions)?.area, range);
    let selected = selection.cell_starts(&flow);
    assert_eq!(selected.len(), 4);
    assert!(!selected.contains(&flow.rows[5].start));
    assert!(selected.contains(&flow.rows[7].start));
    for (key, value) in [("backgroundColor", json!("#ab0012")), ("verticalAlign", json!("bottom")), ("cellPadding", json!(14))] {
        assert!(flow.style_cells(&mut doc, &positions, key, value)?);
    }
    assert!(doc.content[0].content[1].content[2].attrs["backgroundColor"].is_null());
    let (n,_,_)=grid(&doc.content[0])?.change(range,Action::Header)?;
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

#[test]
fn inspector_styles_only_the_requested_attribute_and_includes_spanned_cells() -> Result<()> {
    let table = create(3, 3, true)?;
    let (mut table, _, _) = grid(&table)?.change(Rect { top: 0, left: 0, bottom: 1, right: 0 }, Action::Merge)?;
    let cell = Node::edit(&mut table, &[1, 0])?;
    cell.attrs["backgroundColor"] = json!("#112266");
    cell.attrs["verticalAlign"] = json!("bottom");
    let mut root = Node::doc(vec![table]);
    let flow = Flow::new(&root);
    let range = flow.rows[0].start..flow.rows[3].end;
    assert!(flow.style_cells(&mut root, &range, "cellPadding", json!(17))?);
    let grid = grid(&root.content[0])?;
    for cell in &grid.cells {
        assert_eq!(cell.node.attrs["cellPadding"] == 17, cell.row <= 1 && cell.col <= 1);
    }
    let cell = grid.locate(1, 1).unwrap();
    assert_eq!(cell.node.attrs["backgroundColor"], "#112266");
    assert_eq!(cell.node.attrs["verticalAlign"], "bottom");
    assert_eq!(grid.locate(1, 0).unwrap().h, 2);
    let flow = Flow::new(&root);
    assert!(!flow.style_cells(&mut root, &range, "cellPadding", json!(17))?);
    assert!(flow.style_cells(&mut root, &range, "cellPadding", json!(33)).is_err());
    assert!(flow.style_cells(&mut root, &range, "rowspan", json!(2)).is_err());
    assert!(flow.style_cells(&mut root, &range, "backgroundColor", Value::Null)?);
    assert!(root.at(&[0, 1, 0]).unwrap().attrs["backgroundColor"].is_null());
    Ok(())
}

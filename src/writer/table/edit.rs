use super::*;

impl Grid {
    fn insert(&mut self,column:bool,at:usize)->Result<()> {
        let header=|c:&Cell|c.node.kind=="tableHeader";
        if column {
            ensure!(at<=self.columns && self.columns<MAX,"열을 더 추가할 수 없습니다.");
            self.widths.insert(at,0);
            self.columns+=1;
        } else {
            ensure!(at<=self.rows && self.rows<MAX,"행을 더 추가할 수 없습니다.");
            self.lines.insert(at,Node::group("tableRow",Value::Null,vec![]));
            self.rows+=1;
        }
        for c in &mut self.cells {
            let (pos,size)=if column {(&mut c.col,&mut c.w)} else {(&mut c.row,&mut c.h)};
            if *pos>=at {*pos+=1;}
            else if *pos+*size>at {*size+=1;}
        }
        for i in 0..if column {self.rows} else {self.columns} {
            let (row,col)=if column {(i,at)} else {(at,i)};
            if self.locate(row,col).is_none() {
                let is_header=if column {
                    self.cells.iter().filter(|c|c.row==row).all(header)
                } else {self.rows>2 && self.cells.iter().filter(|c|c.col==col).all(header)};
                self.cells.push(Cell::empty(row,col,is_header));
            }
        }
        Ok(())
    }

    fn delete(&mut self,column:bool,r:Range<usize>)->Result<()> {
        if column {
            ensure!(r.len()<self.columns,"마지막 열은 표 삭제로 지울 수 있습니다.");
            self.widths.drain(r.clone());
            self.columns-=r.len();
        } else {
            ensure!(r.len()<self.rows,"마지막 행은 표 삭제로 지울 수 있습니다.");
            self.lines.drain(r.clone());
            self.rows-=r.len();
        }
        self.cells.retain_mut(|c|{
            let (pos,size)=if column {(&mut c.col,&mut c.w)} else {(&mut c.row,&mut c.h)};
            let removed=(*pos+*size).min(r.end).saturating_sub((*pos).max(r.start));
            *size-=removed;
            *pos-=pos.saturating_sub(r.start).min(r.len());
            *size>0
        });
        Ok(())
    }

    fn merge(&mut self,a:Rect)->Result<()> {
        let cells=self.cells.iter().filter(|c|a.contains(c.row,c.col)).collect::<Vec<_>>();
        ensure!(cells.len()>1,"인접한 셀 두 개 이상을 선택하세요.");
        let mut merged=cells[0].clone();
        merged.w=a.right-a.left+1;
        merged.h=a.bottom-a.top+1;
        let content=cells.iter().flat_map(|c|c.node.content.iter().cloned()).filter(|n|
            n.kind!="paragraph" || !n.content.is_empty() || n.attrs.as_object().is_some_and(|a|!a.is_empty())).collect::<Vec<_>>();
        Arc::make_mut(&mut merged.node).content=if content.is_empty() {vec![Node::paragraph("")]} else {content};
        self.cells.retain(|c|!a.contains(c.row,c.col));
        self.cells.push(merged);
        Ok(())
    }

    fn split(&mut self,a:Rect)->Result<()> {
        let mut extra=vec![];
        for cell in &mut self.cells {
            if !a.contains(cell.row,cell.col) {continue;}
            for row in cell.row..cell.row+cell.h {
                for col in cell.col..cell.col+cell.w {
                    if row==cell.row && col==cell.col {continue;}
                    let mut copy=cell.clone();
                    copy.row=row;copy.col=col;copy.w=1;copy.h=1;
                    let node=Arc::make_mut(&mut copy.node);
                    node.content=vec![Node::paragraph("")];
                    if let Some(attrs)=node.attrs.as_object_mut() {attrs.remove("id");}
                    extra.push(copy);
                }
            }
            cell.h=1;
            cell.w=1;
        }
        ensure!(!extra.is_empty(),"분할할 병합 셀을 선택하세요.");
        self.cells.extend(extra);
        Ok(())
    }

    pub fn change(mut self,a:Rect,edit:Action)->Result<(Arc<Node>,usize,usize)> {
        ensure!(self.extent((a.top,a.left),(a.bottom,a.right))?==a,"선택한 셀 범위를 다시 확인하세요.");
        let (mut row,mut col)=(a.top,a.left);
        match edit {
            Action::Insert{column,after}=>{
                let target=match (column,after) {
                    (false,false)=>a.top,(true,false)=>a.left,(false,true)=>a.bottom+1,(true,true)=>a.right+1,
                };
                self.insert(column,target)?;
                if column {col=target;} else {row=target;}
            }
            Action::Delete{column}=>{
                self.delete(column,if column {a.left..a.right+1} else {a.top..a.bottom+1})?;
                row=row.min(self.rows-1);col=col.min(self.columns-1);
            }
            Action::Merge=>self.merge(a)?,
            Action::Split=>self.split(a)?,
            Action::Header=>{
                let enable=self.cells.iter().filter(|c|a.contains(c.row,c.col)).any(|c|c.node.kind!="tableHeader");
                for cell in self.cells.iter_mut().filter(|c|a.contains(c.row,c.col)) {
                    Arc::make_mut(&mut cell.node).kind=if enable {"tableHeader"} else {"tableCell"}.into();
                }
            }
            Action::Width(column,n)=>{
                ensure!(column<self.columns && (n==0 || (24..=10000).contains(&n)),"열 너비를 확인하세요.");
                self.widths[column]=n;
            }
            Action::Remove=>bail!("표를 선택하세요."),
        }
        Ok((self.build()?,row,col))
    }
}

impl Selection {
    fn position(&self,flow:&Flow,cell:&Cell)->Result<usize> {
        let mut path=self.path.clone();
        path.extend([cell.row,cell.slot]);
        let i=flow.rows.partition_point(|r|r.path<path);
        flow.rows.get(i).filter(|n|n.path.starts_with(&path)).map(|row|row.start).context("선택할 셀이 없습니다.")
    }

    pub fn cell_starts(&self, flow: &Flow) -> std::collections::HashSet<usize> {
        self.grid.cells.iter().filter(|c| self.area.contains(c.row, c.col))
            .filter_map(|cell| self.position(flow, cell).ok()).collect()
    }

    pub fn text_range(&self, flow: &Flow) -> Result<Range<usize>> {
        let a = self.grid.locate(self.area.top, self.area.left).context("시작 셀을 확인하세요.")?;
        let b = self.grid.locate(self.area.bottom, self.area.right).context("마지막 셀을 확인하세요.")?;
        let start = self.position(flow, a)?;
        let end = self.position(flow, b)?;
        Ok(start.min(end)..start.max(end))
    }

    pub fn tab(self,root:&mut Arc<Node>,flow:&Flow,backward:bool)->Result<Option<usize>> {
        let pos=self.grid.cells.iter().position(|c|c.rect().contains(self.area.top,self.area.left)).context("셀을 선택하세요.")?;
        let next=if backward {pos.checked_sub(1)} else {Some(pos+1)};
        if let Some(c)=next.and_then(|i|self.grid.cells.get(i)) {return self.position(flow,c).map(Some);}
        if backward {return Ok(None);}
        let mut first=self.path.clone();
        first.extend([self.grid.rows,0]);
        self.change(root,flow,Action::Insert{column:false,after:true})?;
        let after=Flow::new(root);
        let i=after.rows.partition_point(|r|r.path<first);
        Ok(Some(after.rows.get(i).filter(|r|r.path.starts_with(&first)).context("새 행으로 이동할 수 없습니다.")?.start))
    }

    pub fn change(self,root:&mut Arc<Node>,flow:&Flow,edit:Action)->Result<usize> {
        let mut table=self;
        let (&slot,parent)=table.path.split_last().context("본문에서 표를 선택하세요.")?;
        ensure!(root.at(&table.path).is_some_and(|old|Arc::ptr_eq(old,&table.grid.table)),"표가 변경되었습니다. 셀 범위를 다시 확인하세요.");
        if matches!(edit,Action::Remove) {
            let index=flow.rows.partition_point(|r|r.path<table.path);
            let p=Node::edit(root,parent)?;
            p.content.remove(slot);
            if p.content.is_empty() {p.content.push(Node::paragraph(""));}
            let changed=Flow::new(root);
            return Ok(changed.rows[index.min(changed.rows.len()-1)].start);
        }
        let (node,row,col)=table.grid.change(table.area,edit)?;
        table.grid=Grid::read(&node)?;
        Node::edit(root,parent)?.content[slot]=node;
        let cell=table.grid.locate(row,col).context("변경 후 셀을 확인하세요.")?;
        table.position(&Flow::new(root),cell)
    }
}

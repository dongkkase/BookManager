//! Table coordinates are logical row and column positions, independent of
//! TipTap child offsets. A covered cell has a single owner, including after
//! moving a row or column through the middle of a merged area.
use super::*;
use std::ops::Range;
mod edit;
#[cfg(test)]
mod tests;

const MAX:usize=100;

#[derive(Clone,Copy,PartialEq,Debug)]
pub(crate) struct Rect {
    pub top:usize,
    pub left:usize,
    pub bottom:usize,
    pub right:usize,
}

impl Rect {
    #[cfg(test)]
    pub fn one(row:usize,col:usize)->Self {Self{top:row,left:col,bottom:row,right:col}}
    fn union(self,b:Self)->Self {
        Self{top:self.top.min(b.top),left:self.left.min(b.left),bottom:self.bottom.max(b.bottom),right:self.right.max(b.right)}
    }
    pub fn contains(self,row:usize,col:usize)->bool {
        (self.top..=self.bottom).contains(&row) && (self.left..=self.right).contains(&col)
    }
    fn intersects(self,b:Self)->bool {
        self.top<=b.bottom && b.top<=self.bottom && self.left<=b.right && b.left<=self.right
    }
}

#[derive(Clone)]
pub(crate) struct Cell {
    pub row:usize,
    pub col:usize,
    pub h:usize,
    pub w:usize,
    pub slot:usize,
    pub node:Arc<Node>,
}

impl Cell {
    pub fn rect(&self)->Rect {Rect{top:self.row,left:self.col,bottom:self.row+self.h-1,right:self.col+self.w-1}}
    fn empty(row:usize,col:usize,header:bool)->Self {
        let kind=if header {"tableHeader"} else {"tableCell"};
        let node=Node::group(kind,json!({"colspan":1,"rowspan":1}),vec![Node::paragraph("")]);
        Self{row,col,h:1,w:1,slot:col,node}
    }
}

#[derive(Clone)]
pub(crate) struct Grid {
    pub columns:usize,
    pub rows:usize,
    pub cells:Vec<Cell>,
    pub widths:Vec<usize>,
    table:Arc<Node>,
    lines:Vec<Arc<Node>>,
}

#[derive(Clone,Debug)]
pub(crate) enum Action {
    Insert{column:bool,after:bool},
    Delete{column:bool},
    Merge,
    Split,
    Header,
    Width(usize,usize),
    Remove,
}

pub(crate) fn create(rows:usize,columns:usize,header:bool)->Result<Arc<Node>> {
    ensure!((1..=30).contains(&rows) && (1..=20).contains(&columns),"표의 행은 1~30, 열은 1~20 사이로 입력하세요.");
    Ok(Node::group("table",Value::Null,(0..rows).map(|i|Node::group("tableRow",Value::Null,
        (0..columns).map(|j|Cell::empty(i,j,i==0 && header).node).collect())).collect()))
}

impl Grid {
    pub fn read(table:&Arc<Node>)->Result<Self> {
        let rows=table.content.len();
        ensure!(table.kind=="table" && (1..=MAX).contains(&rows),"다시 편집할 수 있는 표인지 확인하세요.");
        let mut cells=vec![];
        let mut occupied=vec![[false;MAX];rows];
        let mut columns=0;
        let mut widths=vec![0;MAX];
        for (row,line) in table.content.iter().enumerate() {
            ensure!(line.kind=="tableRow" && !line.content.is_empty(),"빈 표 행은 편집할 수 없습니다.");
            let mut col=0;
            for (slot,node) in line.content.iter().enumerate() {
                while col<MAX && occupied[row][col] {col+=1;}
                let span=|name:&str|node.attrs[name].as_u64().unwrap_or(1).min((MAX+1) as u64) as usize;
                let h=span("rowspan");
                let w=span("colspan");
                ensure!(h>0 && w>0 && col+w<=MAX && row+h<=rows,"표 범위가 너무 크거나 셀 크기가 올바르지 않습니다.");
                for line in &mut occupied[row..row+h] {
                    for busy in &mut line[col..col+w] {
                        ensure!(!*busy,"병합된 셀 범위가 겹칩니다.");
                        *busy=true;
                    }
                }
                if let Some(items)=node.attrs["colwidth"].as_array() {
                    for (width,v) in widths[col..col+w].iter_mut().zip(items) {
                        if let Some(n)=v.as_u64().filter(|&n|n>0) {*width=n.clamp(24,10000) as usize;}
                    }
                }
                cells.push(Cell{row,col,h,w,slot,node:node.clone()});
                col+=w;
                columns=columns.max(col);
            }
        }
        ensure!(columns>0 && occupied.iter().all(|r|r[..columns].iter().all(|v|*v)),"모든 행의 열 수가 일치해야 합니다.");
        widths.truncate(columns);
        Ok(Self{table:table.clone(),lines:table.content.clone(),rows,columns,cells,widths})
    }

    pub fn locate(&self,row:usize,col:usize)->Option<&Cell> {
        self.cells.iter().find(|c|c.rect().contains(row,col))
    }

    pub fn extent(&self,first:(usize,usize),last:(usize,usize))->Result<Rect> {
        let start=self.locate(first.0,first.1).context("시작 셀을 확인하세요.")?;
        let end=self.locate(last.0,last.1).context("마지막 셀을 확인하세요.")?;
        let mut rect=start.rect().union(end.rect());
        for c in &self.cells {
            if c.rect().intersects(rect) {rect=rect.union(c.rect());}
        }
        ensure!(self.cells.iter().filter(|c|c.rect().intersects(rect)).all(|c|rect.union(c.rect())==rect),
            "기존 병합 영역을 모두 포함해 선택하세요.");
        Ok(rect)
    }

    fn by_path(&self,path:&[usize])->Result<&Cell> {
        ensure!(path.len()>=2,"셀 안에 커서를 놓으세요.");
        self.cells.iter().find(|c|c.row==path[0] && c.slot==path[1]).context("선택한 셀을 확인하세요.")
    }

    fn build(mut self)->Result<Arc<Node>> {
        self.cells.sort_by_key(|c|(c.row,c.col));
        for line in &mut self.lines {Arc::make_mut(line).content.clear();}
        for cell in self.cells {
            let mut item=cell.node;
            let n=Arc::make_mut(&mut item);
            n.attrs["rowspan"]=json!(cell.h);
            n.attrs["colspan"]=json!(cell.w);
            let widths=&self.widths[cell.col..cell.col+cell.w];
            n.attrs["colwidth"]=if widths.iter().all(|&w|w==0) {Value::Null} else {json!(widths)};
            Arc::make_mut(&mut self.lines[cell.row]).content.push(item);
        }
        ensure!(self.lines.iter().all(|r|!r.content.is_empty()),"각 행에 병합 시작 셀 또는 독립 셀 하나는 남겨야 합니다.");
        Arc::make_mut(&mut self.table).content=self.lines;
        Self::read(&self.table)?;
        Ok(self.table)
    }
}

#[derive(Clone)]
pub(crate) struct Selection {
    pub path:Vec<usize>,
    pub grid:Grid,
    pub area:Rect,
}

pub(crate) fn parent(root:&Arc<Node>,path:&[usize])->Option<usize> {
    (1..path.len()).rev().find(|&d|root.at(&path[..d]).is_some_and(|n|n.kind=="table"))
}

impl Flow {
    pub fn crosses_cells(&self, root: &Arc<Node>, range: &Range<usize>) -> bool {
        if range.is_empty() { return false; }
        let path = &self.row(range.start).path;
        parent(root, path).is_some_and(|depth| {
            let end = &self.row(range.end).path;
            end.starts_with(&path[..depth]) && path.get(..depth + 2) != end.get(..depth + 2)
        })
    }

    pub fn table(&self,root:&Arc<Node>,r:&Range<usize>)->Result<Selection> {
        let a=&self.row(r.start).path;
        let b=&self.row(r.end).path;
        let depth=parent(root,a).context("표의 셀 안에 커서를 두세요.")?;
        let path=a[..depth].to_vec();
        ensure!(b.starts_with(&path),"한 표 안에서 셀을 선택하세요.");
        let grid=Grid::read(root.at(&path).context("표를 찾을 수 없습니다.")?)?;
        let start=grid.by_path(&a[depth..])?;
        let end=grid.by_path(&b[depth..])?;
        let area=grid.extent((start.row,start.col),(end.row,end.col))?;
        Ok(Selection{path,grid,area})
    }
}

impl Flow {
    /// A live property control edits one attribute. Keep each cell's other
    /// attributes, child positions, spans and independent column widths intact.
    pub fn style_cells(&self, root: &mut Arc<Node>, range: &Range<usize>, key: &str, value: Value) -> Result<bool> {
        let valid = match key {
            "backgroundColor" => value.is_null() || validation::color(&value),
            "verticalAlign" => matches!(value.as_str(), Some("top" | "middle" | "bottom")),
            "cellPadding" => value.as_u64().is_some_and(|n| n <= 32),
            _ => false,
        };
        ensure!(valid, "셀 서식 값을 확인하세요.");
        let selection = self.table(root, range)?;
        let mut path = selection.path;
        let depth = path.len();
        let mut changed = false;
        for cell in &selection.grid.cells {
            if !selection.area.contains(cell.row, cell.col) || cell.node.attrs[key] == value { continue; }
            path.truncate(depth);
            path.extend([cell.row, cell.slot]);
            Node::edit(root, &path)?.attrs[key] = value.clone();
            changed = true;
        }
        Ok(changed)
    }
}

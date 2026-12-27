//! Persistent node identities belong to the manuscript. Handles, hit positions
//! and drop indicators belong to the editor and are discarded on save.
use super::*;
use std::ops::Range;
use flow::inline_range;
pub(crate) use validation::DIVIDERS;

mod inline;
#[cfg(test)]
mod tests;

pub(crate) const SEPARATORS:[&str;12]=["실선","굵은 실선","이중선","파선","점선","짧은 실선","짧은 이중선","세 점","별 장식","마름모 장식","삼각 별표","잎 장식"];
pub(crate) fn decoration(name:&str)->&'static str {
    match name {"dots"=>"● ● ●","stars"=>"✦ ✦ ✦","diamonds"=>"◆ ◇ ◆","asterism"=>"⁂","flourish"=>"❦",_=>""}
}

pub(crate) fn movable(kind:&str)->bool {
    matches!(kind,"image"|"media"|"audio"|"horizontalRule"|"columns"|"table")
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) enum Change {
    AddLine(bool),
    Remove,
    Move(bool),
    Drop{over:usize,after:bool},
    Expand,
    Separator(usize),
}

fn parent_ok(n:&Node)->bool {matches!(n.kind.as_str(),"doc"|"blockquote"|"column"|"tableHeader"|"tableCell"|"listItem")}

fn normalize(n:&mut Node) {
    if n.content.is_empty() || n.kind=="listItem" && n.content[0].kind!="paragraph" {n.content.insert(0,Node::paragraph(""));}
}

impl Flow {
    pub fn element(&self,root:&Arc<Node>,at:usize)->Option<Vec<usize>> {
        let path=&self.row(at).path;
        (1..=path.len()).rev().find(|&d|root.at(&path[..d]).is_some_and(|n|movable(&n.kind))).map(|d|path[..d].to_vec())
    }

    pub fn locate_path(&self,path:&[usize])->Option<Range<usize>> {
        let i=self.rows.partition_point(|r|r.path.as_slice()<path);
        let row=self.rows.get(i).filter(|r|r.path.starts_with(path))?;
        Some(row.start..row.end)
    }

    pub fn change_element(&self,root:&mut Arc<Node>,at:usize,edit:Change)->Result<Range<usize>> {
        let path=self.element(root,at);
        if let Change::Separator(index)=edit {
            let design=DIVIDERS.get(index).context("구분선을 선택하세요.")?;
            if self.row(at).node.kind!="horizontalRule" {
                let divider=Node::leaf("horizontalRule",json!({"id":uid("n"),"dividerStyle":design}));
                return self.insert_blocks(root,at,vec![divider]);
            }
            Node::edit(root,&self.row(at).path)?.attrs["dividerStyle"]=json!(design);
            let row=self.row(at);
            return Ok(row.start..row.end);
        }
        let path=path.context("먼저 본문 요소를 선택하세요.")?;
        let (&i,parent)=path.split_last().context("본문 위치를 확인하세요.")?;
        let mut target=path.clone();
        if let Change::Drop{over,after}=edit {
            let row=self.row(over);
            ensure!(!row.path.starts_with(&path),"자기 자신 안으로는 이동할 수 없습니다.");
            let mut dest=self.element(root,over).unwrap_or_else(||row.path.clone());
            if dest.starts_with(parent) && dest.len()>parent.len() && dest[parent.len()]>i {
                dest[parent.len()]-=1;
            }
            let container=Node::edit(root,parent)?;
            let item=container.content.remove(i);
            if !dest.starts_with(parent) {normalize(container);}
            let j=dest.pop().context("본문 요소 사이로 이동하세요.")?+usize::from(after);
            let to=Node::edit(root,&dest)?;
            ensure!(parent_ok(to) && (to.kind!="listItem" || j>0) && j<=to.content.len(),"현재 위치로는 옮길 수 없습니다.");
            to.content.insert(j,item);
            dest.push(j);
            target=dest;
        } else {
            let container=Node::edit(root,parent)?;
            let index=match edit {
                Change::Move(after)=>{
                    let j=if after {i+1} else {i.checked_sub(1).context("첫 요소입니다.")?};
                    ensure!(j<container.content.len() && (j>0 || container.kind!="listItem"),"같은 영역 안에서만 옮길 수 있습니다.");
                    container.content.swap(i,j);
                    j
                }
                Change::Remove=>{
                    container.content.remove(i);
                    normalize(container);
                    i.min(container.content.len()-1)
                }
                Change::AddLine(after)=>{
                    let j=i+usize::from(after);
                    container.content.insert(j,Node::paragraph(""));
                    j
                }
                Change::Expand=>{
                    let block=&container.content[i];
                    ensure!(block.kind=="columns","다단을 선택하세요.");
                    let values=block.content.iter().flat_map(|v|v.content.iter().cloned()).collect::<Vec<_>>();
                    container.content.splice(i..=i,values);
                    i
                }
                _=>bail!("선택한 작업을 적용할 수 없습니다."),
            };
            target[parent.len()]=index;
        }
        Self::new(root).locate_path(&target).context("변경한 요소를 찾을 수 없습니다.")
    }

    pub fn columns(&self,root:&mut Arc<Node>,r:Range<usize>,columns:usize)->Result<Range<usize>> {
        ensure!(matches!(columns,2|3),"2단 또는 3단을 선택하세요.");
        let a=self.row(r.start);
        let rows=&self.rows[self.selected_rows(&r)];
        let group=|items:Vec<Arc<Node>>|Node::group("column",Value::Null,items);
        let mut parts=vec![];
        if r.is_empty() {
            parts.resize_with(columns,||group(vec![Node::paragraph("")]));
            return self.insert_blocks(root,r.start,vec![Node::group("columns",json!({"id":uid("n")}),parts)]);
        }
        let (&i,parent)=a.path.split_last().context("본문 위치를 확인하세요.")?;
        ensure!(rows.iter().all(|v|v.path.len()==parent.len()+1 && v.path.starts_with(parent)),
            "여러 단으로 배치할 문단을 같은 영역에서 선택하세요.");
        let block=Node::edit(root,parent)?;
        ensure!(parent_ok(block) && (block.kind!="listItem" || i>0),"목록의 첫 문단을 제외하고 선택하세요.");
        let count=rows.len().div_ceil(columns);
        for group_rows in rows.chunks(count) {parts.push(group(group_rows.iter().map(|row|row.node.clone()).collect()));}
        parts.resize_with(columns,||group(vec![Node::paragraph("")]));
        block.content.splice(i..i+rows.len(),[Node::group("columns",json!({"id":uid("n")}),parts)]);
        Self::new(root).locate_path(&a.path).context("첫 단으로 이동할 수 없습니다.")
    }
}

use super::*;

fn is_list(n:&Node)->bool {matches!(n.kind.as_str(),"bulletList"|"orderedList")}
fn kind(ordered:bool)->&'static str {if ordered {"orderedList"} else {"bulletList"}}

fn slice(list:&Node,range:Range<usize>)->Arc<Node> {
    let mut attrs=list.attrs.clone();
    if range.start!=0 {
        if let Some(a)=attrs.as_object_mut() {a.remove("id");}
        if list.kind=="orderedList" {
            attrs["start"]=json!(attrs["start"].as_u64().unwrap_or(1)+range.start as u64);
        }
    }
    Node::group(&list.kind,attrs,list.content[range].to_vec())
}

fn list_path(root:&Arc<Node>,path:&[usize])->Option<usize> {
    (1..path.len()).rev().find(|&i|root.at(&path[..i]).is_some_and(|n|is_list(n)))
}

fn nest(list:&mut Node,items:Range<usize>) {
    if items.start==0 {return;}
    let i=items.start-1;
    let nested:Vec<_>=list.content.drain(items).collect();
    let target=&mut Arc::make_mut(&mut list.content[i]).content;
    if let Some(other)=target.last_mut().filter(|n|n.kind==list.kind) {
        Arc::make_mut(other).content.extend(nested);
    } else {target.push(Node::group(&list.kind,Value::Null,nested));}
}

fn lift(root:&mut Arc<Node>,path:&[usize],items:Range<usize>)->Result<()> {
    let (&slot,parent)=path.split_last().context("목록 안에 커서를 두세요.")?;
    let list=at(root,path)?;
    let mut blocks=vec![];
    if items.start!=0 {blocks.push(slice(list,0..items.start));}
    if at(root,parent)?.kind=="listItem" {
        let (&item,outer)=parent.split_last().context("상위 목록을 확인하세요.")?;
        let mut raised=list.content[items.clone()].to_vec();
        let last=Arc::make_mut(raised.last_mut().context("이동할 목록을 선택하세요.")?);
        if items.end<list.content.len() {
            last.content.push(slice(list,items.end..list.content.len()));
        }
        let container=Node::edit(root,parent)?;
        last.content.extend(container.content.drain(slot+1..));
        container.content.splice(slot..=slot,blocks);
        Node::edit(root,outer)?.content.splice(item+1..item+1,raised);
    } else {
        for entry in &list.content[items.clone()] {blocks.extend_from_slice(&entry.content);}
        if items.end<list.content.len() {blocks.push(slice(list,items.end..list.content.len()));}
        Node::edit(root,parent)?.content.splice(slot..=slot,blocks);
    }
    Ok(())
}

pub(super) fn edit(root:&mut Arc<Node>,a:&[usize],b:&[usize],action:Block)->Result<bool> {
    if let Some(depth)=list_path(root,a) {
        let path=&a[..depth];
        ensure!(b.starts_with(path) && b.len()>depth,"한 목록 안에서 변경할 항목을 선택하세요.");
        let items=a[depth]..b[depth]+1;
        ensure!(!items.is_empty(),"변경할 항목을 선택하세요.");
        match action {
            Block::Tab(true)=>lift(root,path,items)?,
            Block::Tab(false)=>nest(Node::edit(root,path)?,items),
            Block::List(ordered)=>{
                let list=Node::edit(root,path)?;
                if list.kind==kind(ordered) {lift(root,path,items)?;}
                else {
                    list.kind=kind(ordered).to_owned();
                    tidy(list,&["start","type"]);
                }
            }
            _=>return Ok(false),
        }
        return Ok(true);
    }
    let Block::List(ordered)=action else {return Ok(false);};
    let (&first,parent)=a.split_last().context("목록으로 바꿀 문단을 선택하세요.")?;
    let (&last,other)=b.split_last().context("문단 범위를 확인하세요.")?;
    ensure!(parent==other,"같은 영역 안에서 문단을 선택하세요.");
    let n=Node::edit(root,parent)?;
    let mut entries=vec![];
    for block in &n.content[first..=last] {
        ensure!(block.textblock(),"본문 문단이나 제목을 선택하세요.");
        let mut p=block.clone();
        if p.kind!="paragraph" {paragraph(Arc::make_mut(&mut p));}
        entries.push(Node::group("listItem",Value::Null,vec![p]));
    }
    n.content.splice(first..=last,[Node::group(kind(ordered),Value::Null,entries)]);
    Ok(true)
}

pub(in crate::writer) fn split_item(root:&mut Arc<Node>,path:&[usize],slot:usize,parts:Vec<Arc<Node>>)->Result<()> {
    let (&idx,parent)=path.split_last().context("목록 위치를 확인하세요.")?;
    let list=Node::edit(root,parent)?;
    let first=Arc::make_mut(&mut list.content[idx]);
    let mut tail=first.content.split_off(slot+1);
    first.content[slot]=parts[0].clone();
    let count=parts.len();
    let mut entries=vec![];
    for (i,part) in parts.into_iter().enumerate().skip(1) {
        let mut next=vec![part];
        if i==count-1 {next.append(&mut tail);}
        entries.push(Node::group("listItem",Value::Null,next));
    }
    list.content.splice(idx+1..idx+1,entries);
    Ok(())
}

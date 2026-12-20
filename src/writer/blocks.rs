//! Paragraph and list transactions operate on the original paths and never
//! flatten inline marks. A failed edit is discarded before it reaches history.
use super::*;
use std::ops::Range;
pub(super) mod lists;
#[cfg(test)]
mod tests;

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) enum Block {
    Heading(u8),
    List(bool),
    Quote,
    Code,
    Indent(i8),
    First(Option<i8>),
    Align(&'static str),
    Style(&'static str),
    Clear,
    Tab(bool),
}

fn at<'a>(root:&'a Arc<Node>,path:&[usize])->Result<&'a Arc<Node>> {
    if path.is_empty() {Ok(root)} else {root.at(path).context("현재 문단을 찾을 수 없습니다.")}
}

fn tidy(n:&mut Node,keys:&[&str]) {
    if let Some(map)=n.attrs.as_object_mut() {
        for key in keys {map.remove(*key);}
    }
}

fn paragraph(node:&mut Node) {
    if node.kind=="codeBlock" {
        let mut items=Vec::new();
        for ch in &node.content {
            for (i,line) in ch.text.split('\n').enumerate() {
                if i>0 {items.push(Node::leaf("hardBreak",Value::Null));}
                if !line.is_empty() {items.push(Node::run(line,ch.marks.clone()));}
            }
        }
        node.content=items;
        tidy(node,&["language"]);
    }
    node.kind="paragraph".into();
    tidy(node,&["level"]);
}

fn code(n:&mut Node)->Result<()> {
    ensure!(n.content.iter().all(|t|matches!(t.kind.as_str(),"text"|"hardBreak") &&
        !t.marks.iter().any(|m|matches!(m.kind.as_str(),"link"|"audioRange"|"tts"))),
        "각주·링크·오디오·낭독 표시가 있는 문단은 코드로 바꿀 수 없습니다.");
    let text=n.flatten();
    n.kind="codeBlock".into();
    tidy(n,&["indentLevel","firstLineIndent","textAlign","level","blockStyle","paragraphFormat"]);
    n.content=if text.is_empty() {vec![]} else {vec![Node::run(text,vec![])]};
    Ok(())
}

fn set_level(n:&mut Node,delta:i8) {
    let old=n.attrs["indentLevel"].as_i64().unwrap_or(0);
    let level=(old+i64::from(delta)).clamp(0,8);
    if level==old {return;}
    if level==0 {tidy(n,&["indentLevel"]);} else {n.attrs["indentLevel"]=json!(level);}
}

fn code_tab(root:&mut Arc<Node>,range:&mut Range<usize>,path:&[usize],base:usize,less:bool)->Result<()> {
    let n=Node::edit(root,path)?;
    let text=n.flatten();
    let mut out=String::with_capacity(text.len());
    let mut at=base;
    let old=range.clone();
    for line in text.split('\n') {
        if at!=base {out.push('\n');}
        let end=at+line.len();
        let selected=old.start<=end && (at<old.end || old.start==at);
        if selected {
            let cut=if !less {0} else if line.starts_with('\t') {1}
                else {line.bytes().take(4).take_while(|b|*b==b' ').count()};
            let extra=if less {0} else {4};
            if !less {out.push_str("    ");}
            out.push_str(&line[cut..]);
            for (next,initial) in [(&mut range.start,old.start),(&mut range.end,old.end)] {
                if initial>=at {*next=*next+extra-cut.min(initial-at);}
            }
        } else {out.push_str(line);}
        at=end+1;
    }
    if out!=text {n.content=if out.is_empty() {vec![]} else {vec![Node::run(out,vec![])]};}
    Ok(())
}

impl Flow {
    pub fn selected_rows(&self,r:&Range<usize>)->Range<usize> {
        let first=self.index(r.start);
        let last=self.index(r.end.saturating_sub(usize::from(!r.is_empty())));
        first..last+1
    }

    pub fn block(&self,root:&mut Arc<Node>,r:&mut Range<usize>,action:Block)->Result<()> {
        ensure!(r.start<=r.end && r.end<=self.text.len_bytes(),"선택 범위를 확인하세요.");
        let rows=&self.rows[self.selected_rows(r)];
        let a=&rows[0];
        let b=&rows[rows.len()-1];
        let parents=|n:&[usize]|->Vec<usize>{n[..n.len().saturating_sub(1)].to_vec()};
        let p=parents(&a.path);
        let q=parents(&b.path);
        match action {
            Block::Tab(less) if a.node.kind=="codeBlock" && a.path==b.path=>{
                return code_tab(root,r,&a.path,a.start,less);
            }
            Block::List(_)|Block::Tab(_)=>{
                if lists::edit(root,&a.path,&b.path,action)? {return Ok(());}
            }
            Block::Quote=>{
                ensure!(p==q,"같은 영역 안에서 인용할 문단을 선택하세요.");
                let first=*a.path.last().context("문단을 선택하세요.")?;
                let last=*b.path.last().context("문단을 선택하세요.")?;
                let parent=at(root,&p)?;
                if parent.kind=="blockquote" {
                    let k=*p.last().context("인용 문단을 확인하세요.")?;
                    let mut blocks=vec![];
                    if first>0 {blocks.push(Node::group("blockquote",parent.attrs.clone(),parent.content[..first].to_vec()));}
                    blocks.extend_from_slice(&parent.content[first..=last]);
                    if last+1<parent.content.len() {
                        blocks.push(Node::group("blockquote",Value::Null,parent.content[last+1..].to_vec()));
                    }
                    Node::edit(root,&p[..p.len()-1])?.content.splice(k..=k,blocks);
                } else {
                    ensure!(parent.kind!="listItem" || first!=0,"첫 문단을 인용하려면 목록을 먼저 해제하세요.");
                    let selected=parent.content[first..=last].to_vec();
                    Node::edit(root,&p)?.content.splice(first..=last,[Node::group("blockquote",Value::Null,selected)]);
                }
                return Ok(());
            }
            _=>{}
        }
        let remove_code=rows.iter().all(|row|row.node.kind=="codeBlock");
        for row in rows {
            if !row.node.textblock() {continue;}
            let is_code=row.node.kind=="codeBlock";
            if is_code && !matches!(action,Block::Heading(_)|Block::Code) {continue;}
            if matches!(action,Block::Code|Block::Heading(1..)) && row.path.last()==Some(&0)
                && at(root,&parents(&row.path))?.kind=="listItem" {
                bail!("첫 문단의 형식을 바꾸려면 목록을 먼저 해제하세요.");
            }
            let n=Node::edit(root,&row.path)?;
            match action {
                Block::Heading(level)=>{
                    paragraph(n);
                    tidy(n,&["paragraphFormat"]);
                    if level>0 {n.kind="heading".into();n.attrs["level"]=json!(level);}
                }
                Block::Code if remove_code=>paragraph(n),
                Block::Code=>code(n)?,
                Block::Tab(less)=>set_level(n,if less {-1} else {1}),
                Block::Indent(delta)=>set_level(n,delta),
                Block::First(Some(amount))=>n.attrs["firstLineIndent"]=json!(amount),
                Block::First(None)=>tidy(n,&["firstLineIndent"]),
                Block::Align(value)=>n.attrs["textAlign"]=json!(value),
                Block::Style("")=>tidy(n,&["blockStyle"]),
                Block::Style(name)=>n.attrs["blockStyle"]=json!(name),
                Block::Clear=>tidy(n,&["indentLevel","firstLineIndent","textAlign","blockStyle","paragraphFormat"]),
                _=>{}
            }
        }
        Ok(())
    }
}

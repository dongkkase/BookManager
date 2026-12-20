//! Query adjacent text runs as one string. Never span paragraph boundaries,
//! manual line breaks or embedded objects. Captures copy original marked runs.
use super::*;
use crate::cleaner::search::Query;
use std::{ops::Range,sync::{Weak,atomic::{AtomicBool,Ordering}}};
use regress::Regex;
mod replacement;
mod worker;
pub(crate) use worker::serve;

#[derive(Clone,Default)]
pub(crate) struct Counts {
    pub count:usize,
    pub first:Range<usize>,
    pub last:Range<usize>,
    doc:Weak<Node>,
}

#[derive(Default,Clone)]
pub(crate) struct Results {
    pub total:usize,
    pub matches:Vec<Range<usize>>,
    pub counts:Vec<Counts>,
    pub index:usize,
    pub query:Query,
    pub revision:u64,
    pub whole:bool,
}

impl Results {
    pub fn at(&self,range:&Range<usize>)->Option<usize> {
        self.matches.binary_search_by_key(&range.start,|h|h.start).ok().filter(|&i|self.matches[i].end==range.end)
    }
    pub fn next(&self,range:Range<usize>,forward:bool,include:bool)->Option<(usize,Range<usize>)> {
        let hits=&self.matches;
        let active=self.at(&range);
        if include && active.is_some() {return Some((self.index,range));}
        let i=if forward {
            Some(active.map_or_else(||hits.partition_point(|h|h.start<range.end),|n|n+1))
        } else {active.unwrap_or_else(||hits.partition_point(|h|h.end<=range.start)).checked_sub(1)};
        if let Some(h)=i.and_then(|j|hits.get(j)) {return Some((self.index,h.clone()));}
        let n=self.counts.len();
        for offset in 1..=n {
            let j=if forward {(self.index+offset)%n} else {(self.index+n-offset)%n};
            let ch=&self.counts[j];
            if ch.count>0 {return Some((j,if forward {ch.first.clone()} else {ch.last.clone()}));}
        }
        None
    }
}

pub(crate) struct Changes {
    pub revision:u64,
    pub changed:usize,
    pub chapters:Vec<(usize,Arc<Node>)>,
    pub after:Option<Range<usize>>,
}

#[derive(Serialize,Deserialize,Default)]
struct Answer {
    count:usize,
    first:Range<usize>,
    last:Range<usize>,
    hits:Vec<Range<usize>>,
    updated:Option<Arc<Node>>,
    changed:usize,
    after:Option<Range<usize>>,
}

#[derive(Serialize,Deserialize)]
struct Request {
    root:Arc<Node>,
    current:bool,
    one:Option<Range<usize>>,
}

fn engine(request:Request,re:&Regex,query:&Query)->Result<Answer> {
    let Request{mut root,current,one}=request;
    let mut output=Answer::default();
    let mut budget=128<<20;
    let flow=Flow::new(&root);
    let mut node_count=0;
    for row in &flow.rows {
        if !row.node.textblock() {continue;}
        let node=&row.node;
        let mut offset=0;
        let mut source=String::new();
        let mut copied=0;
        let mut result=vec![];
        let mut touched=false;
        let edits=query.replacement.as_ref().map(|_|replacement::Row::new(node));
        let mut index=0;
        loop {
            source.clear();
            for child in &node.content[index..] {
                if child.kind!="text" {break;}
                source.push_str(&child.text);
                index+=1;
            }
            if !source.is_empty() || node.content.is_empty() {
                for m in re.find_iter(&source) {
                    let a=offset+m.range.start;
                    let b=offset+m.range.end;
                    let hit=row.start+a..row.start+b;
                    if output.count==0 {output.first=hit.clone();}
                    output.count+=1;
                    ensure!(output.count<=100000,"한 장의 검색 결과가 10만 건을 넘습니다. 검색 범위를 좁혀 주세요.");
                    output.last=hit.clone();
                    if current && edits.is_none() {output.hits.push(hit.clone());}
                    let Some(parts)=&edits else {continue;};
                    if one.as_ref().is_some_and(|v|v!=&hit) {continue;}
                    let next=parts.make(&source,offset,&m,query,&mut budget)?;
                    let replacement=next.iter().map(|n|n.inline_str()).collect::<String>();
                    if replacement==source[m.range.clone()] {continue;}
                    parts.copy(copied..a,&mut result);
                    for n in next {flow::append(&mut result,n);}
                    node_count+=1;
                    ensure!(result.len()<=MAX_NODES && node_count<=MAX_NODES,"바꿀 요소가 너무 많습니다.");
                    copied=b;
                    touched=true;
                    output.changed+=1;
                    if one.is_some() {output.after=Some(hit.start..hit.start+replacement.len());}
                }
            }
            let Some(child)=node.content.get(index) else {break;};
            offset+=source.len()+child.inline_str().len();
            index+=1;
        }
        if touched && let Some(parts)=&edits {
            parts.copy(copied..row.end-row.start,&mut result);
            Node::edit(&mut root,&row.path)?.content=result;
        }
    }
    if output.changed!=0 {output.updated=Some(root);}
    Ok(output)
}

pub(crate) fn find(p:&Project,active:usize,whole:bool,query:Query,prior:Option<&Results>,cancel:&AtomicBool)->Result<Results> {
    let mut results=Results{revision:p.revision,whole,index:active,counts:vec![Counts::default();p.chapters.len()],..Default::default()};
    ensure!(query.replacement.is_none() && !query.query.is_empty(),"검색어를 입력하세요.");
    let cache=prior.filter(|v|v.query==query && v.whole==whole);
    let mut lines=vec![];
    for (i,ch) in p.chapters.iter().enumerate() {
        if !whole && active!=i {continue;}
        if let Some(prev)=cache && let Some(c)=prev.counts.get(i)
            && c.doc.ptr_eq(&Arc::downgrade(&ch.content)) && (i!=active || prev.index==active) {
            results.counts[i]=c.clone();
            results.total+=c.count;
            if i==active {results.matches=prev.matches.clone();}
        } else {lines.push((i,Request{root:ch.content.clone(),current:i==active,one:None}));}
    }
    worker::batch(&query,lines,cancel,|i,answer|{
        if i==active {results.matches=answer.hits;}
        results.total+=answer.count;
        results.counts[i]=Counts{count:answer.count,first:answer.first,last:answer.last,doc:Arc::downgrade(&p.chapters[i].content)};
        Ok(())
    })?;
    results.query=query;
    Ok(results)
}

pub(crate) fn replace(p:&Project,results:&Results,text:String,one:Option<Range<usize>>,cancel:&AtomicBool)->Result<Changes> {
    ensure!(results.revision==p.revision && results.counts.len()==p.chapters.len(),"원고가 변경됐습니다. 다시 검색하세요.");
    ensure!(text.len()<=65536,"바꿀 문구가 너무 깁니다.");
    let query=Query{replacement:Some(text),..results.query.clone()};
    let mut out=Changes{revision:p.revision,changed:0,chapters:vec![],after:None};
    let mut lines=vec![];
    for (i,n) in results.counts.iter().enumerate() {
        if n.count==0 || (one.is_some() && i!=results.index) {continue;}
        lines.push((i,Request{root:p.chapters[i].content.clone(),current:i==results.index,one:one.clone()}));
    }
    let mut budget=DOCUMENT;
    worker::batch(&query,lines,cancel,|i,reply|{
        if let Some(root)=reply.updated {
            let mut chapter=p.chapters[i].as_ref().clone();
            chapter.content=root.clone();
            chapter.validate()?;
            budget=budget.checked_sub(serde_json::to_vec(&chapter)?.len()).context("바꾸기 결과가 보관 용량을 넘습니다.")?;
            out.changed+=reply.changed;
            out.chapters.push((i,root));
            if i==results.index {out.after=reply.after;}
        }
        Ok(())
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample()->Project {
        let mut p=Project::new("essay","ko");
        let parts=vec![
            Node::run("제",vec![]),Node::run("12",vec![Mark::new("bold",Value::Null),Mark::new("link",json!({"href":"https://example.invalid"}))]),
            Node::run("장",vec![]),Node::leaf("hardBreak",Value::Null),Node::run("다음",vec![]),
        ];
        let br=Node::group("paragraph",Value::Null,parts);
        Arc::make_mut(&mut p.chapters[0]).content=Node::doc(vec![br,Node::paragraph("마지막")]);
        Arc::make_mut(&mut p.chapters[2]).content=Node::doc(vec![Node::paragraph("제12장 Chapter")]);
        p
    }

    #[test]
    fn marked_text_search_cycles_and_only_changes_targeted_chapters()->Result<()> {
        let p=sample();
        let cancel=&AtomicBool::new(false);
        let run=|term:&str|find(&p,0,true,Query{query:term.to_owned(),..Default::default()},None,cancel);
        for term in ["장\n다음","장다음","음\n마","음마"] {assert_eq!(run(term)?.total,0);}
        let result=run("제12장")?;
        assert_eq!(result.total,2);
        assert_eq!(result.matches,vec![0..8]);
        assert_eq!(result.next(0..8,true,false),Some((2,0..8)));
        assert_eq!(result.next(0..8,false,false),Some((2,0..8)));
        let changes=replace(&p,&result,"제12장".into(),None,cancel)?;
        assert_eq!(changes.changed,0);
        let changes=replace(&p,&result,"시작".into(),Some(0..8),cancel)?;
        assert_eq!(changes.after,Some(0..6));
        assert_eq!(changes.chapters.len(),1);
        let changes=replace(&p,&result,"첫 장".into(),None,cancel)?;
        assert_eq!(changes.changed,2);
        assert_eq!(changes.chapters[0].1.flatten(),"첫 장\n다음마지막");
        let mut edited=p.clone();
        Arc::make_mut(&mut edited.chapters[0]).content=Node::doc(vec![Node::paragraph("다른 장")]);
        edited.revision+=1;
        assert!(replace(&edited,&result,"새".into(),None,cancel).is_err());
        let refreshed=find(&edited,2,true,result.query.clone(),Some(&result),cancel)?;
        assert_eq!(refreshed.total,1);
        assert_eq!(refreshed.matches,vec![0..8]);
        Ok(())
    }

    #[test]
    fn regex_captures_keep_original_marks_links_and_hard_breaks()->Result<()> {
        let root=sample().chapters[0].content.clone();
        let q=Query{query:r"제(?<num>\d+)장".into(),regex:true,replacement:Some(r"$<num>화\n$1 $&".into()),..Default::default()};
        let reply=engine(Request{root,current:true,one:None},&q.expression()?,&q)?;
        assert_eq!(reply.changed,1);
        let next=reply.updated.unwrap();
        assert_eq!(next.flatten(),"12화\n12 제12장\n다음마지막");
        let paragraph=&next.content[0].content;
        assert_eq!(paragraph[0].marks[0].kind,"bold");
        assert_eq!(paragraph[0].marks[1].kind,"link");
        assert_eq!(paragraph[2].kind,"hardBreak");
        assert_eq!(paragraph[3].marks,paragraph[0].marks);
        let root=Node::doc(vec![Node::paragraph("가나"),Node::paragraph("")]);
        let q=Query{query:"^".into(),regex:true,..Default::default()};
        let reply=engine(Request{root,current:true,one:None},&q.expression()?,&q)?;
        assert_eq!(reply.hits,vec![0..0,7..7]);
        Ok(())
    }
}

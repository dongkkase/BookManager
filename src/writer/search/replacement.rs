use super::*;
use regress::Match;
use std::ops::Range;

pub(super) struct Row<'a> {
    elements:&'a [Arc<Node>],
    starts:Vec<usize>,
    code:bool,
}

impl<'a> Row<'a> {
    pub fn new(n:&'a Node)->Self {
        let mut pos=0;
        let starts=n.content.iter().map(|c|{let at=pos;pos+=c.inline_str().len();at}).collect();
        Self{elements:&n.content,starts,code:n.kind=="codeBlock"}
    }

    fn index(&self,at:usize)->usize {self.starts.partition_point(|v|*v<=at).saturating_sub(1)}

    pub fn copy(&self,range:Range<usize>,out:&mut Vec<Arc<Node>>) {
        if range.is_empty() {return;}
        for i in self.index(range.start)..self.elements.len() {
            let at=self.starts[i];
            if at>=range.end {break;}
            let node=&self.elements[i];
            let clip=range.start.saturating_sub(at)..(range.end-at).min(node.inline_str().len());
            if clip.is_empty() {continue;}
            if clip.len()==node.inline_str().len() {flow::append(out,node.clone());}
            else if node.kind=="text" && let Some(s)=node.text.get(clip) {
                flow::append(out,Node::run(s,node.marks.clone()));
            }
        }
    }

    pub fn make(&self,source:&str,start:usize,m:&Match,q:&Query,budget:&mut usize)->Result<Vec<Arc<Node>>> {
        let data=q.replacement.as_deref().unwrap_or("");
        let at=start+m.range.start;
        let marks=self.elements.get(self.index(if m.range.is_empty() {at.saturating_sub(1)} else {at}))
            .map(|n|n.marks.clone()).unwrap_or_default();
        let mut out=vec![];
        let mut literal=String::new();
        let flush=|text:&mut String,nodes:&mut Vec<Arc<Node>>|{
            let value=std::mem::take(text).replace("\r\n","\n").replace('\r',"\n");
            if self.code || !value.contains('\n') {flow::append(nodes,Node::run(value,marks.clone()));}
            else {
                for (i,s) in value.split('\n').enumerate() {
                    if i!=0 {
                        let mut br=Node::leaf("hardBreak",Value::Null);
                        Arc::make_mut(&mut br).marks=marks.clone();
                        nodes.push(br);
                    }
                    flow::append(nodes,Node::run(s,marks.clone()));
                }
            }
        };
        if q.regex {
            crate::cleaner::search::expand_parts(data,m,source,|part|{
                match part {
                    crate::cleaner::search::Part::Original(r)=>{
                        *budget=budget.checked_sub(r.len()).context("바꾸기 결과가 너무 큽니다.")?;
                        flush(&mut literal,&mut out);
                        self.copy(start+r.start..start+r.end,&mut out);
                    }
                    crate::cleaner::search::Part::Text(s)=>{
                        *budget=budget.checked_sub(s.len()).context("바꾸기 결과가 너무 큽니다.")?;
                        literal.push_str(s);
                    }
                }
                Ok(())
            })?;
        } else {
            *budget=budget.checked_sub(data.len()).context("바꾸기 결과가 너무 큽니다.")?;
            literal.push_str(data);
        }
        flush(&mut literal,&mut out);
        Ok(out)
    }
}

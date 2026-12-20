//! Share the selection rules for rich paste and saved content templates.
use super::*;
use std::ops::Range;
use flow::inline_range;

mod native;

pub(crate) fn clipboard_html()->Option<String> {native::html()}
const LIMIT:usize=1<<20;

fn clip(n:&Arc<Node>,from:Option<&Position>,to:Option<&Position>)->Result<Option<Arc<Node>>> {
    if from.is_none() && to.is_none() {return Ok(Some(n.clone()));}
    if n.textblock() {
        let start=from.map_or(0,|v|v.offset);
        let end=to.map_or(usize::MAX,|v|v.offset);
        let mut copy=n.clone();
        Arc::make_mut(&mut copy).content=inline_range(n,start..end);
        return Ok(Some(copy));
    }
    if n.content.is_empty() {
        return Ok((from.is_none_or(|v|v.offset==0) && to.is_none_or(|v|v.offset>0)).then(||n.clone()));
    }
    let index=|p:&Position|p.path.first().copied().unwrap_or_default();
    let rest=|p:&Position|Position{path:p.path.iter().skip(1).copied().collect(),offset:p.offset};
    let i=from.map_or(0,index);
    let j=to.map_or(n.content.len()-1,index);
    ensure!(i<=j && j<n.content.len(),"복사할 영역을 확인하세요.");
    let mut blocks=vec![];
    for (k,item) in n.content.iter().enumerate().take(j+1).skip(i) {
        let a=from.filter(|_|i==k).map(rest);
        let b=to.filter(|_|j==k).map(rest);
        if let Some(child)=clip(item,a.as_ref(),b.as_ref())? {blocks.push(child);}
    }
    if n.kind=="columns" && blocks.len()==1 {
        return Ok(Some(Node::group("blockquote",Value::Null,blocks[0].content.clone())));
    }
    Ok(structure::rebuild(n,blocks,i))
}

impl Flow {
    pub fn fragment(&self,root:&Arc<Node>,range:Range<usize>)->Result<Arc<Node>> {
        ensure!(!range.is_empty() && range.end<=self.text.len_bytes(),"본문을 선택하세요.");
        let a=self.position(range.start);
        let b=self.position(range.end);
        clip(root,Some(&a),Some(&b))?.context("선택한 본문을 확인하세요.")
    }

    pub fn replace_fragment(&self,root:&mut Arc<Node>,r:Range<usize>,doc:&Node,join:bool)->Result<Range<usize>> {
        ensure!(r.start<=r.end && r.end<=self.text.len_bytes() && !doc.content.is_empty(),"본문 위치를 확인하세요.");
        let a=self.row(r.start);
        let b=self.row(r.end);
        if join && doc.content.len()==1 && doc.content[0].kind=="paragraph" &&
            matches!(a.node.kind.as_str(),"heading"|"paragraph") && a.path==b.path {
            let row=Node::edit(root,&a.path)?;
            let origin=doc.content[0].attr("id");
            if !origin.is_empty() && row.attr("id").is_empty() {row.attrs["id"]=json!(origin);}
            let before=inline_range(row,0..r.start-a.start);
            let after=inline_range(row,r.end-a.start..usize::MAX);
            let mut next=before;
            let mut last=r.start;
            for child in &doc.content[0].content {
                let mut n=child.clone();
                if !origin.is_empty() && row.attr("id")!=origin && n.marks.iter().any(|m|m.kind=="link") {
                    for m in &mut Arc::make_mut(&mut n).marks {
                        if m.kind=="link" && let Some(href)=m.attrs["href"].as_str().filter(|s|s.starts_with("epub:"))
                            && let Some((path,id))=href.split_once('#') && id==origin {
                            m.attrs["href"]=json!(format!("{path}#{}",row.attr("id")));
                        }
                    }
                }
                last+=n.inline_str().len();
                flow::append(&mut next,n);
            }
            for n in after {flow::append(&mut next,n);}
            row.content=next;
            return Ok(last..last);
        }
        if r.start==0 && r.end==self.text.len_bytes() {
            *root=Node::doc(doc.content.clone());
            let at=Flow::new(root).text.len_bytes();
            return Ok(at..at);
        }
        if !r.is_empty() {
            self.apply_text(root,r.clone(),"",None)?;
            return Flow::new(root).replace_fragment(root,r.start..r.start,doc,false);
        }
        let inserted=self.insert_blocks(root,r.start,doc.content.clone())?;
        let start=inserted.start;
        let end=start+Flow::new(&Arc::new(doc.clone())).text.len_bytes();
        Ok(end..end)
    }
}

#[derive(Serialize,Deserialize,Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fragment {
    version:u32,
    source:String,
    root:Arc<Node>,
}

impl Fragment {
    pub fn copy(source:&str,flow:&Flow,root:&Arc<Node>,r:Range<usize>)->Option<String> {
        if r.len()>LIMIT {return None;}
        let fragment=Self{version:1,source:source.to_owned(),root:flow.fragment(root,r).ok()?};
        let mut data=vec![];
        struct Buffer<'a>(&'a mut Vec<u8>);
        impl std::io::Write for Buffer<'_> {
            fn flush(&mut self)->std::io::Result<()> {Ok(())}
            fn write(&mut self,data:&[u8])->std::io::Result<usize> {
                if self.0.len()+data.len()>LIMIT {return Err(std::io::Error::other("복사 크기 제한"));}
                self.0.extend_from_slice(data);
                Ok(data.len())
            }
        }
        serde_json::to_writer(Buffer(&mut data),&fragment).ok()?;
        String::from_utf8(data).ok()
    }

    pub fn read(raw:Option<&String>,plain:&str)->Option<Self> {
        if let Some(data)=raw.filter(|s|s.len()<=LIMIT)
            && let Ok(copy)=serde_json::from_str::<Self>(data) && copy.version==1 && validation::valid_id(&copy.source) {
            let mut ch=Chapter::new("");
            ch.content=copy.root.clone();
            if ch.validate().is_ok() && Flow::new(&ch.content).text==plain {return Some(copy);}
        }
        if let Some(url)=media::video(plain) {
            let video=Node::leaf("media",json!({"url":url,"title":"","id":uid("n")}));
            return Some(Self{version:1,source:String::new(),root:Node::doc(vec![video])});
        }
        let rich=incoming::pasted_html(&native::html()?).ok()?;
        Some(Self{version:1,source:String::new(),root:rich})
    }

    pub fn prepare(&self,book:&Book,target:&str)->Result<Arc<Node>> {
        let has=|id:&str|id.is_empty() || book.resources.contains_key(id);
        let mut valid=true;
        self.root.visit(&mut |n|{
            valid&=has(n.attr("assetId")) && n.marks.iter().all(|m|{
                has(m.attrs["assetId"].as_str().unwrap_or_default()) &&
                m.attrs["fontFamily"].as_str().and_then(|v|v.strip_prefix("font-")).is_none_or(has)
            });
        });
        ensure!(valid,"다른 원고의 자료입니다. 자료가 포함된 본문은 템플릿으로 옮기세요.");
        let mut root=self.root.clone();
        structure::paste_ids(&mut root,&self.source,target)?;
        Ok(root)
    }
}

#[cfg(test)]
mod tests;

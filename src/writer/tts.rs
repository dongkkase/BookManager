//! The dictionary is matched against the visible text across inline styles.
//! Explicit annotations delimit runs. Dictionary-derived marks are temporary
//! and are only used for synthesis and generated XHTML.
use super::*;
use aho_corasick::{AhoCorasick,MatchKind};
use std::ops::Range;

mod render;
pub(crate) use render::{Preview,preview};
#[cfg(test)]
mod tests;

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub(crate) struct Word {
    pub id:String,
    pub source:String,
    pub replacement:String,
}

pub(crate) fn words(p:&Project)->Result<Vec<Word>> {
    if p.tts.is_null() {return Ok(vec![]);}
    Ok(serde_json::from_value(p.tts["dictionary"].clone())?)
}

pub(crate) fn draft_error(words: &[Word], replacement: Option<&str>) -> Option<&'static str> {
    if words.len() > 500 { return Some("발음 사전은 최대 500개까지 등록할 수 있습니다."); }
    let mut ids = HashSet::new();
    let mut sources = HashSet::new();
    for word in words {
        if word.source.trim().is_empty() || word.replacement.trim().is_empty() {
            return Some("발음 사전의 원문과 읽을 발음을 모두 입력하거나 빈 항목을 삭제하세요.");
        }
        if word.source.encode_utf16().count() > 200 || word.replacement.encode_utf16().count() > 2000 {
            return Some("사전의 원문은 200자, 읽을 발음은 2,000자까지 입력할 수 있습니다.");
        }
        if !sources.insert(&word.source) || !ids.insert(&word.id) {
            return Some("발음 사전에 같은 원문이 중복되어 있습니다. 하나만 남겨주세요.");
        }
        if !word.valid_text() { return Some("지원하지 않는 제어 문자가 있습니다. 입력한 문장을 확인하세요."); }
    }
    if let Some(text) = replacement {
        if text.trim().is_empty() { return Some("대체할 낭독 문장을 입력하세요. 생략하려면 읽지 않기를 선택하세요."); }
        if text.encode_utf16().count() > 2000 { return Some("대체할 낭독 문장은 2,000자까지 입력할 수 있습니다."); }
        if !validation::plain(text, 2000) { return Some("지원하지 않는 제어 문자가 있습니다. 입력한 문장을 확인하세요."); }
    }
    None
}

impl Word {
    pub(crate) fn valid_text(&self) -> bool {
        !self.source.trim().is_empty() && !self.replacement.trim().is_empty()
            && validation::plain(&self.source, 200) && validation::plain(&self.replacement, 2000)
    }
}

pub(crate) fn settings(words:&[Word])->Result<Value> {
    let next=json!({"dictionary":words});
    ensure!(words.len()<=500,"한 책에 등록할 수 있는 발음은 최대 500개입니다.");
    ensure!(validation::dictionary(&next),"중복된 원문과 빈 항목을 확인하세요. 원문은 200자, 발음은 2,000자까지 등록할 수 있습니다.");
    Ok(next)
}

pub(crate) struct Dictionary {
    entries:Vec<Word>,
    engine:Option<AhoCorasick>,
}

#[derive(Default)]
pub(crate) struct Tags {
    used:HashSet<String>,
    index:usize,
    expanded:usize,
}

impl Tags {
    pub fn reserve(&mut self,doc:&Node) {
        doc.visit(&mut |n|for m in &n.marks {
            if m.kind=="tts" && let Some(id)=m.attrs["id"].as_str() {self.used.insert(id.to_string());}
        });
    }

    fn next(&mut self,replacement:&str)->Result<Mark> {
        self.expanded+=replacement.len();
        ensure!(self.expanded<=32<<20 && self.index<500_000,"이 장의 발음 변환 결과가 너무 큽니다. 사전의 짧은 원문을 확인하세요.");
        loop {
            let id=format!("tts_dictionary_{}",self.index);
            self.index+=1;
            if self.used.insert(id.clone()) {
                return Ok(Mark::new("tts",json!({"mode":"replace","id":id,"text":replacement})));
            }
        }
    }
}

fn allowed(n:&Node)->bool {
    matches!(n.kind.as_str(),"text"|"hardBreak") && !n.marks.iter().any(|m|m.kind=="tts")
}

impl Dictionary {
    pub fn new(entries:Vec<Word>)->Result<Self> {
        settings(&entries)?;
        let engine=if entries.is_empty() {None} else {
            Some(AhoCorasick::builder().match_kind(MatchKind::LeftmostLongest).build(entries.iter().map(|w|&w.source))?)
        };
        Ok(Self{entries,engine})
    }

    pub fn field(&self,text:&str,tags:&mut Tags)->Result<Arc<Node>> {
        let mut kids=vec![];
        for (i,line) in text.split('\n').enumerate() {
            if i>0 {kids.push(Node::leaf("hardBreak",Value::Null));}
            if !line.is_empty() {kids.push(Node::run(line,vec![]));}
        }
        self.annotate(&Node::group("paragraph",Value::Null,kids),tags)
    }

    fn annotate_run(&self,nodes:&[Arc<Node>],tags:&mut Tags,out:&mut Vec<Arc<Node>>)->Result<bool> {
        let engine=self.engine.as_ref().context("발음 사전을 먼저 확인하세요.")?;
        let source=nodes.iter().map(|n|n.inline_str()).collect::<String>();
        let mut found=engine.find_iter(&source).peekable();
        if found.peek().is_none() {out.extend_from_slice(nodes);return Ok(false);}
        let mut offset=0;
        let mut mark=None;
        for n in nodes {
            let text=n.inline_str();
            let end=offset+text.len();
            let mut pos=offset;
            while pos<end {
                while found.peek().is_some_and(|m|m.end()<=pos) {found.next();mark=None;}
                let current=found.peek();
                let active=current.is_some_and(|m|m.start()<=pos);
                let stop=current.map_or(end,|m|if active {m.end()} else {m.start()}).min(end);
                let mut fragment=n.clone();
                if pos!=offset || stop!=end {Arc::make_mut(&mut fragment).text=text[pos-offset..stop-offset].into();}
                if let Some(m)=current.filter(|_|active) {
                    if mark.is_none() {mark=Some(tags.next(&self.entries[m.pattern().as_usize()].replacement)?);}
                    Arc::make_mut(&mut fragment).marks.push(mark.clone().context("발음 정보를 확인하세요.")?);
                }
                out.push(fragment);
                pos=stop;
            }
            offset=end;
        }
        Ok(true)
    }

    pub fn annotate(&self,node:&Arc<Node>,tags:&mut Tags)->Result<Arc<Node>> {
        if self.engine.is_none() || node.content.is_empty() {return Ok(node.clone());}
        let mut changed=false;
        let mut parts=vec![];
        let mut at=0;
        while at<node.content.len() {
            let n=&node.content[at];
            if allowed(n) {
                let end=at+node.content[at..].iter().take_while(|n|allowed(n)).count();
                changed|=self.annotate_run(&node.content[at..end],tags,&mut parts)?;
                at=end;
            } else {
                let child=self.annotate(n,tags)?;
                changed|= !Arc::ptr_eq(&child,n);
                parts.push(child);
                at+=1;
            }
        }
        if !changed {return Ok(node.clone());}
        Ok(Arc::new(Node{content:parts,..(**node).clone()}))
    }
}

#[derive(Clone,Debug)]
pub(crate) struct Span {
    pub range:Range<usize>,
    pub current:Option<Value>,
    pub expanded:bool,
    pub mixed:bool,
    pub allowed:bool,
}

impl Flow {
    pub fn narration(&self,r:Range<usize>)->Span {
        let mut range=r.clone();
        if r.is_empty() {
            if let Some((_,inside))=self.marked(r.start,"tts") {range=inside;}
        } else {
            if let Some((_,a))=self.marked(r.start,"tts") && a.end>r.start {range.start=a.start;}
            if let Some((_,b))=self.marked(r.end.saturating_sub(1),"tts") && b.end>=r.end {range.end=b.end;}
        }
        let row=self.row(range.start);
        let mut allowed= !range.is_empty() && matches!(row.node.kind.as_str(),"paragraph"|"heading") && row.end>=range.end;
        let mut first=None;
        let mut mixed=false;
        let mut offset=row.start;
        for n in &row.node.content {
            let end=offset+n.inline_str().len();
            if offset<range.end && end>range.start {
                allowed&=matches!(n.kind.as_str(),"text"|"hardBreak") && !n.marks.iter().any(|m|m.kind=="code");
                let mark=n.marks.iter().find(|m|m.kind=="tts").map(|m|&m.attrs);
                if let Some(prev)=first {mixed|=prev!=mark;} else {first=Some(mark);}
            }
            offset=end;
        }
        Span{expanded:r!=range,range,allowed,mixed,current:if mixed || !allowed {None} else {first.flatten().cloned()}}
    }
}

impl Span {
    pub fn change(&self,flow:&Flow,root:&mut Arc<Node>,mode:&str,text:&str)->Result<()> {
        ensure!(self.allowed,"한 문단 또는 제목에서 코드와 각주를 제외하고 낭독할 글을 선택하세요.");
        ensure!(matches!(mode,"auto"|"replace"|"skip"|"read"),"낭독 방법을 확인하세요.");
        let id=self.current.as_ref().and_then(|m|m["id"].as_str()).map(str::to_owned).unwrap_or_else(||uid("tts"));
        let text=if mode=="replace" {text} else {""};
        let item=Mark::new("tts",json!({"id":id,"mode":mode,"text":text}));
        ensure!(mode=="auto" || validation::mark_valid(&item),"바꿔 읽을 내용을 1~2,000자로 입력하세요.");
        flow.change_marks(root,self.range.clone(),|marks|{
            marks.retain(|m|m.kind!="tts");
            if mode!="auto" {marks.push(item.clone());}
        })
    }
}

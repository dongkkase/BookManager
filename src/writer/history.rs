//! Body, structure and CSS have independent histories. Restoring the order
//! carries through edits to chapters untouched by that structural transaction.
use super::*;
use std::ops::Range;

#[derive(Clone,Debug,Hash,PartialEq,Eq)]
pub(crate) enum Scope {
    Text(String),
    Structure,
    Book,
    Css(Option<String>),
}

#[derive(Clone)]
enum Data {
    Body(Arc<Node>),
    Chapters(Vec<Arc<Chapter>>),
    Css(String),
}

#[derive(Clone)]
pub(crate) struct Point {
    chapter:String,
    selection:Range<usize>,
    data:Data,
    dictionary:Option<Value>,
}

impl Point {
    pub fn capture(s:&Scope,p:&Project,i:usize,selection:Range<usize>)->Self {
        let current=&p.chapters[i];
        let data=match s {
            Scope::Text(_)=>Data::Body(current.content.clone()),
            Scope::Css(Some(_))=>Data::Css(current.css.clone()),
            Scope::Css(None)=>Data::Css(p.common_css.clone()),
            Scope::Structure|Scope::Book=>Data::Chapters(p.chapters.clone()),
        };
        Self{chapter:current.id.clone(),selection,data,dictionary:None}
    }

    pub fn narration(p:&Project,i:usize,selection:Range<usize>)->Self {
        let mut out=Self::capture(&Scope::Book,p,i,selection);
        out.dictionary=Some(p.tts.clone());
        out
    }

    fn apply(&self,previous:&Point,p:&mut Project)->Result<(usize,Range<usize>)> {
        if let Some(expected)=&previous.dictionary {
            ensure!(&p.tts==expected,"발음 사전이 바뀌었습니다. 사전 변경을 먼저 취소하세요.");
        }
        let current=p.chapter(&self.chapter);
        match (&self.data,&previous.data) {
            (Data::Body(next),Data::Body(expected))=>{
                let i=current.context("먼저 삭제한 장을 복원하세요.")?;
                ensure!(p.chapters[i].content==*expected,"책 전체 편집을 먼저 취소하세요.");
                Arc::make_mut(&mut p.chapters[i]).content=next.clone();
            }
            (Data::Chapters(next),Data::Chapters(expected))=>{
                ensure!(expected.iter().map(|c|&c.id).eq(p.chapters.iter().map(|c|&c.id)),"장 순서가 달라졌습니다.");
                let mut planned=next.clone();
                let lookup=next.iter().enumerate().map(|(i,c)|(c.id.as_str(),i)).collect::<HashMap<_,_>>();
                for (after,edited) in expected.iter().zip(&p.chapters) {
                    if Arc::ptr_eq(after,edited) {continue;}
                    let Some(&i)=lookup.get(edited.id.as_str()) else {
                        ensure!(after==edited,"새 장에서 변경한 내용을 먼저 취소하세요.");
                        continue;
                    };
                    if Arc::ptr_eq(&planned[i],after) {planned[i]=edited.clone();continue;}
                    let before=Arc::make_mut(&mut planned[i]);
                    if edited.content!=after.content {
                        ensure!(before.content==after.content,"이 장의 최근 편집을 먼저 취소하세요.");
                        before.content=edited.content.clone();
                    }
                    if edited.css!=after.css {
                        ensure!(before.css==after.css,"이 장의 CSS 수정을 먼저 취소하세요.");
                        before.css=edited.css.clone();
                    }
                    if edited.title!=after.title {before.title=edited.title.clone();}
                    if edited.toc_title!=after.toc_title {before.toc_title=edited.toc_title.clone();}
                    if edited.in_toc!=after.in_toc {before.in_toc=edited.in_toc;}
                }
                p.chapters=planned;
            }
            _=>bail!("같은 편집 영역을 선택하세요."),
        }
        if let Some(next)=&self.dictionary {p.tts=next.clone();}
        Ok((p.chapter(&self.chapter).unwrap_or(0),self.selection.clone()))
    }
}

struct Action {before:Point,after:Point,serial:u64,content_structure:bool}
#[derive(Default)]
struct Stack {past:Vec<Action>,future:Vec<Action>}

#[derive(Default)]
pub(crate) struct History {
    stacks:HashMap<Scope,Stack>,
    selected:Option<Scope>,
    serial:u64,
}

impl History {
    pub fn available(&self, scope: &Scope, redo: bool) -> bool {
        self.stacks.get(scope).is_some_and(|s| if redo { !s.future.is_empty() } else { !s.past.is_empty() })
    }

    pub fn selected(&self,chapter:&str,redo:bool)->Scope {
        match &self.selected {
            Some(Scope::Css(None)) => return Scope::Css(None),
            Some(Scope::Css(Some(id))) if id == chapter => return Scope::Css(Some(id.clone())),
            _ => {}
        }
        let action = |scope: &Scope| self.stacks.get(scope).and_then(|stack|
            if redo { stack.future.last() } else { stack.past.last() });
        let structure = action(&Scope::Structure);
        if self.selected == Some(Scope::Structure) && structure.is_some_and(|a| !a.content_structure) {
            return Scope::Structure;
        }
        let text = Scope::Text(chapter.into());
        let candidate = match (action(&text), action(&Scope::Book)) {
            (None, Some(_)) => Scope::Book,
            (Some(a), Some(b)) if (a.serial > b.serial) == redo => Scope::Book,
            _ => text,
        };
        // Import, split and merge replace the editing state of the affected chapters.
        // Cross that boundary before applying an older body edit to the replaced text.
        if let Some(item) = structure.filter(|a| a.content_structure) {
            let local = item.before.chapter == chapter || item.after.chapter == chapter;
            if action(&candidate).is_none_or(|next|
                (local || candidate == Scope::Book) && (next.serial > item.serial) == redo) {
                return Scope::Structure;
            }
        }
        candidate
    }

    pub fn chapter(&mut self,id:&str) {
        self.focus(Scope::Text(id.to_owned()));
    }

    pub fn focus(&mut self,s:Scope) {self.selected=Some(s);}

    pub fn push(&mut self,scope:Scope,before:Point,after:Point,join:bool) {
        self.record(scope, before, after, join, false);
    }

    pub fn push_structure(&mut self, before: Point, after: Point, changes_content: bool) {
        self.record(Scope::Structure, before, after, false, changes_content);
    }

    fn record(&mut self, scope: Scope, before: Point, after: Point, join: bool, content_structure: bool) {
        self.serial+=1;
        self.focus(scope.clone());
        let limit=if matches!(scope,Scope::Structure|Scope::Book) {40} else {140};
        let stack=self.stacks.entry(scope).or_default();
        if join && stack.future.is_empty() && let Some(last)=stack.past.last_mut() {
            last.after=after;
        } else {
            stack.past.push(Action{before,after,serial:self.serial,content_structure});
            if stack.past.len()>limit {stack.past.remove(0);}
        }
        stack.future.clear();
    }

    pub fn step(&mut self,p:&mut Project,scope:&Scope,redo:bool)->Result<Option<(usize,Range<usize>)>> {
        let Some(stack)=self.stacks.get_mut(scope) else {return Ok(None);};
        let (take,give)=if redo {(&mut stack.future,&mut stack.past)} else {(&mut stack.past,&mut stack.future)};
        let Some(action)=take.last() else {return Ok(None);};
        let (target,expected)=if redo {(&action.after,&action.before)} else {(&action.before,&action.after)};
        let out=if let (Scope::Css(id),Data::Css(next),Data::Css(prev))=(scope,&target.data,&expected.data) {
            let i=p.chapter(&target.chapter).unwrap_or(0);
            let text=if let Some(id)=id {
                let n=p.chapter(id).context("먼저 삭제한 장을 복원하세요.")?;
                &mut Arc::make_mut(&mut p.chapters[n]).css
            } else {&mut p.common_css};
            ensure!(text==prev,"CSS가 변경됐습니다. 책 구성을 먼저 확인하세요.");
            *text=next.clone();
            (i,target.selection.clone())
        } else {target.apply(expected,p)?};
        give.push(take.pop().unwrap());
        self.selected=Some(scope.clone());
        Ok(Some(out))
    }
}

impl History {
    pub fn needs_asset(&self,id:&str)->bool {
        let mut seen=HashSet::new();
        let mut uses=|n:&Arc<Node>|{
            if !seen.insert(Arc::as_ptr(n)) {return false;}
            let mut yes=false;
            n.visit(&mut |item|yes|=item.attr("assetId")==id || item.marks.iter().any(|m|
                m.attrs["assetId"]==id || m.attrs["fontFamily"].as_str().is_some_and(|s|s.contains(id))));
            yes
        };
        self.stacks.values().flat_map(|s|s.past.iter().chain(&s.future)).flat_map(|a|[&a.before,&a.after])
            .any(|p|match &p.data {
                Data::Body(n)=>uses(n),
                Data::Chapters(cs)=>cs.iter().any(|ch|ch.css.contains(id) || uses(&ch.content)),
                Data::Css(text)=>text.contains(id),
            })
    }
}

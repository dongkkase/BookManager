//! Map a chapter's editable text to its tree without round-tripping HTML.
//! Each embedded object occupies a single replacement character. Structural
//! boundaries such as cells are kept distinct from user-entered hard breaks.
use super::*;
use ropey::{Rope,RopeBuilder};
use std::ops::Range;

pub(crate) const OBJECT:&str="\u{fffc}";

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Insertion {
    Caret(usize),
    Before(usize),
    After(usize),
}

impl From<usize> for Insertion {
    fn from(at:usize)->Self {Self::Caret(at)}
}

#[derive(Clone,Debug)]
pub(crate) struct Position {
    pub path:Vec<usize>,
    pub offset:usize,
}

#[derive(Clone)]
pub(crate) struct Row {
    pub path:Vec<usize>,
    pub start:usize,
    pub end:usize,
    pub node:Arc<Node>,
}

#[derive(Clone)]
pub(crate) struct Flow {
    pub rows:Vec<Row>,
    pub text:Rope,
}

impl Node {
    pub fn at(&self,path:&[usize])->Option<&Arc<Node>> {
        let (first,rest)=path.split_first()?;
        let child=self.content.get(*first)?;
        if rest.is_empty() {Some(child)} else {child.at(rest)}
    }
    pub fn edit<'a>(root:&'a mut Arc<Node>,path:&[usize])->Result<&'a mut Node> {
        let mut node=Arc::make_mut(root);
        for &i in path {node=Arc::make_mut(node.content.get_mut(i).context("편집할 항목의 위치가 달라졌습니다.")?);}
        Ok(node)
    }
    pub fn flatten(&self)->String {
        let mut result=String::new();
        self.visit(&mut |node|match node.kind.as_str() {
            "text"=>result.push_str(&node.text),
            "hardBreak"=>result.push('\n'),
            _=>{}
        });
        result
    }
    pub fn inline_str(&self)->&str {
        match self.kind.as_str() {"text"=>&self.text,"hardBreak"=>"\n",_=>OBJECT}
    }
    pub fn has_content(&self)->bool {
        self.kind=="text" && !self.text.trim().is_empty() ||
            matches!(self.kind.as_str(),"image"|"audio"|"media"|"footnote"|"table"|"horizontalRule") ||
            self.content.iter().any(|child|child.has_content())
    }
}

fn walk(node:&Arc<Node>,path:&mut Vec<usize>,rows:&mut Vec<Row>,text:&mut RopeBuilder) {
    if node.textblock() || node.content.is_empty() {
        let start=if let Some(prev)=rows.last() {text.append("\n");prev.end+1} else {0};
        let mut end=start;
        if node.textblock() {
            for child in &node.content {
                let value=child.inline_str();
                end+=value.len();
                text.append(value);
            }
        } else {text.append(OBJECT);end+=OBJECT.len();}
        rows.push(Row{path:path.clone(),start,end,node:node.clone()});
    } else {
        for (i,child) in node.content.iter().enumerate() {
            path.push(i);
            walk(child,path,rows,text);
            path.pop();
        }
    }
}

pub(super) fn append(content:&mut Vec<Arc<Node>>,node:Arc<Node>) {
    if node.kind=="text" {
        if node.text.is_empty() {return;}
        if let Some(last)=content.last_mut() && last.kind=="text" && last.marks==node.marks && last.attrs==node.attrs
            && last.text.len()+node.text.len()<=2<<20 {
            Arc::make_mut(last).text.push_str(&node.text);
            return;
        }
    }
    content.push(node);
}

pub(super) fn inline_range(n:&Node,range:Range<usize>)->Vec<Arc<Node>> {
    let mut out=vec![];
    let mut i=0;
    for run in &n.content {
        let end=i+run.inline_str().len();
        if i>=range.end {break;}
        if end>range.start {
            let a=range.start.saturating_sub(i);
            let b=range.end.min(end)-i;
            if a==0 && b==end-i {out.push(run.clone());}
            else if run.kind=="text" && let Some(s)=run.text.get(a..b).filter(|s|!s.is_empty()) {
                let mut part=run.as_ref().clone();
                part.text=s.into();
                out.push(Arc::new(part));
            }
        }
        i=end;
    }
    out
}

impl Row {
    pub fn marks(&self,at:usize)->Vec<Mark> {
        let mut base=self.start;
        for run in &self.node.content {
            let end=base+run.inline_str().len();
            if end>=at && run.kind=="text" {return run.marks.clone();}
            base=end;
        }
        vec![]
    }
    fn parent(&self)->&[usize] {&self.path[..self.path.len().saturating_sub(1)]}
    fn index(&self)->Result<usize> {self.path.last().copied().context("본문 위치를 찾을 수 없습니다.")}
}

impl Flow {
    pub fn new(root:&Arc<Node>)->Self {
        let mut rows=vec![];
        let mut text=RopeBuilder::new();
        walk(root,&mut vec![],&mut rows,&mut text);
        Self{rows,text:text.finish()}
    }
    pub fn index(&self,at:usize)->usize {self.rows.partition_point(|v|v.end<at).min(self.rows.len()-1)}
    pub fn row(&self,at:usize)->&Row {&self.rows[self.index(at)]}
    pub fn position(&self,at:usize)->Position {
        let row=self.row(at);
        Position{path:row.path.clone(),offset:at.min(row.end).saturating_sub(row.start)}
    }

    pub fn apply_text(&self,root:&mut Arc<Node>,range:Range<usize>,replacement:&str,style:Option<&[Mark]>)->Result<()> {
        let a=self.row(range.start);
        let b=self.row(range.end);
        let start=a.index()?;
        let end=b.index()?;
        ensure!(range.start<=range.end && range.end<=self.text.len_bytes(),"선택 범위를 확인하세요.");
        ensure!(a.parent()==b.parent(),"표나 여러 블록에 걸친 편집은 요소 단위로 변경하세요.");
        let parent=Node::edit(root,a.parent())?;
        if !a.node.textblock() || !b.node.textblock() {
            ensure!(range.start==a.start && range.end==b.end,"이미지와 미디어는 요소 단위로 선택하세요.");
            let values:Vec<_>=replacement.split('\n').map(Node::paragraph).collect();
            parent.content.splice(start..=end,values);
            return Ok(());
        }
        let mut before=inline_range(&a.node,0..range.start-a.start);
        let after=inline_range(&b.node,range.end-b.start..usize::MAX);
        let marks=style.map_or_else(||a.marks(range.start),<[Mark]>::to_vec);
        let mut additions=vec![];
        let code=a.node.kind=="codeBlock";
        let lines=if code {vec![replacement]} else {replacement.split('\n').collect()};
        let n=lines.len();
        for (i,line) in lines.into_iter().enumerate() {
            let mut block=if i==0 {a.node.clone()} else if i+1==n && start!=end {b.node.clone()} else {
                let mut block=Node::paragraph("");
                if a.node.kind=="paragraph" {
                    Arc::make_mut(&mut block).attrs=a.node.attrs.clone();
                    if !block.attr("id").is_empty() {Arc::make_mut(&mut block).attrs["id"]=json!(uid("n"));}
                }
                block
            };
            let mut parts=std::mem::take(&mut before);
            if !line.is_empty() {append(&mut parts,Node::run(line,marks.clone()));}
            if i+1==n {for run in &after {append(&mut parts,run.clone());}}
            Arc::make_mut(&mut block).content=parts;
            additions.push(block);
        }
        if parent.kind=="listItem" && a.node.kind=="paragraph" && start==end && n>1 {
            if a.node.content.is_empty() && replacement=="\n" {
                let mut pos=range;
                return self.block(root,&mut pos,blocks::Block::Tab(true));
            }
            return blocks::lists::split_item(root,a.parent(),start,additions);
        }
        parent.content.splice(start..=end,additions);
        Ok(())
    }

    pub fn change_marks(&self,root:&mut Arc<Node>,range:Range<usize>,change:impl Fn(&mut Vec<Mark>))->Result<()> {
        ensure!(!range.is_empty(),"먼저 본문을 선택하세요.");
        for row in &self.rows[self.index(range.start)..=self.index(range.end)] {
            if !row.node.textblock() || row.node.kind=="codeBlock" {continue;}
            let a=range.start.saturating_sub(row.start);
            let b=range.end.min(row.end)-row.start;
            if a>=b {continue;}
            let mut next=inline_range(&row.node,0..a);
            for mut part in inline_range(&row.node,a..b) {
                if matches!(part.kind.as_str(),"text"|"hardBreak") {change(&mut Arc::make_mut(&mut part).marks);}
                append(&mut next,part);
            }
            for part in inline_range(&row.node,b..usize::MAX) {append(&mut next,part);}
            Node::edit(root,&row.path)?.content=next;
        }
        Ok(())
    }
}

/// A caret splits its paragraph or appends to an object. An explicit drop
/// boundary keeps the target block intact on the requested side.
impl Flow {
    pub fn insert_blocks(&self,root:&mut Arc<Node>,at:usize,blocks:Vec<Arc<Node>>)->Result<Range<usize>> {
        self.insert_at(root,Insertion::Caret(at),blocks)
    }

    fn insertion_row(&self, at: usize) -> Result<&Row> {
        ensure!(at<=self.text.len_bytes() && self.text.try_byte_to_char(at).is_ok_and(|i|self.text.char_to_byte(i)==at),
            "요소의 위치를 확인하세요.");
        Ok(self.row(at))
    }

    // A TXT import inserts complete paragraphs, including the file's final
    // empty line. It never needs the extra caret paragraph used after media.
    pub(super) fn insert_paragraphs(&self, root: &mut Arc<Node>, at: usize, mut blocks: Vec<Arc<Node>>) -> Result<()> {
        let row = self.insertion_row(at)?;
        let parent = Node::edit(root, row.parent())?;
        let index = row.index()?;
        if !row.node.textblock() {
            let place = index + usize::from(at > row.start);
            parent.content.splice(place..place, blocks);
            return Ok(());
        }

        let offset = at - row.start;
        let split = |range, fresh_id| {
            let mut part = row.node.clone();
            let node = Arc::make_mut(&mut part);
            node.content = inline_range(&row.node, range);
            if fresh_id && !node.attr("id").is_empty() { node.attrs["id"] = json!(uid("n")); }
            part
        };
        // Headings and code blocks are defining nodes in the editor. Preserve
        // the leading block when inserting at the start of a nonempty one.
        let keep_left = offset > 0 || (row.node.kind != "paragraph" && row.start != row.end);
        if keep_left { blocks.insert(0, split(0..offset, false)); }
        if at < row.end { blocks.push(split(offset..usize::MAX, keep_left)); }
        parent.content.splice(index..=index, blocks);
        Ok(())
    }

    pub fn insert_at(&self,root:&mut Arc<Node>,target:Insertion,mut blocks:Vec<Arc<Node>>)->Result<Range<usize>> {
        let at=match target {Insertion::Caret(at)|Insertion::Before(at)|Insertion::After(at)=>at};
        let row=self.insertion_row(at)?;
        ensure!(!blocks.is_empty(),"삽입할 자료를 확인하세요.");
        let parent=Node::edit(root,row.parent())?;
        let index=row.index()?;
        let mut before=vec![];
        let mut after=vec![];
        if matches!(target,Insertion::Before(_)) && !(index==0 && parent.kind=="listItem") {
            after.push(row.node.clone());
        } else if row.node.textblock() && !matches!(target,Insertion::After(_)) {
            let offset=at.min(row.end).saturating_sub(row.start);
            // At the start of a paragraph its anchor belongs to the original
            // text after the new block. Lists require a leading paragraph.
            let keep = offset > 0 || (index == 0 && parent.kind == "listItem");
            if keep {
                let mut left=row.node.clone();
                Arc::make_mut(&mut left).content=inline_range(&row.node,0..offset);
                before.push(left);
            }
            if offset < row.end - row.start || index + 1 == parent.content.len() || !keep && !row.node.attr("id").is_empty() {
                let mut right=if !keep {row.node.clone()} else {Node::paragraph("")};
                Arc::make_mut(&mut right).content=inline_range(&row.node,offset..usize::MAX);
                after.push(right);
            }
        } else {
            before.push(row.node.clone());
            if index+1==parent.content.len() {after.push(Node::paragraph(""));}
        }
        let position=index+before.len();
        before.append(&mut blocks);
        before.append(&mut after);
        parent.content.splice(index..=index,before);
        let mut dest=row.parent().to_vec();
        dest.push(position);
        let flow=Self::new(root);
        let sel=flow.rows.iter().find(|v|v.path.starts_with(&dest)).context("요소의 위치를 확인하세요.")?;
        Ok(sel.start..sel.end)
    }
}

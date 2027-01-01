//! Text positions are byte indices, including search hits and review markers.
//! Rope snapshots share the untouched parts of the document with undo history.
use super::*;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone,Copy,Default,Debug,PartialEq,Eq)]
pub(super) struct Selection {
    pub anchor:usize,
    pub head:usize,
}
impl Selection {
    pub fn caret(at:usize)->Self {Self{anchor:at,head:at}}
    pub fn range(self)->Range<usize> {self.anchor.min(self.head)..self.anchor.max(self.head)}
    pub fn reversed(self)->bool {self.anchor>self.head}
}

#[derive(Clone,Copy,Default,Debug)]
pub(crate) struct Edit {
    pub at:usize,
    pub removed:usize,
    pub added:usize,
}

impl Edit {
    pub fn map(self,byte:usize,after:bool)->usize {
        if byte<self.at || (byte==self.at && !after) {byte}
        else if byte>=self.at+self.removed {byte-self.removed+self.added}
        else {self.at+(((byte-self.at) as u64*self.added as u64)/self.removed as u64) as usize}
    }
    fn inverse(self)->Self {Self{at:self.at,removed:self.added,added:self.removed}}
}

#[derive(Default,Clone)]
struct State {
    text:Rope,
    sel:Selection,
    id:u64,
}

struct Snapshot {state:State,edit:Edit}

struct Pair {
    start:usize,end:usize,left:char,right:char,
}
impl Pair {
    fn adjust(&mut self,e:Edit)->bool {
        let removed=e.at..e.at+e.removed;
        if removed.contains(&self.start) || removed.contains(&self.end) {return false;}
        self.start=e.map(self.start,true);
        self.end=e.map(self.end,true);
        true
    }
}

#[derive(Default)]
pub(super) struct Document {
    state:State,
    undo:std::collections::VecDeque<Snapshot>,
    redo:Vec<Snapshot>,
    pairs:Vec<Pair>,
    pub marked:Option<Range<usize>>,
    pub revision:u64,
    pub saved:u64,
    pub max_utf16: Option<usize>,
    weight:usize,
}

impl Document {
    pub fn new(text:Rope,dirty:bool)->Self {
        Self{state:State{text,..Default::default()},saved:if dirty {u64::MAX} else {0},..Default::default()}
    }
    pub fn text(&self)->&Rope {&self.state.text}
    pub fn selection(&self)->Selection {self.state.sel}
    pub fn dirty(&self)->bool {self.state.id!=self.saved}
    pub fn mark_saved(&mut self) {self.saved=self.state.id;}
    pub fn clip(&self,index:usize)->usize {
        let text=self.text();
        text.char_to_byte(text.byte_to_char(index.min(text.len_bytes())))
    }
    pub fn utf16(&self,byte:usize)->usize {
        let text=self.text();
        text.char_to_utf16_cu(text.byte_to_char(byte.min(text.len_bytes())))
    }
    pub fn bytes(&self,range:Range<usize>)->Range<usize> {
        let text=self.text();
        let convert=|n:usize| text.char_to_byte(text.utf16_cu_to_char(n.min(text.len_utf16_cu())));
        convert(range.start)..convert(range.end.max(range.start))
    }
    pub fn select(&mut self,anchor:usize,head:usize) {
        self.state.sel=Selection{anchor:self.clip(anchor),head:self.clip(head)};
    }
    pub fn discard_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.weight=0;
    }
    pub fn history(&mut self,redo:bool)->Option<Edit> {
        let snap=if redo {self.redo.pop()?} else {self.undo.pop_back()?};
        let prev=Snapshot{state:std::mem::replace(&mut self.state,snap.state),edit:snap.edit.inverse()};
        if redo {self.undo.push_back(prev);} else {self.redo.push(prev);}
        self.pairs.clear();
        self.marked=None;
        self.revision+=1;
        Some(snap.edit)
    }
    fn record(&mut self,edit:Edit) {
        if self.marked.is_none() {
            for snap in self.redo.drain(..) {self.weight-=snap.edit.added+snap.edit.removed;}
            self.undo.push_back(Snapshot{state:self.state.clone(),edit:edit.inverse()});
            self.weight+=edit.added+edit.removed;
        } else if let Some(last)=self.undo.back_mut() {
            // One transaction for an entire IME composition, including commit.
            self.weight-=last.edit.removed;
            last.edit.removed=last.edit.removed.saturating_sub(edit.removed)+edit.added;
            self.weight+=last.edit.removed;
        }
        while self.undo.len()>1 && (self.undo.len()>500 || self.weight>384<<20) {
            if let Some(snap)=self.undo.pop_front() {self.weight-=snap.edit.added+snap.edit.removed;}
        }
        self.pairs.retain_mut(|p|p.adjust(edit));
        self.marked=None;
        self.revision+=1;
        self.state.id=self.revision;
    }

    pub fn replace(&mut self,range:Range<usize>,value:&str)->Option<Edit> {
        let start=self.clip(range.start);
        let end=self.clip(range.end).max(start);
        let edit=Edit{at:start,removed:end-start,added:value.len()};
        if self.text().len_bytes()-edit.removed+edit.added>crate::cleaner::MAX_OUTPUT {return None;}
        if start==end && value.is_empty() && self.marked.is_none() {return None;}
        if let Some(max) = self.max_utf16 {
            let kept = self.text().len_utf16_cu() - (self.utf16(end) - self.utf16(start));
            if value.encode_utf16().take(max + 1).count() + kept > max { return None; }
        }
        let from=self.text().byte_to_char(start);
        let to=self.text().byte_to_char(end);
        self.record(edit);
        let text=&mut self.state.text;
        if to>from {text.remove(from..to);}
        if !value.is_empty() {text.insert(from,value);}
        self.state.sel=Selection::caret(start+value.len());
        Some(edit)
    }

    pub fn replace_all(&mut self,text:Rope)->Edit {
        let edit=Edit{at:0,removed:self.text().len_bytes(),added:text.len_bytes()};
        let sel=self.selection();
        self.record(edit);
        self.state.text=text;
        self.select(edit.map(sel.anchor,false),edit.map(sel.head,false));
        edit
    }

    pub fn wrap(&mut self,left:char,right:char,skip:bool)->Option<Edit> {
        if self.marked.is_some() {return None;}
        let sel=self.selection();
        let range=sel.range();
        let a=range.start;
        let b=range.end;
        let l=left.len_utf8();
        let r=right.len_utf8();
        if range.is_empty() && skip
            && let Some(i)=self.pairs.iter().position(|p|p.end==a && p.left==left && p.right==right) {
            self.pairs.remove(i);
            self.state.sel=Selection::caret(a+r);
            return None;
        }
        if self.text().len_bytes()+l+r>crate::cleaner::MAX_OUTPUT {return None;}
        if self.max_utf16.is_some_and(|max| self.text().len_utf16_cu() + left.len_utf16() + right.len_utf16() > max) {
            return None;
        }
        let edit=Edit{at:a,removed:b-a,added:b-a+l+r};
        // Wrapping only inserts the delimiters. Retain pairs inside the selection.
        let mut pairs=std::mem::take(&mut self.pairs);
        self.record(edit);
        for pair in &mut pairs {
            pair.adjust(Edit{at:b,removed:0,added:r});
            pair.adjust(Edit{at:a,removed:0,added:l});
        }
        let text=&mut self.state.text;
        text.insert_char(text.byte_to_char(b),right);
        text.insert_char(text.byte_to_char(a),left);
        self.state.sel=Selection{anchor:sel.anchor+l,head:sel.head+l};
        if range.is_empty() && matches!(left,'‘'|'“') {
            pairs.push(Pair{start:a,end:a+l,left,right});
        }
        self.pairs=pairs;
        Some(edit)
    }

    pub fn word_step(&self, at: usize, forward: bool, to_word_end: bool) -> usize {
        let text = self.text();
        let here = text.byte_to_char(self.clip(at));
        // Read a local window from the rope. Extend it only if the word
        // continues across its edge, e.g. a long URL or unbroken title.
        let mut take = 128;
        loop {
            let start = here.saturating_sub(if forward { 1 } else { take });
            let end = (here + if forward { take } else { 1 }).min(text.len_chars());
            let span = text.slice(start..end);
            let segment = std::borrow::Cow::<str>::from(span);
            let offset = crate::input::word_edge(&segment, span.char_to_byte(here - start), forward, to_word_end);
            if (forward && (offset < segment.len() || end == text.len_chars()))
                || (!forward && (offset != 0 || start == 0)) {
                return text.char_to_byte(start) + offset;
            }
            take *= 2;
        }
    }

    pub fn step(&self,at:usize,forward:bool,word:bool)->usize {
        if word { return self.word_step(at, forward, true); }
        let text=self.text();
        let here=text.byte_to_char(self.clip(at));
        let take=96;
        let start=if forward {here} else {here.saturating_sub(take)};
        let end=if forward {(here+take).min(text.len_chars())} else {here};
        let segment=text.slice(start..end).to_string();
        let byte=if forward {segment.graphemes(true).next().map_or(0,str::len)}
        else {segment.grapheme_indices(true).next_back().map_or(0,|(i,_)|i)};
        text.char_to_byte(start)+byte
    }
    pub fn span(&self,at:usize,line:bool)->Range<usize> {
        let text=self.text();
        let n=text.byte_to_line(at);
        if line {return text.line_to_byte(n)..text.line_to_byte(n+1);}
        let i=text.byte_to_char(at);
        let start=i.saturating_sub(2048).max(text.line_to_char(n));
        let end=(i+2048).min(text.line_to_char(n+1));
        let base=text.char_to_byte(start);
        let content=text.slice(start..end).to_string();
        if at == base + content.len() { return at..at; }
        let range = crate::input::word_range(&content, at - base);
        base + range.start..base + range.end
    }
}

//! Look ahead without retaining a per-line copy of a large document.
use super::*;
use super::rules::*;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Flags(Vec<u64>);

impl Flags {
    pub fn has(&self,n:usize)->bool {self.0.get(n/64).is_some_and(|v|v & (1<<(n%64))!=0)}
    fn mark(&mut self,n:usize) {
        if self.0.len()<=n/64 {self.0.resize(n/64+1,0);}
        self.0[n/64]|=1<<(n%64);
    }
}

#[derive(Default)]
pub(super) struct Boundaries {
    pub quoted:Flags,
    pub wrapped:Flags,
    pub decorated:Flags,
}

pub(super) struct Symbol {
    pub offset:usize,
    pub value:char,
    pub closer:Option<char>,
    pub closing_context:bool,
    pub paragraph:bool,
}

pub(super) fn symbols(s:&str)->impl Iterator<Item=Symbol>+'_ {
    let mut slash=false;
    let first=s.len()-s.trim_start_matches(space).len();
    s.char_indices().filter_map(move |(offset,value)|{
        let skip=slash;
        slash=value=='\\' && !slash;
        if skip || !quote(value) {return None;}
        let prev=s[..offset].chars().next_back();
        let next=s[offset+value.len_utf8()..].chars().next();
        if matches!(value,'\''|'’') && prev.is_some_and(word) && next.is_some_and(word) {return None;}
        let straight=matches!(value,'\''|'"');
        let closing_context=straight && prev.is_some_and(|c|!space(c) && (sentence(c)
            || next.is_none_or(|ch|space(ch) || sentence(ch) || ch==',')));
        Some(Symbol{offset,value,closer:closing(value),closing_context,paragraph:first==offset && next.is_some_and(word)})
    })
}

#[derive(Default)]
struct Prose {
    start:usize,
    stack:Vec<char>,
    end:bool,
}

impl Prose {
    fn push(&mut self,n:usize,line:&str,s:&str,flags:&mut Flags)->Result<()> {
        if s.is_empty() {return Ok(());}
        if self.stack.is_empty() && !s.starts_with(|c|closing(c).is_some()) {return Ok(());}
        if heading(s) || timeline(s) || opening(s) || protected(line,false,false,false,true) {
            self.stack.clear();
            return Ok(());
        }
        if self.stack.is_empty() {self.start=n;self.end=false;}
        for symbol in symbols(line) {
            if self.start!=n && self.stack.len()==1 && symbol.closer==Some(self.stack[0]) && symbol.paragraph {
                self.stack.clear();
                self.start=n;
                self.end=false;
            }
            if self.stack.last()==Some(&symbol.value) {
                self.stack.pop();
                if self.stack.is_empty() {
                    if self.end || ends(s) {for i in self.start..n {flags.mark(i);}}
                    return Ok(());
                }
            } else if let Some(close)=symbol.closer.filter(|_|!symbol.closing_context) {
                ensure!(self.stack.len()<1_000_000,"중첩된 인용 부호가 너무 많습니다.");
                self.stack.push(close);
            } else {
                self.stack.clear();
                return Ok(());
            }
        }
        self.end|=ends(s);
        Ok(())
    }
}

#[derive(Default)]
struct Windows {
    lines:VecDeque<(usize,usize)>,
    content:usize,
    alternate:usize,
    cursor:usize,
}

impl Windows {
    fn visit(&mut self,flags:&mut Flags) {
        let (index,size)=self.lines[self.cursor];
        if self.lines.get(self.cursor+1).is_some_and(|(i,_)|*i==index+2) {
            self.alternate+=1;
            let mut buf=[0usize;25];
            for (target,(_,len)) in buf.iter_mut().zip(&self.lines) {*target = *len;}
            let lengths=&mut buf[..self.lines.len()];
            let rank=(lengths.len()-1)*3/4;
            let expected=*lengths.select_nth_unstable(rank).1;
            let tolerance=2.max((expected*6+50)/100);
            let required=4.max((lengths.len()*3).div_ceil(10));
            if size+tolerance>=expected && lengths.iter().filter(|&&n|n.abs_diff(expected)<=tolerance).count()>=required {
                flags.mark(index);
            }
        }
        if self.cursor==12 {self.lines.pop_front();} else {self.cursor+=1;}
    }

    fn push(&mut self,n:usize,s:&str,flags:&mut Flags) {
        if s.is_empty() {return;}
        self.content+=1;
        self.lines.push_back((n,s.encode_utf16().count()));
        if self.lines.len()==self.cursor+13 {self.visit(flags);}
    }

    fn finish(&mut self,flags:&mut Flags) {
        while self.cursor<self.lines.len() {self.visit(flags);}
        if self.alternate<8 || self.alternate*5<self.content*3 {*flags=Flags::default();}
    }
}

pub(super) fn scan(text:&str,join:bool,stop:&impl Fn()->bool)->Result<Boundaries> {
    let mut marks=Boundaries::default();
    let decoration=text.contains("---");
    if !decoration && !join {return Ok(marks);}
    let mut windows=Windows::default();
    let mut prose=Prose::default();
    let mut candidate=None;
    let mut in_fence=false;
    for (n,s) in text.split('\n').enumerate() {
        if n%1024==0 {stopped(stop)?;}
        let trimmed=s.trim_matches(space);
        if join {windows.push(n,trimmed,&mut marks.wrapped);}
        if fence(s) {
            in_fence = !in_fence;
            candidate=None;
            prose.stack.clear();
            continue;
        }
        if in_fence {continue;}
        if join {prose.push(n,s,trimmed,&mut marks.quoted)?;}
        if decoration {
            let width=decoration_start(s);
            if width>0 {candidate=Some((n,width));}
            if let Some((first,marker))=candidate {
                let plain=decorated(s);
                if plain.trim_matches(space).is_empty() || protected(&plain,false,false,false,false)
                    || heading(&plain) || width==0 && opening(&plain) {candidate=None;continue;}
                if trimmed.len()-trimmed.trim_end_matches('-').len()>=marker {
                    if n>first && ends(&plain) {for i in first..=n {marks.decorated.mark(i);}}
                    candidate=None;
                }
            }
        }
    }
    windows.finish(&mut marks.wrapped);
    Ok(marks)
}

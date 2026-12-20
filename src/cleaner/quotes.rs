use super::*;
use super::{boundaries::symbols,rules::*};

#[derive(Clone,Copy,PartialEq,Eq,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) enum Reason {Unclosed,Mismatch,Unexpected}

impl Reason {
    pub fn title(self)->&'static str {
        match self {Self::Unclosed=>"닫는 따옴표 누락",Self::Mismatch=>"따옴표 쌍 불일치",Self::Unexpected=>"여는 따옴표 누락"}
    }
}

pub(crate) struct Issue {
    pub reason:Reason,
    pub range:Range<usize>,
    pub line:usize,
    pub expected:Option<char>,
    pub actual:Option<char>,
    pub preview:String,
}

#[derive(Default)]
pub(crate) struct Review {
    pub issues:Vec<Issue>,
    pub total:usize,
}

struct Opening {
    at:usize,
    line:usize,
    expected:Option<char>,
    first:usize,
    last:usize,
}

impl Review {
    fn record(&mut self,text:&str,reason:Reason,entry:Opening,end:usize,actual:Option<char>) {
        self.total+=1;
        if self.issues.len()>=MAX_QUOTES {return;}
        let left=text[entry.first..entry.at].char_indices().rev().nth(69).map_or(entry.first,|(n,_)|entry.first+n);
        let right=text[entry.at..entry.last].char_indices().nth(100).map_or(entry.last,|(n,_)|entry.at+n);
        self.issues.push(Issue{reason,range:entry.at..end,line:entry.line,expected:entry.expected,actual,
            preview:text[left..right].to_owned()});
    }

    fn flush(&mut self,text:&str,stack:&mut Vec<Opening>) {
        for entry in stack.drain(..) {
            let end=entry.at+text[entry.at..].chars().next().unwrap().len_utf8();
            self.record(text,Reason::Unclosed,entry,end,None);
        }
    }
}

pub(crate) fn inspect(text:&str,stop:&impl Fn()->bool)->Result<Review> {
    let mut review=Review::default();
    let mut stack=Vec::<Opening>::new();
    let mut in_fence=false;
    for (i,(first,s)) in lines(text).enumerate() {
        if i%1024==0 {stopped(stop)?;}
        if s.trim_matches(space).is_empty() || protected(s,in_fence,false,false,true) {
            review.flush(text,&mut stack);
        } else {
            for symbol in symbols(s) {
                let c=symbol.value;
                let at=first+symbol.offset;
                if stack.last().is_some_and(|v|v.expected==Some(c)) {stack.pop();continue;}
                let entry=Opening{at,line:i+1,expected:symbol.closer,first,last:first+s.len()};
                if symbol.closer.is_none() || symbol.closing_context {
                    let end=at+c.len_utf8();
                    if let Some(open)=stack.pop() {
                        review.record(text,Reason::Mismatch,open,end,Some(c));
                        if stack.last().is_some_and(|v|v.expected==Some(c)) {stack.pop();}
                    } else {
                        review.record(text,Reason::Unexpected,Opening{expected:None,..entry},end,Some(c));
                    }
                } else {
                    ensure!(stack.len()<1_000_000,"중첩된 인용 부호가 너무 많습니다.");
                    stack.push(entry);
                }
            }
        }
        if fence(s) {in_fence = !in_fence;}
    }
    review.flush(text,&mut stack);
    review.issues.sort_by_key(|v|v.range.start);
    Ok(review)
}

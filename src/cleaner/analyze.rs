use super::*;
use super::{boundaries::Boundaries,rules::*};

struct Line<'a> {
    raw:&'a str,
    at:usize,
    n:usize,
    cleaned:Cow<'a,str>,
    protected:bool,
    han:bool,
    decorated:bool,
}

impl Line<'_> {
    fn blank(&self)->bool {self.raw.trim_matches(space).is_empty()}
    fn end(&self)->usize {self.at+self.raw.len()}
}

#[derive(Default)]
struct Classify {
    in_fence:bool,
    depth:usize,
    quote:bool,
    count:usize,
}

impl Classify {
    fn line<'a>(&mut self,n:usize,at:usize,raw:&'a str,options:Options,marks:&Boundaries)->Line<'a> {
        let marked=marks.decorated.has(n);
        let plain=if marked {decorated(raw)} else {Cow::Borrowed(raw)};
        let trimmed=raw.trim_matches(space);
        let han=(self.quote || trimmed.starts_with(|c|closing(c).is_some())) && han_phrase(trimmed);
        let protect=protected(&plain,self.in_fence,self.depth>0,han,false);
        self.quote=han && !protect && !trimmed.ends_with(end_quote);
        if protect || trimmed.is_empty() || heading(&plain) || timeline(raw) {self.depth=0;}
        else {
            for c in raw.chars() {
                match c {'('|'（'=>self.depth+=1,')'|'）'=>self.depth=self.depth.saturating_sub(1),_=>{}}
            }
        }
        self.count+=usize::from(protect);
        if fence(raw) {self.in_fence = !self.in_fence;}
        Line{raw,at,n,cleaned:clean_line(raw,options,protect),protected:protect,han,decorated:marked}
    }
}

fn preview(value:&str,escape:bool)->String {
    let mut out=String::new();
    let mut units=0;
    let mut limit=0;
    for c in value.chars() {
        if escape && c=='\n' {units+=2;out.push_str("\\n");}
        else {units+=c.len_utf16();out.push(c);}
        if units<=177 {limit=out.len();}
        if units>180 {out.truncate(limit);out.push('…');break;}
    }
    out
}

impl Analysis {
    fn record(&mut self,kind:Kind,line:usize,s:&str,source:Range<usize>,result:Range<usize>) {
        self.count+=1;
        if self.changes.len()>=MAX_CHANGES {return;}
        let before=preview(&s[source.clone()],matches!(kind,Kind::BlankLine|Kind::LineBreak));
        let after=preview(&self.text[result.clone()],false);
        self.changes.push(Change{kind,line:line+1,source,result,before,after});
    }

    fn emit(&mut self,source:&str,line:&Line<'_>,options:Options,paragraph:bool)->bool {
        let start=self.text.len();
        let newline=line.end()<source.len();
        if options.remove_blank_lines && !line.protected && line.blank() {
            if newline || !line.raw.is_empty() {
                self.record(Kind::BlankLine,line.n,source,line.at..line.end()+usize::from(newline),start..start);
            }
            return false;
        }
        let content=line.cleaned.trim_start_matches(space);
        let indent=options.indent_paragraphs && paragraph && !line.protected && !content.is_empty()
            && !(options.indent_exclude_quotes && content.starts_with(quote));
        let prefix=&"        "[..usize::from(options.paragraph_indent_size.clamp(1,8))];
        if indent {self.text.push_str(prefix);self.text.push_str(content);}
        else {self.text.push_str(&line.cleaned);}
        if &self.text[start..]!=line.raw {
            let kind=if indent && &line.raw[..line.raw.len()-line.raw.trim_start_matches(space).len()]!=prefix {
                Kind::Indentation
            } else {Kind::Whitespace};
            self.record(kind,line.n,source,line.at..line.end(),start..self.text.len());
        }
        newline
    }

    fn boundary(&mut self,source:&str,current:&Line<'_>,next:&Line<'_>,marks:&Boundaries,mode:Join)->bool {
        let quoted=marks.quoted.has(current.n);
        let between=next.n-current.n-1;
        let allowed=!current.protected && !next.protected && (between==0 || between==1 && marks.wrapped.has(current.n));
        let direct=allowed && {
            let a=if current.decorated {decorated(&current.cleaned)}else{Cow::Borrowed(current.cleaned.as_ref())};
            join(&a,&next.cleaned,current.han && next.han,between>0)
        };
        if !quoted && !direct {return false;}
        let original_space=current.raw.ends_with(space) || next.raw.starts_with(space);
        let sep=separator(&current.cleaned,&next.cleaned,mode,original_space,quoted && !direct);
        let at=self.text.len();
        self.text.push_str(sep);
        self.record(Kind::LineBreak,current.n,source,current.end()..next.at,at..self.text.len());
        true
    }
}

pub(crate) fn clean(source:&str,options:Options,stop:&impl Fn()->bool)->Result<Analysis> {
    stopped(stop)?;
    let marks=boundaries::scan(source,options.join_broken_lines,stop)?;
    let mut state=Classify::default();
    let mut input=lines(source).enumerate().map(|(n,(at,s))|state.line(n,at,s,options,&marks)).peekable();
    let mut analysis=Analysis{text:String::with_capacity(source.len().min(MAX_OUTPUT)),..Default::default()};
    let mut paragraph=true;
    let mut current=input.next();
    while let Some(line)=current {
        if line.n%1024==0 {stopped(stop)?;}
        let newline=analysis.emit(source,&line,options,paragraph);
        current=input.next();
        if newline {
            let mut joined=false;
            if options.join_broken_lines {
                if marks.quoted.has(line.n) {
                    while current.as_ref().is_some_and(Line::blank) {current=input.next();}
                }
                if current.as_ref().is_some_and(Line::blank) && marks.wrapped.has(line.n)
                    && let Some(next)=input.peek().filter(|v|!v.blank()) {
                    joined=analysis.boundary(source,&line,next,&marks,options.line_join_mode);
                    if joined {current=input.next();}
                } else if let Some(next)=&current {
                    joined=analysis.boundary(source,&line,next,&marks,options.line_join_mode);
                }
            }
            if !joined {analysis.text.push('\n');}
            paragraph = !joined;
        }
        ensure!(analysis.text.len()<=MAX_OUTPUT,"정리 결과가 256 MiB를 넘습니다.");
    }
    analysis.protected=state.count;
    stopped(stop)?;
    Ok(analysis)
}

//! Resource-free author CSS. The editor can save unfinished sheets, but only
//! checked text is passed to an EPUB, a reader preview, or the preset library.
use super::*;
use cssparser::{Token as T,Parser,ParserInput,ParseError};
use std::ops::Range;

mod rules;
#[cfg(test)]
mod tests;

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct Problem {
    pub offset:usize,
    pub resource:bool,
}

impl Problem {
    pub fn position(self,source:&str)->(usize,usize) {
        let before=&source[..self.offset];
        (1+before.matches('\n').count(),1+before.rsplit('\n').next().unwrap_or_default().encode_utf16().count())
    }

    pub fn message(self,source:&str)->String {
        let (line,column)=self.position(source);
        let reason = if self.resource {
            "외부 자원, @import, 지원하지 않는 규칙은 사용할 수 없습니다."
        } else {
            "CSS 문법을 확인하세요. 오류가 있는 CSS는 적용되지 않습니다."
        };
        format!("{} · {line}:{column}", crate::interface::tr(reason))
    }
}

#[derive(Clone,Copy)]
pub(crate) enum Color {Name,Property,String,Value,Comment,Rule,Punctuation}

#[derive(Default)]
pub(crate) struct Code {
    pub styles:Vec<(Range<usize>,Color)>,
    pub pairs:Vec<(usize,usize)>,
    pub error:Option<Problem>,
}

struct Word<'i> {
    token:T<'i>,
    start:usize,
    end:usize,
    nested:Vec<Word<'i>>,
    index:usize,
}

fn invalid(offset:usize)->Problem {Problem{offset,resource:false}}

type Checked<V>=std::result::Result<V,Problem>;

impl Code {
    fn tokenize<'i>(&mut self,p:&mut Parser<'i,'_>,source:&str,depth:usize)->Checked<Vec<Word<'i>>> {
        if depth>48 {return Err(invalid(p.position().byte_index()));}
        let mut words=vec![];
        loop {
            let start=p.position().byte_index();
            let Ok(token)=p.next_including_whitespace_and_comments().cloned() else {break;};
            let end=p.position().byte_index();
            let text=&source[start..end];
            let mut pair=None;
            let mut forbid=false;
            let color=match &token {
                T::WhiteSpace(_)=>continue,
                T::Comment(_)=>{
                    if !text.ends_with("*/") || text.len()<4 {return Err(invalid(start));}
                    self.styles.push((start..end,Color::Comment));
                    continue;
                }
                T::QuotedString(_)=>{
                    if text.len()<2 || text.as_bytes().last()!=text.as_bytes().first()
                        || text.as_bytes()[..text.len()-1].iter().rev().take_while(|&&b|b==b'\\').count()%2==1 {return Err(invalid(start));}
                    Color::String
                }
                T::BadString(_)|T::BadUrl(_)|T::CloseParenthesis|T::CloseSquareBracket|T::CloseCurlyBracket=>return Err(invalid(start)),
                T::UnquotedUrl(_)=>{forbid=true;Color::String}
                T::AtKeyword(name)=>{
                    forbid= !matches!(name.to_ascii_lowercase().as_str(),"media"|"supports"|"page");
                    Color::Rule
                }
                T::Function(name)=>{
                    forbid=matches!(name.to_ascii_lowercase().as_str(),"url"|"src"|"image"|"image-set"|"-webkit-image-set"|"expression");
                    pair=Some(b')');
                    Color::Rule
                }
                T::SquareBracketBlock=>{pair=Some(b']');Color::Punctuation}
                T::ParenthesisBlock=>{pair=Some(b')');Color::Punctuation}
                T::CurlyBracketBlock=>{pair=Some(b'}');Color::Punctuation}
                T::Number{..}|T::Dimension{..}|T::Percentage{..}|T::Hash(_)|T::IDHash(_)=>Color::Value,
                T::Ident(_) => Color::Name,
                _ => Color::Punctuation,
            };
            let index=self.styles.len();
            self.styles.push((start..end,color));
            if forbid {return Err(Problem{offset:start,resource:true});}
            let mut nested=vec![];
            if let Some(want)=pair {
                let (inside,last)=p.parse_nested_block(|q|{
                    let inner=self.tokenize(q,source,depth+1).map_err(|e|q.new_custom_error(e))?;
                    Ok((inner,q.position().byte_index()))
                }).map_err(|e:ParseError<'_,Problem>|match e.kind {
                    cssparser::ParseErrorKind::Custom(e)=>e,
                    _=>invalid(start),
                })?;
                if source.as_bytes().get(last)!=Some(&want) {return Err(invalid(start));}
                self.pairs.push((end-1,last));
                self.styles.push((last..last+1,Color::Punctuation));
                nested=inside;
            }
            words.push(Word{token,start,end,nested,index});
        }
        Ok(words)
    }

    fn parse(source:&str,ids:Option<&HashMap<String,String>>,edits:&mut Vec<(Range<usize>,String)>)->Self {
        let mut code=Self::default();
        let mut input=ParserInput::new(source);
        let mut parser=Parser::new(&mut input);
        let result=code.tokenize(&mut parser,source,0).and_then(|words|{
            code.rules(&words,ids,edits)
        });
        code.error=result.err();
        code
    }

    pub fn inspect(source:&str)->Self {Self::parse(source,None,&mut vec![])}

    pub fn validate(source:&str)->Result<()> {
        if let Some(problem)=Self::inspect(source).error {bail!("{}",problem.message(source));}
        Ok(())
    }
}

pub(super) fn remap(source:&str,map:&HashMap<String,String>)->Result<String> {
    if map.is_empty() || source.is_empty() {return Ok(source.to_string());}
    let mut edits=vec![];
    let code=Code::parse(source,Some(map),&mut edits);
    if let Some(problem)=code.error {bail!("장 CSS · {}",problem.message(source));}
    let mut out=String::with_capacity(source.len());
    let mut offset=0;
    for (range,text) in edits {
        out.push_str(&source[offset..range.start]);
        out.push_str(&text);
        offset=range.end;
    }
    out.push_str(&source[offset..]);
    Ok(out)
}

impl Code {
    pub fn markup(source:&str)->Self {
        static XML:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(
            r#"(?s)</?[a-zA-Z_:][a-zA-Z_0-9:.-]*|<\?.*?\?>|<![^>]*>|"[^"]*"|[a-zA-Z_:-][a-zA-Z_0-9:.-]*=|&[^&;<>\s]{1,16};|/?>"#).unwrap());
        let mut styles = vec![];
        let mut in_tag = false;
        for token in XML.find_iter(source) {
            if styles.len() >= 300_000 { break; }
            let range = token.range();
            let bytes = token.as_str().as_bytes();
            match bytes[0] {
                b'<' if matches!(bytes[1], b'?' | b'!') => styles.push((range, Color::Rule)),
                b'<' => {
                    in_tag = true;
                    let name = range.start + if bytes[1] == b'/' { 2 } else { 1 };
                    styles.push((name..range.end, Color::Name));
                }
                b'/' | b'>' => in_tag = false,
                b'"' if in_tag => styles.push((range, Color::String)),
                b'&' => {}
                _ if in_tag => styles.push((range.start..range.end - 1, Color::Property)),
                _ => {}
            }
        }
        Self{styles,..Default::default()}
    }
}

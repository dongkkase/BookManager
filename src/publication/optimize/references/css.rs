use super::*;
use cssparser::{Parser,ParserInput,Token,ParseError};

type Parsed<'i,T=()>=Result<T,ParseError<'i,()>>;

struct Style<'a> {
    graph:&'a mut Graph,
    doc:&'a str,
    start:Option<usize>,
}

impl Graph {
    pub(in super::super) fn css(&mut self,name:&str,raw:&str,start:usize,decoded:Option<&str>) {
        let css=decoded.unwrap_or(raw);
        let mut input=ParserInput::new(css.trim_start_matches('\u{feff}'));
        let mut parser=Parser::new(&mut input);
        let offset=(css==raw).then_some(start+css.len()-css.trim_start_matches('\u{feff}').len());
        let mut style=Style{graph:self,doc:name,start:offset};
        if style.block(&mut parser,0,false,false).is_err() {self.uncertain=true;}
    }
}

fn hint<'i>(p:&mut Parser<'i,'_>)->Parsed<'i,(Range<usize>,String)> {
    p.skip_whitespace();
    let start=p.position().byte_index();
    p.expect_function_matching("format")?;
    let value=p.parse_nested_block::<_,_,()>(|p|Ok(p.expect_ident_or_string()?.to_ascii_lowercase()))?;
    Ok((start..p.position().byte_index(),value))
}

impl Style<'_> {
    fn url(&mut self,p:&mut Parser<'_,'_>,value:&str,font:bool,import:bool) {
        let Some(target)=self.graph.link(self.doc,value,import) else {return;};
        if !self.graph.media.get(&target).is_some_and(|m|Kind::classify(m,&target)==Kind::Font) {return;}
        if font && let Some(start)=self.start {
            if let Ok((span,hint))=p.try_parse(hint) {
                if matches!(hint.as_str(),"truetype"|"opentype"|"woff") {
                    self.graph.record(self.doc,&target,start+span.start..start+span.end,"format(\"woff\")");
                    return;
                }
            } else {
                let at=start+p.position().byte_index();
                self.graph.record(self.doc,&target,at..at," format(\"woff\")");
                return;
            }
        }
        self.graph.skip_fonts.insert(target);
    }

    fn block<'i>(&mut self,p:&mut Parser<'i,'_>,depth:u8,face:bool,images:bool)->Parsed<'i> {
        if depth>40 {return Err(p.new_custom_error(()));}
        let mut next_face=false;
        let mut import=false;
        let mut src=false;
        let mut property=false;
        while let Ok(tok)=p.next_including_whitespace_and_comments().cloned() {
            if tok.is_parse_error() {return Err(p.new_custom_error(()));}
            match tok {
                Token::AtKeyword(v)=>{
                    next_face=v.eq_ignore_ascii_case("font-face");
                    import=v.eq_ignore_ascii_case("import");
                    if v.eq_ignore_ascii_case("charset") {
                        let encoding=p.expect_string()?.to_ascii_lowercase();
                        if !matches!(encoding.as_str(),"utf-8"|"us-ascii") {return Err(p.new_custom_error(()));}
                    }
                }
                Token::Ident(v)=>property=v.eq_ignore_ascii_case("src"),
                Token::Colon=>src=property,
                Token::Semicolon=>{import=false;next_face=false;src=false;property=false;}
                Token::QuotedString(v) if import || images=>self.graph.regular(self.doc,&v,import),
                Token::UnquotedUrl(v)=>self.url(p,&v,face && src,import),
                Token::Function(ref v) if v.eq_ignore_ascii_case("url")=>{
                    let value=p.parse_nested_block::<_,_,()>(|p|Ok(p.expect_string_cloned()?))?;
                    self.url(p,&value,face && src,import);
                }
                Token::Function(v)=>{
                    let f=v.to_ascii_lowercase();
                    if matches!(f.as_str(),"attr"|"expression"|"format"|"src"|"paint"|"element") {
                        self.graph.uncertain=true;
                    }
                    let scan=matches!(f.as_str(),"image-set"|"-webkit-image-set"|"image");
                    p.parse_nested_block(|p|self.block(p,depth+1,false,scan))?;
                }
                Token::CurlyBracketBlock=>{
                    p.parse_nested_block(|p|self.block(p,depth+1,next_face,false))?;
                    next_face=false;
                }
                Token::ParenthesisBlock|Token::SquareBracketBlock=>{
                    p.parse_nested_block(|p|self.block(p,depth+1,false,images))?;
                }
                _=>{}
            }
        }
        Ok(())
    }
}

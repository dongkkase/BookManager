//! The regular-expression engine is isolated from the window. Its interface
//! uses normalized UTF-8 byte offsets, including for empty matches.
use super::*;
use regress::{Match,Regex as Expression};
use std::sync::atomic::{AtomicBool,Ordering};
mod worker;
pub(crate) use worker::{execute,serve,isolated};
const MAX_RESULTS:usize=100_000;

#[derive(Default,Debug,Clone,Serialize,Deserialize,PartialEq,Eq)]
#[serde(default,rename_all="camelCase")]
pub(crate) struct Query {
    pub query:String,
    pub case_sensitive:bool,
    pub whole_word:bool,
    pub regex:bool,
    pub preserve_case:bool,
    pub replacement:Option<String>,
    pub all:bool,
    pub start:usize,
}

#[derive(Default,Serialize,Deserialize,Debug)]
pub(crate) struct Reply {
    pub matches:Vec<Range<usize>>,
    pub total:usize,
    pub edit:Option<Range<usize>>,
    pub count:usize,
    #[serde(skip)]
    pub insert:String,
    pub next:usize,
}

fn preserve(original:&str,replacement:&str)->String {
    let upper=original.to_uppercase();
    let lower=original.to_lowercase();
    if upper==lower {return replacement.into();}
    if original==upper {return replacement.to_uppercase();}
    if original==lower {return replacement.to_lowercase();}
    if original.contains(['-','_']) {
        let mut parts=original.split(['-','_']);
        if parts.clone().count()==replacement.split(['-','_']).count() {
            let mut result=String::new();
            for piece in replacement.split_inclusive(['-','_']) {
                let (part,sep)=piece.strip_suffix(['-','_']).map_or((piece,""),|s|(s,&piece[s.len()..]));
                result.push_str(&preserve(parts.next().unwrap_or_default(),part));
                result.push_str(sep);
            }
            return result;
        }
    }
    let mut letters=original.chars();
    if letters.next().is_some_and(|c|c.to_lowercase().ne([c])) && letters.as_str().to_lowercase()==letters.as_str() {
        let mut next=replacement.chars();
        if let Some(c)=next.next() {return format!("{}{}",c.to_uppercase(),next.as_str().to_lowercase());}
    }
    replacement.into()
}

fn append(out:&mut String,data:&str)->Result<()> {
    ensure!(out.len().saturating_add(data.len())<=MAX_OUTPUT,"바꾸기 결과가 256 MiB를 넘습니다.");
    out.push_str(data);
    Ok(())
}

pub(crate) enum Part<'a> {Text(&'a str),Original(Range<usize>)}

/// The manuscript editor copies ranges directly so that captures retain links
/// and inline formatting. The plain text editor copies the corresponding slice.
pub(crate) fn expand_parts(value:&str,found:&Match,source:&str,mut emit:impl FnMut(Part<'_>)->Result<()>)->Result<()> {
    static TOKEN:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\\([nrt\\])|\$(\$|&|\x60|'|[0-9]{1,2}|<[^>]+>)").unwrap());
    let mut start=0;
    let capture=|n|found.group(n).map_or(Part::Text(""),Part::Original);
    for token in TOKEN.captures_iter(value) {
        let span=token.get(0).unwrap().range();
        emit(Part::Text(&value[start..span.start]))?;
        start=span.end;
        if let Some(code)=token.get(1) {
            emit(Part::Text(match code.as_str() {"n"=>"\n","t"=>"\t","r"=>"\r",_=>"\\"}))?;
            continue;
        }
        let key=&token[2];
        let part=match key {
            "$"=>Part::Text("$"),"&"=>capture(0),"\x60"=>Part::Original(0..found.range.start),
            "'"=>Part::Original(found.range.end..source.len()),
            s if s.starts_with('<')=>{
                if found.named_groups().next().is_none() {Part::Text(&value[span])}
                else {found.named_group(&s[1..s.len()-1]).map_or(Part::Text(""),Part::Original)}
            }
            digits=>{
                let index=digits.parse::<usize>()?;
                let first=(digits.as_bytes()[0]-b'0') as usize;
                if (1..=found.captures.len()).contains(&index) {capture(index)}
                else if digits.len()==2 && (1..=found.captures.len()).contains(&first) {
                    emit(capture(first))?;
                    Part::Text(&digits[1..])
                } else {Part::Text(&value[span])}
            }
        };
        emit(part)?;
    }
    emit(Part::Text(&value[start..]))
}

fn expand(value:&str,found:&Match,source:&str)->Result<String> {
    let mut out=String::new();
    expand_parts(value,found,source,|part|append(&mut out,match part {
        Part::Text(s)=>s,Part::Original(r)=>&source[r],
    }))?;
    Ok(out)
}

impl Query {
    pub(crate) fn expression(&self)->Result<Expression> {
        ensure!(self.query.len()<=64<<10,"검색어가 너무 깁니다.");
        let mut pattern=String::new();
        if self.regex {pattern.clone_from(&self.query);}
        else {
            for c in self.query.chars() {
                if r".*+?^$()[]{}\|".contains(c) {pattern.push('\\');}
                pattern.push(c);
            }
        }
        let compile=|pat:&str|Expression::with_flags(pat,if self.case_sensitive {"mu"} else {"imu"})
            .map_err(|e|anyhow::anyhow!("정규식을 확인하세요. {e}"));
        if self.whole_word {
            if self.regex {compile(&pattern)?;}
            let word=r"[\p{L}\p{N}\p{M}_]";
            pattern=format!("(?<!{word})(?:{pattern})(?!{word})");
        }
        compile(&pattern)
    }

    fn insert(&self,template:&str,found:&Match,source:&str)->Result<String> {
        let mut result=if self.regex {expand(template,found,source)?} else {template.to_owned()};
        if result.contains('\r') {result=result.replace("\r\n","\n").replace('\r',"\n");}
        if self.preserve_case {result=preserve(&source[found.range()],&result);}
        Ok(result)
    }

    fn process(&self,mut source:String)->Result<Reply> {
        let mut result=Reply::default();
        if self.query.is_empty() {return Ok(result);}
        let re=self.expression()?;
        if let Some(replacement)=&self.replacement {
            if self.all {
                let mut end=0;
                for found in re.find_iter(&source) {
                    append(&mut result.insert,&source[end..found.range.start])?;
                    append(&mut result.insert,&self.insert(replacement,&found,&source)?)?;
                    end=found.range.end;
                    result.count+=1;
                }
                if result.count>0 {
                    append(&mut result.insert,&source[end..])?;
                    result.edit=Some(0..source.len());
                    source.clear();
                    source.push_str(&result.insert);
                }
            } else if let Some(hit)=re.find_iter(&source).find(|v|v.range.start>=self.start).or_else(||re.find(&source)) {
                result.insert=self.insert(replacement,&hit,&source)?;
                ensure!(source.len()-hit.range.len()+result.insert.len()<=MAX_OUTPUT,"바꾸기 결과가 256 MiB를 넘습니다.");
                result.count=1;
                result.edit=Some(hit.range());
                result.next=hit.range.start+result.insert.len();
                if hit.range.is_empty() {result.next+=source[hit.range.end..].chars().next().map_or(1,char::len_utf8);}
                source.replace_range(hit.range,&result.insert);
            }
        }
        for hit in re.find_iter(&source) {
            result.total+=1;
            if result.matches.len()<MAX_RESULTS {result.matches.push(hit.range);}
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_boundaries_empty_matches_and_non_overlapping_replacements()->Result<()> {
        let mut q=Query{whole_word:true,query:"책".into(),..Default::default()};
        assert_eq!(q.process("책 책상 헌책 (책) 책_1 책가".into())?.total,2);
        q.query="[".into();
        q.regex=true;
        assert!(q.process("abc".into()).is_err());
        q.whole_word=false;
        q.query="^|$".into();
        assert_eq!(q.process("a\nb".into())?.matches,[0..0,1..1,2..2,3..3]);
        q.query="(?=.)".into();
        assert_eq!(q.process("깃a".into())?.matches,[0..0,3..3]);
        q.query="(?<word>[a-z]+)([0-9]+)".into();
        q.replacement=Some("$2\\n$<word>$$$&".into());
        let answer=q.process("Ab42".into())?;
        assert_eq!(answer.insert,"42\nAb$Ab42");
        q.query="a".into();
        q.replacement=Some("aa".into());
        q.all=true;
        let reply=q.process("a ".repeat(100005))?;
        assert_eq!((reply.matches.len(),reply.total,reply.count),(MAX_RESULTS,200010,100005));
        assert_eq!(reply.insert,"aa ".repeat(100005));
        Ok(())
    }

    #[test]
    fn preserves_separated_case_and_wraps_back_to_first_occurrence()->Result<()> {
        assert_eq!(preserve("Long-ABC_a","tALL-new_WORD"),"Tall-NEW_word");
        let q=Query{query:"cat".into(),preserve_case:true,replacement:Some("Dog".into()),start:80,..Default::default()};
        let reply=q.process("CAT Cat".into())?;
        assert_eq!((reply.edit,reply.insert,reply.next),(Some(0..3),"DOG".to_string(),3));
        Ok(())
    }
}

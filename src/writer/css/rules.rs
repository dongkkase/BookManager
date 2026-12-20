use super::*;

type Edits=Vec<(Range<usize>,String)>;

fn attributes(words:&[Word<'_>],ids:&HashMap<String,String>,edits:&mut Edits) {
    if let [k,eq,value,..]=words && matches!(&k.token,T::Ident(name) if name.as_ref()=="id")
        && eq.token==T::Delim('=') && let T::Ident(name)|T::QuotedString(name)=&value.token
        && let Some(next)=ids.get(name.as_ref()) {
        edits.push((value.start..value.end,format!("\"{next}\"")));
    }
}

fn selectors(words:&[Word<'_>],ids:Option<&HashMap<String,String>>,edits:&mut Edits)->Checked<()> {
    for (i,word) in words.iter().enumerate() {
        let next=words.get(i+1);
        match &word.token {
            T::IDHash(name)=>{
                if let Some(target)=ids.and_then(|m|m.get(name.as_ref())) {
                    edits.push((word.start..word.end,format!("#{target}")));
                }
            }
            T::SquareBracketBlock=>{
                if word.nested.is_empty() {return Err(invalid(word.start));}
                if let Some(ids)=ids {attributes(&word.nested,ids,edits);}
            }
            T::Function(_)=>selectors(&word.nested,ids,edits)?,
            T::Delim('.') if !next.is_some_and(|v|matches!(v.token,T::Ident(_)))=>return Err(invalid(word.start)),
            T::AtKeyword(_)|T::CurlyBracketBlock|T::Semicolon|T::Delim('!'|'?'|'='|'@')=>return Err(invalid(word.start)),
            _=>{}
        }
    }
    Ok(())
}

impl Code {
    fn declarations(&mut self,words:&[Word<'_>])->Checked<()> {
        for group in words.split(|v|v.token==T::Semicolon) {
            let Some(key)=group.first() else {continue;};
            let T::Ident(name)=&key.token else {return Err(invalid(key.start));};
            self.styles[key.index].1=Color::Property;
            if group.get(1).is_none_or(|v|v.token!=T::Colon) {
                return Err(invalid(group.get(1).map_or(key.end,|v|v.start)));
            }
            let custom=name.starts_with("--");
            let value=&group[2..];
            if value.is_empty() && !custom {return Err(invalid(key.start));}
            for (i,item) in value.iter().enumerate() {
                match &item.token {
                    T::AtKeyword(_)|T::CurlyBracketBlock=>return Err(invalid(item.start)),
                    T::Colon if !custom=>return Err(invalid(item.start)),
                    T::Delim('!') if i+2!=value.len() || !matches!(&value[i+1].token,T::Ident(s) if s.eq_ignore_ascii_case("important"))=>return Err(invalid(item.start)),
                    T::Ident(_)=>self.styles[item.index].1=Color::Value,
                    _=>{}
                }
            }
        }
        Ok(())
    }

    pub(super) fn rules(&mut self,mut words:&[Word<'_>],ids:Option<&HashMap<String,String>>,edits:&mut Edits)->Checked<()> {
        while let Some(first)=words.first() {
            let boundary=words.iter().position(|w|matches!(w.token,T::CurlyBracketBlock|T::Semicolon)).ok_or_else(||invalid(first.start))?;
            let opener=&words[boundary];
            if boundary==0 || opener.token==T::Semicolon {return Err(invalid(opener.start));}
            let head=&words[..boundary];
            if let T::AtKeyword(name)=&first.token {
                if name.eq_ignore_ascii_case("page") {self.declarations(&opener.nested)?;}
                else {
                    if head.len()==1 {return Err(invalid(first.end));}
                    self.rules(&opener.nested,ids,edits)?;
                }
            } else {
                for selector in head.split(|w|w.token==T::Comma) {
                    let Some(begin)=selector.first() else {return Err(invalid(first.start));};
                    if matches!(begin.token,T::Delim('>'|'+'|'~')|T::Number{..}|T::Dimension{..}|T::QuotedString(_)|T::Hash(_)) {
                        return Err(invalid(begin.start));
                    }
                    if let Some(end)=selector.last() && matches!(end.token,T::Colon|T::Delim('>'|'+'|'~'|'|')) {return Err(invalid(end.start));}
                    selectors(selector,ids,edits)?;
                }
                self.declarations(&opener.nested)?;
            }
            words=&words[boundary+1..];
        }
        Ok(())
    }
}

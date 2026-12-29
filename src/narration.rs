//! Shared normalization for authoring and playback. Explicit pronunciation
//! overrides must survive even when their enclosing parentheses are removed.
mod reading;
pub(crate) mod options;
pub(crate) mod stream;
pub(crate) mod cloud;
pub(crate) mod history;
pub(crate) mod installer;
pub(crate) mod manage;
pub(crate) use reading::Replacements;

use regex::Regex;
use std::sync::LazyLock;

const MARK:char='\u{fffc}';

pub(crate) fn model_dir()->std::path::PathBuf {
    installed_model().unwrap_or_else(||crate::profile::root().join("models/supertonic-3"))
}

pub(crate) fn installed_model()->Option<std::path::PathBuf> {
    model_status().ok().flatten()
}

fn model_status() -> std::io::Result<Option<std::path::PathBuf>> {
    let roots = std::iter::once(crate::profile::root()).chain(crate::profile::source());
    locate_model(roots.map(|root| root.join("models/supertonic-3")), leaf::neural::model::installation_status)
}

fn locate_model(roots: impl IntoIterator<Item = std::path::PathBuf>,
    check: impl Fn(&std::path::Path) -> std::io::Result<bool>) -> std::io::Result<Option<std::path::PathBuf>> {
    let mut error = None;
    for path in roots {
        match check(&path) {
            Ok(true) => return Ok(Some(path)),
            Ok(false) => {}
            Err(e) => error = Some(e),
        }
    }
    match error {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

#[derive(Default)]
pub(crate) struct Words {
    plain:String,
    protected:Vec<String>,
}

fn remove_brackets(input:&str)->String {
    const PAIRS:[(char,char);6]=[('(',')'),('[',']'),('{','}'),('（','）'),('［','］'),('【','】')];
    let mut stack:[Vec<usize>;6]=std::array::from_fn(|_|vec![]);
    let mut ranges=Vec::<(usize,usize)>::new();
    for (at,c) in input.char_indices() {
        if let Some(i)=PAIRS.iter().position(|p|p.0==c) {stack[i].push(at);}
        else if let Some(i)=PAIRS.iter().position(|p|p.1==c) && let Some(start)=stack[i].pop() {
            for pending in &mut stack {
                while pending.last().is_some_and(|&s|s>start) {pending.pop();}
            }
            while ranges.last().is_some_and(|&(s,_)|s>=start) {ranges.pop();}
            ranges.push((start,at+c.len_utf8()));
        }
    }
    let mut result=String::new();
    let mut last=0;
    for (a,b) in ranges {
        result.push_str(&input[last..a]);
        result.push(' ');
        for _ in input[a..b].matches(MARK) {result.push(MARK);result.push(' ');}
        last=b;
    }
    result.push_str(&input[last..]);
    result
}

fn trim_space(source:&str)->String {
    static SPACE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[ \t\x{a0}]+").unwrap());
    static EOL:LazyLock<Regex>=LazyLock::new(||Regex::new(" *\n *").unwrap());
    static MANY:LazyLock<Regex>=LazyLock::new(||Regex::new("\n{3,}").unwrap());
    let text=SPACE.replace_all(source," ");
    let text=EOL.replace_all(&text,"\n");
    MANY.replace_all(&text,"\n\n").trim().to_owned()
}

impl Words {
    pub fn auto(&mut self,text:&str) {
        if text.contains(MARK) {self.plain.push_str(&text.replace(MARK," "));}
        else {self.plain.push_str(text);}
    }

    pub fn literal(&mut self,text:&str) {
        self.plain.push(MARK);
        self.protected.push(text.to_owned());
    }

    pub fn finish(self,dialogue:bool)->String {
        static SYMBOL:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[^\p{L}\p{N}\s.,!?;:。！？、'’\x{fffc}]+").unwrap());
        static DIALOGUE:LazyLock<Regex>=LazyLock::new(||Regex::new(r#"[^\p{L}\p{N}\s.,!?;:。！？、'’‘\x60"“”「」『』\x{fffc}]+"#).unwrap());
        let cleaned=remove_brackets(&self.plain);
        let filtered=if dialogue {&DIALOGUE} else {&SYMBOL};
        let input=trim_space(&filtered.replace_all(&cleaned," "));
        let mut result=String::new();
        let mut parts=input.split(MARK);
        if let Some(first)=parts.next() {result.push_str(first);}
        for (literal,rest) in self.protected.into_iter().zip(parts) {
            result.push_str(&literal);
            result.push_str(rest);
        }
        trim_space(&result)
    }
}

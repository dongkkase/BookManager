//! Local TXT tools. All offsets inside the Rust editor describe byte boundaries
//! of normalized UTF-8. Convert to UTF-16 only when talking to the IME.
use anyhow::{Context,Result,ensure};
use serde::{Deserialize,Serialize};
use std::{borrow::Cow,ops::Range,path::{Path,PathBuf},sync::LazyLock};
use regex::Regex;

mod rules;
mod boundaries;
mod quotes;
mod analyze;
mod prefs;
mod disk;
pub(crate) mod search;
pub(crate) use disk::{Source,Saved};
pub(crate) use prefs::Preferences;
#[cfg(test)]
mod tests;
pub(crate) use analyze::clean;
pub(crate) use quotes::{Review,inspect};

const MAX_CHANGES:usize=10_000;
const MAX_QUOTES:usize=1_000;
pub(crate) const MAX_INPUT:usize=128<<20;
pub(crate) const MAX_OUTPUT:usize=(256<<20)-3;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="lowercase")]
pub(crate) enum Join {
    #[default] Space,
    Word,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default,rename_all="camelCase")]
pub(crate) struct Options {
    pub trim_leading_whitespace:bool,
    pub collapse_repeated_spaces:bool,
    pub join_broken_lines:bool,
    pub line_join_mode:Join,
    pub remove_blank_lines:bool,
    pub indent_paragraphs:bool,
    pub paragraph_indent_size:u8,
    pub indent_exclude_quotes:bool,
}

impl Default for Options {
    fn default()->Self {
        Self{trim_leading_whitespace:true,collapse_repeated_spaces:true,join_broken_lines:true,line_join_mode:Join::Space,
            remove_blank_lines:false,indent_paragraphs:false,paragraph_indent_size:2,indent_exclude_quotes:false}
    }
}

#[derive(Debug,PartialEq,Eq,Clone,Copy,Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) enum Kind {Whitespace,LineBreak,BlankLine,Indentation}

impl Kind {
    pub fn title(self)->&'static str {
        match self {
            Self::Whitespace=>"공백 정리",Self::LineBreak=>"개행 연결",
            Self::BlankLine=>"빈 줄 삭제",Self::Indentation=>"들여쓰기",
        }
    }
}

pub(crate) struct Change {
    pub kind:Kind,
    pub line:usize,
    pub source:Range<usize>,
    pub result:Range<usize>,
    pub before:String,
    pub after:String,
}

#[derive(Default)]
pub(crate) struct Analysis {
    pub text:String,
    pub changes:Vec<Change>,
    pub count:usize,
    pub protected:usize,
}

fn lines(text:&str)->impl Iterator<Item=(usize,&str)> {
    text.split('\n').scan(0,|start,s|{
        let at=*start;
        *start+=s.len()+1;
        Some((at,s))
    })
}

fn stopped(stop:&impl Fn()->bool)->Result<()> {
    ensure!(!stop(),"작업을 중단했습니다.");
    Ok(())
}

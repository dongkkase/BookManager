use super::{Custom,Profile,Settings};
use regex::Regex;
use serde::{Deserialize,Serialize};
use std::sync::{Arc,LazyLock};

#[derive(Clone,Default)]
pub struct Quotes(Vec<char>);

#[derive(Clone,Copy,PartialEq)]
enum Role { Narration, Dialogue, Thought }

struct Segment {
    text:String,
    role:Role,
    closed:bool,
}

fn word(c:char)->bool {
    static LETTER:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[\p{Latin}\pN]").unwrap());
    c.is_ascii_alphanumeric() || (!c.is_ascii() && LETTER.is_match(c.encode_utf8(&mut [0;4])))
}

impl Quotes {
    fn split(&mut self,text:&str)->Vec<Segment> {
        let mut all=vec![];
        let mut section=String::new();
        let mut previous=' ';
        let mut input=text.chars().peekable();
        let flush=|q:&Quotes,current:&mut String,segments:&mut Vec<Segment>,closed:bool| {
            if current.is_empty() {return;}
            let role=match q.0.first() {
                None=>Role::Narration,
                Some('\''|'’'|'\x60')=>Role::Thought,
                _=>Role::Dialogue,
            };
            segments.push(Segment{text:std::mem::take(current),role,closed});
        };
        while let Some(ch)=input.next() {
            let end=self.0.last()==Some(&ch);
            if matches!(ch,'\''|'’') && word(previous) && (!end || input.peek().is_some_and(|&c|word(c))) {
                section.push(ch);
            } else if end {
                if self.0.len()==1 {flush(self,&mut section,&mut all,true);}
                self.0.pop();
            } else if let Some(close)=match ch {
                '"'|'\''|'\x60'=>Some(ch),'“'=>Some('”'),'‘'=>Some('’'),'「'=>Some('」'),'『'=>Some('』'),_=>None,
            } {
                if self.0.is_empty() {flush(self,&mut section,&mut all,false);}
                self.0.push(close);
            } else if matches!(ch,'”'|'’'|'」'|'』') {
                flush(self,&mut section,&mut all,false);
            } else {
                section.push(ch);
            }
            previous=ch;
        }
        flush(self,&mut section,&mut all,false);
        all
    }
}

#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Part {
    pub text:String,
    pub voice:String,
    pub custom_style:Option<Arc<Custom>>,
    pub speed:f64,
    pub pause:f64,
    #[serde(skip_serializing_if="Option::is_none")]
    pub pause_after:Option<f64>,
    pub volume:f64,
    pub max_seconds:Option<f64>,
    pub effect:bool,
    pub soften:bool,
}

const MARKS:&str="!！?？~〜….-";
fn shorten(raw:&str)->String {
    let core=raw.trim_end_matches(|c|MARKS.contains(c));
    let mut short=String::new();
    for c in core.chars() {
        if !("아으꺄악AaHhあぁアァ".contains(c) && short.ends_with(c)) {short.push(c);}
    }
    if core.len()!=raw.len() {short.push('.');}
    short
}

impl Settings {
    pub fn plan(&self,text:&str,default_voice:&str,quotes:&mut Quotes)->Vec<Part> {
        static CRY:LazyLock<Regex>=LazyLock::new(||Regex::new(concat!(
            r"(?:[으우꺄꺅끄크]?아{2,}[악앗]?|으{3,}[악아]?|꺄{2,}[악아]?|악{2,}|[꺄꺅]아*[악앗]|",
            r"으아[악앗]|아[악앗]|[Aa]{3,}[Hh]*|[Aa][Aa][Hh]{2,}|[あぁアァ]{3,}[っッー]*|",
            r"[きキ][ゃャ][あぁアァ]{2,}[っッー]*)(?:[!！?？~〜….\-]*)"
        )).unwrap());
        static LETTER:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[\pL\pN]").unwrap());
        let mut plan:Vec<Part>=vec![];
        let mut previous=Role::Narration;
        for s in quotes.split(text) {
            let (role,p):(_, &Profile)=match s.role {
                Role::Dialogue if self.dialogue_enabled=>(s.role,&self.dialogue),
                Role::Thought if self.thought_enabled=>(s.role,&self.thought),
                _=>(Role::Narration,&self.narration),
            };
            let mut merge=previous==Role::Narration && role==previous;
            previous=role;
            let start=plan.len();
            let mut add=|raw:&str,effect:bool| {
                let content=raw.trim();
                if !LETTER.is_match(content) {return;}
                let voice=if p.voice.is_empty() {default_voice} else {&p.voice};
                if merge && !effect && let Some(last)=plan.last_mut() && !last.effect && last.voice==voice
                    && last.custom_style.as_ref().map(|c|&c.id)==p.custom_style.as_ref().map(|c|&c.id)
                    && last.speed==p.speed && last.pause==p.pause {
                    last.text.push(' ');
                    last.text.push_str(content);
                    return;
                }
                plan.push(Part{text:content.into(),voice:voice.into(),custom_style:p.custom_style.clone(),
                    speed:p.speed,pause:p.pause,pause_after:None,volume:if effect {self.effects_volume} else {1.},
                    max_seconds:effect.then_some(self.effects_max_seconds),effect,soften:effect && self.effects_soften});
                merge=true;
            };
            let mut from=0;
            if self.effects_mode!="original" {
                for hit in CRY.find_iter(&s.text) {
                    if s.text[..hit.start()].chars().next_back().is_some_and(char::is_alphanumeric)
                        || (!hit.as_str().ends_with(|c|MARKS.contains(c)) &&
                            s.text[hit.end()..].chars().next().is_some_and(char::is_alphanumeric)) {continue;}
                    add(&s.text[from..hit.start()],false);
                    if self.effects_mode=="shorten" {add(&shorten(hit.as_str()),true);}
                    from=hit.end();
                }
            }
            add(&s.text[from..],false);
            if role!=Role::Narration && s.closed && plan.len()>start {
                plan.last_mut().unwrap().pause_after=Some(p.pause.max(if role==Role::Thought {0.4} else {0.45}));
            }
        }
        plan
    }
}

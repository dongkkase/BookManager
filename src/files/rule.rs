//! The library and archive organizer share the same rename grammar.
use anyhow::{Result,ensure};
use regex::{Captures,Regex,RegexBuilder};
use std::{collections::HashMap,sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

static TOKENS:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\p{L}+|[0-9]+|\s+|[^\p{L}0-9\s_]+|_").unwrap());
static PARTS:LazyLock<Regex>=LazyLock::new(||Regex::new(r"%[0-9]+|\*|\?").unwrap());
static VARIABLES:LazyLock<Regex>=LazyLock::new(||Regex::new(r"%([0-9]+)").unwrap());
static REFS:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\\([0-9]+)|\$\$|\$&|\$[0-9]+").unwrap());
static NUMBERS:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[0-9]+").unwrap());
static SUFFIX:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[0-9]+(?:\s*[._~～\-–—]\s*[0-9]+)*(?:\s*[권화회巻話卷])?\s*$").unwrap());

fn split(name:&str)->(&str,&str) {
    name.rfind('.').filter(|&i|i>0).map_or((name,""),|i|name.split_at(i))
}

// Intersect the matching tokens of the first name with the LCS of each other name.
// Bound quadratic work for long names or large queues.
pub fn infer(names:&[String])->String {
    let Some(first)=names.first() else {return "%1".into();};
    let ext=split(first).1;
    let shared=if names.iter().all(|n|split(n).1==ext) {ext} else {""};
    let tokens=|s:&str|TOKENS.find_iter(s.strip_suffix(shared).unwrap_or(s))
        .map(|m|m.as_str().to_string()).collect::<Vec<_>>();
    let base=tokens(first);
    let mut mask=vec![true;base.len()];
    let mut budget=12_000_000usize;
    for name in names.iter().skip(1) {
        let row=tokens(name);
        let width=row.len()+1;
        let cells=(base.len()+1).saturating_mul(width);
        if cells>budget || cells>262_144 {return format!("%1{shared}");}
        budget-=cells;
        let mut counts=vec![0u16;cells];
        for i in (0..base.len()).rev() {
            for j in (0..row.len()).rev() {
                let k=i*width+j;
                counts[k]=if base[i]==row[j] {1+counts[k+width+1]}
                    else {counts[k+width].max(counts[k+1])};
            }
        }
        let (mut i,mut j)=(0,0);
        while i<base.len() && j<row.len() {
            let k=i*width+j;
            if base[i]==row[j] {i+=1;j+=1;}
            else if counts[k+width]>=counts[k+1] {mask[i]=false;i+=1;}
            else {j+=1;}
        }
        mask[i..].fill(false);
    }
    let mut pattern=String::new();
    let mut index=0;
    for (i,token) in base.iter().enumerate() {
        if mask[i] {pattern.push_str(token);}
        else if i==0 || mask[i-1] {
            index+=1;
            pattern.push_str(&format!("%{index}"));
        }
    }
    if pattern.is_empty() {pattern.push_str("%1");}
    pattern+shared
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Rule {
    pub old:String,
    pub new:String,
    pub regex:bool,
    pub case:bool,
    pub pad:bool,
    pub digits:usize,
    pub sequence:bool,
    pub before:bool,
    pub width:usize,
    pub start:usize,
}

impl Default for Rule {
    fn default()->Self {
        Self {old:String::new(),new:String::new(),regex:false,case:false,pad:false,digits:3,
            sequence:false,before:true,width:3,start:1}
    }
}

fn variable(number:&str)->&str {
    let key=number.trim_start_matches('0');
    if key.is_empty() {"0"} else {key}
}

fn normal(text:&str)->(String,HashMap<String,usize>) {
    let mut expression=String::new();
    let mut pos=0;
    let mut count=0;
    let mut groups=HashMap::new();
    for token in PARTS.find_iter(text) {
        if pos==0 {expression.push('^');}
        escape_literal(&text[pos..token.start()], &mut expression);
        pos=token.end();
        match token.as_str() {
            "*"=>expression.push_str(".*?"),
            "?"=>expression.push('.'),
            var=>{
                count+=1;
                groups.insert(variable(&var[1..]).to_owned(),count);
                expression.push_str("(.*?)");
            }
        }
    }
    escape_literal(&text[pos..], &mut expression);
    if pos>0 {expression.push('$');}
    (expression,groups)
}

// Keep the source and replacement independent. Editing one field while in
// regex mode does not make the other fields safe to reconstruct from syntax.
pub(super) struct Conversion {
    regex: bool,
    before: [String; 3],
    after: [String; 3],
}

static CAPTURES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\.\*\??\)|\(\\d\+\)").unwrap());
static BACKREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\([0-9]+)").unwrap());

fn escape_literal(text: &str, output: &mut String) {
    for c in text.chars() {
        if r".*+?^${}()|[]\".contains(c) { output.push('\\'); }
        output.push(c);
    }
}

fn normal_replacement(value: &str, groups: &HashMap<String, usize>) -> String {
    VARIABLES.replace_all(&value.replace('$', "$$"), |c: &Captures| {
        groups.get(variable(&c[1])).map_or_else(|| c[0].to_owned(), |i| format!(r"\{i}"))
    }).into_owned()
}

impl Rule {
    pub(super) fn switch_mode(&self, original: &mut Option<Conversion>, folder: &mut Option<String>) -> (String, String) {
        let before = [self.old.clone(), self.new.clone(), folder.clone().unwrap_or_default()];
        let mut after = if self.regex {
            let mut index = 0;
            let source = CAPTURES.replace_all(&self.old, |_: &Captures| {
                index += 1;
                format!("%{index}")
            }).into_owned();
            let to_normal = |s: &str| BACKREF.replace_all(s, "%$1").into_owned();
            [source, to_normal(&before[1]), to_normal(&before[2])]
        } else {
            let (source, groups) = normal(&self.old);
            [source, normal_replacement(&before[1], &groups), normal_replacement(&before[2], &groups)]
        };
        if let Some(saved) = original.take() && saved.regex != self.regex {
            for (i, previous) in saved.before.into_iter().enumerate() {
                if before[i] == saved.after[i] { after[i] = previous; }
            }
        }
        *original = Some(Conversion { regex: self.regex, before, after: after.clone() });
        let [old, new, saved] = after;
        if folder.is_some() { *folder = Some(saved); }
        (old, new)
    }

    pub fn use_parent(&self,folder:&str)->String {
        let pattern=&self.new;
        let group=if self.regex {BACKREF.find(pattern)} else {VARIABLES.find(pattern)};
        if let Some(m)=group {return format!("{folder} {}",&pattern[m.start()..]);}
        let (stem,ext)=split(pattern);
        let suffix=if stem==folder {None} else {SUFFIX.find(stem)};
        format!("{folder}{}{ext}",suffix.map(|v|format!(" {}",v.as_str().trim())).unwrap_or_default())
    }

    pub fn compile(&self)->Result<Pattern> {
        ensure!(self.old.len()<=4096 && self.new.len()<=4096,"규칙이 너무 깁니다.");
        ensure!((1..=4).contains(&self.digits) && (1..=10).contains(&self.width) && self.start<=99_999,
            "순번과 자릿수를 확인하세요.");
        let (source,groups)=if self.regex {(self.old.clone(),HashMap::new())} else {normal(&self.old)};
        let matcher=RegexBuilder::new(&source).case_insensitive(!self.case).size_limit(2*1024*1024)
            .build().map_err(|_|anyhow::anyhow!("올바른 정규식을 입력하세요."))?;
        if self.regex && !self.old.is_empty() {
            for cap in REFS.captures_iter(&self.new) {
                if let Some(digit)=cap.get(1) {
                    let n=digit.as_str().parse::<usize>().unwrap_or_default();
                    ensure!(n>0 && n<matcher.captures_len() && n<=99,"바꿀 형식의 그룹 번호를 확인하세요.");
                }
            }
        }
        Ok(Pattern {options:self.clone(),matcher,groups})
    }
}

pub struct Pattern {
    options:Rule,
    matcher:Regex,
    groups:HashMap<String,usize>,
}

impl Pattern {
    fn replacement(&self,captures:&Captures)->String {
        let r=&self.options;
        if r.regex {
            REFS.replace_all(&r.new,|c:&Captures|match &c[0] {
                "$$"=>"$".to_string(),
                "$&"=>captures[0].to_string(),
                token=>{
                    let id=token[1..].parse::<usize>().unwrap_or_default();
                    if id==0 || id>=captures.len() {token.to_string()}
                    else {captures.get(id).map(|v|v.as_str()).unwrap_or("").to_owned()}
                }
            }).into_owned()
        } else {
            VARIABLES.replace_all(&r.new,|c:&Captures|self.groups.get(variable(&c[1]))
                .and_then(|&i|captures.get(i)).map_or_else(||c[0].to_owned(),|v|v.as_str().to_owned())).into_owned()
        }
    }

    pub fn name(&self,name:&str,index:usize)->String {
        let (stem,extension)=split(name);
        let r=&self.options;
        let explicit=!extension.is_empty() && (r.old.to_lowercase().contains(&extension.to_lowercase())
            || (!r.regex && r.new.to_lowercase().contains(&extension.to_lowercase()))
            || (r.regex && (r.old.contains(r"\.") || r.old.contains("[.]"))
                && !self.matcher.is_match(stem) && self.matcher.is_match(name)));
        let input=if explicit {name} else {stem};
        let mut result=if r.old.is_empty() {
            if r.new.is_empty() {stem.to_string()} else {
                VARIABLES.replace_all(&r.new,regex::NoExpand(stem)).into_owned()
            }
        } else {
            let mut out=String::new();
            let mut pos=0;
            for found in self.matcher.captures_iter(input) {
                let range=found.get(0).unwrap();
                out.push_str(&input[pos..range.start()]);
                out.push_str(&self.replacement(&found));
                if out.len()>4096 {return String::new();}
                pos=range.end();
            }
            out.push_str(&input[pos..]);
            out
        };
        let existing=if !extension.is_empty() && result.to_lowercase().ends_with(&extension.to_lowercase())
            && (explicit || r.new.to_lowercase().ends_with(&extension.to_lowercase())) {split(&result).1.to_owned()} else {String::new()};
        result.truncate(result.len()-existing.len());
        if r.pad {
            result=NUMBERS.replace_all(&result,|cap:&Captures|{
                let n=cap[0].trim_start_matches('0');
                format!("{n:0>width$}",width=r.digits)
            }).into_owned();
        }
        if r.sequence {
            let n=format!("{:0width$}",r.start.saturating_add(index),width=r.width);
            result=if r.before {format!("{n}_{result}")} else {format!("{result}_{n}")};
        }
        if !existing.is_empty() {result.push_str(&existing);}
        else if !explicit {result.push_str(extension);}
        result.nfc().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_modes_preserves_each_untouched_field_and_the_hidden_folder_pattern() {
        let mut rule = Rule {
            old: "A-#&~ [%04] %1.cbz".into(),
            new: "cost $ %04 %1".into(),
            ..Rule::default()
        };
        let mut saved = None;
        let mut folder = Some("series $ %04".to_owned());
        (rule.old, rule.new) = rule.switch_mode(&mut saved, &mut folder);
        assert_eq!(rule.old, r"^A-#&~ \[(.*?)\] (.*?)\.cbz$");
        assert_eq!(rule.new, r"cost $$ \1 \2");
        assert_eq!(folder.as_deref(), Some(r"series $$ \1"));
        rule.regex = true;
        rule.new = r"vol \2".into();
        (rule.old, rule.new) = rule.switch_mode(&mut saved, &mut folder);
        assert_eq!(rule.old, "A-#&~ [%04] %1.cbz");
        assert_eq!(rule.new, "vol %2");
        assert_eq!(folder.as_deref(), Some("series $ %04"));
        rule.regex = false;
        rule.old = "new %2".into();
        (rule.old, rule.new) = rule.switch_mode(&mut saved, &mut folder);
        assert_eq!(rule.old, "^new (.*?)$");
        assert_eq!(rule.new, r"vol \2");
        assert_eq!(folder.as_deref(), Some(r"series $$ \1"));
    }

    #[test]
    fn an_edited_expression_survives_a_second_round_trip_and_parent_names_skip_literal_dollars() {
        let mut rule = Rule { old: "%1 %2.%3".into(), new: "%1 %2.%3".into(), ..Rule::default() };
        let mut saved = None;
        (rule.old, rule.new) = rule.switch_mode(&mut saved, &mut None);
        rule.regex = true;
        rule.old = r"(?i)^part\.(\d+)$".into();
        (rule.old, rule.new) = rule.switch_mode(&mut saved, &mut None);
        assert_eq!(rule.old, r"(?i)^part\.%1$");
        assert_eq!(rule.new, "%1 %2.%3");
        rule.regex = false;
        (rule.old, rule.new) = rule.switch_mode(&mut saved, &mut None);
        assert_eq!(rule.old, r"(?i)^part\.(\d+)$");
        rule.regex = true;
        rule.new = r"cost $$ old \1.cbz".into();
        assert_eq!(rule.use_parent("Series"), r"Series \1.cbz");
    }

    #[test]
    fn repeated_numbered_groups_and_wildcards_keep_their_values_in_both_modes() {
        let r=Rule{old:"시리즈 * %02.%1.%2?".into(),new:"%01 $ %2 %88".into(),..Default::default()};
        let name="시리즈 바다 왼쪽.가.끝권.cbz";
        let expected="가 $ 끝 %88.cbz";
        assert_eq!(r.compile().unwrap().name(name,0),expected);
        let (old,new)=r.switch_mode(&mut None, &mut None);
        assert_eq!(Rule{old,new,regex:true,..r}.compile().unwrap().name(name,0),expected);
    }

    #[test]
    fn names_variables_and_extensions() {
        let p=infer(&["테스트 01권.완결.cbz".into(),"테스트 2권.완결.cbz".into()]);
        assert_eq!(p,"테스트 %1권.완결.cbz");
        let mut r=Rule{old:p,new:"가 %1.cbz".into(),sequence:true,start:7,..Default::default()};
        assert_eq!(r.compile().unwrap().name("테스트 01권.완결.cbz",1),"008_가 01.cbz");
        assert_eq!(r.use_parent("나"),"나 %1.cbz");
        let (old,new)=r.switch_mode(&mut None, &mut None);
        r.old=old;r.new=new;r.regex=true;
        assert_eq!(r.compile().unwrap().name("테스트 01권.완결.cbz",1),"008_가 01.cbz");
        r.new=r"\9".into();
        assert!(r.compile().is_err());
        r.old="[".into();
        assert!(r.compile().is_err());
        let mut r=Rule {old:"a".into(),new:"test$".into(),pad:true,before:false,sequence:true,..Default::default()};
        for digits in 1..=4 {
            r.width=digits;r.digits=digits;
            assert_eq!(r.compile().unwrap().name("A.0002.epub",3),format!("test$.{:0digits$}_{:0digits$}.epub",2,4));
        }
        r.case=true;
        assert_eq!(r.compile().unwrap().name("A.0.epub",0),"A.0000_0001.epub");
        let r=Rule {old:r"(\d+)\.(cbz|zip)$".into(),new:r"권\1.\2".into(),regex:true,..Default::default()};
        assert_eq!(r.compile().unwrap().name("책3.zip",0),"책권3.zip");
    }
}

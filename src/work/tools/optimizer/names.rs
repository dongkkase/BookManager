//! Only compose modern Hangul in the stem. Avoid NFC/NFKC on the entire
//! filename: the original extension and other languages are user data too.
use crate::files::engine;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const LEAD:&str="ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
const VOWEL:&str="ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ";
const TAIL:&str=" ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ";
static HANGUL:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[\x{1100}-\x{1112}][\x{1161}-\x{1175}][\x{11a8}-\x{11c2}]?|[가-힣][\x{11a8}-\x{11c2}]").unwrap());
static RUN:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[ㄱ-ㅣ]+[\x{11a8}-\x{11c2}]*").unwrap());

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Reason {Jamo,Modern,Both}

#[derive(Debug)]
pub(super) struct Suggestion {
    pub name:String,
    pub reason:Reason,
    pub review:bool,
}

pub(super) fn split(name:&str)->(&str,&str) {
    if let Some(i)=name.rfind('.') && i>0 && i+1<name.len() {name.split_at(i)} else {(name,"")}
}

pub(super) fn valid(original:&str,new:&str)->bool {
    let (stem,suffix)=split(new);
    if !engine::valid(new) || suffix!=split(original).1 || stem.trim().is_empty() {return false;}
    let device=new.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let n=device.strip_prefix("LPT").or_else(||device.strip_prefix("COM"));
    !matches!(n,Some("¹"|"²"|"³"))
}

fn pair(a:char,b:char)->Option<char> {
    Some(match (a,b) {
        ('ㅗ','ㅏ')=>'ㅘ',('ㅗ','ㅐ')=>'ㅙ',('ㅗ','ㅣ')=>'ㅚ',('ㅜ','ㅓ')=>'ㅝ',('ㅜ','ㅔ')=>'ㅞ',
        ('ㅜ','ㅣ')=>'ㅟ',('ㅡ','ㅣ')=>'ㅢ',('ㄱ','ㅅ')=>'ㄳ',('ㄴ','ㅈ')=>'ㄵ',('ㄴ','ㅎ')=>'ㄶ',
        ('ㄹ','ㄱ')=>'ㄺ',('ㄹ','ㅁ')=>'ㄻ',('ㄹ','ㅂ')=>'ㄼ',('ㄹ','ㅅ')=>'ㄽ',('ㄹ','ㅌ')=>'ㄾ',
        ('ㄹ','ㅍ')=>'ㄿ',('ㄹ','ㅎ')=>'ㅀ',('ㅂ','ㅅ')=>'ㅄ',
        _=>return None,
    })
}

fn compose(values:&[char])->Option<String> {
    let get=|i:usize|values.get(i).copied().unwrap_or('\0');
    let index=|set:&str,target:char|set.chars().position(|c|c==target).map(|i|i as u32);
    let mut text=String::new();
    let mut i=0;
    while i<values.len() {
        let lead=index(LEAD,get(i))?;
        i+=1;
        let combined=pair(get(i),get(i+1)).filter(|v|VOWEL.contains(*v));
        let vowel=index(VOWEL,combined.unwrap_or(get(i)))?;
        i+=if combined.is_some(){2}else{1};
        let mut tail=0;
        if TAIL.contains(get(i)) && !VOWEL.contains(get(i+1)) {
            let combined=pair(get(i),get(i+1)).filter(|v|TAIL.contains(*v) && !VOWEL.contains(get(i+2)));
            tail=index(TAIL,combined.unwrap_or(get(i)))?;
            i+=if combined.is_some(){2}else{1};
        }
        text.push(char::from_u32(0xac00+(lead*21+vowel)*28+tail)?);
    }
    Some(text)
}

pub(super) fn propose(name:&str,modern:bool,compat:bool)->Option<Suggestion> {
    if name.is_empty() || name.contains(['\0','/','\\']) {return None;}
    let (stem,ext)=split(name);
    let normalized=if modern {
        HANGUL.replace_all(stem,|cap:&regex::Captures|cap[0].nfc().collect::<String>())
    } else {std::borrow::Cow::Borrowed(stem)};
    let mut syllables=0;
    let mut review=false;
    let rebuilt=if compat {
        RUN.replace_all(&normalized,|cap:&regex::Captures|{
            let letters=cap[0].chars().collect::<Vec<_>>();
            if let Some(result)=compose(&letters) {
                syllables+=result.chars().count();
                review|=letters.windows(3).any(|v|v[0]==v[1] && "ㄱㄷㅂㅅㅈ".contains(v[0]) && VOWEL.contains(v[2]));
                result
            } else {
                review|=letters.iter().any(|v|('ㄱ'..='ㅎ').contains(v)) && letters.iter().any(|v|VOWEL.contains(*v));
                cap[0].to_string()
            }
        })
    } else {std::borrow::Cow::Borrowed(normalized.as_ref())};
    if rebuilt==stem {return None;}
    let reason=if normalized==stem {Reason::Jamo} else if syllables>0 {Reason::Both} else {Reason::Modern};
    Some(Suggestion{name:format!("{rebuilt}{ext}"),reason,review:review || syllables==1})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hangul_changes_and_partial_or_ambiguous_runs_do_not_auto_apply() {
        let example="e\u{301} 한글·ㅂㅜㄱㅁㅐㄴㅣㅈㅓ.한";
        let out=propose(example,true,true).unwrap();
        assert_eq!(out.name,"e\u{301} 한글·북매니저.한");
        assert_eq!(out.reason,Reason::Both);
        assert!(!out.review);
        assert_eq!(propose("ㄱㅏㅂㅅㅇㅣ ㅅㅏㄹㅁ.002.TXT",false,true).unwrap().name,"값이 삶.002.TXT");
        assert_eq!(propose("ㄱㅗㅏㅇㅣㄹ",false,true).unwrap().name,"과일");
        assert!(propose("ㄱㅏㄴ.cbz",true,true).unwrap().review);
        assert!(propose("ㄱㅏㄱㄱㅏ.txt",true,true).unwrap().review);
        assert!(propose("ㄱㅏᆫ.abc",true,true).is_none());
        assert!(propose("가ㄱㅏㅏ.txt",true,true).unwrap().review);
        assert!(propose("ㄱㅏㅏ.txt",true,true).is_none());
        assert!(propose("각.abc",false,true).is_none());
        assert_eq!(propose("각 각",true,false).unwrap().name,"각 각");
    }

    #[test]
    fn extensions_and_device_names_cannot_be_changed_by_direct_entry() {
        for name in [" "," .TXT","CON.TXT","lpt².TXT","conin$.TXT","a.txt","a.TXT ","a?.TXT","../a.TXT","b\\c.TXT","a.TXT."] {
            assert!(!valid("a.TXT",name));
        }
        assert!(valid("한.TXT","제목 (완결).TXT"));
        assert!(valid(".설정",".설정2"));
        assert!(!valid("a.TXT",&format!("{}.TXT","a".repeat(252))));
    }
}

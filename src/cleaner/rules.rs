use super::*;

macro_rules! matches_text {
    ($value:expr,$pattern:literal)=>{{
        static RE:LazyLock<Regex>=LazyLock::new(||Regex::new($pattern).unwrap());
        RE.is_match($value)
    }};
}

pub(super) fn space(c:char)->bool {c.is_whitespace() || c=='\u{feff}'}
pub(super) fn word(c:char)->bool {
    if c.is_ascii() {return c.is_ascii_alphanumeric();}
    if ('가'..='힣').contains(&c) {return true;}
    matches_text!(c.encode_utf8(&mut [0;4]),r"[\pL\pN]")
}
pub(super) fn closing(c:char)->Option<char> {
    Some(match c {'"'|'\''=>c,'“'=>'”','‘'=>'’','「'=>'」','『'=>'』',_=>return None})
}
pub(super) fn end_quote(c:char)->bool {"\"'”’」』".contains(c)}
pub(super) fn quote(c:char)->bool {end_quote(c) || closing(c).is_some()}
pub(super) fn sentence(c:char)->bool {".!?。？！…".contains(c)}
pub(super) fn punctuation(c:char)->bool {",;:，、".contains(c)}
pub(super) fn fence(s:&str)->bool {s.trim_start_matches(space).starts_with("\x60\x60\x60")}
pub(super) fn ends(s:&str)->bool {
    s.trim_end_matches(|c|space(c) || "\"'’”」』】)）》〉〕］}".contains(c)).ends_with(sentence)
}
pub(super) fn opening(s:&str)->bool {
    s.trim_start_matches(|c|space(c) || "\"'‘“「『【《〈〔［{(".contains(c))
        .starts_with(|c|"-–—•·※◇◆○●□■▶▷►▸☆★".contains(c))
}
pub(super) fn timeline(s:&str)->bool {
    s.contains('년') && matches_text!(s,r"^\s*[0-9]{1,4}년\s*[0-9]{1,2}월\s*[0-9]{1,2}일\s*[:：]")
}

pub(super) fn heading(s:&str)->bool {
    if matches_text!(s,r"^\s*[-=+_*#~]{3,}\s*[\pL\pN]|(?:^|\s)제?\s*[0-9]+\s*권\s*$") {return true;}
    let trimmed=s.trim_matches(space);
    if trimmed.is_empty() || trimmed.len()>360 || trimmed.encode_utf16().count()>120 {return false;}
    let mut title=Cow::Borrowed(trimmed);
    for (left,right) in [('[',']'),('【','】'),('(',')'),('（','）'),('〈','〉'),('《','》')] {
        if let Some(rest)=trimmed.strip_prefix(left) {
            let Some((first,last))=rest.split_once(right) else {return false;};
            title=Cow::Owned(format!("{} {}",first.trim(),last.trim()));
            break;
        }
    }
    static MARKER:LazyLock<Regex>=LazyLock::new(||Regex::new(
        r"(?i)^((?:제\s*)?[0-9]+\s*(?:권|장|화|회|편)|(?:chapter|episode)\s+[0-9]+|ep\.?\s*[0-9]+|프롤로그|에필로그|서장|종장|외전|머리말|맺음말|후기|prologue|epilogue)(?:$|[\s:：.．\-–—])"
    ).unwrap());
    let title=title.trim();
    let Some(m)=MARKER.captures(title) else {return false;};
    let tail=title[m.get(1).unwrap().end()..].trim_start_matches(|c|space(c) || ":：.．-–—".contains(c));
    if tail.is_empty() {return true;}
    if ends(tail) || m[1].ends_with('회') && matches_text!(tail,r"^(?:초|말)(?:에|부터|까지|\s|$)") {return false;}
    !matches_text!(tail,r"(?:했다|한다|된다|있다|없다|였다|이다|는다|니다|어요|아요|지요|네요)$")
}

pub(super) fn han_phrase(s:&str)->bool {
    matches_text!(s,r#"^["'“‘「『]?[가-힣]+(?:\(\p{Han}+\)|（\p{Han}+）)(?:\s+[가-힣]+(?:\(\p{Han}+\)|（\p{Han}+）))*[.!?。？！…]*["'”’」』]?$"#)
}
fn han_boundary(a:&str,b:&str)->bool {
    matches_text!(a,r"[가-힣]+(?:\(\p{Han}+\)|（\p{Han}+）)$") &&
        matches_text!(b,r"^[가-힣]+(?:\(\p{Han}+\)|（\p{Han}+）)")
}
fn annotation(a:&str,b:&str)->bool {
    a.ends_with(|c|('가'..='힣').contains(&c)) && matches_text!(b,r"^(?:\(\p{Han}+(?:\)|$)|（\p{Han}+(?:）|$))")
}

pub(super) fn decorated(s:&str)->Cow<'_,str> {
    if !s.contains("---") {return Cow::Borrowed(s);}
    let left=s.trim_start_matches(space);
    let right=s.trim_end_matches(space);
    let lead=if left.starts_with("---") {left.len()-left.trim_start_matches('-').len()} else {0};
    let trail=if right.ends_with("---") {right.len()-right.trim_end_matches('-').len()} else {0};
    if lead+trail==0 {return Cow::Borrowed(s);}
    let start=s.len()-left.len();
    let end=right.len();
    let middle=&s[(start+lead).min(end)..(end-trail).max(start+lead)];
    Cow::Owned(format!("{}{middle}{}",&s[..start],&s[end..]))
}

pub(super) fn decoration_start(s:&str)->usize {
    let s=s.trim_start_matches(space);
    if !s.starts_with("---") {return 0;}
    let tail=s.trim_start_matches('-');
    if matches_text!(tail,r"^\s*\pL") {s.len()-tail.len()} else {0}
}

pub(super) fn protected(line:&str,in_fence:bool,parens:bool,han:bool,ignore_ratio:bool)->bool {
    if in_fence || fence(line) {return true;}
    let s=line.trim_matches(space);
    if s.is_empty() {return false;}
    if s.chars().filter(|c|('\u{2500}'..='\u{257f}').contains(c)).nth(1).is_some()
        || matches_text!(s,r"^[-=+_*#~]{4,}$")
        || line.split('\t').filter(|v|!v.trim_matches(space).is_empty()).nth(1).is_some()
        || s.matches(['|','｜']).nth(1).is_some() {return true;}
    if heading(s) || parens && matches_text!(s,r"^[\pL\pN][^()（）]*[)）]") || han && han_phrase(s) {return false;}
    let mut columns=0;
    let mut wide=false;
    let mut count=0;
    let mut visible=0;
    let mut symbols=0;
    let mut single=false;
    for c in s.chars() {
        if space(c) {count+=1;continue;}
        if count==1 {single=true;}
        if count>=2 {columns+=1;}
        wide|=count>=3;
        count=0;
        visible+=c.len_utf16();
        if !word(c) {symbols+=c.len_utf16();}
    }
    if !single && (columns>=2 || wide) {return true;}
    if ignore_ratio || s.starts_with(|c|closing(c).is_some()) && (visible!=symbols ||
        matches_text!(s,r#"^(?:"[^"]*"|'[^']*'|“[^”]*”|‘[^’]*’|「[^」]*」|『[^』]*』)$"#)) {return false;}
    visible>=4 && symbols*100>=visible*55
}

pub(super) fn clean_line<'a>(s:&'a str,opts:Options,protected:bool)->Cow<'a,str> {
    if protected || s.is_empty() {return Cow::Borrowed(s);}
    let s=if opts.trim_leading_whitespace {s.trim_start_matches(space)} else {s};
    if opts.collapse_repeated_spaces {
        static RE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[\s\u{feff}]{2,}").unwrap());
        RE.replace_all(s," ")
    } else {Cow::Borrowed(s)}
}

pub(super) fn join(a:&str,b:&str,han:bool,wrapped:bool)->bool {
    let a=a.trim_end_matches(space);
    let b=b.trim_start_matches(space);
    if a.is_empty() || b.is_empty() || timeline(a) || timeline(b) || heading(a) || heading(b) || ends(a) || opening(b) {return false;}
    if wrapped {return !a.ends_with(end_quote) && (b.starts_with(word) || annotation(a,b));}
    if han && han_boundary(a,b) || annotation(a,b) {return true;}
    if matches_text!(a,r"[\pL\pN][)）]+$") &&
        matches_text!(b,r"^(?:은|는|이|가|을|를|의|와|과|에|에서|에게|으로|로|도|만|부터|까지)(?:\s|[.,!?。？！…]|$)") {return true;}
    a.ends_with(|c|word(c) || punctuation(c)) && b.starts_with(word)
}

pub(super) fn separator(a:&str,b:&str,mode:Join,original_space:bool,quoted:bool)->&'static str {
    let (Some(last),Some(first))=(a.chars().next_back(),b.chars().next()) else {return "";};
    if space(last) || space(first) {return "";}
    if quoted && !a.trim().chars().all(|c|closing(c).is_some()) &&
        !matches_text!(b.trim(),r#"^["'”’」』]+[.!?。？！…]*$"#) {return " ";}
    if han_boundary(a,b) || punctuation(last) && word(first) {return " ";}
    if word(first) && word(last) {
        let han=|c:char|matches_text!(c.encode_utf8(&mut [0;4]),r"\p{Han}");
        if original_space || mode!=Join::Word && !(han(last) && han(first)) {return " ";}
    }
    ""
}

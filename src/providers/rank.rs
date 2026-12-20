use super::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static PREFIX:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"^\s*(?:\[[^\]]*\]|\([^)]*\)|【[^】]*】|（[^）]*）|〈[^〉]*〉)\s*").unwrap());
static QUALIFIER:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)\s*(?:[\[(（【]\s*)?(?:완결|完結|complete(?:d)?|전자책|e-?book)\s*(?:[\])）】])?\s*$").unwrap());
static DECORATION:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)[\[(（【]\s*(?:완결|완전판|개정판|개정본|단행본|연재|전자책|합본|세트|특별판|소장판|컬러판|完結|complete(?:d)?|e-?book)\s*[\])）】]").unwrap());
static VOLUME:LazyLock<Regex>=LazyLock::new(||{
    let num=r"\d+(?:\.\d+)?";
    let sep=r"\s*[~～〜\-–—]\s*";
    let unit=r"[권화회巻話]";
    Regex::new(&format!(r"(?i)\s*(?:[제第]?\s*{num}(?:\s*{unit}?{sep}[제第]?\s*{num})?\s*{unit}|(?:vol(?:ume)?|v|ch(?:apter)?|ep(?:isode)?)\.?\s*#?\s*{num}(?:{sep}{num})?)\s*$")).unwrap()
});
static BARE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\s+\d+(?:\.\d+)?\s*$").unwrap());
static EXTRA:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"[\[(（【]\s*(외전|번외편?|스핀오프|특별편?|단편)\s*[\])）】]").unwrap());

fn strip(text:&str)->String {
    let mut value=text.trim();
    while let Some(marker)=PREFIX.find(value) {
        let next=value[marker.end()..].trim();
        if next.is_empty() {break;}
        value=next;
    }
    value.to_owned()
}

fn comparable(text:&str)->String {
    normalized(text).chars().filter(|c|c.is_alphanumeric()).collect()
}

fn series(text:&str,term:&str,query:bool)->String {
    let mut value=text.trim();
    for _ in 0..4 {
        let mut next=value;
        for pattern in [&*QUALIFIER,&*VOLUME] {
            if let Some(end)=pattern.find(next) {next=next[..end.start()].trim_end();}
        }
        if let Some(n)=BARE.find(next) {
            let stem=next[..n.start()].trim_end();
            if query || (!term.is_empty() && comparable(stem)==comparable(term)) {next=stem;}
        }
        if next.is_empty() || next==value {break;}
        value=next;
    }
    let result=value.trim_end_matches(|c:char|c.is_whitespace() || "-–—:·,;".contains(c));
    if result.is_empty() {text.to_owned()} else {result.to_owned()}
}

pub fn query_title(text:&str)->String {
    let text=text.nfc().collect::<String>();
    let value=EXTRA.replace_all(&text," $1 ").split_whitespace().collect::<Vec<_>>().join(" ");
    series(&strip(&value),"",true)
}

fn distance(left:&str,right:&str)->u32 {
    let a=left.chars().collect::<Vec<_>>();
    let b=right.chars().collect::<Vec<_>>();
    let n=a.len().max(b.len());
    if n==0 || n>160 || a.len().abs_diff(b.len())>n*2/5 {return 0;}
    let mut cost=(0..=b.len()).collect::<Vec<_>>();
    for (i,c) in a.iter().enumerate() {
        let mut previous=cost[0];
        cost[0]=i+1;
        for (j,d) in b.iter().enumerate() {
            let old=cost[j+1];
            cost[j+1]=(previous+usize::from(c!=d)).min(old.min(cost[j])+1);
            previous=old;
        }
    }
    let edits=cost[b.len()];
    if edits>n*2/5 {0} else {200_000+((n-edits)*10_000/n) as u32}
}

fn core(title:&str,term:&str)->String {comparable(&series(&DECORATION.replace_all(title,""),term,false))}

pub(super) fn rank(items:&mut [Hit],term:&str) {
    let text=comparable(term);
    if text.is_empty() {return;}
    let base=core(term,&text);
    let base=if base.is_empty() {&text} else {&base};
    items.sort_by_cached_key(|item|{
        let mut best=0;
        for (i,title) in [get(&item.fields,"series"),&item.title,get(&item.fields,"title")]
            .into_iter().chain(item.aliases.iter().map(String::as_str)).take(24).enumerate() {
            if title.is_empty() {continue;}
            let title=title.chars().take(2048).collect::<String>();
            let value=comparable(&title);
            if value==text && i!=0 {best=500_000;break;}
            let short=core(&title,base);
            let v=if short.is_empty() {&value} else {&short};
            if v.is_empty() {continue;}
            let score=if v==base || value==text {400_000}
            else if v.contains(base) || base.contains(v) {
                let (a,b)=(v.chars().count(),base.chars().count());
                300_000+(10_000*a.min(b)/a.max(b)) as u32
            } else {distance(v,base)};
            best=best.max(score);
        }
        std::cmp::Reverse(best)
    });
}

fn language(title:&str)->Key {
    let term=query_title(&title.nfkc().collect::<String>());
    if term.chars().any(|c|matches!(c,'가'..='힣'|'\u{1100}'..='\u{11ff}')) {"ko"}
    else if term.chars().any(|c|matches!(c,'\u{3040}'..='\u{30ff}')) {"ja"}
    else if term.chars().any(|c|matches!(c,'\u{3400}'..='\u{9fff}')) {"zh"}
    else if term.chars().any(|c|c.is_ascii_alphabetic()) {"en"}
    else {""}
}

pub(super) fn edits(hit:&Hit,media:Media,term:&str,policy:&Policy,manual:bool)->Fields {
    let source=&hit.fields;
    let mut data=Fields::new();
    for k in media.keys() {
        let raw=get(source,k).trim();
        let value=match k {
            "title"=>strip(raw),
            "series"=>series(&strip(raw),&query_title(term),false),
            "summary"=>raw.trim_start_matches("<책소개>").trim().replace("\n\n\n","\n\n"),
            "genre"|"tags"=>policy.filter(media).clean_tags(raw,&policy.rules),
            "number" if media==Media::Text && raw.is_empty()=>get(source,"volume_count").to_string(),
            "manga" if manual && raw.is_empty()=>"YesAndRightToLeft".into(),
            "language" if manual && raw.is_empty()=>language(if get(source,"title").is_empty() {&hit.title} else {get(source,"title")}).to_string(),
            "age_rating"=>crate::publication::metadata::comic_age(raw).to_owned(),
            _=>raw.to_string(),
        };
        if !value.is_empty() {data.insert(k,value);}
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_lookups_order_exact_then_series_contains_and_keep_equal_results_stable() {
        let mut items=["해변에서","[완결] 해변 2권","해변","바다", "해변에서"].map(|s|Hit::new(Provider::Ridi,s));
        items[3].aliases.push("해변".into());
        rank(&mut items,"해변");
        assert_eq!(items.map(|h|h.title),["해변","바다","[완결] 해변 2권","해변에서","해변에서"]);
        assert_eq!(query_title("[연재] 창가 (외전) 02권 (완결)"),"창가 외전");
        assert_eq!(language("月のしずく 2권"),"ja");
        assert_eq!(language("三國志"),"zh");
        assert_eq!(language("[완결] Fine"),"en");
    }

    #[test]
    fn search_application_infers_defaults_only_for_manual_selection() {
        let mut hit=Hit::new(Provider::Ridi,"[개정판] 오후 2권");
        hit.put("series","[개정판] 오후 2");
        hit.put("volume_count","3");
        let p=Policy::default();
        let f=hit.edits(Media::Comic,"오후",&p,true);
        assert_eq!(f["title"],"오후 2권");
        assert_eq!(f["series"],"오후");
        assert_eq!(f["language"],"ko");
        assert_eq!(f["manga"],"YesAndRightToLeft");
        let f=hit.edits(Media::Comic,"오후",&p,false);
        assert!(!f.contains_key("language") && !f.contains_key("manga"));
        assert_eq!(hit.edits(Media::Text,"오후",&p,true)["number"],"3");
    }
}

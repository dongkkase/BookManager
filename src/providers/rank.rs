use super::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static PREFIX:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"^\s*(?:\[[^\]]*\]|\([^)]*\)|【[^】]*】|（[^）]*）|〈[^〉]*〉)\s*").unwrap());
static QUALIFIER:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)\s*(?:[\[(（【]\s*)?(?:완결|完結|\bcomplete(?:d)?|전자책|\be-?book)\s*(?:[\])）】])?\s*$").unwrap());
static DECORATION:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"(?i)[\[(（【]\s*(?:완결|완전판|개정판|개정본|단행본|연재|전자책|합본|세트|특별판|소장판|컬러판|完結|complete(?:d)?|e-?book)\s*[\])）】]").unwrap());
static VOLUME:LazyLock<Regex>=LazyLock::new(||{
    let num=r"\d+(?:\.\d+)?";
    let sep=r"\s*[~～〜\-–—]\s*";
    let unit=r"[권화회巻話]";
    Regex::new(&format!(r"(?i)\s*(?:[제第]?\s*{num}(?:\s*{unit}?{sep}[제第]?\s*{num})?\s*{unit}|\b(?:vol(?:ume)?|v|ch(?:apter)?|ep(?:isode)?)\.?\s*#?\s*{num}(?:{sep}{num})?)\s*$")).unwrap()
});
static BARE:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\s+\d+(?:\.\d+)?\s*$").unwrap());
static SEARCH_SUFFIX:LazyLock<Regex>=LazyLock::new(||{
    let number=r"[제第]?\s*\d+(?:[.．]\d+)?";
    let unit=r"[권화회편巻話]";
    let end=r"(?:완결|완|完結|完|complete(?:d)?|전자책|e-?book)";
    let range=format!(r"{number}\s*{unit}?\s*[~～〜\-–—]\s*{number}\s*{unit}?");
    let volume=r"(?:vol(?:ume)?|v|ch(?:apter)?|ep(?:isode)?)\.?\s*#?\s*\d+(?:\.\d+)?";
    Regex::new(&format!(r"(?i)(?:\s+|\s*[\[(（【]\s*)(?:{range}|{number}\s*{unit}|{volume}|{end})\s*[\])）】]?\s*$")).unwrap()
});
static EXTRA:LazyLock<Regex>=LazyLock::new(||Regex::new(
    r"[\[(（【]\s*(외전|번외편?|스핀오프|특별편?|단편)\s*[\])）】]").unwrap());

fn strip(text:&str)->String {
    let normalized=text.nfc().collect::<String>();
    let mut value=normalized.trim();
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

fn series(text:&str,term:&str)->String {
    let mut value=text.trim();
    for _ in 0..4 {
        let mut next=value;
        for pattern in [&*QUALIFIER,&*VOLUME] {
            if let Some(end)=pattern.find(next) {next=next[..end.start()].trim_end();}
        }
        if let Some(n)=BARE.find(next) {
            let stem=next[..n.start()].trim_end();
            if !term.is_empty() && comparable(stem)==comparable(term) {next=stem;}
        }
        if next.is_empty() || next==value {break;}
        value=next;
    }
    if value!=text.trim() {
        let stem=value.trim_end_matches([',',';']).trim_end();
        let stem=stem.strip_suffix(['-','–','—',':','·']).filter(|s|s.ends_with(char::is_whitespace)).unwrap_or(stem);
        if !stem.is_empty() {return stem.trim_end().to_owned();}
    }
    value.to_owned()
}

pub fn query_title(text:&str)->String {
    let text=text.nfc().collect::<String>();
    let value=EXTRA.replace_all(&text," $1 ").split_whitespace().collect::<Vec<_>>().join(" ");
    let title=strip(&value);
    let mut query=title.as_str();
    for _ in 0..8 {
        let suffix=SEARCH_SUFFIX.find(query).into_iter().chain(VOLUME.find(query)).min_by_key(|m|m.start());
        let Some(suffix)=suffix else {break;};
        let stem=query[..suffix.start()].trim_end();
        if stem.is_empty() {break;}
        query=stem;
    }
    query.to_owned()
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

fn core(title:&str,term:&str)->String {comparable(&series(&DECORATION.replace_all(title,""),term))}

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
    static HANGUL:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\p{Hangul}").unwrap());
    static KANA:LazyLock<Regex>=LazyLock::new(||Regex::new(r"[\p{Hiragana}\p{Katakana}]").unwrap());
    static HAN:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\p{Han}").unwrap());
    static LATIN:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^[\p{Latin}\P{Letter}]*\p{Latin}[\p{Latin}\P{Letter}]*$").unwrap());
    let text=title.nfkc().collect::<String>();
    let term=series(&query_title(&text),"");
    if PREFIX.find(&term).is_some_and(|v|v.end()==term.len()) {return "";}
    let (ko,ja)=(HANGUL.is_match(&term),KANA.is_match(&term));
    if ko && ja {""}
    else if ko {"ko"}
    else if ja {"ja"}
    else if HAN.is_match(&term) {"zh"}
    else if LATIN.is_match(&term) {"en"}
    else {""}
}

pub(super) fn edits(hit:&Hit,media:Media,term:&str,policy:&Policy,manual:bool)->Fields {
    let source=&hit.fields;
    let mut data=Fields::new();
    for k in media.keys() {
        let raw=get(source,k).trim();
        let value=match k {
            "title"=>strip(raw),
            "series"=>series(&strip(first(&[raw,get(source,"title"),&hit.title])),&query_title(term)),
            "format" if raw.is_empty()=>match hit.provider {
                Provider::Vine=>"Comic",
                Provider::Kmas=>"Webtoon",
                _=>"Manga",
            }.to_owned(),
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
    fn search_title_distinguishes_chapter_ranges_from_titles_containing_numbers() {
        for suffix in ["1-551","1-551 완결","001~551화 [완]","1～551 完","제1화–제551화 (완결)",
            "1권-5권","(1-551 완)","[1-551] [완결]","완결 1-551","551화","제12권","Vol. 12","Chapter 551"] {
            let title=format!("[작가] 전지적 독자 시점 {suffix}");
            assert_eq!(query_title(&title.nfd().collect::<String>()),"전지적 독자 시점","{suffix}");
        }
        for title in ["아이실드 21","작품명 시즌2","작품명 외전","1984","1Q84","22-11-63","86 -에이티식스-",
            "제3인류","0.5인분의 연인","1-551","미완","완","20세기 소년","Incomplete","The Notebook","REV2"] {
            assert_eq!(query_title(title),title);
            assert_eq!(series(title,title),title);
        }
        assert_eq!(query_title("[작가] (외전) 작품명 1-10 완"),"외전 작품명");
        assert_eq!(query_title("작품명12권"),"작품명");
        assert_eq!(query_title("漫画第12巻"),"漫画");
        assert_eq!(query_title("Series Vol. 1-3"),"Series");
        assert_eq!(series("Example Series, Vol. 3",""),"Example Series");
        assert_eq!(series("아이실드 21 3","아이실드 21"),"아이실드 21");
    }

    #[test]
    fn language_uses_the_clean_title_and_leaves_ambiguous_scripts_alone() {
        for (title,expected) in [("[코믹] NARUTO 1권 완결","en"),("NARUTO (1권) (완결)","en"),("NARUTO1권","en"),
            ("나 혼자 Level Up","ko"),("三体 1권 전자책","zh"),("ﾄﾞﾗｺﾞﾝﾎﾞｰﾙ 第１巻","ja"),("Été","en"),
            ("한글 カナ",""),("Hello Привет",""),("1984",""),("[코믹]","")] {
            assert_eq!(language(title),expected,"{title}");
        }
    }

    #[test]
    fn fills_legacy_series_and_comic_format_only_in_applicable_fields() {
        let policy=Policy::default();
        for (provider,format) in [(Provider::OpenLibrary,"Manga"),(Provider::Kmas,"Webtoon"),(Provider::Vine,"Comic")] {
            let mut item=Hit::new(provider,"[개정판] 바람 제3권");
            let comic=item.edits(Media::Comic,"바람",&policy,true);
            assert_eq!((&*comic["series"],&*comic["format"]),("바람",format));
            item.put("series","사계절");
            item.put("format","Omnibus");
            assert_eq!(item.edits(Media::Comic,"바람",&policy,false)["format"],"Omnibus");
            for media in [Media::Text,Media::Book,Media::Audio] {
                let fields=item.edits(media,"바람",&policy,true);
                assert_eq!(fields["series"],"사계절");
                assert!(!fields.contains_key("format"));
            }
            assert!(!item.edits(Media::Pdf,"바람",&policy,true).contains_key("series"));
        }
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

//! Alternative local image references in converted XHTML. No URL is fetched.
use scraper::ElementRef;

fn candidates<T>(el:ElementRef<'_>,accept:&mut impl FnMut(&str)->Option<T>)->Option<T> {
    let src=el.attr("src").map(str::trim);
    // A tiny data URI commonly stands in for a lazy image until the page script runs.
    let placeholder=src.filter(|s|s.get(..5).is_some_and(|p|p.eq_ignore_ascii_case("data:")));
    let attrs=["href","xlink:href","data-src","data-original","data-href","data-lazy-src"];
    for raw in src.filter(|_|placeholder.is_none()).into_iter()
        .chain(attrs.iter().filter_map(|a|el.attr(a)))
        .chain(el.value().attrs().find_map(|(k,v)|(k=="href" && el.attr("href").is_none()).then_some(v))) {
        let raw=raw.trim();
        if !raw.is_empty() && let Some(found)=accept(raw) {return Some(found);}
    }
    for attr in ["srcset","data-srcset"] {
        let Some(mut set)=el.attr(attr).filter(|s|s.len()<=16*1024) else {continue;};
        for _ in 0..16 {
            set=set.trim_start_matches(|c:char|c.is_ascii_whitespace() || c==',');
            if set.is_empty() {break;}
            // A data URI contains a comma. Do not parse its payload as a ZIP path.
            let data=set.get(..5).is_some_and(|s|s.eq_ignore_ascii_case("data:"));
            let end=set.find(|c:char|c.is_ascii_whitespace() || (!data && c==',')).unwrap_or(set.len());
            let raw=&set[..end];
            if let Some(found)=accept(raw.trim_end_matches(',')) {return Some(found);}
            if raw.ends_with(',') {set=&set[end..];continue;}
            let Some((_,rest))=set[end..].split_once(',') else {break;};
            set=rest;
        }
    }
    placeholder.and_then(accept)
}

pub(super) fn first<T>(el:ElementRef<'_>,mut accept:impl FnMut(&str)->Option<T>)->Option<T> {
    if el.value().name()=="img" && el.parent().and_then(ElementRef::wrap)
        .is_some_and(|e|e.value().name()=="picture") {
        let sources=el.prev_siblings().take(32).filter_map(ElementRef::wrap)
            .filter(|e|e.value().name()=="source" && e.attr("media").is_none_or(|v|matches!(v.trim(),"all"|"screen"|"")))
            .collect::<Vec<_>>();
        for source in sources.into_iter().rev() {
            if let Some(found)=candidates(source,&mut accept) {return Some(found);}
        }
    }
    candidates(el,&mut accept)
}

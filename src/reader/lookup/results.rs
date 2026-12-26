//! Only a confirmed selection is sent. Render plain text from the chosen
//! public page without loading its scripts, frames, cookies or subresources.
use super::Provider;
use crate::net;
use scraper::{Html,Selector};

pub(super) fn read(provider:Provider,value:&str,cancel:&super::AtomicBool)->Vec<String> {
    if provider==Provider::DeepL || cancel.load(super::Ordering::Acquire) {return vec![];}
    if provider==Provider::Translate {
        return crate::providers::ai::reader_translation(value,super::language(),cancel)
            .ok().filter(|s|!s.trim().is_empty()).map(|s|s.chars().take(12_000).collect()).into_iter().collect();
    }
    let Some(url)=provider.url(value) else {return vec![];};
    let Ok(data)=net::get(&url,&[provider.host()],2*1024*1024) else {return vec![];};
    if cancel.load(super::Ordering::Acquire) {return vec![];}
    let Ok(markup)=std::str::from_utf8(&data) else {return vec![];};
    extract(provider,markup)
}

fn extract(provider:Provider,markup:&str)->Vec<String> {
    let pattern=match provider {
        Provider::Wiki=>".mw-parser-output > p, .mw-parser-output > section > p, .mw-search-result-heading, .searchresult",
        Provider::Naver=>".component_entry .row, .entry_search_word .mean, .mean_list li, .dic_area .txt_box",
        Provider::Google|Provider::Define=>"#search h3, #search [data-sncf], .result .snippet, [data-dobid='dfn']",
        Provider::Translate=>".result-container, [data-result-index] .translation",
        Provider::DeepL=>return vec![],
    };
    let Ok(selector)=Selector::parse(pattern) else {return vec![];};
    let doc=Html::parse_document(markup);
    let mut output=Vec::new();
    let mut budget=12_000;
    for node in doc.select(&selector).take(80) {
        if budget==0 || output.len()>=24 {break;}
        let mut line=String::new();
        for item in node.descendants().take(2048) {
            let Some(fragment)=item.value().as_text() else {continue;};
            if item.ancestors().any(|parent|parent.value().as_element().is_some_and(|el|{
                matches!(el.name(),"script"|"style"|"noscript"|"iframe"|"template"|"svg"|"form"|"button")
                    || el.attr("hidden").is_some() || el.attr("aria-hidden")==Some("true")
            })) {continue;}
            line.extend(fragment.chars().filter(|c|!c.is_control() || c.is_whitespace()).take(2400));
            if line.len()>=7200 {break;}
        }
        let text=line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(budget.min(1800)).collect::<String>();
        if !text.is_empty() && !output.contains(&text) {
            budget-=text.chars().count();
            output.push(text);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extract_only_supported_text_without_executing_active_content() {
        let wiki=r#"<div class="mw-parser-output"><p>배는 <b>바다</b>로 간다.<script>secret</script></p>
            <p hidden>hidden</p><p>바람 <a href="https://example.invalid">소리</a></p></div>"#;
        assert_eq!(extract(Provider::Wiki,wiki),["배는 바다로 간다.","바람 소리"]);
        assert!(extract(Provider::Google,wiki).is_empty());
        assert!(extract(Provider::DeepL,"<p>no static content</p>").is_empty());
        assert_eq!(extract(Provider::Translate,"<div class='result-container'>A &amp; B</div>"),["A & B"]);
        let large="<div id='search'><h3>바다</h3><div data-sncf>맑음</div></div>".repeat(100);
        assert_eq!(extract(Provider::Google,&large),["바다","맑음"]);
        assert_eq!(extract(Provider::Define,"<div data-dobid='dfn'>사전</div>"),["사전"]);
        assert_eq!(extract(Provider::Naver,"<ul class='mean_list'><li>하늘</li></ul>"),["하늘"]);
    }
}

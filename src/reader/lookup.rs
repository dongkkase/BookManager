//! Selection actions stay local until the user explicitly opens a provider.
use percent_encoding::{utf8_percent_encode,NON_ALPHANUMERIC};
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};

fn language()->&'static str {
    crate::interface::LANGUAGES.get(crate::interface::current()).map_or("ko",|v|v.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lookup {
    Menu, Search, Dictionary, Translation, Preview(Provider),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Provider {
    Google, Define, Naver, Wiki, Translate, DeepL,
}

// Keep the original bytes for locating the passage after reflow. The selection
// tools display a single line and use UTF-16 lengths for excerpts and queries.
pub(super) fn plain_text(text: &str, limit: usize) -> String {
    let mut result = String::with_capacity(text.len().min(limit));
    let mut units = 0;
    for word in text.split_whitespace() {
        if units >= limit { break; }
        if units != 0 {
            result.push(' ');
            units += 1;
        }
        for ch in word.chars() {
            units += ch.len_utf16();
            if units > limit { return result; }
            result.push(ch);
        }
    }
    result
}

pub(super) fn query(text: &str) -> String {
    plain_text(text, 1800)
}

impl Provider {
    pub(super) fn host(self) -> &'static str {
        match self {
            Self::Google | Self::Define => "www.google.com",
            Self::Naver => "dict.naver.com",
            Self::Wiki => match language() {"en"=>"en.wikipedia.org","ja"=>"ja.wikipedia.org",_=>"ko.wikipedia.org"},
            Self::Translate => "translate.google.com",
            Self::DeepL => "www.deepl.com",
        }
    }

    pub(super) fn url(self, text: &str) -> Option<String> {
        let value = query(text);
        if value.is_empty() { return None; }
        let encoded = utf8_percent_encode(&value, NON_ALPHANUMERIC);
        let lang=language();
        let path = match self {
            Self::Google => format!("search?q={encoded}"),
            Self::Define => format!("search?q=define%3A{encoded}"),
            Self::Naver => format!("search.dict?query={encoded}"),
            Self::Wiki => format!("w/index.php?search={encoded}"),
            Self::Translate => format!("?sl=auto&tl={lang}&text={encoded}&op=translate"),
            Self::DeepL => format!("translator#auto/{lang}/{encoded}"),
        };
        Some(format!("https://{}/{path}",self.host()))
    }
}

impl Lookup {
    pub(super) fn tool_index(self) -> Option<usize> {
        match self {
            Self::Search => Some(2),
            Self::Dictionary => Some(3),
            Self::Translation => Some(4),
            _ => None,
        }
    }

    pub(super) fn choice_index(self) -> Option<usize> {
        match self {
            Self::Preview(Provider::Naver | Provider::Translate) => Some(0),
            Self::Preview(Provider::Google | Provider::Define | Provider::DeepL) => Some(1),
            Self::Preview(Provider::Wiki) => Some(2),
            _ => None,
        }
    }

    pub(super) fn parent(self) -> Option<Self> {
        match self {
            Self::Menu => None,
            Self::Preview(Provider::Google) => Some(Self::Search),
            Self::Preview(Provider::Naver|Provider::Define|Provider::Wiki) => Some(Self::Dictionary),
            Self::Preview(Provider::Translate|Provider::DeepL) => Some(Self::Translation),
            _ => Some(Self::Menu),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_collapse_whitespace_without_splitting_supplementary_characters() {
        let text = "\n  문장\t \u{a0}두 줄\n다음  ";
        assert_eq!(super::plain_text(text, usize::MAX), "문장 두 줄 다음");
        assert_eq!(super::plain_text("A𠮷B", 2), "A");
        assert_eq!(super::plain_text("A𠮷B", 3), "A𠮷");
        assert_eq!(super::plain_text("  \t", 120), "");
    }

    #[test]
    fn lookup_language_and_permission_are_bound_to_the_open_sheet() {
        for (id,lang) in [(0,"ko"),(1,"en"),(2,"ja")] {
            crate::interface::with_language(id,||{
                let text="A B/一?한글";
                assert_eq!(Provider::Wiki.host(),format!("{lang}.wikipedia.org"));
                assert!(Provider::Wiki.url(text).unwrap().starts_with(&format!("https://{lang}.wikipedia.org/w/")));
                assert!(Provider::DeepL.url(text).unwrap().contains(&format!("#auto/{lang}/A%20B%2F")));
                assert!(Provider::Translate.url(text).unwrap().contains(&format!("&tl={lang}&text=A%20B%2F")));
                assert_eq!(Provider::Naver.host(),"dict.naver.com");
            });
        }
        let cancel=Arc::new(AtomicBool::new(false));
        let mut sheet=Sheet{state:State::Pending,cancel:Some(cancel.clone()),..Sheet::default()};
        let token=sheet.request;
        sheet.clear();
        assert!(cancel.load(Ordering::Acquire));
        assert_ne!(sheet.request,token);
        assert!(matches!(sheet.state,State::Preview));
        assert!(results::read(Provider::Translate,"A",&cancel).is_empty());
    }

    #[test]
    fn links_escape_selection_once_and_keep_the_original_hosts() {
        assert_eq!(Provider::Naver.url("\n  가  #/  & ").unwrap(),
            "https://dict.naver.com/search.dict?query=%EA%B0%80%20%23%2F%20%26");
        assert_eq!(Provider::DeepL.url(" \t \n "),None);
        assert_eq!(query(&"가".repeat(1802)).chars().count(),1800);
        assert_eq!(query(&("a".repeat(1799)+"𠀀")).len(),1799);
        for provider in [Provider::Google,Provider::Define,Provider::Naver,Provider::Wiki,Provider::Translate,Provider::DeepL] {
            assert!(provider.url("a?x=#b").unwrap().contains("a%3Fx%3D%23b"));
        }
        assert_eq!(Lookup::Preview(Provider::Translate).parent(),Some(Lookup::Translation));
        assert_eq!(Lookup::Preview(Provider::Wiki).parent(),Some(Lookup::Dictionary));
    }
}

mod results;

#[derive(Default)]
pub(super) struct Sheet {
    pub state:State,
    pub(super) dismissed_choices: Option<usize>,
    pub(super) range_replaced: bool,
    request:u64,
    owner:Option<(Provider,usize,super::Selection)>,
    cancel:Option<Arc<AtomicBool>>,
}

#[derive(Default)]
pub(super) enum State {
    #[default]
    Preview,Pending,Failed,Ready(Vec<String>),
}

impl Provider {
    pub(super) fn title(self)->&'static str {
        match self {
            Self::Google=>"구글 검색",Self::Define=>"Google 사전",Self::Naver=>"Naver 사전",
            Self::Wiki=>"위키피디아",Self::Translate=>"Google 번역",Self::DeepL=>"DeepL 번역",
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {self.cancel();}
}

impl Sheet {
    fn cancel(&mut self) {
        if let Some(flag)=self.cancel.take() {flag.store(true,Ordering::Release);}
    }

    pub(super) fn clear(&mut self) {
        self.cancel();
        self.dismissed_choices = None;
        self.owner=None;
        self.request=self.request.wrapping_add(1);
        self.state=State::Preview;
    }
}

impl super::Reader {
    pub(super) fn sync_lookup(&mut self) {
        if let Some((provider,locale,selection))=self.lookup.owner
            && (self.panel!=super::Panel::Selection(Lookup::Preview(provider))
                || self.selection!=Some(selection) || crate::interface::current()!=locale) {
            self.lookup.clear();
        }
    }

    pub(super) fn lookup_text(&mut self,cx:&mut gpui::Context<Self>) {
        use gpui::AppContext;
        let super::Panel::Selection(Lookup::Preview(provider))=self.panel else {return;};
        if provider==Provider::DeepL || matches!(self.lookup.state,State::Pending) {return;}
        let Some(selection)=self.selection else {return;};
        let Some((_,_,_,text))=self.selected() else {return;};
        let text=query(&text);
        if text.is_empty() {return;}
        self.lookup.clear();
        let token=self.lookup.request;
        let locale=crate::interface::current();
        let cancel=Arc::new(AtomicBool::new(false));
        self.lookup.owner=Some((provider,locale,selection));
        self.lookup.cancel=Some(cancel.clone());
        self.lookup.state=State::Pending;
        self.panel_scroll=gpui::ScrollHandle::new();
        let automated=self.automated;
        let operation=cx.background_spawn(async move {
            if automated {
                return if provider==Provider::Translate {vec!["번역 결과 예시".into()]}else{vec![]};
            }
            crate::interface::with_language(locale,||results::read(provider,&text,&cancel))
        });
        cx.spawn(async move |view,cx|{
            let entries=operation.await;
            let _=view.update(cx,|reader,cx|{
                reader.sync_lookup();
                if token!=reader.lookup.request || reader.panel!=super::Panel::Selection(Lookup::Preview(provider)) {return;}
                reader.lookup.cancel=None;
                reader.lookup.state=if entries.is_empty() {State::Failed}else{State::Ready(entries)};
                cx.notify();
            });
        }).detach();
    }
}

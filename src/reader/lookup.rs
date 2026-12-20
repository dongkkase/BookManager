//! Selection actions stay local until the user explicitly opens a provider.
use percent_encoding::{utf8_percent_encode,NON_ALPHANUMERIC};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lookup {
    Menu, Dictionary, Translation, Preview(Provider),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Provider {
    Google, Define, Naver, Wiki, Translate, DeepL,
}

pub(super) fn query(text: &str) -> String {
    let mut units = 0;
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take_while(|ch| {
        units += ch.len_utf16();
        units <= 1800
    }).collect()
}

impl Provider {
    pub(super) fn host(self) -> &'static str {
        match self {
            Self::Google | Self::Define => "www.google.com",
            Self::Naver => "dict.naver.com",
            Self::Wiki => "ko.wikipedia.org",
            Self::Translate => "translate.google.com",
            Self::DeepL => "www.deepl.com",
        }
    }

    pub(super) fn url(self, text: &str) -> Option<String> {
        let value = query(text);
        if value.is_empty() { return None; }
        let encoded = utf8_percent_encode(&value, NON_ALPHANUMERIC);
        let path = match self {
            Self::Google => format!("search?q={encoded}"),
            Self::Define => format!("search?q=define%3A{encoded}"),
            Self::Naver => format!("search.dict?query={encoded}"),
            Self::Wiki => format!("w/index.php?search={encoded}"),
            Self::Translate => format!("?sl=auto&tl=ko&text={encoded}&op=translate"),
            Self::DeepL => format!("translator#auto/ko/{encoded}"),
        };
        Some(format!("https://{}/{path}",self.host()))
    }
}

impl Lookup {
    pub(super) fn parent(self) -> Option<Self> {
        match self {
            Self::Menu => None,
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

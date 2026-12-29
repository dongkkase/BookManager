//! The folder list uses Korean numeric ordering even when the interface is in
//! another language. The folder rail and genre choices use the system language.
//! Other filters, author groups and annotations follow the app. Resolve before a Rayon job.
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences, options::{CollatorOptions, Strength},
    preferences::CollationNumericOrdering};
use icu_locale_core::{Locale, locale};
use std::{cmp::Ordering, sync::LazyLock};
use unicode_script::{Script, UnicodeScript};

pub(crate) struct Names {
    pub lexical: CollatorBorrowed<'static>,
    pub numeric: CollatorBorrowed<'static>,
    pub base: CollatorBorrowed<'static>,
}

pub(crate) static KOREAN: LazyLock<Names> = LazyLock::new(|| Names::new(locale!("ko")));
static ENGLISH: LazyLock<Names> = LazyLock::new(|| Names::new(locale!("en")));
static JAPANESE: LazyLock<Names> = LazyLock::new(|| Names::new(locale!("ja")));

pub(crate) fn current() -> &'static Names {
    match super::current() {
        1 => &ENGLISH,
        2 => &JAPANESE,
        _ => &KOREAN,
    }
}

#[cfg(target_os = "macos")]
fn preferred_language() -> Option<String> {
    objc2_foundation::NSLocale::preferredLanguages().firstObject().map(|name| name.to_string())
}

#[cfg(windows)]
fn preferred_language() -> Option<String> {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut name = [0u16; 85];
    // The default sort ID is zero, so the UI language ID is also its LCID.
    let count = unsafe {
        LCIDToLocaleName(GetUserDefaultUILanguage().into(), name.as_mut_ptr(), name.len() as i32, 0)
    };
    (count > 1).then(|| String::from_utf16_lossy(&name[..count as usize - 1]))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn preferred_language() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter()
        .filter_map(|key| std::env::var(key).ok()).find(|name| !name.is_empty())
        .map(|name| name.split('.').next().unwrap_or_default().replace('_', "-"))
}

static SYSTEM_LOCALE: LazyLock<Option<Locale>> = LazyLock::new(|| preferred_language()?.parse().ok());

pub(super) fn system_language() -> Option<usize> {
    let language = SYSTEM_LOCALE.as_ref()?.id.language.as_str();
    super::LANGUAGES.iter().position(|(code, _)| *code == language)
}

pub(crate) fn folder_rail() -> &'static Names {
    static SYSTEM: LazyLock<Option<Names>> = LazyLock::new(|| SYSTEM_LOCALE.clone().map(Names::new));
    SYSTEM.as_ref().unwrap_or_else(current)
}

impl Names {
    fn new(locale: Locale) -> Self {
        let mut prefs = CollatorPreferences::from(locale);
        let mut options = CollatorOptions::default();
        let lexical = Collator::try_new(prefs, options).expect("built-in collation data");
        prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        let numeric = Collator::try_new(prefs, options).expect("built-in collation data");
        options.strength = Some(Strength::Primary);
        let base = Collator::try_new(prefs, options).expect("built-in collation data");
        Self { lexical, numeric, base }
    }

    pub fn initials(&self, left: char, right: char) -> Ordering {
        if left == right { return Ordering::Equal; }
        let special = |c| match c { '#' => 0, '0' => 1, _ => 2 };
        let first = special(left).cmp(&special(right));
        if !first.is_eq() { return first; }

        // Compare representatives so Korean readings of Han characters never
        // interleave with Hangul initials. Unknown scripts follow these groups.
        let script = |c: char| match c.script() {
            Script::Hangul => Some("ㄱ"),
            Script::Hiragana | Script::Katakana => Some("あ"),
            Script::Latin => Some("A"),
            Script::Greek => Some("Α"),
            Script::Cyrillic => Some("А"),
            Script::Han => Some("一"),
            _ => None,
        };
        match (script(left), script(right)) {
            (Some(a), Some(b)) if a != b => self.numeric.compare(a, b).then(a.cmp(b)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some("ㄱ" | "あ"), _) => left.cmp(&right),
            _ => self.numeric.compare(left.encode_utf8(&mut [0; 4]), right.encode_utf8(&mut [0; 4]))
                .then(left.cmp(&right)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_order_follows_the_character_index_in_each_language() {
        for (id, expected) in ["#0ㄱㅎ一AΑАあわ", "#0AΑАㄱㅎあわ一", "#0Aあわ一ΑАㄱㅎ"].iter().enumerate() {
            super::super::with_language(id, || {
                let mut keys = "わА0ㅎあ一#ΑAㄱ".chars().collect::<Vec<_>>();
                keys.sort_unstable_by(|&a, &b| current().initials(a, b));
                assert_eq!(keys.into_iter().collect::<String>(), *expected);
                assert!(current().base.compare("book 2", "Book 10").is_lt());
            });
        }
    }
}

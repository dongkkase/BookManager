//! The folder list uses Korean numeric ordering even when the interface is in
//! another language. Character rails, author groups and annotations use the
//! current interface language. Take the collator before entering a Rayon job.
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences, options::{CollatorOptions, Strength},
    preferences::CollationNumericOrdering};
use icu_locale_core::{Locale, locale};
use std::{cmp::Ordering, sync::LazyLock};
use unicode_script::{Script, UnicodeScript};

pub(crate) struct Names {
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

impl Names {
    fn new(locale: Locale) -> Self {
        let mut prefs = CollatorPreferences::from(locale);
        prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        let mut options = CollatorOptions::default();
        let numeric = Collator::try_new(prefs, options).expect("built-in collation data");
        options.strength = Some(Strength::Primary);
        let base = Collator::try_new(prefs, options).expect("built-in collation data");
        Self { numeric, base }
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

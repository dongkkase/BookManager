use regex::Regex;
use std::{ops::Range, sync::LazyLock};
use unicode_segmentation::UnicodeSegmentation;

// Keep both edges of the first word or paragraph while reversing a drag.
// For a single click the anchor may come from a previous Shift selection.
#[derive(Clone, Copy)]
pub(crate) struct SelectionDrag<T = usize> {
    pub clicks: usize,
    anchor: T,
    head: T,
}

impl<T: Copy + Ord> SelectionDrag<T> {
    pub fn new(clicks: usize, anchor: T, head: T) -> Self {
        Self { clicks, anchor, head }
    }

    pub fn extend(self, target: Range<T>) -> (T, T) {
        if self.clicks < 2 { (self.anchor, target.end) }
        else if target.start < self.anchor { (self.head, target.start) }
        else { (self.anchor, self.head.max(target.end)) }
    }
}

pub(super) fn paragraph(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
    start..end
}

// Chromium separates Korean syllables from a neighbouring volume number,
// and treats a filename dot differently from a decimal point.
fn unit(part: &str, at: usize) -> Range<usize> {
    if part.is_ascii() && !part.contains(['.', ':']) { return 0..part.len(); }
    let mut start = 0;
    let mut hangul = false;
    let mut separator = false;
    for (i, cluster) in part.grapheme_indices(true) {
        let syllable = matches!(cluster.chars().next(), Some('가'..='힣'));
        let split = cluster == ":" || (cluster == "."
            && !(i > 0 && part.as_bytes()[i - 1].is_ascii_digit()
                && part.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit)));
        if i > 0 && (syllable != hangul || split || separator) {
            if i > at { return start..i; }
            start = i;
        }
        hangul = syllable;
        separator = split;
    }
    start..part.len()
}

pub(crate) fn word_range(text: &str, at: usize) -> Range<usize> {
    let index = at.min(text.len().saturating_sub(1));
    let Some((base, part)) = text.split_word_bound_indices().find(|(i, part)| index < i + part.len())
        else { return 0..0; };
    let range = unit(part, index - base);
    base + range.start..base + range.end
}

// A double click can select one punctuation mark, while word navigation
// crosses a run such as "..." or ")." in one step.
fn adjacent_symbols<'a>(word: &str, parts: impl Iterator<Item = &'a str>) -> usize {
    static PUNCTUATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{P}").unwrap());
    static SYMBOL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{S}").unwrap());
    if word.contains(char::is_alphanumeric) { return 0; }
    let class = if PUNCTUATION.is_match(word) { &PUNCTUATION }
        else if SYMBOL.is_match(word) { &SYMBOL } else { return 0; };
    // Keep modifiers and joiner sequences attached to their base character.
    parts.take_while(|part| class.is_match(part) && !part.contains(char::is_alphanumeric))
        .map(str::len).sum()
}

pub(crate) fn word_edge(text: &str, at: usize, forward: bool, to_word_end: bool) -> usize {
    // Include one adjacent character to preserve the context at a decimal
    // point or apostrophe when the caret starts inside the word.
    if !forward {
        let end = text[..at].trim_end().len();
        if end == 0 { return 0; }
        let limit = end + text[end..].chars().next().map_or(0, char::len_utf8);
        let Some((base, part)) = text[..limit].split_word_bound_indices().rfind(|(i, _)| *i < end)
            else { return 0; };
        let start = base + unit(part, end - 1 - base).start;
        return start - adjacent_symbols(&text[start..end], text[..start].split_word_bounds().rev());
    }
    let start = text.len() - text[at..].trim_start().len();
    if start == text.len() || (!to_word_end && start > at) { return start; }
    let base = start - text[..start].chars().next_back().map_or(0, char::len_utf8);
    let mut end = base + word_range(&text[base..], start - base).end;
    end += adjacent_symbols(&text[start..end], text[end..].split_word_bounds());
    // Ctrl+Right lands at the next word start. Option+Right stops before the spaces.
    if to_word_end { end } else { text.len() - text[end..].trim_start().len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_selection_and_word_keys_agree_on_mixed_titles() {
        for units in [
            &["모험", ".", "제", "1", "권", " ", "07.5", "권", " ", "(", "완결", ")"][..],
            &["book", ".", "title_01", ".", "zip"],
            &["한글", "_", "파일", "  ", "ABC123", "가나", " ", "📖", " ", "e\u{301}"],
            &["가을", "  ", "sky", "-", "봄", ".", "01", " ", "작가"],
            &["2025.12.01", " ", "1,000.50", " ", "a", ":", "b"],
        ] {
            let text = units.concat();
            let mut start = 0;
            for &part in units {
                let end = start + part.len();
                for byte in start..end {
                    assert_eq!(word_range(&text, byte), start..end, "{text} {part}");
                }
                if !part.trim().is_empty() {
                    assert_eq!(word_edge(&text, end, false, false), start, "{text} {part}");
                    assert_eq!(word_edge(&text, start, true, true), end, "{text} {part}");
                    assert_eq!(word_edge(&text, start, true, false), text.len() - text[end..].trim_start().len());
                }
                start = end;
            }
        }
        assert_eq!(word_range("", 0), 0..0);
        assert_eq!(word_range("abc", 3), 0..3);
    }

    #[test]
    fn word_keys_keep_decimal_context_and_cross_punctuation_together() {
        for text in ["07.5", "1,250", "title's", "?!...", "📖💕"] {
            for (at, ch) in text.char_indices() {
                assert_eq!(word_edge(text, at, true, true), text.len(), "{text} {at}");
                assert_eq!(word_edge(text, at + ch.len_utf8(), false, false), 0, "{text} {at}");
            }
        }
        for run in ["📖👩‍💻🎉", "🤝🏽📖", "👨‍👩‍👧‍👦📖"] {
            assert_eq!(word_edge(run, 0, true, true), run.len());
            assert_eq!(word_edge(run, run.len(), false, false), 0);
        }
        assert_eq!(word_range("...", 1), 1..2);
        assert_eq!(word_edge("제1권(완결).zip", "제1권(완결".len(), true, true), "제1권(완결).".len());
    }

    #[test]
    fn triple_click_includes_the_line_break_without_crossing_into_the_next_line() {
        let text = "첫 줄\nabc\n\n끝";
        let start = "첫 줄\n".len();
        assert_eq!(paragraph(text, start + 1), start..start + 4);
        assert_eq!(paragraph(text, start + 4), start + 4..start + 5);
        assert_eq!(&text[paragraph(text, text.len())], "끝");
    }
}

//! The archived EPUB reader joins visible DOM text nodes with spaces,
//! collapses whitespace and trims each page before counting UTF-16 units.
//! Measure the same runs without changing layout, selection or speech.
const PREFIX: u32 = 12;

#[derive(Clone, Copy, Default)]
pub(super) struct SharedText {
    pub(super) units: u32,
    gap: bool,
    // Valid character starts in the first half of the prefix.
    starts: u8,
}

impl SharedText {
    pub(super) fn extend(&mut self, text: &str, new_node: bool) {
        self.gap |= new_node;
        for ch in text.chars() {
            // JavaScript's \s includes the BOM and excludes NEXT LINE.
            if ch == '\u{feff}' || (ch.is_whitespace() && ch != '\u{85}') {
                self.gap = true;
                continue;
            }
            if self.gap && self.units > 0 { self.units += 1; }
            self.gap = false;
            if self.units <= PREFIX / 2 && !unicode_normalization::char::is_combining_mark(ch) {
                self.starts |= 1 << self.units;
            }
            self.units += ch.len_utf16() as u32;
        }
    }

    pub(super) fn join(&mut self, other: Self) {
        if other.units == 0 { return; }
        if self.units > 0 { self.units += 1; }
        if self.units <= PREFIX / 2 { self.starts |= other.starts << self.units; }
        self.units += other.units;
        self.gap = true;
    }

    // A line break may consume a space in only one renderer. Use a point
    // inside the first short phrase, without crossing a surrogate pair or
    // leaving the current page. Keep the exact boundary for incoming offsets.
    pub(super) fn interior(self) -> u8 {
        let mid = self.units.min(PREFIX) / 2;
        let mask = self.starts & ((1_u8 << (mid + 1)) - 1);
        (u8::BITS - mask.leading_zeros()).saturating_sub(1) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_wraps_keep_the_run_but_nodes_and_fragments_get_one_space() {
        let mut line = SharedText::default();
        line.extend("  가\t", true);
        line.extend("   \u{a0}나", false);
        line.extend("라", false);
        line.extend("하", true);
        line.extend("\r\n　", true);
        let mut cell = SharedText::default();
        cell.extend("  깊은   물\u{feff}", true);
        line.join(SharedText::default());
        line.join(cell);
        line.extend("끝", true);
        assert_eq!(line.units, "가 나라 하 깊은 물 끝".encode_utf16().count() as u32);
        let mut combined = SharedText::default();
        combined.extend("가 나라 하 깊은 물 끝", true);
        assert_eq!(line.interior(), combined.interior());
    }

    #[test]
    fn interior_is_a_character_boundary_and_stays_on_the_page() {
        for text in ["", "가", "𠀀", "가𠀀", "가나다𠀀라마바", "ABCDE𠀀FGHIJK", "abcdef\u{301}ghijk"] {
            let mut value = SharedText::default();
            value.extend(text, true);
            let n = value.interior() as usize;
            let utf16 = text.encode_utf16().collect::<Vec<_>>();
            assert!(n <= 6 && n < utf16.len().max(1));
            assert!(String::from_utf16(&utf16[..n]).is_ok());
            let tail = String::from_utf16(&utf16[n..]).unwrap();
            assert!(!tail.starts_with('\u{301}'));
        }
        let mut left = SharedText::default();
        left.extend("abc", true);
        let mut right = SharedText::default();
        right.extend("d𠀀efghij", true);
        left.join(right);
        assert_eq!(left.interior(), 5);
    }
}

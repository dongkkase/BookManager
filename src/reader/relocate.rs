//! Match Electron quotes after pagination changes. Keep the original quote for
//! display, and the exact UTF-8 span from the new layout for painting.
use super::Session;
use leaf::{Meta, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::{UnicodeNormalization, is_nfc};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Hint {
    chapter: Option<usize>,
    progress: Option<f64>,
    quote: Option<String>,
    pub(super) matched: Option<String>,
}

impl Hint {
    pub(super) fn new(value: &Value, bookmark: bool) -> Self {
        Self {
            chapter: value["chapterIndex"].as_u64().filter(|n| *n < 1_000_000).map(|n| n as usize),
            progress: value["chapterProgress"].as_f64().map(|n| n.clamp(0., 1.)),
            quote: value["textQuote"].as_str().filter(|s| bookmark && !s.trim().is_empty())
                .map(|s| s.chars().take(200).collect()),
            matched: None,
        }
    }
}

pub(super) struct Query {
    index: usize,
    page: usize,
    hint: Hint,
    needle: String,
}

fn keep(c: char) -> bool {
    !c.is_whitespace() && !matches!(c, '\u{00ad}' | '\u{200b}' | '\u{feff}')
}

pub(super) fn queries(session: &Session) -> Vec<Query> {
    if !session.reflowable() { return vec![]; }
    let mut queries:Vec<_>=session.marks.iter().chain(&session.highlights).enumerate().filter_map(|(index, mark)| {
        let hint = mark.imported.as_ref().filter(|_| mark.loc.is_none())?;
        let text = hint.quote.as_deref().unwrap_or(&mark.text);
        let needle: String = text.nfc().filter(|&ch| keep(ch)).collect();
        if needle.is_empty() || needle.len() > 128 * 1024 { return None; }
        Some(Query { index, page: mark.page_index, hint: hint.clone(), needle })
    }).collect();
    if session.kind=="epub" && session.resume["nativeAnchor"].is_null() {
        let hint=Hint::new(&session.resume["epubPosition"],true);
        let needle=hint.quote.as_deref().unwrap_or_default().nfc().filter(|&c|keep(c)).collect::<String>();
        if !needle.is_empty() {
            let page=session.resume["pageIndex"].as_u64().unwrap_or_default() as usize;
            queries.push(Query{index:usize::MAX,page,hint,needle});
        }
    }
    queries
}

pub(super) struct Located {
    index: usize,
    loc: (usize, usize),
    start: usize,
    matched: String,
    score: (bool, usize),
}

#[derive(Default)]
struct Section {
    text: String,
    pages: Vec<(usize, usize)>,
}

impl Section {
    fn search(&self, meta: &Meta, queries: &[Query], results: &mut [Option<Located>]) {
        if self.text.is_empty() { return; }
        let mut compact = String::with_capacity(self.text.len());
        let mut offsets: Vec<(usize, usize)> = Vec::with_capacity(self.text.len());
        let mut append = |start: usize, end: usize, ch: char| {
            if keep(ch) {
                compact.push(ch);
                offsets.resize(compact.len(), (start, end));
            }
        };
        if is_nfc(&self.text) {
            for (start, ch) in self.text.char_indices() {
                append(start, start + ch.len_utf8(), ch);
            }
        } else {
            for (start, cluster) in self.text.grapheme_indices(true) {
                for ch in cluster.nfc() { append(start, start + cluster.len(), ch); }
            }
        }
        for (q, best) in queries.iter().zip(results) {
            let chapter = q.hint.chapter.map(|c| c + usize::from(meta.added_cover));
            for (offset, _) in compact.match_indices(&q.needle) {
                let left = offsets[offset].0;
                let right = offsets[offset + q.needle.len() - 1].1;
                let row = self.pages.partition_point(|&(at, _)| at <= left).saturating_sub(1);
                let (base, page) = self.pages[row];
                let (part, byte) = meta.locators[page];
                let expected = if let Some(progress) = q.hint.progress.filter(|_| chapter == Some(part)) {
                    let first = meta.locators.partition_point(|loc| loc.0 < part);
                    let past = meta.locators.partition_point(|loc| loc.0 <= part);
                    first + (progress * (past - first).saturating_sub(1) as f64).round() as usize
                } else { q.page };
                let score = (chapter.is_some_and(|c| c != part), page.abs_diff(expected));
                if best.as_ref().is_none_or(|hit| hit.score > score) {
                    *best = Some(Located {
                        index: q.index, loc: (part, byte + left - base), start: left - base,
                        matched: self.text[left..right].to_owned(), score,
                    });
                }
            }
        }
    }
}

pub(super) fn find(doc: &mut impl Source, queries: Vec<Query>, closed: impl Fn() -> bool) -> Vec<Located> {
    let meta = doc.meta();
    let mut results: Vec<_> = queries.iter().map(|_| None).collect();
    let longest = queries.iter().map(|q| q.needle.len()).max().unwrap_or(0);
    let mut block = Section::default();
    let mut section = None;
    for (page, &(part, _)) in meta.locators.iter().enumerate() {
        if closed() { return vec![]; }
        if section != Some(part) || block.text.len() >= 256 * 1024 {
            block.search(&meta, &queries, &mut results);
            // Retain overlapping pages so a long TXT is never duplicated in full.
            if section == Some(part) {
                let target = block.text.len().saturating_sub(longest * 2 + 256);
                let first = block.pages.partition_point(|&(at, _)| at <= target).saturating_sub(1);
                let bytes = block.pages[first].0;
                block.text.drain(..bytes);
                block.pages.drain(..first);
                for (at, _) in &mut block.pages { *at -= bytes; }
            } else {
                block = Section::default();
                section = Some(part);
            }
        }
        if let Ok(text) = doc.search_text(page) {
            block.pages.push((block.text.len(), page));
            block.text.push_str(&text.value);
        }
    }
    block.search(&meta, &queries, &mut results);
    results.into_iter().flatten().collect()
}

pub(super) fn install(session: &mut Session, found: Vec<Located>) {
    for hit in found {
        if hit.index==usize::MAX {
            if !hit.score.0 {session.resume["nativeAnchor"]=serde_json::json!(hit.loc);}
            continue;
        }
        let Some(mark) = session.marks.iter_mut().chain(&mut session.highlights).nth(hit.index) else { continue };
        mark.loc = Some(hit.loc);
        mark.start = hit.start;
        mark.end = hit.start + hit.matched.len();
        if let Some(hint) = &mut mark.imported && mark.text != hit.matched {
            hint.matched = Some(hit.matched);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leaf::Size;
    use std::sync::Arc;

    #[test]
    fn joins_pages_and_prefers_the_correct_chapter_with_an_added_cover() {
        let meta = Meta {
            sizes: vec![Size { w: 300., h: 420. }; 4].into(), toc: Arc::from([]),
            locators: Arc::from([(0, 0), (1, 0), (2, 0), (2, 11)]), added_cover: true,
        };
        let q = Query {
            index: 0, page: 1, needle: "같은문장".into(),
            hint: Hint { chapter: Some(1), progress: Some(0.), ..Default::default() },
        };
        let mut results = [None];
        for section in [
            Section { text: "같은문장".into(), pages: vec![(0, 1)] },
            Section { text: "앞 같은\n문장".into(), pages: vec![(0, 2), (11, 3)] },
        ] {
            section.search(&meta, std::slice::from_ref(&q), &mut results);
        }
        let hit = results[0].as_ref().unwrap();
        assert_eq!(hit.loc, (2, 4));
        assert_eq!(hit.matched, "같은\n문장");
    }
}

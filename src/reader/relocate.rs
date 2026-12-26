//! Match Electron quotes after pagination changes. Keep the original quote for
//! display, and the exact UTF-8 span from the new layout for painting.
use super::Session;
use leaf::{Meta, Positions, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::{UnicodeNormalization, is_nfc};
use unicode_segmentation::UnicodeSegmentation;

const MAX_QUOTE_CHARS: usize = 200;

#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Hint {
    #[serde(skip_serializing_if = "Option::is_none")]
    entry: Option<String>,
    chapter: Option<usize>,
    progress: Option<f64>,
    quote: Option<String>,
    pub(super) matched: Option<String>,
}

impl Hint {
    pub(super) fn new(value: &Value, bookmark: bool) -> Self {
        Self {
            entry: value["entryName"].as_str().filter(|s| !s.is_empty() && s.len() <= 8192).map(str::to_owned),
            chapter: value["chapterIndex"].as_u64().filter(|n| *n < 1_000_000).map(|n| n as usize),
            progress: value["chapterProgress"].as_f64().map(|n| n.clamp(0., 1.)),
            quote: value["textQuote"].as_str().filter(|s| bookmark && !s.trim().is_empty())
                .map(|s| s.chars().take(MAX_QUOTE_CHARS).collect()),
            matched: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Resume,
    Bookmark(usize),
    Highlight(usize),
}

impl Target {
    fn is_position(self) -> bool {
        !matches!(self, Self::Highlight(_))
    }
}

pub(super) struct Query {
    target: Target,
    page: usize,
    hint: Hint,
    needle: String,
}

fn keep(c: char) -> bool {
    !c.is_whitespace() && !matches!(c, '\u{00ad}' | '\u{200b}' | '\u{feff}')
}

impl Query {
    fn new(target: Target, page: usize, mut hint: Hint, label: &str) -> Option<Self> {
        let position = target.is_position() && (hint.entry.is_some() || hint.chapter.is_some());
        // Older records can omit progress. A bookmark label can be a file
        // name, so only use its chapter quote for a positioned bookmark.
        if position { hint.progress.get_or_insert(0.); }
        let text = hint.quote.as_deref().unwrap_or(if position { "" } else { label });
        let needle: String = text.nfc().filter(|&ch| keep(ch)).collect();
        if (needle.is_empty() && !position) || needle.len() > 128 * 1024 { return None; }
        Some(Self { target, page, hint, needle })
    }
}

fn resume_query(state: &Value) -> Option<Query> {
    if !state["nativeAnchor"].is_null() { return None; }
    let hint = Hint::new(&state["epubPosition"], true);
    let page = state["pageIndex"].as_u64().unwrap_or_default() as usize;
    Query::new(Target::Resume, page, hint, "")
}

pub(super) fn queries(session: &Session) -> Vec<Query> {
    if !session.reflowable() { return vec![]; }
    let marks = session.marks.iter().enumerate().map(|(i,m)| (Target::Bookmark(i), m));
    let highlights = session.highlights.iter().enumerate().map(|(i,m)| (Target::Highlight(i), m));
    let mut queries: Vec<_> = marks.chain(highlights).filter_map(|(target, mark)| {
        let hint = mark.imported.as_ref().filter(|_| mark.loc.is_none())?;
        Query::new(target, mark.page_index, hint.clone(), &mark.text)
    }).collect();
    if session.kind == "epub" && let Some(query) = resume_query(&session.resume) {
        queries.push(query);
    }
    queries
}

pub(super) struct Located {
    target: Target,
    loc: (usize, usize),
    start: usize,
    matched: String,
    score: (bool, f64),
}

struct Candidate<'a> {
    query: &'a Query,
    section: Option<usize>,
    best: Option<Located>,
}

impl<'a> Candidate<'a> {
    fn new(query: &'a Query, meta: &Meta, positions: &Positions) -> Self {
        let hint = &query.hint;
        let section = super::positions::section(meta, positions, hint.entry.as_deref(), hint.chapter);
        Self { query, section, best: None }
    }
}

// The archived reader measures progress within a chapter by the UTF-16
// length of its text without whitespace. Raw byte anchors and the portable
// database offsets include whitespace and cannot be used as this measure.
struct Chapter {
    first: usize,
    ends: Vec<usize>,
}

fn text_units(text: &str) -> usize {
    text.chars().filter(|&ch| keep(ch)).map(char::len_utf16).sum()
}

impl Chapter {
    fn measure(doc: &mut impl Source, pages: std::ops::Range<usize>, closed: &impl Fn() -> bool) -> Option<Self> {
        let mut total = 0;
        let mut ends = Vec::with_capacity(pages.len());
        let first = pages.start;
        for page in pages {
            if closed() { return None; }
            let text = doc.search_text(page).ok()?;
            total += text_units(&text.value);
            ends.push(total);
        }
        Some(Self { first, ends })
    }

    fn before(&self, page: usize) -> usize {
        if page == self.first { 0 } else { self.ends[page - self.first - 1] }
    }

    fn target(&self, progress: f64) -> f64 {
        progress * *self.ends.last().unwrap() as f64
    }

    fn page(&self, progress: f64) -> usize {
        if self.ends.last() == Some(&0) {
            return self.first + (progress * (self.ends.len() - 1) as f64).round() as usize;
        }
        let target = self.target(progress);
        let i = self.ends.partition_point(|&end| end as f64 <= target + 1e-7);
        self.first + i.min(self.ends.len() - 1)
    }
}

#[derive(Default)]
struct Section {
    text: String,
    pages: Vec<(usize, usize)>,
}

impl Section {
    fn search(&self, meta: &Meta, candidates: &mut [Candidate<'_>], chapter: Option<&Chapter>) {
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
        let (part, _) = meta.locators[self.pages[0].1];
        for candidate in candidates {
            let q = candidate.query;
            if q.needle.is_empty() { continue; }
            let other = candidate.section.is_some_and(|id| id != part);
            if other && (q.target.is_position() || candidate.best.as_ref().is_some_and(|hit| !hit.score.0)) {
                continue;
            }
            let target = q.hint.progress.filter(|_| candidate.section == Some(part))
                .and_then(|progress| chapter.map(|c| c.target(progress)));
            let mut units = chapter.map_or(0, |c| c.before(self.pages[0].1));
            let mut counted = 0;
            // Advance by one character so overlapping copies of a short
            // quote can both be considered. Count each intervening span once.
            let mut from = 0;
            let advance = if q.needle.len() <= MAX_QUOTE_CHARS * 4 {
                q.needle.chars().next().unwrap().len_utf8()
            } else {
                q.needle.len()
            };
            while let Some(next) = compact[from..].find(&q.needle) {
                let offset = from + next;
                from = offset + advance;
                let left = offsets[offset].0;
                let right = offsets[offset + q.needle.len() - 1].1;
                let row = self.pages.partition_point(|&(at, _)| at <= left).saturating_sub(1);
                let (base, page) = self.pages[row];
                let (_, byte) = meta.locators[page];
                let distance = if let Some(goal) = target {
                    let until = left.max(counted);
                    units += text_units(&self.text[counted..until]);
                    counted = until;
                    (units as f64 - goal).abs()
                } else {
                    page.abs_diff(q.page) as f64
                };
                let score = (other, distance);
                if candidate.best.as_ref().is_none_or(|hit| hit.score > score) {
                    candidate.best = Some(Located {
                        target: q.target, loc: (part, byte + left - base), start: left - base,
                        matched: self.text[left..right].to_owned(), score,
                    });
                }
            }
        }
    }
}

pub(super) fn find(doc: &mut impl Source, positions: &Positions, queries: Vec<Query>,
    closed: impl Fn() -> bool) -> Vec<Located> {
    let meta = doc.meta();
    let mut candidates = queries.iter().map(|q| Candidate::new(q, &meta, positions)).collect::<Vec<_>>();
    let longest = queries.iter().map(|q| q.needle.len()).max().unwrap_or(0);
    // A resume position or a bookmark in a known chapter can skip all
    // other chapters. Imported highlights may refer to a moved paragraph.
    let scoped = candidates.iter().all(|c| c.query.target.is_position() && c.section.is_some());
    let mut range = 0..meta.locators.len();
    if let [only] = candidates.as_slice() && scoped && let Some(section) = only.section {
        range = super::positions::pages(&meta, section);
    }
    let mut first = range.start;
    while first < range.end {
        if closed() { return vec![]; }
        let part = meta.locators[first].0;
        let past = first + meta.locators[first..range.end].partition_point(|loc| loc.0 == part);
        if scoped && !candidates.iter().any(|c| c.section == Some(part)) {
            first = past;
            continue;
        }
        let need_progress = candidates.iter().any(|c| c.section == Some(part) && c.query.hint.progress.is_some());
        let chapter = if need_progress { Chapter::measure(doc, first..past, &closed) } else { None };
        if closed() { return vec![]; }
        if let Some(chapter) = &chapter {
            // Missing or edited quotations still have a chapter position.
            // Never invent a matching span for an imported annotation.
            for c in &mut candidates {
                // Image-only resume records keep their scroll and page
                // fallback in the reader. Bookmarks need a target here.
                if c.query.target.is_position() && c.section == Some(part)
                    && (c.query.target != Target::Resume || chapter.ends.last() != Some(&0))
                    && let Some(progress) = c.query.hint.progress {
                    let page = chapter.page(progress);
                    c.best = Some(Located { target: c.query.target, loc: meta.locators[page], start: 0,
                        matched: String::new(), score: (false, f64::INFINITY) });
                }
            }
        }
        if longest != 0 {
            let mut block = Section::default();
            for page in first..past {
                if closed() { return vec![]; }
                if block.text.len() >= 256 * 1024 {
                    block.search(&meta, &mut candidates, chapter.as_ref());
                    // Retain overlapping pages so a long TXT is never duplicated in full.
                    let target = block.text.len().saturating_sub(longest * 2 + 256);
                    let at = block.pages.partition_point(|&(offset, _)| offset <= target).saturating_sub(1);
                    let bytes = block.pages[at].0;
                    block.text.drain(..bytes);
                    block.pages.drain(..at);
                    for (offset, _) in &mut block.pages { *offset -= bytes; }
                }
                if let Ok(text) = doc.search_text(page) {
                    block.pages.push((block.text.len(), page));
                    block.text.push_str(&text.value);
                }
            }
            block.search(&meta, &mut candidates, chapter.as_ref());
        }
        first = past;
    }
    candidates.into_iter().filter_map(|c| c.best).collect()
}

pub(super) fn install(session: &mut Session, found: Vec<Located>) {
    for hit in found {
        let mark = match hit.target {
            Target::Resume => {
                if !hit.score.0 { session.resume["nativeAnchor"] = serde_json::json!(hit.loc); }
                continue;
            }
            Target::Bookmark(i) => session.marks.get_mut(i),
            Target::Highlight(i) => session.highlights.get_mut(i),
        };
        let Some(mark) = mark else { continue };
        mark.loc = Some(hit.loc);
        mark.start = hit.start;
        mark.end = hit.start + hit.matched.len();
        if !hit.matched.is_empty() && let Some(hint) = &mut mark.imported && mark.text != hit.matched {
            hint.matched = Some(hit.matched);
        }
    }
}

#[cfg(test)]
#[path = "relocate/audit.rs"]
mod audit;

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
            target: Target::Highlight(0), page: 1, needle: "같은문장".into(),
            hint: Hint { chapter: Some(1), progress: Some(0.), ..Default::default() },
        };
        let mut results = [Candidate::new(&q, &meta, &Positions::default())];
        for section in [
            Section { text: "같은문장".into(), pages: vec![(0, 1)] },
            Section { text: "앞 같은\n문장".into(), pages: vec![(0, 2), (11, 3)] },
        ] {
            section.search(&meta, &mut results, None);
        }
        let hit = results[0].best.as_ref().unwrap();
        assert_eq!(hit.loc, (2, 4));
        assert_eq!(hit.matched, "같은\n문장");
    }

    struct Pages {
        meta: Meta,
        values: Vec<String>,
        visited: Vec<usize>,
    }

    impl Pages {
        fn new(input: &[(usize, &str)], added_cover: bool) -> Self {
            let mut offset = 0;
            let mut locators = vec![];
            let mut values = vec![];
            for &(part, text) in input {
                if locators.last().is_some_and(|&(id, _)| id != part) { offset = 0; }
                locators.push((part, offset));
                values.push(text.to_owned());
                offset += text.len() + 1;
            }
            let meta = Meta { sizes: vec![Size { w: 300., h: 420. }; input.len()].into(),
                toc: Arc::from([]), locators: locators.into(), added_cover };
            Self { meta, values, visited: vec![] }
        }

        fn locate(&mut self, position: &Value, names: &[&str]) -> Option<Located> {
            let positions = Positions { paths: names.iter().map(|s| s.to_string()).collect(), ..Positions::default() };
            let query = resume_query(&serde_json::json!({"epubPosition":position,"pageIndex":0}))?;
            find(self, &positions, vec![query], || false).pop()
        }
    }

    impl Source for Pages {
        fn meta(&self) -> Meta { self.meta.clone() }
        fn text(&mut self, page: usize) -> anyhow::Result<Arc<leaf::Text>> {
            self.visited.push(page);
            Ok(Arc::new(leaf::Text { value: self.values[page].clone(), ..Default::default() }))
        }
        fn render(&mut self, _: usize, _: Size) -> anyhow::Result<leaf::Raster> { unreachable!() }
    }

    #[test]
    #[ignore = "runs the archived position resolver via Node.js"]
    fn compare_archived_epub_positions() -> anyhow::Result<()> {
        #[derive(Deserialize)]
        struct Case {
            target: usize,
            added: bool,
            position: Value,
            chapters: Vec<usize>,
            rows: Vec<String>,
            expected: usize,
            locator: Value,
            portable: usize,
        }
        let output = std::process::Command::new("node")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .arg("scripts/measure-epub-positions.mjs").output()?;
        anyhow::ensure!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let groups: [Vec<Case>; 2] = serde_json::from_slice(&output.stdout)?;
        for (layout, cases) in ["same", "reflow"].into_iter().zip(groups) {
            assert_eq!(cases.len(), 2048);
            for (n, case) in cases.into_iter().enumerate() {
                let shift = usize::from(case.added);
                let mut paths = (0..5).map(|i| format!("Text/{i}.xhtml")).collect::<Vec<_>>();
                let mut pages = vec![];
                if case.added {
                    paths.insert(0, String::new());
                    pages.push((0, ""));
                }
                assert_eq!(case.chapters.len(), case.rows.len());
                pages.extend(case.chapters.iter().zip(&case.rows)
                    .map(|(index, row)| (index + shift, row.as_str())));
                let mut book = Pages::new(&pages, case.added);
                let mut part = None;
                let mut units = 0;
                let utf16 = pages.iter().map(|&(chapter, text)| {
                    if part != Some(chapter) { units = 0; part = Some(chapter); }
                    let start = units;
                    units += text.encode_utf16().count() as u32;
                    start
                }).collect();
                let pos = Positions { paths, utf16, ..Positions::default() };
                let shared = super::super::positions::resolve(&book.meta, &pos, &case.locator);
                assert_eq!(shared, Some(case.portable), "shared {layout} {n}");
                let state = serde_json::json!({"pageIndex":case.target,"epubPosition":case.position});
                let query = resume_query(&state).expect("chapter in position");
                let hit = find(&mut book, &pos, vec![query], || false).pop();
                let got = hit.filter(|h| !h.score.0).map(|h| book.meta.resolve(h.loc))
                    .or_else(|| super::super::positions::chapter(&book.meta, &pos, &case.position));
                assert_eq!(got, Some(case.expected), "{layout} {n}");
            }
            println!("{layout} local 2048/2048, shared 2048/2048");
        }
        Ok(())
    }

    #[test]
    fn resume_prefers_the_spine_name_and_uses_text_lengths_for_repeated_quotes() {
        let mut doc = Pages::new(&[(0,""), (1,"같은 글"), (2,&"문".repeat(100)),
            (2,"같은 글"), (2,"중간"), (2,"같은 글"), (3,"다음")], true);
        let hint = serde_json::json!({"entryName":"OPS/장.xhtml".nfd().collect::<String>(),
            "chapterIndex":0,"chapterProgress":100./108.,"textQuote":"같은글"});
        let hit = doc.locate(&hint, &["","old","OPS/장.xhtml","end"]).unwrap();
        assert_eq!(hit.loc, doc.meta.locators[3]);
        assert_eq!(hit.matched, "같은 글");
        assert!(!doc.visited.is_empty() && doc.visited.iter().all(|i| (2..=5).contains(i)));
    }

    #[test]
    fn progress_without_a_matching_quote_skips_empty_pages_and_counts_utf16() {
        let mut doc = Pages::new(&[(0,""),(1,"가 \n\u{20000}"),(1,""),(1,"나")], true);
        for (progress, page) in [(0.,1),(0.7,1),(0.75,3),(1.,3)] {
            for quote in ["","수정된 글"] {
                let hint = serde_json::json!({"entryName":"missing","chapterIndex":0,
                    "chapterProgress":progress,"textQuote":quote});
                let hit = doc.locate(&hint, &["","other"]).unwrap();
                assert_eq!(hit.loc,doc.meta.locators[page]);
                assert!(hit.matched.is_empty());
            }
        }
    }

    #[test]
    fn an_older_record_without_a_progress_starts_at_the_first_text_page() {
        let mut doc = Pages::new(&[(0,"첫 장"),(1,""),(1,"   "),(1,"시작"),(1,"시작")],false);
        for quote in ["","시작","바뀐 글"] {
            let hint = serde_json::json!({"chapterIndex":1,"textQuote":quote});
            let hit = doc.locate(&hint,&[]).unwrap();
            assert_eq!(hit.loc,doc.meta.locators[3]);
        }
        assert!(resume_query(&serde_json::json!({"epubPosition":{"chapterProgress":0.8}})).is_none());
    }

    #[test]
    fn bookmarks_follow_their_chapter_without_highlighting_a_replacement_sentence() {
        let names = Positions { paths: vec!["a".into(),"b".into(),"c".into()], ..Default::default() };
        let mut doc = Pages::new(&[(0,"없어진 글"), (1,"앞쪽"), (1,""), (1,"다음"), (2,""), (2,""), (2,"")],false);
        let book = Hint::new(&serde_json::json!({"entryName":"b","chapterProgress":0.5}),true);
        let image = Hint::new(&serde_json::json!({"entryName":"c","chapterProgress":0.5}),true);
        let mut edited = book.clone();
        edited.quote = Some("없어진 글".into());
        let requests = vec![
            Query::new(Target::Bookmark(0), 0, book.clone(), "앞쪽").unwrap(),
            Query::new(Target::Bookmark(1), 0, image, "같은 제목").unwrap(),
            Query::new(Target::Bookmark(2), 0, edited, "앞쪽").unwrap(),
        ];
        let hits = find(&mut doc, &names, requests, || false);
        assert_eq!(hits.len(), 3);
        for (hit, page) in hits.iter().zip([3,5,3]) {
            assert_eq!(hit.loc, doc.meta.locators[page]);
            assert!(hit.matched.is_empty());
        }
        assert!(!doc.visited.contains(&0));
        let highlight = Query::new(Target::Highlight(0), 0, book, "수정 전 문장").unwrap();
        assert!(find(&mut doc, &names, vec![highlight], || false).is_empty());
    }

    #[test]
    fn image_only_sections_keep_their_page_fallback_and_native_anchors_win() {
        let mut doc = Pages::new(&[(0,""),(0,""),(0,""),(1,"본문")],false);
        let hint = serde_json::json!({"entryName":"image","chapterIndex":0,"chapterProgress":0.49});
        assert!(doc.locate(&hint,&["image","text"]).is_none());
        let pos = Positions { paths: vec!["image".into(),"text".into()], ..Default::default() };
        assert_eq!(super::super::positions::chapter(&doc.meta,&pos,&hint),Some(1));
        assert!(resume_query(&serde_json::json!({"nativeAnchor":[0,1],"epubPosition":hint})).is_none());
    }

    #[test]
    fn overlapping_and_cross_page_quotes_use_the_original_byte_offsets() {
        let mut doc = Pages::new(&[(0,"가가"),(0,"가가")],false);
        let hit = doc.locate(&serde_json::json!({"chapterIndex":0,"chapterProgress":0.25,
            "textQuote":"가가"}), &[]).unwrap();
        assert_eq!(hit.loc,(0,"가".len()));
        assert_eq!(hit.matched,"가가");
    }

    #[test]
    fn repeated_text_after_a_search_block_keeps_its_full_chapter_offset() {
        let long = "a".repeat(260_000);
        let mut doc = Pages::new(&[(0,&long),(0,"구절"),(0,"가나다라"),(0,"구절")],false);
        let hint = serde_json::json!({"chapterIndex":0,"chapterProgress":260_002./260_008.,"textQuote":"구절"});
        let hit = doc.locate(&hint,&[]).unwrap();
        assert_eq!(hit.loc,doc.meta.locators[1]);
        assert!(!hit.matched.is_empty());
    }
}

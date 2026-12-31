//! Anchor marks to the spine text while pages are resized. Static sheets and
//! turning sheets share rectangles, including a mark that now spans two pages.
use super::{Mark, Picture, Place, Reader, Rect, RenderImage, Text, Arc};
use leaf::{TextMark, TextOrientation, TextPaint};
use std::collections::{HashMap, HashSet};

pub(super) use crate::notes::COLORS as MARKS;

fn paint(mut rect: Rect, style: usize, marker: Option<usize>, direction:TextOrientation) -> (Rect,u32) {
    let ink = marker.and_then(|index| MARKS.get(index)).copied();
    if matches!(style,crate::notes::UNDERLINE | crate::notes::STRIKE) {
        let vertical=direction.vertical();
        let span=if vertical {rect.w}else{rect.h};
        let thickness=(span*0.073).clamp(1.,3.).min(span);
        let at=if style==crate::notes::STRIKE {0.5}
            else if matches!(direction,TextOrientation::Clockwise|TextOrientation::Flipped) {0.04}
            else {0.96};
        if vertical {
            rect.x+=(rect.w-thickness)*at;
            rect.w=thickness;
        }else{
            rect.y+=(rect.h-thickness)*at;
            rect.h=thickness;
        }
        return (rect,(ink.unwrap_or(0x4d80d7) << 8) | 0xee);
    }
    (rect, marker_rgba(style, ink))
}

fn marker_rgba(style: usize, ink: Option<u32>) -> u32 {
    let color = ink.unwrap_or_else(|| MARKS.get(style).copied().unwrap_or(MARKS[0]));
    let alpha = match color { 0xffe255 => 148, 0x52a9ff => 133, _ => 128 };
    (color << 8) | alpha
}

pub(super) const LIMIT: usize = 300;

pub(super) fn add(list: &mut Vec<Mark>, value: Mark) {
    // Imported editions and earlier native builds used different list orders.
    list.sort_by_cached_key(|item| std::cmp::Reverse(crate::notes::timestamp(
        &item.created_at,item.source_id.as_deref().unwrap_or(""))));
    list.truncate(LIMIT-1);
    list.insert(0,value);
}

impl Mark {
    fn quote(&self) -> &str {
        self.imported.as_ref().and_then(|h| h.matched.as_deref()).unwrap_or(&self.text)
    }

    fn touches(&self, page: usize, anchor: Option<(usize, usize)>) -> bool {
        self.page_index == page || self.loc.zip(anchor).is_some_and(|((section, start), (part, base))|
            section == part && base > start && base - start < self.quote().len())
    }

    fn style(&self) -> TextPaint {
        let color = self.marker_color.and_then(|i| MARKS.get(i)).copied();
        match self.color {
            crate::notes::UNDERLINE => TextPaint::Underline(color),
            crate::notes::STRIKE => TextPaint::Strike(color),
            _ => TextPaint::Highlight(marker_rgba(self.color, color)),
        }
    }

    fn on_sheet(&self, page: usize, anchor: Option<(usize, usize)>, body: &str) -> Option<(usize, usize)> {
        let text = self.quote();
        if text.is_empty() {
            return None;
        }
        if let (Some((section, start)), Some((part, base))) = (self.loc, anchor) {
            if section != part {
                return None;
            }
            let left = start.max(base);
            let right = start.saturating_add(text.len()).min(base.saturating_add(body.len()));
            if right > left && text.get(left-start..right-start)
                .is_some_and(|s| body.get(left-base..right-base) == Some(s))
            {
                return Some((left-base, right-base));
            }
        }
        if self.page_index != page {
            return None;
        }
        if body.get(self.start..self.end) == Some(text) {
            return Some((self.start, self.end));
        }
        body.find(text).map(|i| (i, i + text.len()))
    }
}

struct Sheet {
    anchor: Option<(usize, usize)>,
    notes: Vec<Mark>,
}

// The worker receives only the notes needed by newly requested sheets.
// Cached pages, thumbnails and ordinary turns do not copy the note list.
#[derive(Default)]
pub(super) struct Plan {
    query: String,
    sheets: HashMap<usize, Sheet>,
}

impl Plan {
    pub(super) fn for_page(&self, key: super::Key, text: &str) -> Vec<TextMark> {
        let mut marks = Vec::new();
        if let Some(sheet) = self.sheets.get(&key.index) {
            let mut seen = HashSet::new();
            for note in &sheet.notes {
                let Some((start, end)) = note.on_sheet(key.index, sheet.anchor, text) else { continue; };
                let quote = note.quote();
                let paint = note.style();
                if key.index == note.page_index && text.get(start..end) == Some(quote) {
                    if seen.insert(quote) {
                        marks.extend(text.match_indices(quote).map(|(at, _)| TextMark { bytes: at..at + quote.len(), paint }));
                    }
                } else {
                    // Preserve just the anchored fragment after a page break.
                    marks.push(TextMark { bytes: start..end, paint });
                }
            }
        }
        if key.search != 0 {
            marks.extend(super::search::ranges(text, &self.query).into_iter()
                .map(|bytes| TextMark { bytes, paint: TextPaint::Search }));
        }
        // Equal ranges keep the most recent annotation. Earlier, longer
        // matches take precedence over overlapping matches on the same line.
        marks.sort_by_key(|m| (m.bytes.start, std::cmp::Reverse(m.bytes.end)));
        let mut cursor = 0;
        marks.retain(|m| {
            if m.bytes.start < cursor || m.bytes.is_empty() { return false; }
            cursor = m.bytes.end;
            true
        });
        marks
    }
}

impl Reader {
    pub(super) fn notes_key(&self, page: usize) -> u64 {
        if self.session.reflowable() && !self.session.highlights.is_empty() {
            let anchor = self.loc(page);
            if self.session.highlights.iter().any(|m| m.touches(page, anchor)) { return self.notes_version; }
        }
        0
    }

    pub(super) fn paint_plan(&self, tasks: &[(super::Key, leaf::comic::Priority)]) -> Plan {
        let mut plan = Plan::default();
        for (key, _) in tasks {
            if key.search != 0 && plan.query.is_empty() { plan.query.clone_from(&self.submitted); }
            if key.notes == 0 { continue; }
            plan.sheets.entry(key.index).or_insert_with(|| {
                let anchor = self.loc(key.index);
                let notes = self.session.highlights.iter().filter(|m| m.touches(key.index, anchor)).cloned().collect();
                Sheet { anchor, notes }
            });
        }
        plan
    }

    pub(super) fn selection_key(&self, place: Place) -> Option<super::Key> {
        if !self.session.reflowable() || self.lookup.range_replaced || self.selection?.page != place.index { return None; }
        let colors = super::chrome();
        let palette = if self.session.kind == "epub" && !self.prefs.optimized {
            *self.original_selection.get_or_init(crate::style::document_selection)
        } else { None };
        let selection = Some(palette.unwrap_or((colors.accent, colors.button)));
        Some(super::Key { search: 0, notes: 0, selection, ..place.key })
    }

    pub(super) fn selection_box(&self, rect: Rect, direction: TextOrientation) -> Rect {
        if direction != TextOrientation::Horizontal || !self.session.reflowable() { return rect; }
        if self.session.kind == "epub" && !self.prefs.optimized {
            // Original pages include the leading of the line around the text.
            Rect { y: rect.y - rect.h * 0.25, h: rect.h * 1.625, ..rect }
        } else {
            // Blink uses the font ascent/descent for a range. Native hit
            // boxes are tighter and start a little below that top edge.
            Rect { y: rect.y - rect.h * 0.27, h: rect.h * 1.36, ..rect }
        }
    }

    pub(super) fn annotations(&self, page: usize, text: &Text) -> Vec<(Rect, u32)> {
        let mut marks = Vec::new();
        for mark in self.session.highlights.iter().filter(|_| !self.session.reflowable()) {
            if let Some((start, end)) = mark.on_sheet(page, self.loc(page), &text.value) {
                marks.extend(text.oriented_boxes(start,end).into_iter().map(|(r,direction)|paint(r,mark.color,mark.marker_color,direction)));
            }
        }
        let mut add = |start, end, color| {
            marks.extend(text.boxes(start, end).into_iter().map(|r| (r, color)));
        };
        if !self.session.reflowable()
            && let Some(hit) = self.found.and_then(|i| self.results.get(i)).filter(|h| h.page == page) {
            add(hit.start, hit.end, 0xffb52296);
        }
        if !self.session.reflowable() && !self.lookup.range_replaced && let Some(range) = self.selection_range(page, text) {
            add(range.start, range.end, 0x3498db73);
        }
        marks
    }

    // Composite once at the start of a turn. Never change the cached full page,
    // or duplicate an unmarked page. The renderer and the GPUI atlas use BGRA.
    pub(super) fn turn_texture(&self, place: Place) -> Option<Picture> {
        let tile = self.cache.get(&place.key)?;
        let marks = self.annotations(place.index, &tile.text);
        if marks.is_empty() {
            return Some(tile.image.clone());
        }
        let (w, h) = (place.key.w, place.key.h);
        let size = self.meta.sizes[place.index];
        let mut bytes = tile.image.as_bytes(0)?.to_vec();
        for (rect, color) in marks {
            let x = |v: f32| (v * w as f32 / size.w).round().clamp(0., w as f32) as usize;
            let y = |v: f32| (v * h as f32 / size.h).round().clamp(0., h as f32) as usize;
            let left = x(rect.x);
            let right = x(rect.x + rect.w);
            if right <= left {
                continue;
            }
            let [r,g,b,alpha] = color.to_be_bytes();
            let a = alpha as u32;
            for row in y(rect.y)..y(rect.y + rect.h) {
                let base = row * w as usize;
                for pixel in bytes[(base+left)*4..(base+right)*4].as_chunks_mut::<4>().0 {
                    for (channel,ink) in pixel.iter_mut().zip([b,g,r,255]) {
                        *channel = ((*channel as u32 * (255-a) + ink as u32 * a + 127) / 255) as u8;
                    }
                }
            }
        }
        let image = image::RgbaImage::from_raw(w, h, bytes)?;
        Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_three_hundred_ranges_remain_in_the_reader() {
        let mut list:Vec<_>=(0..300).rev().map(|i| Mark {
            created_at:format!("{}",1_700_000_000_000u64+i), ..sample()
        }).collect();
        list.swap(29,299);
        add(&mut list,Mark {created_at:"1800000000000".into(), ..sample()});
        assert_eq!(list.len(),300);
        assert_eq!(list[0].created_at,"1800000000000");
        assert_eq!(list[299].created_at,"1700000000001");
    }

    fn sample() -> Mark {
        Mark {
            page_index: 3, loc: Some((2, 16)), text: "가나다".to_owned(),
            start: 4, end: 13, color: 1, created_at: String::new(), imported: None, source_id: None, marker_color: None, extra: Default::default(),
        }
    }

    #[test]
    fn colored_lines_do_not_paint_an_entire_character_box() {
        let rect = Rect { x:3., y:5., w:25., h:18. };
        let (line,ink) = paint(rect,crate::notes::UNDERLINE,Some(6),TextOrientation::Horizontal);
        let (strike,_) = paint(rect,crate::notes::STRIKE,None,TextOrientation::Horizontal);
        assert!(line.h < 2. && strike.h < 2.);
        assert!(line.y>20. && strike.y>12. && strike.y<15.);
        assert_eq!(ink>>8,MARKS[6]);
        let underline=|o|paint(rect,crate::notes::UNDERLINE,None,o).0;
        assert!(underline(TextOrientation::Clockwise).x<5.);
        assert!(underline(TextOrientation::CounterClockwise).x>24.);
        assert!(underline(TextOrientation::Vertical).x>24.);
        assert!(underline(TextOrientation::Flipped).y<7.);
        let (fill,tint) = paint(rect,7,None,TextOrientation::Horizontal);
        assert_eq!(fill.h,rect.h);
        assert_eq!(tint,0xa8b95f80);
    }

    #[test]
    fn highlights_survive_reflow_across_a_korean_line_break() {
        let m = sample();
        assert_eq!(m.on_sheet(3, Some((2, 12)), "abc 가나다"), Some((4, 13)));
        assert_eq!(m.on_sheet(3, Some((2, 12)), "abc 가"), Some((4, 7)));
        assert_eq!(m.on_sheet(4, Some((2, 19)), "나다라"), Some((0, 6)));
        assert_eq!(m.on_sheet(5, Some((2, 25)), "가나다"), None);
        assert_eq!(m.on_sheet(3, Some((3, 12)), "abc 가나다"), None);
    }

    #[test]
    fn page_marks_repeat_without_duplicate_ink_and_keep_a_split_anchor() {
        let key = crate::reader::Key { index: 3, w: 100, h: 200, generation: 0, small: false,
            band: None, search: 1, notes: 1, selection: None };
        let first = Mark { color: crate::notes::UNDERLINE, ..sample() };
        let sheet = Sheet { anchor: Some((2, 12)), notes: vec![first.clone(), sample()] };
        let mut plan = Plan { query: "가나".to_owned(), sheets: HashMap::from([(3, sheet)]) };
        let marks = plan.for_page(key, "abc 가나다 가나다 가나");
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[0].bytes, 4..13);
        assert_eq!(marks[1].bytes, 14..23);
        assert_eq!(marks[1].paint, TextPaint::Underline(None));
        assert_eq!(marks[2].paint, TextPaint::Search);
        assert!(first.touches(4, Some((2, 19))));
        assert!(!first.touches(5, Some((2, 25))));
        assert!(!first.touches(4, Some((3, 19))));
        plan.sheets.insert(4, Sheet { anchor: Some((2, 19)), notes: vec![first] });
        let fragment = plan.for_page(crate::reader::Key { index: 4, search: 0, ..key }, "나다라 나다");
        assert_eq!(fragment.len(), 1);
        assert_eq!(fragment[0].bytes, 0..6);
    }

    #[test]
    fn pdf_marks_are_page_specific_and_resilient_to_repeated_words() {
        let m = Mark {loc: None, start: 10, end: 19, ..sample()};
        assert_eq!(m.on_sheet(3, None, "가나다 가나다"), Some((10, 19)));
        assert_eq!(m.on_sheet(4, None, "가나다 가나다"), None);
    }
}

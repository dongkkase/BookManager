//! Anchor marks to the spine text while pages are resized. Static sheets and
//! turning sheets share rectangles, including a mark that now spans two pages.
use super::{Mark, Picture, Place, Reader, Rect, RenderImage, Text, Arc};
use leaf::TextOrientation;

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
    let color = ink.unwrap_or_else(|| MARKS.get(style).copied().unwrap_or(MARKS[0]));
    let alpha = match color { 0xffe255 => 148, 0x52a9ff => 133, _ => 128 };
    (rect,(color << 8) | alpha)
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
    fn on_sheet(&self, page: usize, anchor: Option<(usize, usize)>, body: &str) -> Option<(usize, usize)> {
        let text = self.imported.as_ref().and_then(|h| h.matched.as_deref()).unwrap_or(&self.text);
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

impl Reader {
    pub(super) fn annotations(&self, page: usize, text: &Text) -> Vec<(Rect, u32)> {
        let mut marks = Vec::new();
        for mark in &self.session.highlights {
            if let Some((start, end)) = mark.on_sheet(page, self.loc(page), &text.value) {
                marks.extend(text.oriented_boxes(start,end).into_iter().map(|(r,direction)|paint(r,mark.color,mark.marker_color,direction)));
            }
        }
        let mut add = |start, end, color| {
            marks.extend(text.boxes(start, end).into_iter().map(|r| (r, color)));
        };
        if let Some(hit) = self.found.and_then(|i| self.results.get(i)).filter(|h| h.page == page) {
            add(hit.start, hit.end, 0xffb52296);
        }
        if let Some((i, start, end, _)) = self.selected() && i == page {
            add(start, end, 0x3b82f657);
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
    fn pdf_marks_are_page_specific_and_resilient_to_repeated_words() {
        let m = Mark {loc: None, start: 10, end: 19, ..sample()};
        assert_eq!(m.on_sheet(3, None, "가나다 가나다"), Some((10, 19)));
        assert_eq!(m.on_sheet(4, None, "가나다 가나다"), None);
    }
}

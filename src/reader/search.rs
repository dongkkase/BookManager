//! The viewer uses literal, case-sensitive matches. The library's global
//! search has its own tokenizer. Keep the original UTF-8 offsets so drawing
//! and copying a result do not depend on whitespace in the preview.
use super::*;

pub(super) const LIMIT:usize=200;

fn context_bytes(chars: impl Iterator<Item = char>) -> usize {
    let mut units = 0;
    chars.take_while(|c| {
        units += c.len_utf16();
        units <= 30
    }).map(char::len_utf8).sum()
}

fn collect_matches<T>(value: &str, query: &str, room: usize,
    mut map: impl FnMut(&str, usize, std::ops::Range<usize>) -> T) -> Vec<T> {
    let query = query.trim();
    if query.is_empty() || room == 0 || !query.contains(' ') && !value.contains(query) { return vec![]; }
    let mut normalized = String::with_capacity(value.len());
    let mut skipped = vec![];
    let mut blank = true;
    for (i, c) in value.char_indices() {
        if c.is_whitespace() {
            blank = true;
        } else {
            if blank {
                if !normalized.is_empty() { normalized.push(' '); }
                let delta = i - normalized.len();
                if delta > 0 && skipped.last().is_none_or(|&(_, n)| n != delta) {
                    skipped.push((normalized.len(), delta));
                }
            }
            normalized.push(c);
            blank = false;
        }
    }
    let original = |n: usize| {
        let count = skipped.partition_point(|&(i, _)| i <= n);
        n + if count == 0 { 0 } else { skipped[count - 1].1 }
    };
    normalized.match_indices(query).take(room).map(|(at, _)| {
        map(&normalized, at, original(at)..original(at + query.len()))
    }).collect()
}

pub(super) fn ranges(value: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    // The result list is capped for the book, not for the marks on the chosen sheet.
    collect_matches(value, query, usize::MAX, |_, _, range| range)
}

pub(super) fn hits(page: usize, value: &str, query: &str, room: usize) -> Vec<Hit> {
    let query = query.trim();
    collect_matches(value, query, room.min(LIMIT), |normalized, at, range| {
        let after = at + query.len();
        let left = at - context_bytes(normalized[..at].chars().rev());
        let right = after + context_bytes(normalized[after..].chars());
        let prefix = if left > 0 { "..." } else { "" };
        let suffix = if right < normalized.len() { "..." } else { "" };
        let content = &normalized[left..right];
        let summary = if content.chars().take(201).count() > 200 {
            format!("{prefix}{}...", content.chars().take(200).collect::<String>())
        } else { format!("{prefix}{content}{suffix}") };
        Hit { page, start: range.start, end: range.end, summary }
    })
}

impl Reader {
    pub(super) fn schedule_find(&mut self,resume:bool) {
        self.query_id+=1;
        if !resume {
            self.found=None;
            self.sides.left=ScrollHandle::new();
        }
        self.follow_hit=None;
        self.results.clear();
        self.finding= !self.submitted.is_empty();
        if self.finding || !resume {
            let _=self.sender.send(Task::Find(self.query_id,self.submitted.clone()));
        }
    }

    pub(super) fn choose_result(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(hit)=self.results.get(index) else {return;};
        let page=hit.page;
        self.found=Some(index);
        self.jump(page,w,cx);
        self.follow_hit=Some(page);
        self.reveal_hit(page,w,cx);
    }

    pub(super) fn reveal_hit(&mut self,page:usize,w:&mut Window,cx:&mut Context<Self>) {
        if self.follow_hit!=Some(page) {return;}
        let Some(text)=self.text_at(page) else {return;};
        self.follow_hit=None;
        let Some(hit)=self.found.and_then(|i|self.results.get(i)).filter(|h|h.page==page) else {return;};
        let Some(area)=text.boxes(hit.start,hit.end).into_iter().next() else {return;};
        let Some(size)=self.meta.sizes.get(page) else {return;};
        let target=self.page_size(page);
        let stage=self.stage();
        let left=(area.x+area.w*0.5)/size.w.max(1.);
        let top=area.y/size.h.max(1.);
        if self.scrolling() {
            let local=(top-stage.h*0.28/target.h.max(1.)).clamp(0.,1.);
            self.jump_at(page,local,w,cx);
        }
        if let Some(place)=self.places(self.page).into_iter().find(|p|p.index==page) {
            let x=place.rect.x+left*place.rect.w;
            let y=place.rect.y+top*place.rect.h;
            let dx=if target.w>stage.w && (x<24. || x>stage.w-24.) {stage.w*0.5-x}else{0.};
            let dy=if !self.scrolling() && target.h>stage.h && (y<12. || y>stage.h-32.) {stage.h*0.3-y}else{0.};
            if dx!=0. || dy!=0. {self.pan_by(dx,dy);}
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_counts_utf16_units_in_the_normalized_book() {
        let text = format!("  {}  \n\t바다\r\n풍경  {}  ", "𠀀".repeat(15), "A".repeat(33));
        let result = hits(3, &text, "바다 풍경", 1).pop().unwrap();
        assert_eq!(&text[result.start..result.end], "바다\r\n풍경");
        assert_eq!(result.summary, format!("...{} 바다 풍경 {}...", "𠀀".repeat(14), "A".repeat(29)));
        let plain = hits(3, &text, "바다", 1).pop().unwrap();
        assert_eq!(&text[plain.start..plain.end], "바다");
        assert!(plain.summary.starts_with(&format!("...{} 바다 풍경 ", "𠀀".repeat(14))));
    }

    #[test]
    fn exact_context_and_source_offsets_survive_collapsed_spaces() {
        let v="  첫째  \n차례    A B. 바다\t풍경. 바다 \r\n\n풍경 끝";
        let pair=hits(9,v,"바다 풍경",LIMIT);
        assert_eq!(pair.len(),2);
        assert_eq!(&v[pair[0].start..pair[0].end],"바다\t풍경");
        assert_eq!(&v[pair[1].start..pair[1].end],"바다 \r\n\n풍경");
        assert_eq!(pair[1].summary,"첫째 차례 A B. 바다 풍경. 바다 풍경 끝");
        assert_eq!(hits(0,v,"a b",LIMIT).len(),0);
        assert_eq!(hits(0,v,"바다",1).len(),1);
        assert_eq!(hits(0,"","",LIMIT).len(),0);
        assert_eq!(hits(0,&"A".repeat(500),"A",LIMIT).len(),200);
        assert_eq!(ranges(&"A".repeat(500), "A").len(), 500);
        assert_eq!(ranges(v, "바다 풍경"), pair.iter().map(|h| h.start..h.end).collect::<Vec<_>>());
        assert_eq!(ranges("AAaaa", "aa"), vec![2..4]);
        assert!(ranges("A B", "  ").is_empty());
    }
}

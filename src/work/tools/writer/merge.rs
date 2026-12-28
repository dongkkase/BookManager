use super::*;
use crate::work::panel::archive_check;

#[derive(Default)]
pub(super) struct Merge {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) headings: bool,
    pub(super) error: String,
}

impl Merge {
    fn new(current: usize, count: usize) -> Self {
        let first = current.min(count - 2);
        Self { first, last: first + 1, ..Default::default() }
    }

    fn select(&mut self, end: bool, index: usize) {
        if end {
            self.last = self.first + 1 + index;
        } else {
            self.first = index;
            self.last = self.last.max(index + 1);
        }
        self.error.clear();
    }
}

impl Editor {
    pub(super) fn prepare_merge(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        let Some(s) = &self.session else { return; };
        self.merge = Merge::new(s.i, s.project().chapters.len());
        let title = &s.project().chapters[self.merge.first].title;
        self.input.update(cx, |v, cx| v.set(title, w, cx));
    }

    pub(super) fn set_merge_range(&mut self, end: bool, i: usize, w: &mut Window, cx: &mut Context<Desk>) {
        let Some(s) = &self.session else { return; };
        let chapters = &s.project().chapters;
        let index = if end { self.merge.first + 1 + i } else { i };
        if index >= chapters.len() || !end && index + 1 == chapters.len() { return; }
        if !end && self.input.read(cx).content.as_ref() == chapters[self.merge.first].title {
            self.input.update(cx, |v, cx| v.set(&chapters[index].title, w, cx));
        }
        self.merge.select(end, i);
    }

    pub(super) fn can_merge(&self, cx: &App) -> bool {
        let field = self.input.read(cx);
        let title = field.content.trim();
        field.marked_range.is_none() && !title.is_empty() && title.encode_utf16().count() <= 2000
    }
}

impl Desk {
    pub(super) fn merge_options(&self, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let Some(s) = &t.session else { return col(); };
        let c = self.c;
        let m = &t.merge;
        let chapters = &s.project().chapters;
        let count = m.last - m.first + 1;
        let pad = self.writer_insets().0;
        let hint = |text: &'static str| label(text, 11., 400., c.muted).w_full().whitespace_normal()
            .line_height(px(interface::size(18.7)));
        let inputs = row().w_full().gap(px(12.)).mt(px(13.)).mb(px(14.))
            .child(self.writer_select(false, true, cx)).child(self.writer_select(true, true, cx));
        let title = col().w_full().gap(px(7.)).mb(px(1.))
            .child(label("합친 장 제목", 11., 400., c.muted).line_height(px(interface::size(17.))))
            .child(outline(c).w_full().h(px(interface::row_height(38.))).rounded(px(7.)).border_color(rgb(c.edge)).child(t.input.clone()));
        let keep = row().w_full().gap(px(8.)).items_start().rounded(px(4.))
            .child(archive_check(usize::from(m.headings), 1, c).mt(px(3.)))
            .child(label("두 번째 장부터 기존 장 제목을 본문 제목으로 남기기", 12., 400., c.ink)
                .line_height(px(interface::size(19.2))).whitespace_normal().flex_1());
        let keep = click(keep, "merge-head", cx, |d, _, cx| {
            let m = &mut d.studio_mut().merge;
            m.headings = !m.headings;
            cx.notify();
        });
        let selection = format!("{} · {} {}", interface::tr("합칠 장 · 책 순서"), number(count), interface::tr("장"));
        let mut form = col().w_full().gap(px(12.)).p(px(pad)).pb(px(pad + 12.))
            .child(hint("시작 장부터 끝 장까지 책 순서대로 하나의 장으로 합칩니다. 본문·이미지·표·각주·오디오를 유지하며 책 구성 되돌리기로 취소할 수 있습니다."))
            .child(inputs).child(title).child(keep)
            .child(label(selection, 11., 400., c.muted).line_height(px(interface::size(18.7))))
            .child(self.merge_list(&chapters[m.first..=m.last], cx))
            .child(hint("목차 포함 여부와 목차 표시 이름은 첫 장의 설정을 사용합니다. 사라지는 장으로 향하는 내부 링크는 합친 본문의 해당 위치로 연결합니다."));
        if chapters[m.first..=m.last].iter().any(|ch| !ch.css.trim().is_empty()) {
            form = form.child(label("장별 CSS도 순서대로 합칩니다. 합친 CSS는 전체 본문에 적용되어 기존과 모양이 달라질 수 있으며, 우선순위가 같으면 뒤쪽 규칙이 적용됩니다. 합친 뒤 미리보기를 확인하세요.", 12., 400., c.ink)
                .w_full().whitespace_normal().line_height(px(interface::size(19.2))).px(px(12.)).py(px(10.))
                .rounded(px(7.)).border_1().border_color(rgba(0xbc955450)).bg(rgba(0xbc955415)));
        }
        if !m.error.is_empty() {
            form = form.child(label(interface::tr(&m.error).to_owned(), 12., 400., c.danger).w_full().whitespace_normal());
        }
        form
    }

    fn merge_list(&self, chapters: &[Arc<Chapter>], cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let scroll = self.keys.inner.clone();
        let step = interface::size(17.) + 12.;
        let len = chapters.len();
        let height = (len as f32 * step + 22.).min(180.);
        // Count characters only for visible chapters, including when merging a whole book.
        let visible = (height / step).ceil() as usize + 2;
        let start = ((f32::from(-scroll.offset().y) / step) as usize).saturating_sub(1).min(len.saturating_sub(visible));
        let end = (start + visible).min(len);
        let mut list = col().id("merge-chapters").size_full().overflow_y_scroll().track_scroll(&scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).px(px(12.))
            .child(div().flex_none().h(px(10. + start as f32 * step)));
        for (i, chapter) in chapters.iter().enumerate().take(end).skip(start) {
            let title = if chapter.title.is_empty() { interface::tr("장") } else { &chapter.title };
            let chars = format!("{} {}", number(t.panels.count(chapter)), interface::tr("자"));
            let item = row().w_full().flex_none().h(px(step)).gap(px(12.))
                .child(line(format!("{}. {}", t.merge.first + i + 1, title), 12., 400., c.ink).pl(px(13.)).min_w_0())
                .child(label(chars, 10., 400., c.muted).flex_none());
            list = list.child(item);
        }
        list = list.child(div().flex_none().h(px(10. + (len - end) as f32 * step)));
        col().w_full().h(px(height)).relative().flex_none().border_1().border_color(rgb(c.line)).rounded(px(7.))
            .child(list).child(self.scroll_thumb(&scroll, height - 2., 57, cx))
    }

}

#[cfg(test)]
mod tests {
    use super::Merge;

    #[test]
    fn merge_starts_with_a_pair_and_keeps_the_end_after_the_start() {
        for count in [2, 3, 4, 2000] {
            for current in 0..count {
                let mut m = Merge::new(current, count);
                assert_eq!((m.first, m.last), (current.min(count - 2), (current + 1).min(count - 1)));
                assert!(!m.headings);
                m.select(false, 0);
                m.select(true, count - 2);
                assert_eq!((m.first, m.last), (0, count - 1));
                m.select(true, 0);
                m.select(false, count - 2);
                assert_eq!((m.first, m.last), (count - 2, count - 1));
            }
        }
    }
}

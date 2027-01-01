use super::*;

#[derive(Default)]
pub(super) struct Merge {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) headings: bool,
    pub(super) error: String,
    preview: std::cell::RefCell<Preview>,
}

#[derive(Default)]
struct Preview {
    width: f32,
    edges: Vec<f32>,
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
        self.preview.get_mut().edges.clear();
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
    pub(super) fn merge_options(&self, body_width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let Some(s) = &t.session else { return col(); };
        let c = self.c;
        let m = &t.merge;
        let chapters = &s.project().chapters;
        let count = m.last - m.first + 1;
        let (pad, _, input_height) = self.writer_insets();
        let width = body_width - 2. * pad;
        let hint = |text: &'static str| {
            let font = Lettering::workspace(11., 400., c.muted);
            let lines = font.normal_lines(interface::tr(text), px(width), None, w);
            shaped_paragraph(lines, width, leading(font.size, 1.7))
        };
        let inputs = row().w_full().gap(px(12.)).mt(px(13.)).mb(px(14.))
            .child(self.writer_select(false, true, cx)).child(self.writer_select(true, true, cx));
        let caption = label("합친 장 제목", 12., 550., c.muted).line_height(px((interface::size(12.) * 1.44).round()));
        let field = outline(c).w_full().h(px(input_height)).rounded(px(7.)).border_color(rgb(c.edge))
            .when(t.input.focus_handle(cx).is_focused(w), |d| d.shadow(choice_ring(c, false, true)));
        let title = col().w_full().gap(px(7.)).mb(px(1.))
            .child(TextInput::label(&t.input, caption, cx)).child(TextInput::padded(&t.input, field));
        let keep = row().group("checkbox-label").w_full().gap(px(8.)).items_start().rounded(px(4.))
            .child(style::native_checkbox(interface::size(15.).max(15.), m.headings, c).mt(px(3.)))
            .child(label("두 번째 장부터 기존 장 제목을 본문 제목으로 남기기", 12., 400., c.ink)
                .line_height(px(leading(interface::size(12.), 1.6))).whitespace_normal().flex_1());
        let keep = click(keep, "merge-head", cx, |d, _, cx| {
            let m = &mut d.studio_mut().merge;
            m.headings = !m.headings;
            cx.notify();
        });
        keyboard::checked(m.headings);
        let selection = format!("{} · {} {}", interface::tr("합칠 장 · 책 순서"), number(count), interface::tr("장"));
        let mut form = col().w_full().gap(px(12.)).p(px(pad)).pb(px(pad + 12.))
            .child(hint("시작 장부터 끝 장까지 책 순서대로 하나의 장으로 합칩니다. 본문·이미지·표·각주·오디오를 유지하며 책 구성 되돌리기로 취소할 수 있습니다."))
            .child(inputs).child(title).child(keep)
            .child(label(selection, 11., 400., c.muted).line_height(px(leading(interface::size(11.), 1.7))))
            .child(self.merge_list(&chapters[m.first..=m.last], width, w, cx))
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

    fn merge_list(&self, chapters: &[Arc<Chapter>], width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let scroll = self.keys.inner.clone();
        let font = Lettering::workspace(12., 400., c.ink);
        let small = Lettering::workspace_at_size(font.size * 5. / 6., 400., c.muted);
        let step = (font.size * 1.44).round();
        let title = |i: usize| {
            let name = chapters[i].title.as_str();
            if name.is_empty() { interface::tr("장") } else { name }
        };
        let count = |n| small.shape(&format!("{} {}", number(n), interface::tr("자")), w);
        let chars = |i: usize| count(t.panels.count(&chapters[i]));
        let mut preview = t.merge.preview.borrow_mut();
        // The merge dialog owns a fixed chapter range until a selector changes.
        // Cache row edges so a scroll only lays out the visible titles.
        if preview.width != width || preview.edges.is_empty() {
            let longest = count(usize::MAX).width;
            let mut gutter = if chapters.len() as f32 * (step + 12.) + 22. > 180. { 10. } else { 0. };
            loop {
                let available = px((width - 52. - gutter).max(1.));
                let mut top = 0.;
                preview.edges.clear();
                preview.edges.push(top);
                for i in 0..chapters.len() {
                    let lines = font.normal_lines(title(i), available, None, w);
                    let last = lines.last().map_or(px(0.), |line| line.width);
                    let room = available - last - px(12.);
                    // Avoid counting an off-screen chapter's body unless its
                    // character count could force the title onto another line.
                    let extra = room < longest && chars(i).width > room;
                    top += 12. + step * (lines.len().max(1) + usize::from(extra)) as f32;
                    preview.edges.push(top);
                }
                if top + 22. <= 180. || gutter > 0. { break; }
                gutter = 10.;
            }
            preview.width = width;
        }
        let edges = &preview.edges;
        let total = edges[chapters.len()];
        let height = (total + 22.).min(180.);
        let gutter = if total + 22. > height { 10. } else { 0. };
        let available = (width - 52. - gutter).max(1.);
        let offset = f32::from(-scroll.offset().y).clamp(0., total + 22. - height);
        let start = edges.partition_point(|&edge| edge < offset).saturating_sub(2);
        let end = edges.partition_point(|&edge| edge < offset + height).min(chapters.len());
        let mut list = col().id("merge-chapters").size_full().overflow_y_scroll().smooth_scroll(&scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).pl(px(38.)).pr(px(12. + gutter))
            .child(div().flex_none().h(px(10. + edges[start])));
        for i in start..end {
            let lines = font.normal_lines(title(i), px(available), None, w);
            let label = chars(i);
            let last = lines.last().map_or(px(0.), |line| line.width);
            let suffix = if last + px(12.) + label.width > px(available) { px(12.) } else { last + px(12.) };
            let marker = font.shape(&format!("{}.", t.merge.first + i + 1), w);
            let item_height = edges[i + 1] - edges[i];
            let item = col().w_full().flex_none().h(px(item_height)).relative().pt(px(6.))
                .child(shaped_caption(marker, step).absolute().right(relative(1.)).mr(px(3.)).top(px(6.)))
                .child(shaped_paragraph(lines, available, step))
                .child(shaped_caption(label, (small.size * 1.44).round()).absolute().left(suffix).bottom(px(6.)));
            list = list.child(item);
        }
        list = list.child(div().flex_none().h(px(10. + total - edges[end])));
        col().w_full().h(px(height)).relative().flex_none().border_1().border_color(rgb(c.line)).rounded(px(6.))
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

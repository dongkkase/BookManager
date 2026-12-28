use super::*;

// The search worker uses UTF-8 byte ranges. Limit the preview in characters,
// and only copy the two surrounding slices and the visible part of the match.
fn excerpt(text: &Rope, hit: Option<&Range<usize>>) -> (String, Option<Range<usize>>) {
    let end = text.len_chars();
    let Some(hit) = hit.filter(|hit| hit.start <= hit.end && hit.end <= text.len_bytes()) else {
        return (text.slice(..end.min(460)).to_string(), None);
    };
    let a = text.byte_to_char(hit.start);
    let b = text.byte_to_char(hit.end);
    let mut result = String::new();
    if a > 160 { result.push('…'); }
    result.extend(text.slice(a.saturating_sub(160)..a).chars());
    let start = result.len();
    result.extend(text.slice(a..b.min(a + 140)).chars());
    if b > a + 140 { result.push('…'); }
    if a == b { result.push('\u{2009}'); }
    let mark = start..result.len();
    result.extend(text.slice(b..end.min(b + 240)).chars());
    if b + 240 < end { result.push('…'); }
    (result, Some(mark))
}

impl Desk {
    fn txt_preview(&self, height: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.txt();
        let f = &t.searches[1];
        let scroll = self.cleaner_scroll(28);
        let bg = mix(c.panel, c.line, 0.2);
        let frame = col().w_full().flex_none().h(px(height))
            .bg(rgb(bg)).rounded(px(9.)).overflow_hidden();
        let Some(doc) = t.doc(1) else { return frame; };
        let d = doc.read(cx);
        let ready = !f.busy() && f.error.is_empty() && !f.term.read(cx).content.is_empty();
        if ready && f.hits.is_empty() {
            return frame.child(center().size_full().child(label("일치하는 내용이 없습니다.", 13., 400., c.muted)));
        }
        let hit = if ready {
            let index = f.current.unwrap_or_else(|| f.hits.partition_point(|item| item.start < d.range().start));
            f.hits.get(index).or_else(|| f.hits.first())
        } else { None };
        let (text, mark) = excerpt(d.text(), hit);
        let mut marks = Vec::new();
        if let Some(range) = &mark {
            marks.push((range.clone(), HighlightStyle {
                color: Some(rgb(0x272216).into()),
                background_color: Some(rgb(0xffe59c).into()),
                ..Default::default()
            }));
        }
        let base = style::text_style(13., 400., c.ink).whitespace_normal().w_full().flex_none().line_height(px(interface::size(13.) * 1.8));
        let (node, styled) = self.selectable_rich(base, Passage::TextExcerpt, 0, text.into(), marks, cx);
        let layout = styled.layout().clone();
        let body = col().id("txt-excerpt").size_full().p(px(16.)).overflow_y_scroll().child(node.child(styled));
        let handle = scroll.clone();
        let reveal = f.reveal.clone();
        let id = cx.entity_id();
        frame.child(self.scroll_region(body, scroll, 28, cx)).on_children_prepainted(move |_, w, _| {
            if !reveal.replace(false) { return; }
            let delta = mark.as_ref().and_then(|range| layout.position_for_index(range.start))
                .map_or(px(0.), |p| handle.offset().y + handle.bounds().center().y - p.y);
            let y = delta.clamp(-handle.max_offset().y, px(0.));
            if handle.offset().y != y {
                handle.set_offset(point(px(0.), y));
                w.on_next_frame(move |_, cx| cx.notify(id));
            }
        })
    }

    pub(super) fn txt_find_body(&self, padding: f32, compact: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let f = &self.txt().searches[1];
        let ready = !f.busy() && f.error.is_empty() && !f.term.read(cx).content.is_empty();
        let enabled = ready && f.total > 0;
        let mut title = interface::tr("정리 결과").to_owned();
        if ready {
            title.push_str(" · ");
            title.push_str(&interface::translated!("{}건", number(f.total)));
        }
        let search = center().h(px(30.)).rounded(px(6.)).px(px(7.)).gap(px(7.))
            .child(icon("Search", 15., c.muted))
            .child(label(["찾기", "Find", "検索"][interface::current()].to_owned(), 13., 400., c.muted));
        let heading = row().w_full().flex_none().child(label(title, 13., 700., c.ink)).child(grow());
        let heading = if enabled {
            heading.child(button(search, "txt-go", c, cx, |s, w, cx| s.txt_find_move(1, true, w, cx)))
        } else { heading.child(search.opacity(0.42)) };
        let fields = if self.txt().dialog_replace { 381. } else { 299. };
        let room = self.height - 32. - fields + if compact { 44. } else { 0. }
            - (interface::size(13.) - 13.).max(0.) * 7.;
        let height = (self.height * 0.37).min(245.).min(room).max(74.);
        let body = col().id("txt-find-body").w_full().min_h_0().flex_1().overflow_y_scroll()
            .track_scroll(&self.keys.scroll).p(px(padding)).gap(px(if compact { 12. } else { 16. }))
            .child(self.txt_search_bar(1, true, cx))
            .child(col().w_full().flex_none().gap(px(12.)).child(heading).child(self.txt_preview(height, cx)));
        let action = |text, primary, available| {
            let tint = |ink| if available { ink } else { mix(c.card, ink, 0.38) };
            let color = tint(if primary { c.button } else { c.ink });
            center().min_h(px(36.)).gap(px(7.)).px(px(11.)).rounded(px(9.)).border_1()
                .border_color(rgb(tint(if primary { c.accent } else { c.line })))
                .when(primary, |n| n.bg(rgb(tint(c.accent))).child(icon("Check", 15., color)))
                .child(label(text, 13., if primary { 650. } else { 400. }, color))
        };
        let mut foot = row().flex_none().w_full().flex_wrap().px(px(padding)).py(px(if compact { 9. } else { 14. }))
            .gap(px(8.)).border_t_1().border_color(rgb(c.line)).justify_end()
            .child(button(action("닫기", false, true), "txt-dismiss", c, cx, Self::close_txt_dialog));
        let actions = [(false, "바꾸기", "txt-replace"), (true, "모두 바꾸기", "txt-all")];
        for (all, name, id) in actions.into_iter().filter(|_| self.txt().dialog_replace) {
            let control = action(name, all, enabled);
            foot = if enabled {
                foot.child(click(control, id, cx, move |s, w, cx| s.replace_txt(all, w, cx))
                    .hover(move |n| n.bg(rgb(if all { mix(c.accent, c.ink, 0.12) } else { c.hover }))))
            } else { foot.child(control) };
        }
        col().flex_1().w_full().child(body).child(foot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn excerpt_keeps_unicode_boundaries_and_limits_all_three_sections() {
        let source = Rope::from_str(&format!("{}{}{}", "하\n".repeat(150), "💭".repeat(220), "한".repeat(500)));
        let range = source.char_to_byte(300)..source.char_to_byte(520);
        let (preview, mark) = excerpt(&source, Some(&range));
        let mark = mark.unwrap();
        assert_eq!(&preview[..mark.start], format!("…{}", "하\n".repeat(80)));
        assert_eq!(&preview[mark.clone()], format!("{}…", "💭".repeat(140)));
        assert_eq!(&preview[mark.end..], format!("{}…", "한".repeat(240)));
        assert_eq!(excerpt(&source, None).0.chars().count(), 460);
        let (empty, range) = excerpt(&source, Some(&(source.len_bytes()..source.len_bytes())));
        assert_eq!(&empty[range.unwrap()], "\u{2009}");
        assert_eq!(excerpt(&Rope::new(), None), (String::new(), None));
    }
}

use super::*;
use panel::Layout;

impl Desk {
    pub(super) fn art_candidate_button(&self, card: Div, source: &'static str, i: usize, selected: bool,
        cx: &Context<Self>, action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let c = self.c;
        let key = shell::BarButton::ToolAction(source, i);
        let amount = if selected { 1. } else { self.bar_hover.amount(key) };
        let card = card.bg(rgb(mix(c.card, c.tint, amount))).border_color(rgb(mix(c.line, c.accent, amount)));
        let control = click(card, (source, i), cx, action)
            .active(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)));
        self.bar_button(control, key, cx)
    }

    pub(super) fn gallery_panel(&self, l: Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let grid = &t.gallery;
        let Some(book) = t.current.as_ref() else { return div(); };
        let disabled = t.report.is_some();
        let placeholder = |text| center().w_full().flex_1().p(px(15.))
            .child(label(text, 12., 470., c.muted).whitespace_normal().text_center());
        if !matches!(Media::of(&book.path), Media::Comic | Media::Book) {
            return placeholder("이 파일에서는 내부 이미지를 선택할 수 없습니다. ZIP, CBZ, 7Z, CB7, RAR, CBR 또는 EPUB 파일을 선택하세요.");
        }
        let source = interface::translated!("이미지 원본: {}", filename(&book.path));
        let mut header = row().w_full().flex_none().h(px(interface::row_height(51.))).px(px(15.)).gap(px(6.))
            .border_b_1().border_color(rgb(c.line)).child(icon("FileArchive", 15., c.muted))
            .child(line(source, 12., 500., c.muted).flex_1());
        let first = grid.page * images::PAGE;
        for next in [false, true] {
            if next && grid.total > 0 {
                let count = interface::translated!("{}–{} / {}개 이미지", number(first + 1), number(first + grid.items.len()), number(grid.total));
                header = header.child(label(count, 11., 510., c.muted));
            }
            let glyph = if next { "ChevronRight" } else { "ChevronLeft" };
            let button_node = center().size(px(28.)).rounded(px(6.)).child(icon(glyph, 15., c.muted));
            if !t.fetching && !disabled && if next { grid.page + 1 < grid.pages() } else { grid.page > 0 } {
                let page = if next { grid.page + 1 } else { grid.page - 1 };
                let page_button = button(button_node, ("art-archive-page", usize::from(next)), c, cx,
                    move |s, w, cx| s.tool_gallery(page, w, cx));
                header = header.child(explain(page_button, if next { "다음" } else { "이전" }, c));
            } else { header = header.child(button_node.opacity(0.45)); }
        }
        let panel = col().w_full().flex_1().min_h_0().child(header);
        if t.fetching { return panel.child(placeholder("이미지를 불러오는 중…")); }
        if !t.gallery_error.is_empty() {
            let retry = button(chip("RotateCcw", "다시 불러오기", c), "art-archive-retry", c, cx,
                |s, w, cx| s.tool_gallery(0, w, cx));
            return panel.child(center().gap(px(8.)).flex_1().child(line(t.gallery_error.clone(), 12., 530., c.danger)).child(retry));
        }
        if grid.items.is_empty() { return panel.child(placeholder("선택할 수 있는 이미지가 없습니다.")); }
        let gap = if l.compact { 8. } else { 12. };
        let pad = if l.compact { 8. } else { 13. };
        let available = l.main - 2. - 2. * pad;
        let count = ((available + gap) / (if l.compact { 120. } else { 136. } + gap)).floor().max(1.);
        let width = ((available + gap) / count - gap).floor();
        let mut grid_view = row().flex_wrap().gap(px(gap)).items_start().content_start()
            .id("cover-archive-grid").size_full().px(px(pad)).py(px(if l.compact { 8. } else { 10. })).overflow_y_scroll();
        let origin = t.scope.as_ref().and_then(|scope| t.origins.get(scope));
        for (i, entry) in grid.items.iter().enumerate() {
            let selected = matches!(origin, Some(Origin::Archive(path, name)) if *path == book.path && name == &entry.name);
            let mut art = center().w_full().h(px((width - 16.) * 1.25)).p(px(6.)).flex_none().relative()
                .bg(rgb(c.panel)).rounded(px(5.)).overflow_hidden();
            let dimensions = if let Some((image, x, y)) = &entry.preview {
                let ratio = ((width - 28.) / *x as f32).min(((width - 16.) * 1.25 - 12.) / *y as f32);
                art = art.child(image.frame(*x as f32 * ratio, *y as f32 * ratio, true));
                format!("{x} × {y}")
            } else {
                art = art.child(icon("ImageOutline", 26., c.muted));
                interface::tr("미리보기 없음").to_owned()
            };
            let key = label(number(first + i + 1), 11., 590., 0xffffff).absolute().left(px(5.)).top(px(5.))
                .bg(rgba(0x10212bd6)).rounded(px(4.)).py(px(2.)).px(px(5.));
            art = art.child(key).when(selected, |n| n.child(center().absolute().top(px(4.)).right(px(4.)).size(px(21.))
                .rounded_full().bg(rgb(c.accent)).child(icon("Check", 15., c.button))));
            let tip = if entry.current { format!("{} · {}", entry.name, interface::tr("기존 표지")) } else { entry.name.clone() };
            let tile = col().w(px(width)).flex_none().min_w_0().p(px(7.)).gap(px(3.)).border_1().rounded(px(9.))
                .border_color(rgb(if selected { c.accent } else { c.line })).when(selected, |n| n.bg(rgb(c.tint)))
                .child(art).child(line(filename(Path::new(&entry.name)), 12., 540., c.ink)).child(line(dimensions, 11., 440., c.muted));
            if disabled { grid_view = grid_view.child(tile.opacity(0.48)); }
            else {
                let tile = self.art_candidate_button(tile, "art-gallery-item", i, selected, cx,
                    move |s, w, cx| s.gallery_choice(i, w, cx));
                grid_view = grid_view.child(explain(tile, tip, c));
            }
        }
        panel.child(self.scroll_region(grid_view, &t.gallery_scroll, 50, cx).h_full())
    }
}

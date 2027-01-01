use super::*;
use panel::Layout;

pub(super) struct Grid {
    pub(super) columns: usize,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) gap: f32,
    pub(super) inset: f32,
    pad: f32,
    gutter: f32,
}

impl Grid {
    pub(super) fn new(l: Layout, scroll: &ScrollHandle) -> Self {
        let (gap, pad, min, inset) = if l.compact { (8., 8., 120., 8.) } else { (12., 13., 136., 10.) };
        let gutter = if scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let space = l.main - 2. - 2. * pad - gutter + gap;
        let columns = (space / (min + gap)).floor().max(1.) as usize;
        let width = space / columns as f32 - gap;
        let height = ((width - 16.) * 1.25).min(192.);
        Self { columns, width, height, gap, inset, pad, gutter }
    }

    pub(super) fn list(&self, id: &'static str) -> Stateful<Div> {
        col().gap(px(self.gap)).id(id).size_full().pl(px(self.pad)).pr(px(self.pad + self.gutter))
            .py(px(self.inset)).overflow_y_scroll()
    }

    pub(super) fn row(&self) -> Div {
        row().w_full().flex_none().gap(px(self.gap)).items_start()
    }
}

impl Desk {
    pub(super) fn art_candidate_button(&self, card: Div, source: &'static str, i: usize, selected: bool,
        cx: &Context<Self>, action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let c = self.c;
        let key = shell::BarButton::ToolAction(source, i);
        let amount = if selected { 1. } else { self.bar_hover.amount(key) };
        let card = card.bg(rgb(mix(c.card, c.tint, amount))).border_color(rgb(mix(c.line, c.accent, amount)));
        let card = card.relative().when(selected, |node| node.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
            w.paint_quad(gpui::outline(bounds, rgb(c.accent), BorderStyle::default()).corner_radii(px(8.)).border_widths(px(1.)));
        }).absolute().inset_0()));
        let control = click(card, (source, i), cx, action)
            .active(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)));
        self.bar_button(control, key, cx)
    }

    pub(super) fn art_page_button(&self, id: &'static str, next: bool, enabled: bool,
        cx: &Context<Self>, action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> AnyElement {
        let c = self.c;
        let key = shell::BarButton::ToolAction(id, usize::from(next));
        let amount = if enabled { self.bar_hover.amount(key) } else { 0. };
        let glyph = if next { "ChevronRight" } else { "ChevronLeft" };
        let node = center().size(px(28.)).rounded(px(7.)).bg(rgb(mix(c.card, c.hover, amount)))
            .child(icon(glyph, 15., mix(c.muted, c.ink, amount)));
        if !enabled { return node.opacity(0.45).into_any_element(); }
        let button = self.bar_button(click(node, (id, usize::from(next)), cx, action), key, cx);
        style::title_hint(button, if next { "다음" } else { "이전" }, c).into_any_element()
    }

    pub(super) fn art_check(&self) -> Div {
        center().absolute().top(px(5.)).right(px(5.)).size(px(21.)).rounded_full()
            .shadow(vec![style::outline_ring(self.c.card, 2.)]).bg(rgb(self.c.accent))
            .child(icon("Check", 14., self.c.button))
    }

    pub(super) fn gallery_panel(&self, l: Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let grid = &t.gallery;
        let Some(book) = t.current.as_ref() else { return div(); };
        let disabled = t.report.is_some();
        let placeholder = |text| center().w_full().flex_1().p(px(12.))
            .child(label(text, 11., 400., c.muted).line_height(px(interface::size(11.) * 1.6))
                .whitespace_normal().text_center());
        if !matches!(Media::of(&book.path), Media::Comic | Media::Book) {
            return placeholder("이 파일에서는 내부 이미지를 선택할 수 없습니다. ZIP, CBZ, 7Z, CB7, RAR, CBR 또는 EPUB 파일을 선택하세요.");
        }
        let source = interface::translated!("이미지 원본: {}", filename(&book.path));
        let source = row().gap(px(6.)).id("art-archive-source")
            .child(icon("FileArchive", 15., c.muted)).child(line(source, 11., 400., c.muted));
        let mut header = row().w_full().flex_none().justify_between().h(px((interface::size(34.) + 16.).max(51.)))
            .px(px(15.)).gap(px(8.)).border_b_1().border_color(rgb(c.line))
            .child(style::title_hint(source, book.path.to_string_lossy().into_owned(), c));
        let first = grid.page * images::PAGE;
        if !t.fetching && t.gallery_error.is_empty() && !grid.items.is_empty() {
            let count = interface::translated!("{}–{} / {}개 이미지", number(first + 1), number(first + grid.items.len()), number(grid.total));
            let page = grid.page;
            header = header.child(row().gap(px(6.)).flex_none()
                .child(self.art_page_button("art-archive-page", false, !disabled && page > 0, cx,
                    move |s, w, cx| s.tool_gallery(page.saturating_sub(1), w, cx)))
                .child(label(count, 11., 400., c.muted))
                .child(self.art_page_button("art-archive-page", true, !disabled && page + 1 < grid.pages(), cx,
                    move |s, w, cx| s.tool_gallery(page + 1, w, cx))));
        }
        let panel = col().w_full().flex_1().min_h_0().child(header);
        if t.fetching { return panel.child(placeholder("이미지를 불러오는 중…")); }
        if !t.gallery_error.is_empty() {
            let retry = button(chip("RotateCcw", "다시 불러오기", c), "art-archive-retry", c, cx,
                |s, w, cx| s.tool_gallery(0, w, cx));
            return panel.child(center().gap(px(8.)).flex_1().child(line(t.gallery_error.clone(), 12., 530., c.danger)).child(retry));
        }
        if grid.items.is_empty() { return panel.child(placeholder("선택할 수 있는 이미지가 없습니다.")); }
        let layout = Grid::new(l, &t.gallery_scroll);
        let (width, height) = (layout.width, layout.height);
        let mut grid_view = layout.list("cover-archive-grid");
        let origin = t.scope.as_ref().and_then(|scope| t.origins.get(scope));
        let mut line_items = layout.row();
        for (i, entry) in grid.items.iter().enumerate() {
            let selected = matches!(origin, Some(Origin::Archive(path, name)) if *path == book.path && name == &entry.name);
            let mut art = center().w_full().h(px(height)).mb(px(3.)).p(px(6.)).flex_none().relative()
                .bg(rgb(c.panel)).rounded(px(5.)).overflow_hidden();
            let dimensions = if let Some((image, x, y)) = &entry.preview {
                let ratio = ((width - 28.) / *x as f32).min((height - 12.) / *y as f32);
                art = art.child(image.frame(*x as f32 * ratio, *y as f32 * ratio, true));
                format!("{x} × {y}")
            } else {
                art = art.child(icon("ImageOutline", 24., c.muted));
                interface::tr("미리보기 없음").to_owned()
            };
            let key = label(number(first + i + 1), 11., 400., 0xffffff).line_height(px(interface::size(11.) * 1.45)).absolute().left(px(5.)).top(px(5.))
                .bg(rgba(0x15212bd9)).rounded(px(4.)).py(px(2.)).px(px(5.));
            art = art.child(key).when(selected, |n| n.child(self.art_check()));
            let tip = if entry.current { format!("{} · {}", entry.name, interface::tr("기존 표지")) } else { entry.name.clone() };
            let tile = col().w(px(width)).flex_none().min_w_0().p(px(7.)).gap(px(3.)).border_1().rounded(px(9.))
                .border_color(rgb(if selected { c.accent } else { c.line })).when(selected, |n| n.bg(rgb(c.tint)))
                .child(art)
                .child(line(entry.name.clone(), 12., 600., c.ink).w_full().px(px(2.)).line_height(px(interface::size(12.) * 1.4)))
                .child(line(dimensions, 11., 450., c.muted).w_full().px(px(2.)).line_height(px(interface::size(11.) * 1.4)));
            if disabled { line_items = line_items.child(tile.opacity(0.48)); }
            else {
                let tile = self.art_candidate_button(tile, "art-gallery-item", i, selected, cx,
                    move |s, w, cx| s.gallery_choice(i, w, cx));
                line_items = line_items.child(style::title_hint(tile, tip, c));
            }
            if (i + 1).is_multiple_of(layout.columns) || i + 1 == grid.items.len() {
                grid_view = grid_view.child(line_items);
                line_items = layout.row();
            }
        }
        panel.child(self.scroll_region(grid_view, &t.gallery_scroll, 50, cx).h_full())
    }
}

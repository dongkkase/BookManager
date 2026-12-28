use super::*;

impl Desk {
    pub(super) fn empty_detail(&self, side: bool, size: f32, w: &Window) -> Stateful<Div> {
        let c = self.c;
        let art = col().flex_none().items_center().gap(px(8.))
            .child(center().w(px(if side { 84. } else { 55. })).h(px(if side { 108. } else { 80. }))
                .rounded_l(px(4.)).rounded_r(px(10.)).border_1().border_dashed().border_color(rgb(c.line))
                .bg(rgb(mix(c.card, c.tint, 0.55))).child(icon("BookOpen", 32., c.accent).opacity(0.75)))
            .child(div().w(px(100.)).h(px(7.)).rounded_full().bg(rgb(c.line)))
            .child(div().w(px(72.)).h(px(7.)).rounded_full().bg(rgb(c.line)));
        let title = interface::tr("선택한 항목이 없습니다");
        let hint = interface::tr("폴더나 책을 선택하면 상세 정보와 파일 작업이 표시됩니다.");
        let heading = Lettering { size: interface::size(15.), weight: 680., ink: c.ink, spacing: -0.025 };
        let caption = Lettering { size: interface::size(13.), weight: 450., ink: c.muted, spacing: -0.015 };
        let available = if side { size - 40. } else { self.grid.width - 162. };
        let width = available.min(f32::from(heading.shape(title, w).width)
            .max(f32::from(caption.shape(hint, w).width).min(if side { caption.size * 16. } else { available }))).max(1.);
        let block = |face: Lettering, text, ratio, limit: f32| {
            let lines = face.wrap_lines(text, px(limit.ceil()), None, w);
            col().w_full().flex_none().when(side, |n| n.items_center())
                .children(lines.into_iter().map(|line| shaped_caption(line, leading(face.size, ratio))))
        };
        let prompt = col().w(px(width)).flex_none().gap(px(if side { 7. } else { 4. }))
            .child(block(heading, title, 1.45, width))
            .child(block(caption, hint, 1.65, if side { width.min(16. * caption.size) } else { width }));
        let content = if side {
            col().items_center().justify_center().gap(px(21.)).pb(px((size * 0.18).min(80.)))
        } else { center().gap(px(22.)) };
        col().size_full().id("detail-empty").overflow_y_scroll()
            .child(content.flex_none().min_h_full().w_full().px(px(20.)).child(art).child(prompt))
    }

    pub(super) fn empty_browse(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let center_box = col().size_full().items_center().justify_center().gap(px(10.));
        if b.needs_results(&self.lib) {
            let spinner = icon("SupportSpinner", 22., c.muted);
            let node = if cx.global::<settings::Motion>().reduced(cx) {
                center_box.child(spinner)
            } else {
                center_box.child(spinner.with_animation("search-busy",
                    Animation::new(Duration::from_millis(900)).repeat().with_max_fps(30.),
                    |n,t| n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))))
            };
            return node.child(label("등록 라이브러리 검색 중...", 12., 500., c.muted));
        }
        let warning = self.search_result().and_then(|r| r.warning);
        let filtered = !b.query.trim().is_empty() || b.route.browse_filters() && b.filter_on() || warning.is_some();
        if b.route.reading_list() && !filtered {
            let title = match b.route {
                Route::Favorites => "즐겨찾기가 없습니다",
                Route::Recent => "최근 읽은 항목이 없습니다.",
                Route::Collections => "등록된 컬렉션이 없습니다. 새 컬렉션을 만들어 보세요.",
                _ => "목록에 파일이나 폴더가 없습니다.",
            };
            let glyph = if b.route == Route::Favorites { "SupportStar" } else { "ReaderBookOpen" };
            return center_box.child(icon(glyph, 22., c.muted)).child(label(title, 12., 500., c.muted));
        }

        let (glyph, size, title, details) = if filtered {
            ("Search", 32., warning.unwrap_or("조건에 맞는 항목이 없습니다"), b.query.trim().to_owned())
        } else if let Route::Folder(id) = b.route {
            ("FolderOpen", 34., "폴더가 비어 있습니다", self.lib.folders[id].path.display().to_string())
        } else {
            ("FolderOpen", 34., "스캔할 폴더를 선택하세요", String::new())
        };
        let width = (self.grid.width - 40.).max(1.);
        let block = |face: Lettering, text: &str, limit: f32| {
            let lines = face.normal_lines(text, px(limit), None, w);
            col().flex_none().items_center().w_full().children(lines.into_iter().map(|line| {
                let height = f32::from(line.ascent.round() + line.descent.round());
                shaped_caption(line, height)
            }))
        };
        let mut panel = col().min_h_full().w_full().items_center().justify_center().flex_none().gap(px(12.)).p(px(20.))
            .child(center().flex_none().size(px(size + 32.)).rounded(px(18.)).bg(rgb(c.tint))
                .child(icon(glyph, size, c.accent)))
            .child(block(Lettering::listing(16., 680., c.ink), interface::tr(title), width));
        if !details.is_empty() {
            panel = panel.child(block(Lettering::listing(12., 500., c.muted), &details, width * 0.8));
        }
        let action = |name: &'static str| {
            let face = Lettering::listing(12., 620., c.button);
            let caption = face.shape(interface::tr(name), w);
            center().flex_none().px(px(13.)).py(px(7.)).bg(rgb(c.accent)).rounded(px(7.))
                .child(shaped_caption(caption, leading(face.size, 1.25)))
        };
        if filtered {
            panel = panel.child(click(action("검색과 필터 해제"), "reset-search", cx, |s, w, cx| {
                s.browser.reset_filters();
                s.browser.folded.clear();
                s.apply_search(String::new(), w, cx);
            }));
        } else if matches!(b.route, Route::Folder(_)) && self.can_go_up() {
            panel = panel.child(click(action("상위 폴더로 이동"), "empty-parent", cx, Desk::go_up));
        }
        div().size_full().child(div().size_full().id("empty-browse").overflow_y_scroll().child(panel))
    }
}

use super::*;

impl Desk {
    pub(super) fn empty_browse(&self, cx: &Context<Self>) -> Div {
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
        if b.route.reading_list() {
            let title = match b.route {
                Route::Favorites => "즐겨찾기가 없습니다",
                Route::Recent => "최근 읽은 항목이 없습니다.",
                Route::Collections => "등록된 컬렉션이 없습니다. 새 컬렉션을 만들어 보세요.",
                _ => "목록에 파일이나 폴더가 없습니다.",
            };
            let glyph = if b.route == Route::Favorites { "Star" } else { "BookOpen" };
            return center_box.child(icon(glyph, 22., c.muted)).child(label(title, 12., 500., c.muted));
        }

        let warning = self.search_result().and_then(|r| r.warning);
        let filtered = b.filter_on() || warning.is_some();
        let (glyph, size, title, details) = if filtered {
            ("Search", 32., warning.unwrap_or("조건에 맞는 항목이 없습니다"), b.query.clone())
        } else if let Route::Folder(id) = b.route {
            ("FolderOpen", 34., "폴더가 비어 있습니다", self.lib.folders[id].path.display().to_string())
        } else {
            ("FolderOpen", 34., "스캔할 폴더를 선택하세요", String::new())
        };
        let mut panel = center_box.gap(px(12.)).p(px(20.)).text_center()
            .child(center().flex_none().size(px(size + 32.)).rounded(px(18.)).bg(rgb(c.tint))
                .child(icon(glyph, size, c.accent)))
            .child(label(title, 16., 680., c.ink).whitespace_normal().line_height(px(interface::size(24.))));
        if !details.is_empty() {
            panel = panel.child(label(details, 12., 500., c.muted).max_w(relative(0.8)).whitespace_normal()
                .line_height(px(interface::size(18.))));
        }
        let action = |name: &'static str| center().flex_none().px(px(13.)).h(px(interface::row_height(29.)))
            .bg(rgb(c.accent)).rounded(px(7.)).child(label(name, 12., 620., c.button));
        if filtered {
            panel = panel.child(click(action("검색과 필터 해제"), "reset-search", cx, |s, w, cx| {
                s.browser.reset_filters();
                s.browser.folded.clear();
                s.apply_search(String::new(), w, cx);
            }).hover(|n| n.opacity(0.9)));
        } else if matches!(b.route, Route::Folder(_)) && self.parent_route(b.route) != b.route {
            panel = panel.child(click(action("상위 폴더로 이동"), "empty-parent", cx, |s, w, cx| {
                s.go(s.parent_route(s.browser.route), w, cx);
            }).hover(|n| n.opacity(0.9)));
        }
        panel
    }
}

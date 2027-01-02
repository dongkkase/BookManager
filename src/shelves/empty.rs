use super::*;

impl Desk {
    pub(crate) fn folder_scan_feedback(&self, compact: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let key = shell::BarButton::Browse("directory-stop", 0);
        let focus = keyboard::was_focus_visible("directory-stop", w);
        let t = if focus { 1. } else { self.bar_hover.amount(key) };
        let face = if compact { Lettering::workspace(12., 600., c.ink) }
            else { Lettering::workspace(14., 600., 0xf5f7fc) };
        let caption = interface::tr("폴더 스캔 중...");
        let stop = interface::tr("작업 중단");
        let small = Lettering::workspace(11., 580., mix(c.danger, 0xffffff, t));
        let button = if compact {
            center().gap(px(7.)).px(px(10.)).py(px(2.)).min_h(px(24.)).min_w(px(108.))
                .rounded(c.round(8.)).border_1().border_color(rgba((mix(c.danger, 0xffb6bf, t) << 8) | (77. + 178. * t) as u32))
                .bg(rgb(mix(c.card, 0xa32235, t)))
                .child(center().size(px(12.)).child(div().size(px(10.)).rounded(px(1.5)).bg(rgb(mix(c.danger, 0xffffff, t)))))
                .child(shaped_caption(small.shape(stop, w), leading(small.size, 1.25)))
        } else {
            process_stop_button("작업 중단", t, c, w)
        };
        let button = self.bar_button(click(button.flex_none(), "directory-stop", cx, Self::stop_directory_scan), key, cx);
        let width = (self.grid.width - 32.).max(1.);
        let rail_width = if compact { (41. + f32::from(small.shape(stop, w).width)).max(108.) }
            else { (width - 20. - 9. * plain_width(w, "0", 12., 600.)).clamp(1., 320.) };
        let mut rail = div().relative().flex_none().w(px(rail_width)).h(px(5.)).rounded_full().overflow_hidden()
            .bg(if compact { rgb(c.line) } else { rgba(0xffffff33) });
        if reduced {
            rail = rail.child(pending_stripes());
        } else {
            let fill = div().absolute().h_full().w(px(rail_width * 0.4)).rounded_full()
                .bg(rgb(if compact { c.accent } else { mix(0xffffff, c.accent, 0.55) }));
            rail = rail.child(fill.with_animation("directory-progress", Animation::new(Duration::from_millis(1800)).repeat(),
                move |n, t| n.left(px(rail_width * (1.4 * t - 0.4)))));
        }
        if compact {
            let text = face.ellipsis(caption.to_owned(), leading(face.size, 1.4)).flex_1().min_w_0().id("scan-caption");
            return row().gap(px(8.)).min_w_0()
                .child(title_hint(text, caption, c))
                .child(col().flex_none().items_center().gap(px(3.))
                    .child(center().h(px(small.size)).child(rail)).child(button));
        }
        let height = (self.grid.height - 32.).max(1.);
        let size = if reduced { 72. } else { (width * 0.42).min(150.) }.min(height * 0.35);
        let picture = if reduced { self.art.logo(size, false).into_any_element() }
            else { div().size(px(size)).flex_none().when(!crate::custom_media::loading::configured(cx), |n| n.mb(px(-26.)))
                .child(crate::custom_media::loading::Indicator("scan-loading")).into_any_element() };
        let text = shaped_caption(face.truncate(caption, px(width), w), leading(face.size, 1.4)).flex_none().id("scan-caption");
        let content = col().min_h_full().w_full().items_center().justify_center().p(px(16.)).gap(px(12.))
            .child(picture).child(title_hint(text, caption, c))
            .child(col().flex_none().items_center().gap(px(14.))
                .child(center().h(px(leading(interface::size(12.), 1.5))).child(rail)).child(button));
        div().size_full().bg(rgba(0x060b10b8))
            .child(crate::style::scroll::Area(div().size_full().id("scan-panel").overflow_y_scroll().child(content)))
    }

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
        let heading = Lettering { spacing: -0.025, ..Lettering::listing(15., 680., c.ink) };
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
        if self.scanning_folder().is_some() {
            return self.folder_scan_feedback(false, w, cx);
        }
        let center_box = col().size_full().items_center().justify_center().gap(px(10.));
        let message = |title| Lettering::workspace(12., 500., c.muted)
            .centered_lines(interface::tr(title), self.grid.width, w);
        if b.needs_results(&self.lib) {
            return center_box.child(message("등록 라이브러리 검색 중..."));
        }
        let warning = self.search_result().and_then(|r| r.warning());
        let filtered = !b.query.trim().is_empty() || b.route.browse_filters() && b.filter_on() || warning.is_some();
        if b.route.reading_list() && !filtered {
            let title = match b.route {
                Route::Favorites => "즐겨찾기가 없습니다",
                Route::Recent => "최근 읽은 항목이 없습니다.",
                Route::Collections => "등록된 컬렉션이 없습니다. 새 컬렉션을 만들어 보세요.",
                _ => "목록에 파일이나 폴더가 없습니다.",
            };
            let glyph = if b.route == Route::Favorites { "SupportStar" } else { "ReaderBookOpen" };
            return center_box.child(icon(glyph, 22. * interface::scale(), c.muted)).child(message(title));
        }

        let issue = self.folder_issue();
        let (glyph, size, title, details) = if let Some(issue) = &issue {
            (issue.icon, 32., issue.title.as_str(), self.lib.folders[issue.id].path.display().to_string())
        } else if filtered {
            ("Search", 32., interface::tr(warning.unwrap_or("조건에 맞는 항목이 없습니다")), b.query.trim().to_owned())
        } else if let Route::Folder(id) = b.route {
            ("FolderOpen", 34., interface::tr("폴더가 비어 있습니다"), self.lib.folders[id].path.display().to_string())
        } else {
            ("FolderOpen", 34., interface::tr("스캔할 폴더를 선택하세요"), String::new())
        };
        let width = (self.grid.width - 40.).max(1.);
        let heading = Lettering::listing(16., 680., c.ink).centered_lines(title, width, w);
        let mut panel = col().min_h_full().w_full().items_center().justify_center().flex_none().gap(px(12.)).p(px(20.))
            .child(center().flex_none().size(px(size + 32.)).rounded(px(18.)).bg(rgb(c.tint))
                .child(icon(glyph, size, c.accent)))
            .child(title_hint(heading.id("empty-heading"), issue.as_ref().map(|i| i.detail.clone()).unwrap_or_default(), c));
        if !details.is_empty() {
            panel = panel.child(Lettering::listing(12., 500., c.muted).centered_lines(&details, width * 0.8, w));
        }
        let action = |name: &'static str| {
            let face = Lettering::listing(12., 620., c.button);
            let caption = face.shape(interface::tr(name), w);
            center().flex_none().px(px(13.)).py(px(7.)).bg(rgb(c.accent)).rounded(px(7.))
                .child(shaped_caption(caption, leading(face.size, 1.25)))
        };
        if let Some(issue) = issue {
            panel = panel.child(click(action("새로고침"), "directory-retry", cx, move |s, w, cx| {
                s.refresh_directory(issue.id, w, cx);
            }));
        } else if filtered {
            panel = panel.child(click(action("검색과 필터 해제"), "reset-search", cx, |s, w, cx| {
                s.browser.reset_filters();
                s.browser.folded.clear();
                s.apply_search(String::new(), w, cx);
            }));
        } else if matches!(b.route, Route::Folder(_)) && self.can_go_up() {
            panel = panel.child(click(action("상위 폴더로 이동"), "empty-parent", cx, Desk::go_up));
        }
        div().size_full().child(crate::style::scroll::Area(div().size_full().id("empty-browse").overflow_y_scroll().child(panel)))
    }
}

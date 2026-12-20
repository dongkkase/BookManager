use super::*;

impl Desk {
    pub fn crumbs(&self, route: Route) -> Vec<Route> {
        let mut out = vec![route];
        let mut next = route.parent(&self.lib);
        while next != Route::Dashboard {
            out.push(next);
            next = next.parent(&self.lib);
        }
        out.reverse();
        out
    }
    pub fn path_bar(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let avail = self.width - self.left();
        let compact = avail < 890.;
        let action = |name, text: &str| if avail < 680. { square(name, c).bg(rgb(c.tint)) } else { chip(name, text, c) };
        let mut bar =
            row().w_full().flex_none().h(px(51.)).pt(px(10.)).px(px(if compact { 8. } else { 19. })).gap(px(3.));
        let route = self.browser.route;
        for (i, name) in ["ChevronLeft", "ChevronRight", "ChevronUp"].into_iter().enumerate() {
            let enabled = match i {
                0 => !self.browser.back.is_empty(),
                1 => !self.browser.forward.is_empty(),
                _ => true,
            };
            bar = bar.child(button(
                square(name, c).when(!enabled, |e| e.opacity(0.42)),
                ("nav", i),
                c,
                cx,
                move |s, w, cx| match i {
                    0 => s.history(false, w, cx),
                    1 => s.history(true, w, cx),
                    _ => s.go(route.parent(&s.lib), w, cx),
                },
            ));
        }
        bar = bar.child(rule(c.line, 30.).mx(px(5.)));
        let mut path = row().flex_1().gap(px(7.)).overflow_hidden().child(button(
            square("FolderOpen", c),
            "choose-path",
            c,
            cx,
            Desk::pick,
        ));
        let crumbs = self.crumbs(route);
        let limit = if compact {
            1
        } else if avail > 1080. {
            4
        } else {
            2
        };
        let skip = crumbs.len().saturating_sub(limit);
        for (i, &part) in crumbs.iter().enumerate().skip(skip) {
            if i > skip {
                path = path.child(icon("ChevronRight", 10., c.muted));
            }
            path = path.child(button(
                row().h(px(28.)).rounded(px(6.)).min_w_0().child(line(
                    part.title(&self.lib).to_owned(),
                    12.,
                    if part == route { 670. } else { 540. },
                    if part == route { c.ink } else { c.muted },
                )),
                ("crumb", i),
                c,
                cx,
                move |s, w, cx| s.go(part, w, cx),
            ));
        }
        bar = bar
            .child(path)
            .child(button(square("ChevronDown", c), "path-folders", c, cx, |s, w, cx| s.pop(Menu::Folders, w, cx)));
        if route == Route::Collections && self.lib.local {
            bar = bar.child(button(action("Plus", "새 컬렉션"), "new-list", c, cx, Self::new_collection));
        } else if route == Route::Recent && self.lib.shared.is_some() {
            bar = bar.child(button(action("Trash2", "기록 비우기"), "clear-history", c, cx, Self::confirm_history))
                .child(button(square("RefreshCw", c), "refresh-recent", c, cx, Self::rescan));
        } else if let Route::Collection(i) = route && self.lib.local {
            bar = bar.child(button(action("Layers", "컬렉션 관리"), "manage-list", c, cx,
                move |s, w, cx| s.pop(Menu::Collection(i), w, cx)));
        } else if route == Route::Missing && self.lib.local && !self.browser.entries.is_empty() {
            bar = bar.child(button(action("Copy", "목록 복사"), "copy-gaps", c, cx, Self::copy_gaps));
        } else if matches!(route, Route::Checked(_)) {
            bar = bar.child(button(action("FolderSearch", "검사 결과"), "files-return", c, cx,
                |s, w, cx| s.pop(Menu::FileCheck, w, cx)));
        } else if route == Route::Notes && self.lib.local && profile::annotation_source().is_some() {
            bar = bar.child(button(action("TextQuote", "주석 가져오기"), "import-notes", c, cx, Self::preview_annotations));
        } else if !compact {
            let fav = matches!(route,Route::Folder(i) if self.lib.favorites.contains(&i));
            let star = center().size(px(30.)).rounded(px(6.)).child(icon(
                if fav { "StarFill" } else { "Star" },
                15.,
                if fav { 0xde9c16 } else { c.muted },
            ));
            bar = bar
                .child(button(star, "fav", c, cx, move |s, w, cx| {
                    if let Route::Folder(i) = route {
                        s.toggle_favorite(i, cx);
                    } else {
                        s.go(Route::Favorites, w, cx);
                    }
                }))
                .child(button(square("RefreshCw", c).mx(px(6.)), "rescan", c, cx, Desk::rescan));
        }
        let search_size = if avail < 680. { avail * 0.34 } else if compact { (avail * 0.44).min(376.) } else { (avail * 0.474).min(710.) };
        let mut search = row()
            .h(px(40.))
            .w(px(search_size))
            .flex_none()
            .rounded(px(7.))
            .px(px(7.))
            .bg(rgb(c.soft))
            .border_1()
            .border_color(rgb(if self.menu == Menu::Search { c.accent } else { c.line }))
            .ml(px(if compact { 2. } else { 11. }));
        if search_size > 375. {
            for (i, text) in [if self.browser.global_search { "전체 서재" } else { "현재 위치" }, "파일 정보"]
                .into_iter()
                .enumerate()
            {
                if i == 0 && matches!(route, Route::Missing | Route::Notes | Route::Checked(_)) {
                    search = search.child(label("목록 내 검색", 12., 570., c.muted).mx(px(10.))).child(rule(c.line, 15.));
                    continue;
                }
                let node = row()
                    .gap(px(5.))
                    .h(px(28.))
                    .rounded(px(6.))
                    .px(px(10.))
                    .child(label(text, 12., 570., c.ink))
                    .child(icon("ChevronDown", 11., c.muted));
                search = search
                    .child(button(node, ("search-scope", i), c, cx, move |s, w, cx| {
                        s.pop(if i == 0 { Menu::Scope } else { Menu::Filter }, w, cx);
                    }))
                    .child(rule(c.line, 15.));
            }
        }
        search = search
            .child(button(square("Search", c).mx(px(4.)), "search-go", c, cx, |s, w, cx| {
                let value = s.search.read(cx).content.to_string();
                if value.is_empty() {
                    s.start_search(w, cx);
                } else {
                    s.apply_search(value, w, cx);
                }
            }))
            .child(div().flex_1().min_w_0().overflow_hidden().text_color(rgb(c.ink)).child(self.search.clone()));
        if !self.browser.query.is_empty() {
            search = search.child(button(square("X", c), "search-clear", c, cx, |s, w, cx| {
                s.apply_search(String::new(), w, cx)
            }));
        } else if search_size > 420. {
            search = search.child(button(
                center()
                    .h(px(18.))
                    .rounded(px(4.))
                    .px(px(5.))
                    .border_1()
                    .border_color(rgb(c.line))
                    .bg(rgb(c.bg))
                    .child(icon("Command", 11., c.muted))
                    .child(label(" F", 10., 560., c.muted)),
                "shortcut-f",
                c,
                cx,
                Desk::start_search,
            ));
        }
        search = search.child(button(square("History", c).ml(px(5.)), "search-history", c, cx, Desk::start_search));
        if !compact {
            search = search
                .child(button(square("Database", c), "search-db", c, cx, |s, w, cx| s.pop(Menu::Libraries, w, cx)));
        }
        bar.child(search).child(button(
            outline(c)
                .h(px(40.))
                .ml(px(6.))
                .px(px(if compact { 8. } else { 14. }))
                .child(icon("Tags", 15., c.ink))
                .when(!compact, |e| e.child(label("태그", 13., 620., c.ink))),
            "genres",
            c,
            cx,
            |s, w, cx| s.pop(Menu::Genres, w, cx),
        ))
    }
    pub fn filter_bar(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let width = self.width - self.left();
        let compact = width < 850.;
        let mut bar = row()
            .w_full()
            .flex_none()
            .h(px(49.))
            .px(px(if compact { 8. } else { 19. }))
            .gap(px(6.))
            .border_b_1()
            .border_color(rgb(c.line));
        let filter = outline(c)
            .gap(px(6.))
            .h(px(29.))
            .px(px(8.))
            .when(b.filter_on(), |e| e.bg(rgb(c.tint)))
            .child(icon("SlidersHorizontal", 14., c.ink))
            .when(width > 630., |n| n.child(label(b.filter.label(), 11.5, 610., c.ink)))
            .child(icon("ChevronDown", 11., c.muted));
        let group = row()
            .gap(px(6.))
            .px(px(7.))
            .h(px(29.))
            .rounded(px(6.))
            .child(icon("Layers", 15., c.ink))
            .when(width > 725., |n| n.child(label(b.group.label(), 11.5, 620., c.ink)))
            .child(icon("ChevronDown", 11., c.muted));
        let sort = center()
            .gap(px(6.))
            .h(px(29.))
            .px(px(9.))
            .rounded(px(6.))
            .bg(rgb(c.tint))
            .child(label(b.sort.text(), 11.5, 620., c.accent))
            .child(icon(if b.descending { "ArrowDown" } else { "ArrowUp" }, 14., c.accent));
        bar = bar
            .child(button(filter, "filters", c, cx, |s, w, cx| s.pop(Menu::Filter, w, cx)))
            .child(button(group, "groups", c, cx, |s, w, cx| s.pop(Menu::Group, w, cx)))
            .child(rule(c.line, 15.))
            .child(button(sort, "sort", c, cx, |s, w, cx| s.pop(Menu::Sort, w, cx)))
            .child(button(
                center()
                    .px(px(6.))
                    .h(px(28.))
                    .rounded(px(6.))
                    .when(self.show_initials, |n| n.bg(rgb(c.tint)))
                    .child(label("ㄱ-ㅎ", 11., 630., c.ink)),
                "initial",
                c,
                cx,
                |s, _, _| s.show_initials = !s.show_initials,
            ));
        if width > 955. && (b.files > b.folders && b.entries.len() > b.folders || !b.formats.is_empty()) {
            for (i, format) in ["EPUB", "CBZ", "PDF", "TXT", "M4B"].into_iter().enumerate() {
                let active = b.formats.contains(format);
                let node = center()
                    .px(px(4.))
                    .h(px(26.))
                    .rounded(px(5.))
                    .when(active, |n| n.bg(rgb(c.tint)))
                    .child(label(format, 11., 570., if active { c.accent } else { c.muted }));
                bar = bar.child(button(node, ("format", i), c, cx, move |s, w, cx| s.filter_format(format, w, cx)));
            }
        }
        bar = bar.child(grow());
        if width > 730. {
            bar = bar
                .child(button(square("Columns3", c), "view-options", c, cx, |s, w, cx| s.pop(Menu::Layout, w, cx)));
        }
        let mut modes =
            row().h(px(32.)).rounded(px(8.)).bg(rgb(c.panel)).p(px(2.)).border_1().border_color(rgb(c.line));
        for (i, (view, name)) in
            [(View::Table, "List"), (View::Grid, "Grid2X2"), (View::Tile, "Rows3")].into_iter().enumerate()
        {
            let node = center()
                .w(px(32.))
                .h(px(27.))
                .rounded(px(6.))
                .when(b.view == view, |n| n.bg(rgb(c.card)).border_1().border_color(rgb(c.line)))
                .child(icon(name, 15., if b.view == view { c.accent } else { c.muted }));
            modes = modes.child(button(node, ("view", i), c, cx, move |s, w, cx| s.set_view(view, w, cx)));
        }
        let selection = !b.selection.indices.is_empty();
        let work = outline(c)
            .h(px(30.))
            .gap(px(5.))
            .when(selection, |n| n.bg(rgb(c.accent)))
            .child(icon("Wrench", 15., if selection { c.button } else { c.edge }))
            .when(!compact, |n| n.child(label("파일 작업", 11.5, 610., if selection { c.button } else { c.edge })));
        bar.child(modes)
            .child(button(square("Ellipsis", c), "more", c, cx, |s, w, cx| s.pop(Menu::More, w, cx)))
            .child(button(
                center().size(px(30.)).rounded(px(6.)).when(self.detail, |n| n.bg(rgb(c.tint))).child(icon(
                    if self.right_detail { "PanelRight" } else { "PanelBottom" },
                    16.,
                    c.accent,
                )),
                "detail",
                c,
                cx,
                |s, _, _| s.detail = !s.detail,
            ))
            .child(click(work, "actions", cx, |s, w, cx| s.show_context(w, cx)))
    }

    pub fn filter_format(&mut self, format: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !self.browser.formats.remove(format) {
            self.browser.formats.insert(format.to_owned());
        }
        self.refresh(w, cx);
    }

    pub fn show_context(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match self.browser.selection.active.map(|ix| self.browser.entries[ix]) {
            Some(Entry::Book(i)) => self.pop(Menu::Context(i), w, cx),
            Some(Entry::Note(i)) => self.pop(Menu::Note(i), w, cx),
            Some(Entry::Collection(i)) if self.lib.local => self.pop(Menu::Collection(i), w, cx),
            Some(Entry::Collection(i)) => self.go(Route::Collection(i), w, cx),
            Some(Entry::Author(i)) => self.go(Route::Author(i), w, cx),
            Some(_) => self.pop(Menu::Folders, w, cx),
            None => self.message("먼저 도서나 폴더를 선택해 주세요.", cx),
        }
    }

    pub fn filter_tags(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let mut tags = row()
            .h(px(35.))
            .flex_none()
            .w_full()
            .px(px(16.))
            .bg(rgb(c.panel))
            .gap(px(6.))
            .border_b_1()
            .border_color(rgb(c.line))
            .id("tags")
            .overflow_x_scroll();
        if b.filter_on() {
            tags = tags.child(button(chip("X", "조건 해제", c).h(px(24.)), "clear-all", c, cx, |s, w, cx| {
                s.browser.reset_filters();
                s.apply_search(String::new(), w, cx);
            }));
        }
        if let Some(genre) = &b.genre {
            tags = tags.child(label(genre.clone(), 12., 600., c.muted));
        }
        if let Some(ch) = b.initial_filter {
            tags = tags.child(label(ch.to_string(), 12., 600., c.muted));
        }
        if self.show_initials {
            for (i, &ch) in b.initials.keys().enumerate() {
                tags = tags.child(button(
                    center().flex_none().w(px(22.)).h(px(23.)).rounded(px(5.)).child(label(
                        ch.to_string(),
                        11.,
                        620.,
                        c.ink,
                    )),
                    ("pick-initial", i),
                    c,
                    cx,
                    move |s, w, cx| {
                        s.browser.initial_filter = Some(ch);
                        s.show_initials = false;
                        s.refresh(w, cx);
                    },
                ));
            }
        }
        for (i, (_, name, n)) in b.groups.iter().enumerate() {
            let group = name.clone();
            let closed = b.folded.contains(name);
            tags = tags.child(button(
                chip(if closed { "ChevronRight" } else { "ChevronDown" }, &format!("{name}  {}", number(*n)), c)
                    .h(px(24.)),
                ("sub-group", i),
                c,
                cx,
                move |s, w, cx| {
                    if !s.browser.folded.remove(&group) {
                        s.browser.folded.insert(group.clone());
                    }
                    s.refresh(w, cx);
                },
            ));
        }
        col().flex_none().child(tags)
    }

    pub fn scale_to(&mut self, offset: f32, _: &mut Window, cx: &mut Context<Self>) {
        let top = self.visible.start;
        let limit = if self.browser.view == View::Table { 100. } else { 150. };
        let scale = (10. + (offset.clamp(0., 118.) / 118.) * (limit - 10.)).round();
        self.scales[self.browser.view as usize] = scale;
        if self.browser.view == View::Grid {
            self.thumb_size = (72. + scale * 0.52 + (scale - 75.).max(0.)).round();
        }
        self.grid = self.measure_grid();
        self.reveal(top, ScrollStrategy::Top);
        cx.notify();
    }
    pub fn status_bar(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let selected = b.selection.indices.len();
        let mut desc = String::new();
        if b.folders > 0 {
            desc.push_str(&format!("폴더 {}개 · ", number(b.folders)));
        }
        desc.push_str(&format!("파일 {}개 · {}", number(b.files), bytes(b.total)));
        if selected > 0 {
            desc.push_str(&format!(" · 선택 용량 {}", bytes(b.selection.bytes)));
        }
        let mut bar = row()
            .w_full()
            .h(px(47.))
            .flex_none()
            .gap(px(10.))
            .px(px(19.))
            .bg(rgb(c.card))
            .border_t_1()
            .border_b_1()
            .border_color(rgb(c.line))
            .child(button(square("PanelRight", c), "toggle-side", c, cx, |s, _, _| s.toggle_right()))
            .child(line(desc, 11., 520., c.muted));
        let text = if selected == 0 { "전체 선택".to_owned() } else { format!("{}개 선택", number(selected)) };
        let selection = row()
            .gap(px(5.))
            .h(px(24.))
            .px(px(5.))
            .flex_none()
            .rounded(px(5.))
            .when(selected > 0, |n| n.bg(rgb(c.tint)))
            .child(label(text, 11., 610., if selected > 0 { c.accent } else { c.muted }))
            .when(selected > 0, |n| n.child(icon("X", 12., c.accent)));
        bar = bar
            .child(button(selection, "select-all", c, cx, move |s, _, _| {
                if selected > 0 {
                    s.browser.selection = Selection::default();
                } else {
                    s.browser.all(&s.lib);
                }
            }))
            .child(grow());
        if width > 735. {
            let start = self.left() + width - 340.;
            let limit = if b.view == View::Table { 100. } else { 150. };
            let point = (self.scales[b.view as usize] - 10.) / (limit - 10.) * 118.;
            let slider = row()
                .w(px(118.))
                .h(px(26.))
                .relative()
                .flex_none()
                .cursor_pointer()
                .child(
                    div()
                        .w_full()
                        .h(px(3.))
                        .rounded_full()
                        .bg(rgb(c.line))
                        .child(div().h_full().w(px(point)).bg(rgb(c.accent))),
                )
                .child(dot(15., c.accent).absolute().left(px(point - 7.)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        s.drag = Some(Drag::Zoom(start));
                        s.scale_to(f32::from(e.position.x) - start, w, cx);
                    }),
                );
            bar = bar.child(slider.mr(px(9.)));
        }
        bar.child(button(square("ChevronUp", c).w(px(23.)), "first-item", c, cx, |s, w, cx| s.jump_to(0, w, cx)))
            .when(width > 560., |e| e.child(label("항목 이동", 11., 550., c.muted)))
            .child(
                row()
                    .w(px(65.))
                    .h(px(28.))
                    .px(px(7.))
                    .border_1()
                    .border_color(rgb(c.line))
                    .rounded(px(5.))
                    .text_size(px(11.))
                    .child(self.jump.clone()),
            )
            .child(button(square("ChevronDown", c).w(px(23.)), "last-item", c, cx, |s, w, cx| {
                s.jump_to(s.browser.entries.len().saturating_sub(1), w, cx)
            }))
    }

    pub fn toggle_right(&mut self) {
        self.detail_sizes[usize::from(self.right_detail)] = self.detail_size;
        self.right_detail = !self.right_detail;
        self.detail = true;
        self.detail_size = self.detail_sizes[usize::from(self.right_detail)];
    }
}

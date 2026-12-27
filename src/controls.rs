use super::*;
use crate::shell::BarButton;

#[derive(Debug, PartialEq)]
enum Crumb {
    Location(Route),
    Directory(PathBuf),
}

fn trail(lib: &Library, routes: &[Route], limit: usize) -> (bool, Vec<Crumb>) {
    // Show the real path for a local library. Favorites and collections keep
    // their own path so the route back to the originating list stays intact.
    if lib.local && routes.first() == Some(&Route::Libraries)
        && let Some(&Route::Folder(id)) = routes.last()
        && lib.folders[id].path.is_absolute()
    {
        let mut ancestors = lib.folders[id].path.ancestors();
        let mut parts = ancestors.by_ref().take(limit).map(|p| Crumb::Directory(p.into())).collect::<Vec<_>>();
        parts.reverse();
        return (ancestors.next().is_some(), parts);
    }
    let skip = routes.len().saturating_sub(limit);
    (skip > 0, routes[skip..].iter().copied().map(Crumb::Location).collect())
}

impl Desk {
    pub fn crumbs(&self, route: Route) -> Vec<Route> {
        let mut out = vec![route];
        let mut next = self.parent_route(route);
        while next != Route::Dashboard && !out.contains(&next) {
            out.push(next);
            next = self.parent_route(next);
        }
        out.reverse();
        out
    }
    pub fn search_extra(&self) -> f32 {
        if self.browse_width() <= 760. { 38. } else { 0. }
    }
    pub(crate) fn browse_padding(&self) -> Pixels {
        px((self.width * 0.0135).clamp(10., 24.))
    }

    pub fn path_bar(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let avail = self.browse_width();
        let compact = avail < 890.;
        let action = |name, text: &str| if avail < 680. { square(name, c).bg(rgb(c.tint)) } else { chip(name, text, c) };
        let wrap = self.search_extra() > 0.;
        let padding = self.browse_padding();
        let inner = avail - 2. * f32::from(padding);
        let tools_width = if wrap { inner } else { (inner * 0.56).clamp(300., 680.) };
        let small = tools_width <= 425_f32.max(interface::size(24. * 13.));
        let tag_title = !small;
        let narrow = tools_width <= 545.;
        let along = if small { 24. } else { 28. };
        let mut bar = row().w_full().flex_none()
            .h(px(if wrap { 44. } else { 51. })).pt(px(if wrap { 6. } else { 10. }))
            .px(padding).gap(px(3.));
        let route = self.browser.route;
        let list = route.reading_list();
        let virtual_path = matches!(route, Route::Favorites | Route::Collections | Route::Collection(_) | Route::Authors | Route::Author(_) | Route::Notes);
        let collections = matches!(route, Route::Collections | Route::Collection(_));
        for (i, name) in ["ChevronLeft", "ChevronRight", "ChevronUp"].into_iter().enumerate() {
            let parent = matches!(route, Route::Author(_) | Route::Finished | Route::Collection(_));
            let enabled = match i {
                0 => parent || !list && !self.browser.back.is_empty(),
                1 => !list && !self.browser.forward.is_empty(),
                _ => parent || !list && self.parent_route(route) != route,
            };
            if enabled {
                bar = bar.child(button(square(name, c), ("nav", i), c, cx, move |s, w, cx| match i {
                    0 if !list => s.history(false, w, cx),
                    1 => s.history(true, w, cx),
                    _ => s.go(s.parent_route(route), w, cx),
                }));
            } else {
                bar = bar.child(square(name, c.inactive()).opacity(0.58));
            }
        }
        bar = bar.child(rule(c.line, 30.).mx(px(4.)));
        let mut path = row().flex_1().gap(px(7.)).overflow_hidden().child(button(
            square("FolderOpen", c),
            "choose-path",
            c,
            cx,
            Desk::edit_path,
        ));
        let limit = if avail > 1080. || wrap { 3 } else if compact { 1 } else { 2 };
        let location = if matches!(route, Route::Author(_)) { Route::Authors } else { route };
        let (hidden, parts) = trail(&self.lib, &self.crumbs(location), limit);
        let last = parts.len().saturating_sub(1);
        if hidden && (!compact || wrap) {
            path = path.child(button(row().h(px(28.)).child(label("…", 12., 500., c.muted)),
                "more-crumbs", c, cx, Desk::edit_path));
        }
        for (i, part) in parts.into_iter().enumerate() {
            if i > 0 || hidden && (!compact || wrap) {
                path = path.child(icon("ChevronRight", 10., c.muted));
            }
            let caption = match &part {
                Crumb::Location(loc) => loc.title(&self.lib).to_owned(),
                Crumb::Directory(p) => p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned(),
            };
            path = path.child(button(
                row().h(px(28.)).rounded(c.round(6.)).min_w_0().child(line(
                    caption, 12., if i == last { 630. } else { 540. },
                    if i == last { c.ink } else { c.muted },
                )),
                ("crumb", i), c, cx,
                move |s, w, cx| {
                    if i == last && matches!(route, Route::Author(_)) { s.go(Route::Authors, w, cx); return; }
                    if i == last { s.edit_path(w, cx); return; }
                    match &part {
                        Crumb::Location(loc) => s.go(*loc, w, cx),
                        Crumb::Directory(p) => {
                            if let Some(id) = s.lib.directory(p) { s.go(Route::Folder(id), w, cx); }
                            else { s.browse_here(p.clone(), w, cx); }
                        }
                    }
                },
            ));
        }
        bar = bar.child(path);
        if !virtual_path {
            bar = bar.child(button(square("ChevronDown", c), "path-folders", c, cx, |s, w, cx| s.pop(Menu::Folders, w, cx)));
        }
        if list {
            bar = bar.child(button(square("RefreshCw", c).mx(px(6.)), "rescan", c, cx, Self::rescan));
            if collections && self.lib.local {
                let (name, text) = if self.lib.collections.is_empty() { ("Plus", "컬렉션 등록") } else { ("Settings", "컬렉션 관리") };
                let node = outline(c).h(px(34.)).gap(px(6.)).ml(px(10.)).child(icon(name, 13., c.ink))
                    .when(!compact || wrap, |n| n.child(label(text, 12., 550., c.ink)));
                bar = bar.child(button(node, "new-list", c, cx, Self::new_collection));
            } else if matches!(route, Route::Authors | Route::Author(_)) && self.can_automate_authors() {
                let enabled = self.automatic_authors();
                bar = bar.child(button(action(if enabled { "RefreshCw" } else { "Search" },
                    interface::tr(if enabled { "자동 조회 중" } else { "저자 자동 조회" })), "author-auto", c, cx,
                    |s, w, cx| s.pop(Menu::AuthorAuto, w, cx)));
            } else if route == Route::Notes {
                bar = bar.child(button(action("TextQuote", "주석 모아보기"), "show-notes", c, cx, |s, _, _| s.notebook.feed = true));
            }
        } else if route == Route::Missing && self.lib.local {
            if !self.browser.entries.is_empty() {
                bar = bar.child(button(action("Copy", "목록 복사"), "copy-gaps", c, cx, Self::copy_gaps));
            }
            bar=bar.child(button(if self.lib.detecting_gaps {action("X","검사 중단")} else {action("RefreshCw","다시 검사")},
                "manual-gap-check",c,cx,Self::recheck_volumes));
        } else if matches!(route, Route::Checked(_)) {
            bar = bar.child(button(action("FolderSearch", "검사 결과"), "files-return", c, cx,
                |s, w, cx| s.pop(Menu::FileCheck, w, cx)));
        } else if matches!(route, Route::Folder(_)) {
            let fav = matches!(route,Route::Folder(i) if self.lib.favorites.contains(&i));
            let star = center().size(px(30.)).rounded(c.round(6.)).child(icon(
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
        let accessory = if route == Route::Recent { if compact && !wrap { 46. } else { 145. } }
            else if list { 0. } else if small { 45. } else if narrow { 74. } else { 84. };
        let search_size = (tools_width - accessory - if collections && !wrap { 108. } else { 0. }).max(180.);
        let mut search = row()
            .h(px(40.))
            .when_else(wrap, |n| n.flex_1(), |n| n.w(px(search_size)).flex_none())
            .rounded(c.round(8.))
            .px(px(6.))
            .bg(rgb(c.soft))
            .border_1()
            .border_color(rgb(if self.menu == Menu::Search { c.accent } else { c.line }))
            .ml(px(if wrap { 0. } else { 17. }));
        if !list {
            let targets = self.browser.global_search && self.browser.can_search_all() && self.lib.local;
            let target = if targets { self.browser.target.label() } else { "파일 정보" };
            for (i, text) in [if self.browser.global_search { "전체 서재" } else { "현재 위치" }, target]
                .into_iter()
                .enumerate()
            {
                if i == 0 && !self.browser.can_search_all() {
                    search = search.child(label("목록 내 검색", 12., 570., c.muted).mx(px(10.))).child(rule(c.line, 15.));
                    continue;
                }
                if i == 1 && !targets { continue; }
                let menu = if i == 0 { Menu::Scope } else { Menu::Target };
                let expanded = self.menu == menu;
                let key = BarButton::Browse("search-scope", i);
                let hover = self.bar_hover.amount(key);
                let ink = if expanded { c.accent } else { mix(c.ink, c.muted, 0.4 * (1. - hover)) };
                let node = row().gap(px(5.)).h(px(30.)).rounded(px(6.))
                    .px(px(if narrow { 6. } else { 10. }))
                    .when(small, |n| n.max_w(px(search_size * 0.29)))
                    .bg(if expanded { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) })
                    .child(line(text, if narrow { 12. } else { 12.5 }, 500., ink).min_w_0())
                    .child(icon("ChevronDown", 12., c.muted));
                let trigger = click(node, ("search-scope", i), cx, move |s, w, cx| s.pop(menu, w, cx));
                search = search.child(self.bar_button(trigger, key, cx)).child(rule(c.line, 14.));
            }
        }
        search = search
            .child(button(square("Search", c).w(px(along)).mx(px(4.)), "search-go", c, cx, |s, w, cx| {
                let value = s.search.read(cx).content.to_string();
                if value.is_empty() {
                    s.start_search(w, cx);
                } else {
                    s.apply_search(value, w, cx);
                }
            }))
            .child(div().flex_1().min_w_0().overflow_hidden().text_color(rgb(c.ink))
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx|{
                    if s.menu==Menu::None {s.start_search(w,cx);}
                })).child(self.search.clone()));
        if !self.browser.query.is_empty() {
            search = search.child(button(square("X", c), "search-clear", c, cx, |s, w, cx| {
                s.apply_search(String::new(), w, cx)
            }));
        } else if tools_width > 465_f32.max(interface::size(28. * 13.)) {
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
        search = search.child(button(square("History", c).w(px(along)).ml(px(5.)), "search-history", c, cx, Desk::start_search));
        if !list && self.lib.local {
            search = search
                .child(button(square("Database", c).w(px(along)), "search-db", c, cx, Self::open_index));
        }
        let (path, mut tools) = if wrap { (Some(bar), row().flex_none().h(px(40.)).w_full().px(padding)) }
            else { (None, bar) };
        tools = tools.child(search);
        if !list {
            let tags = outline(c).h(px(40.)).ml(px(if wrap { 9. } else { 6. })).px(px(if narrow { 9. } else { 14. }))
                .child(icon("Tags", 15., c.ink)).when(tag_title, |e| e.child(label("태그", 13., 620., c.ink)));
            tools = tools.child(button(tags, "genres", c, cx, Self::open_tags));
        } else if route == Route::Recent {
            let clear = outline(c).ml(px(10.)).h(px(34.)).gap(px(6.)).child(icon("Trash2", 12., c.danger))
                .when(!compact || wrap, |n| n.child(label("최근 기록 전체 삭제", 12., 550., c.danger)));
            tools = if self.lib.recent.is_empty() || self.lib.shared.is_none() { tools.child(clear.opacity(0.45)) }
                else { tools.child(button(clear, "clear-history", c, cx, Self::confirm_history)) };
        }
        if let Some(path) = path { col().flex_none().w_full().gap(px(5.)).child(path).child(tools) } else { tools }
    }

    fn stacked_filters(&self) -> bool {
        let width = self.browse_width() - 2. * f32::from(self.browse_padding());
        let b = &self.browser;
        let mut target = if self.has_detail_panel() { 536. } else { 500. };
        if b.initial_choices.len() < 2 && b.initial_filter.is_none() { target -= 42.; }
        if b.group == Group::AuthorSeries { target += 40.; }
        if self.browser.route == Route::Collections { target += 22.; }
        if interface::current() != 0 { target += 62.; }
        b.route.browse_filters() && width < target + 210. * (interface::scale() - 1.)
    }

    pub(crate) fn filter_bar_height(&self) -> f32 {
        let compact = self.search_extra() > 0.;
        let base = if matches!(self.browser.route, Route::Authors | Route::Author(_)) {
            return if compact { 4. } else { 9. };
        } else if compact { 44. } else { 49. };
        if self.stacked_filters() { base + interface::row_height(36.) } else { base }
    }

    pub fn filter_bar(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let width = self.browse_width();
        let stacked = self.stacked_filters();
        let mut bar = (if stacked { col().justify_center().gap(px(7.)) } else { row().gap(px(6.)) })
            .w_full().flex_none().h(px(self.filter_bar_height())).px(self.browse_padding())
            .border_b_1().border_color(rgb(c.line));
        if matches!(b.route, Route::Authors | Route::Author(_)) { return bar; }
        if b.route.recent().is_some() {
            bar = bar.child(self.recent_toolbar(cx));
        } else if b.route.browse_filters() {
            bar = bar.child(self.browse_tools(width, cx));
        } else { bar = bar.child(grow()); }
        bar.child(self.view_controls(width, cx))
    }

    fn browse_tools(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let compact = width <= 1080.;
        let narrow = width <= 890.;
        let gap = if compact { 2. } else { 4. };
        let padding = if narrow { 4. } else if compact { 5. } else { 8. };
        let mut tools = row().gap(px(gap)).when_else(self.stacked_filters(),
            |n| n.w_full().flex_none(), |n| n.flex_1());
        let filtered = b.filter != Filter::Off || b.recursive || b.files_only || b.missing_metadata
            || b.initial_filter.is_some() || !b.formats.is_empty();
        let sorted = b.sort.key() != "name" || b.descending;
        let initial = b.initial_filter.map(library::initial_label)
            .unwrap_or_else(|| interface::tr("ㄱ–ㅎ").to_owned());
        for (name, menu, caption, glyph, selected) in [
            ("filters", Menu::Filter, interface::tr("필터"), Some("SlidersHorizontal"), filtered),
            ("groups", Menu::Group, interface::tr(b.group.label()), Some("Layers"), b.group != Group::Off),
            ("sort", Menu::Sort, interface::tr(b.sort_label()), None, sorted),
            ("initial", Menu::Initials, initial.as_str(), None, b.initial_filter.is_some()),
        ] {
            if menu == Menu::Initials && b.initial_choices.len() < 2 && !selected { continue; }
            let key = BarButton::Browse(name, 0);
            let hover = self.bar_hover.amount(key);
            let active = self.menu == menu || selected;
            let ink = if active { c.accent } else { c.ink };
            let boxed = menu == Menu::Filter && !active;
            let bg = if boxed || active {
                rgb(mix(if active { c.tint } else { c.card }, c.hover, hover))
            } else { rgba((c.hover << 8) | (255. * hover) as u32) };
            if menu == Menu::Sort {
                tools = tools.child(rule(c.line, 15.).ml(px(if compact { 0. } else { 4. })).mr(px(6. - gap)));
            }
            let node = center().flex_none().gap(px(if compact { 4. } else { 6. }))
                .h(px(interface::row_height(29.))).px(px(padding)).rounded(px(6.))
                .border_1().border_color(if boxed { rgb(c.line) } else { rgba(0) }).bg(bg)
                .when(menu == Menu::Initials, |n| n.min_w(px(interface::size(39.6))))
                .when_some(glyph, |n, name| n.child(icon(name, 15., ink)))
                .child(label(caption.to_owned(), 11., if active { 650. } else { 550. }, ink))
                .when(glyph.is_some() && !narrow, |n| n.child(icon("ChevronDown", 12., mix(c.card, ink, 0.6))))
                .when(menu == Menu::Sort, |n| n.child(icon(if b.descending { "ArrowDown" } else { "ArrowUp" }, 15., ink)));
            let trigger = self.bar_button(click(node, name, cx, move |s, w, cx| s.pop(menu, w, cx)), key, cx);
            let tip = match menu {
                Menu::Sort if b.descending => Some("내림차순"),
                Menu::Sort => Some("오름차순"),
                Menu::Initials => Some("초성 필터"),
                _ => None,
            };
            tools = tools.child(if let Some(text) = tip && self.menu != menu {
                explain(trigger, text, c)
            } else { trigger });
        }
        let formats = b.format_choices.len() >= 2 || !b.formats.is_empty();
        if formats && width > 960_f32.max(interface::size(72. * 13.)) {
            let mut quick = row().id("quick-formats").flex_1().min_w_0().gap(px(4.)).ml(px(7. - gap)).overflow_x_scroll();
            for (i, (format, count)) in b.format_choices.iter().enumerate() {
                let active = b.formats.contains(format);
                let key = format.clone();
                let id = BarButton::Browse("format", i);
                let hover = self.bar_hover.amount(id);
                let node = center().flex_none().px(px(5.)).min_w(px(24.)).h(px(23.)).rounded(px(4.))
                    .bg(if active { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) })
                    .child(label(format.clone(), 11., if active { 660. } else { 540. }, if active { c.accent } else { c.muted }));
                let button = click(node, ("format", i), cx, move |s, w, cx| s.filter_format(&key, w, cx));
                quick = quick.child(explain(self.bar_button(button, id, cx), format!("{} · {}", format, number(*count)), c));
            }
            if !b.formats.is_empty() {
                quick = quick.child(explain(button(center().size(px(24.)).rounded(px(4.)).child(icon("X", 13., c.muted)),
                    "clear-formats", c, cx, |s, w, cx| {
                        s.browser.formats.clear();
                        s.refresh(w, cx);
                    }), "선택 해제", c));
            }
            tools = tools.child(quick);
        }
        tools
    }

    fn view_controls(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let narrow = width <= 480.;
        let mut bar = row().flex_none().gap(px(if narrow { 4. } else { 6. }))
            .when(self.stacked_filters(), |n| n.w_full().justify_end());
        let dropdown = |id, name, menu, active| {
            let key = BarButton::Browse(id, 0);
            let hover = self.bar_hover.amount(key);
            let active = self.menu == menu || active;
            let ink = if active { c.accent } else { mix(c.muted, c.ink, hover) };
            let node = center().flex_none().w(px(30.)).h(px(31.))
                .rounded(if menu == Menu::Layouts { c.round(8.) } else { px(7.) })
                .bg(if active { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) })
                .child(icon(name, 16., ink));
            let trigger = click(node, id, cx, move |s, w, cx| s.pop(menu, w, cx));
            self.bar_button(trigger, key, cx)
        };
        if b.route.browse_filters() {
            let layout = dropdown("view-options", "Columns3", Menu::Layouts, false);
            bar = bar.child(if self.menu == Menu::Layouts { layout } else { explain(layout, "레이아웃 관리", c) });
        }
        let mut modes = row().flex_none().gap(px(1.)).h(px(32.)).rounded(c.round(8.))
            .bg(rgb(c.panel)).p(px(2.)).border_1().border_color(rgb(c.line));
        for (i, (view, name, title)) in [
            (View::Table, "List", "자세히"),
            (View::Grid, "LayoutGrid", "썸네일"),
            (View::Tile, "Rows3", "타일"),
        ].into_iter().enumerate() {
            let key = BarButton::Browse("view", i);
            let hover = self.bar_hover.amount(key);
            let node = center().w(px(if narrow { 28. } else { 31. })).h(px(26.)).rounded(c.round(5.))
                .when_else(b.view == view, |n| n.bg(rgb(c.card))
                    .shadow(shadow(0x18293918, 1., 3.)).relative()
                    .child(div().absolute().inset(px(-1.)).rounded(c.round(6.)).border_1().border_color(rgb(c.line))),
                    |n| n.bg(rgba((c.hover << 8) | (255. * hover) as u32)))
                .child(icon(name, 16., if b.view == view { c.accent } else { c.muted }));
            let trigger = click(node, ("view", i), cx, move |s, w, cx| s.set_view(view, w, cx));
            modes = modes.child(explain(self.bar_button(trigger, key, cx), title, c));
        }
        bar = bar.child(modes);
        if b.route.browse_filters() {
            bar = bar.child(dropdown("more", "Ellipsis", Menu::More, self.matching_enabled()));
        }
        if self.has_detail_panel() {
            let key = BarButton::Browse("detail", 0);
            let hover = self.bar_hover.amount(key);
            let node = center().size(px(30.)).flex_none().rounded(px(6.))
                .bg(if self.detail { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) })
                .child(icon(if self.right_detail { "PanelRight" } else { "PanelBottom" }, 17.,
                    if self.detail { c.accent } else { mix(c.muted, c.ink, hover) }));
            let trigger = click(node, "detail", cx, |s, _, _| s.detail = !s.detail);
            bar = bar.child(explain(self.bar_button(trigger, key, cx),
                if self.detail { "상세 패널 접기" } else { "상세 패널 열기" }, c));
        }
        let enabled = !b.selection.indices.is_empty();
        let collection = b.route == Route::Collections;
        let key = BarButton::Browse("actions", 0);
        let ink = if enabled { c.button } else { c.muted };
        let work = center().h(px(30.)).gap(px(6.)).px(px(if narrow { 6. } else { 10. })).rounded(px(7.))
            .border_1().border_color(rgb(c.line)).bg(rgb(if enabled {
                mix(c.accent, c.ink, self.bar_hover.amount(key) * 0.14)
            } else { c.card }))
            .child(icon(if collection { "Layers" } else { "Wrench" }, 15., ink))
            .child(line(if collection { "컬렉션 관리" } else { "파일 작업" }, 11., 560., ink));
        if enabled {
            let trigger = click(work, "actions", cx, |s, w, cx| s.show_context(w, cx));
            bar.child(self.bar_button(trigger, key, cx))
        } else { bar.child(work.opacity(0.5)) }
    }

    pub fn filter_format(&mut self, format: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !self.browser.formats.remove(format) {
            self.browser.formats.insert(format.to_owned());
        }
        self.refresh(w, cx);
    }

    pub(crate) fn context_row(&mut self,ix:usize,w:&mut Window,cx:&mut Context<Self>) {
        if ix>=self.browser.entries.len() {return;}
        if self.browser.selection.indices.contains(&ix) {
            self.browser.selection.active=Some(ix);
        } else {
            self.choose(ix,false,false,w,cx);
        }
        self.show_context(w,cx);
    }

    pub fn show_context(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match self.browser.selection.active.map(|ix| self.browser.entries[ix]) {
            Some(Entry::Book(i)) => self.pop(Menu::Context(i), w, cx),
            Some(Entry::Note(i)) => self.pop(Menu::Note(i), w, cx),
            Some(Entry::Collection(i)) if self.lib.local => self.pop(Menu::Collection(i), w, cx),
            Some(Entry::Collection(i)) => self.go(Route::Collection(i), w, cx),
            Some(Entry::Author(i)) => self.edit_author(i,authors::Tab::Edit,w,cx),
            Some(Entry::Folder(id)) => self.pop(Menu::FolderContext(id, false), w, cx),
            None => self.notice(notice::Tone::Warning,"먼저 도서나 폴더를 선택해 주세요.", cx),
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
            .bg(c.surface(c.panel))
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
        tags = self.search_badges(tags,cx);
        if b.tags.active() {
            tags = tags.child(button(chip("Tags",if b.tags.any { "하나 이상" } else { "모두 일치" },c).h(px(24.)),
                "edit-tags",c,cx,Self::open_tags));
            for (i,tag) in b.tags.selected.iter().enumerate() {
                tags = tags.child(button(chip("X",&tag.name,c).h(px(24.)).max_w(px(198.)).overflow_hidden(),
                    ("remove-tag",i),c,cx,move |s,w,cx| {
                        if i < s.browser.tags.selected.len() { s.browser.tags.selected.remove(i); }
                        s.refresh(w,cx);
                    }));
            }
        }
        if let Some(ch) = b.initial_filter {
            tags = tags.child(label(library::initial_label(ch), 12., 600., c.muted));
        }
        if !b.groups.is_empty() {
            tags = tags.child(button(chip("Layers", &interface::translated!("그룹 {}개", number(b.groups.len())), c).h(px(24.)),
                "browse-groups", c, cx, |s,w,cx| s.pop(Menu::GroupList,w,cx)));
        }
        let top=self.shelf_rows().first_group(&self.grid_scroll.0.borrow().base_handle);
        let start = top.saturating_sub(1).min(b.groups.len().saturating_sub(12));
        for (i, (_, name, n)) in b.groups.iter().enumerate().skip(start).take(12) {
            let closed = b.folded.contains(name);
            tags = tags.child(button(
                chip(if closed { "ChevronRight" } else { "ChevronDown" }, &format!("{name}  {}", number(*n)), c)
                    .h(px(24.)).max_w(px(230.)).overflow_hidden().when(i == top && !closed, |e| e.bg(rgb(c.tint))),
                ("sub-group", i),
                c,
                cx,
                move |s, w, cx| s.fold_groups(Some(i), !closed, w, cx),
            ));
        }
        col().flex_none().child(tags)
    }

    pub fn fold_groups(&mut self, idx: Option<usize>, close: bool, w: &mut Window, cx: &mut Context<Self>) {
        let b = &mut self.browser;
        if let Some(i) = idx {
            let Some((_, name, _)) = b.groups.get(i) else { return; };
            if close { b.folded.insert(name.clone()); } else { b.folded.remove(name); }
        } else if close {
            b.folded.extend(b.groups.iter().map(|g| g.1.clone()));
        } else { b.folded.clear(); }
        b.project_groups(&self.lib);
        self.letter_at = None;
        self.jump.update(cx, |t,cx| t.reset(w,cx));
        if self.menu != Menu::GroupList {
            let rows=self.shelf_rows();
            let scroll=self.grid_scroll.0.borrow().base_handle.clone();
            let y=idx.and_then(|i|rows.group_top(i)).unwrap_or(0.);
            rows.set_offset(&scroll,y,self.grid.height);
            cx.on_next_frame(w,|_,_,cx|cx.notify());
        }
        cx.notify();
    }

    pub fn group_list(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let heading = row().w_full().h(px(38.)).gap(px(7.))
            .child(label(interface::translated!("{}개", number(self.browser.groups.len())),12.,600.,c.muted))
            .child(grow())
            .child(button(chip("ChevronRight", "모두 접기", c), "fold-groups",c,cx,
                |s,w,cx| s.fold_groups(None, true, w, cx)))
            .child(button(chip("ChevronDown", "모두 펼치기", c), "unfold-groups",c,cx,
                |s,w,cx| s.fold_groups(None, false, w, cx)));
        let groups = uniform_list("group-jump", self.browser.groups.len(),
            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                range.map(|i| {
                    let (_, name, size) = &s.browser.groups[i];
                    let closed = s.browser.folded.contains(name);
                    let name = row().flex_1().min_w_0().rounded(c.round(6.)).h(px(32.)).pr(px(8.))
                        .child(line(name.clone(), 12.5, 600., c.ink)).child(grow())
                        .child(label(number(*size), 12., 500., c.muted));
                    row().h(px(36.)).gap(px(5.)).w_full()
                        .child(button(square(if closed { "ChevronRight" } else { "ChevronDown" }, c),
                            ("group-fold", i), c, cx, move |s,w,cx| s.fold_groups(Some(i), !closed,w,cx)))
                        .child(button(name, ("group-go", i), c, cx, move |s,w,cx| {
                            if closed { s.fold_groups(Some(i), false,w,cx); }
                            if let Some(&(index,_,_)) = s.browser.groups.get(i) { s.jump_to(index,w,cx); }
                        }))
                }).collect::<Vec<_>>()
            })).w_full().h(px((self.height - 170.).clamp(108., 391.)));
        col().w_full().flex_none().child(heading).child(groups)
    }

    pub fn scale_to(&mut self, offset: f32, _: &mut Window, cx: &mut Context<Self>) {
        let top = self.visible.start;
        let selected=self.browser.selection.active.filter(|i| self.visible.contains(i));
        let limit = if self.browser.view == View::Table { 100. } else { 150. };
        let scale = (10. + (offset.clamp(0., 118.) / 118.) * (limit - 10.)).round();
        self.scales[self.browser.view as usize] = scale;
        if self.browser.view == View::Grid {
            self.thumb_size = (72. + scale * 0.52 + (scale - 75.).max(0.)).round();
        }
        self.grid = self.measure_grid();
        if let Some(i)=selected {self.reveal(i,ScrollStrategy::Nearest);}
        else {self.reveal(top, ScrollStrategy::Top);}
        cx.notify();
    }
    pub fn status_bar(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let selected = b.selection.indices.len();
        let mut desc = String::new();
        if b.folders > 0 {
            desc.push_str(&interface::translated!("폴더 {}개",number(b.folders)));
            desc.push_str(" · ");
        }
        let total = if b.size_unknown { "—".to_string() } else { bytes(b.total) };
        let authors = matches!(b.route, Route::Authors | Route::Author(_));
        if authors {
            desc = format!("{} · {}", interface::translated!("저자 {}명", number(self.lib.authors.len())),
                interface::translated!("도서 {}권", number(self.lib.authored_books)));
        } else {
            desc.push_str(&interface::translated!("파일 {}개",number(b.files)));
            desc.push_str(&format!(" · {total}"));
        }
        if selected > 0 && !authors {
            let unknown = b.size_unknown && b.selection.indices.iter().any(|&i| b.entries[i].known_size(&self.lib).is_none());
            desc.push_str(" · ");
            desc.push_str(&interface::translated!("선택 용량 {}", if unknown { "—".to_owned() } else { bytes(b.selection.bytes) }));
        }
        let mut bar = row()
            .w_full()
            .h(px(47.))
            .flex_none()
            .gap(px(10.))
            .px(px(19.))
            .bg(c.surface(c.card))
            .border_t_1()
            .border_b_1()
            .border_color(rgb(c.line))
            .child(button(square("PanelRight", c), "toggle-side", c, cx, |s, _, _| s.toggle_right()))
            .child(line(desc, 11., 520., c.muted));
        let text = if selected == 0 { interface::tr("전체 선택").to_owned() } else { interface::translated!("{}개 선택", number(selected)) };
        let selection = row()
            .gap(px(5.))
            .h(px(24.))
            .px(px(5.))
            .flex_none()
            .rounded(px(5.))
            .when(selected > 0, |n| n.bg(rgb(c.tint)))
            .child(label(text, 11., 610., if selected > 0 { c.accent } else { c.muted }))
            .when(selected > 0, |n| n.child(icon("X", 12., c.accent)));
        if !b.entries.is_empty() && !authors {
            bar = bar.child(button(selection, "select-all", c, cx, move |s, _, _| {
                if selected > 0 {
                    s.browser.selection = Selection::default();
                } else {
                    s.browser.all(&s.lib);
                }
            }));
        }
        bar = bar.child(grow());
        if !self.browser.entries.is_empty() && let Some(status)=self.directory_notice(true,cx) {
            bar=bar.child(status);
        } else if let Some((id,text))=self.changed_folder() {
            bar=bar.child(button(chip("RefreshCw",text,c),"disk-delta",c,cx,
                move|s,w,cx|s.select_scan(id,false,w,cx)));
        }
        if authors { return bar; }
        let jump = !b.entries.is_empty();
        if width > 735. {
            let start = self.left() + width - if jump { 340. } else { 146. };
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
        if !jump { return bar; }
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

#[cfg(test)]
mod tests {
    use super::{Crumb, Library, PathBuf, Route, trail};

    #[test]
    fn disk_breadcrumbs_include_real_parents_while_favorites_stay_logical() {
        let root = if cfg!(windows) { PathBuf::from(r"C:\") } else { PathBuf::from("/") };
        let path = root.join("books").join("서재");
        let mut lib = Library { local: true, ..Library::default() };
        lib.folders.push(crate::library::Folder { path: path.clone(), ..Default::default() });
        let route = Route::Folder(0);
        let physical = [Route::Libraries, route];
        assert_eq!(trail(&lib, &physical, 2), (true, vec![
            Crumb::Directory(root.join("books")), Crumb::Directory(path),
        ]));
        assert!(!trail(&lib, &physical, 3).0);
        assert_eq!(trail(&lib, &[Route::Favorites, route], 2), (false, vec![
            Crumb::Location(Route::Favorites), Crumb::Location(route),
        ]));
        lib.local = false;
        assert_eq!(trail(&lib, &physical, 1), (true, vec![Crumb::Location(route)]));
    }
}

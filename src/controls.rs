use super::*;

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
        if self.width - self.left() < 760. { 33. } else { 0. }
    }
    pub fn path_bar(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let avail = self.width - self.left();
        let compact = avail < 890.;
        let action = |name, text: &str| if avail < 680. { square(name, c).bg(rgb(c.tint)) } else { chip(name, text, c) };
        let wrap = self.search_extra() > 0.;
        let tag_title = !compact || (wrap && avail >= 565.);
        let mut bar = row().w_full().flex_none()
            .h(px(if wrap { 44. } else { 51. })).pt(px(if wrap { 6. } else { 10. }))
            .px(px(if compact { 8. } else { 19. })).gap(px(3.));
        let route = self.browser.route;
        for (i, name) in ["ChevronLeft", "ChevronRight", "ChevronUp"].into_iter().enumerate() {
            let enabled = match i {
                0 => !self.browser.back.is_empty(),
                1 => !self.browser.forward.is_empty(),
                _ => true,
            };
            bar = bar.child(button(
                if enabled { square(name, c) } else { square(name, c.inactive()).opacity(0.58) },
                ("nav", i),
                c,
                cx,
                move |s, w, cx| match i {
                    0 => s.history(false, w, cx),
                    1 => s.history(true, w, cx),
                    _ => s.go(s.parent_route(route), w, cx),
                },
            ));
        }
        bar = bar.child(rule(c.line, 30.).mx(px(5.)));
        let mut path = row().flex_1().gap(px(7.)).overflow_hidden().child(button(
            square("FolderOpen", c),
            "choose-path",
            c,
            cx,
            Desk::edit_path,
        ));
        let limit = if avail > 1080. || (wrap && avail >= 565.) { 3 } else if compact { 1 } else { 2 };
        let (hidden, parts) = trail(&self.lib, &self.crumbs(route), limit);
        let last = parts.len().saturating_sub(1);
        if hidden && !compact {
            path = path.child(button(row().h(px(28.)).child(label("…", 12., 500., c.muted)),
                "more-crumbs", c, cx, Desk::edit_path));
        }
        for (i, part) in parts.into_iter().enumerate() {
            if i > 0 || hidden && !compact {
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
        bar = bar
            .child(path)
            .child(button(square("ChevronDown", c), "path-folders", c, cx, |s, w, cx| s.pop(Menu::Folders, w, cx)));
        if route == Route::Collections && self.lib.local {
            bar = bar.child(button(action("Plus", "새 컬렉션"), "new-list", c, cx, Self::new_collection));
        } else if matches!(route,Route::Authors|Route::Author(_)) && self.can_automate_authors() {
            let enabled=self.automatic_authors();
            bar=bar.child(button(action(if enabled {"RefreshCw"} else {"Search"},
                interface::tr(if enabled {"자동 조회 중"} else {"저자 자동 조회"})),"author-auto",c,cx,
                |s,w,cx|s.pop(Menu::AuthorAuto,w,cx)));
        } else if route == Route::Recent && self.lib.shared.is_some() {
            bar = bar.child(button(action("Trash2", "기록 비우기"), "clear-history", c, cx, Self::confirm_history))
                .child(button(square("RefreshCw", c), "refresh-recent", c, cx, Self::rescan));
        } else if let Route::Collection(i) = route && self.lib.local {
            bar = bar.child(button(action("Layers", "컬렉션 관리"), "manage-list", c, cx,
                move |s, w, cx| s.pop(Menu::Collection(i), w, cx)));
        } else if route == Route::Missing && self.lib.local {
            if !self.browser.entries.is_empty() {
                bar = bar.child(button(action("Copy", "목록 복사"), "copy-gaps", c, cx, Self::copy_gaps));
            }
            bar=bar.child(button(if self.lib.detecting_gaps {action("X","검사 중단")} else {action("RefreshCw","다시 검사")},
                "manual-gap-check",c,cx,Self::recheck_volumes));
        } else if matches!(route, Route::Checked(_)) {
            bar = bar.child(button(action("FolderSearch", "검사 결과"), "files-return", c, cx,
                |s, w, cx| s.pop(Menu::FileCheck, w, cx)));
        } else if route == Route::Notes {
            bar = bar.child(button(action("TextQuote", "주석 모아보기"), "show-notes", c, cx,
                |s,_,_| s.notebook.feed = true));
        } else if !compact || wrap {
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
        let search_size = if wrap { (avail - if tag_title { 107. } else { 68. }).max(190.) } else if compact { 376. } else { (avail * 0.474).min(710.) };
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
                let node = row()
                    .gap(px(5.))
                    .h(px(28.))
                    .rounded(c.round(6.))
                    .px(px(10.))
                    .child(label(text, 12., 570., c.ink))
                    .child(icon("ChevronDown", 11., c.muted));
                search = search
                    .child(button(node, ("search-scope", i), c, cx, move |s, w, cx| {
                        s.pop(if i == 0 { Menu::Scope } else { Menu::Target }, w, cx);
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
            .child(div().flex_1().min_w_0().overflow_hidden().text_color(rgb(c.ink))
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx|{
                    if s.menu==Menu::None {s.start_search(w,cx);}
                })).child(self.search.clone()));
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
        if self.lib.local && search_size > 375. {
            search = search
                .child(button(square("Database", c), "search-db", c, cx, Self::open_index));
        }
        let tags = button(
            outline(c)
                .h(px(40.))
                .ml(px(6.))
                .px(px(if tag_title { 14. } else { 8. }))
                .child(icon("Tags", 15., c.ink))
                .when(tag_title, |e| e.child(label("태그", 13., 620., c.ink))),
            "genres",
            c,
            cx,
            Self::open_tags,
        );
        if wrap {
            col().flex_none().w_full().child(bar).child(
                row().flex_none().h(px(40.)).w_full().px(px(12.)).child(search).child(tags)
            )
        } else { bar.child(search).child(tags) }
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
            .rounded(c.round(6.))
            .child(icon("Layers", 15., c.ink))
            .when(width > 725., |n| n.child(label(b.group.label(), 11.5, 620., c.ink)))
            .child(icon("ChevronDown", 11., c.muted));
        let sort = center()
            .gap(px(6.))
            .h(px(29.))
            .px(px(9.))
            .rounded(c.round(6.))
            .bg(rgb(c.tint))
            .child(label(b.sort_label(), 11.5, 620., c.accent))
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
                    .rounded(c.round(6.))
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
        if self.lib.local && width>705. {
            bar=bar.child(self.match_toggle(width<1110.,cx));
        }
        bar = bar.child(grow());
        if width > 730. {
            bar = bar
                .child(button(square("Columns3", c), "view-options", c, cx, |s, w, cx| s.edit_layout(None, w, cx)));
        }
        let mut modes =
            row().h(px(32.)).rounded(px(8.)).bg(rgb(c.panel)).p(px(2.)).border_1().border_color(rgb(c.line));
        for (i, (view, name)) in
            [(View::Table, "List"), (View::Grid, "Grid2X2"), (View::Tile, "Rows3")].into_iter().enumerate()
        {
            let node = center()
                .w(px(32.))
                .h(px(27.))
                .rounded(c.round(6.))
                .when(b.view == view, |n| n.bg(rgb(c.card)).border_1().border_color(rgb(c.line)))
                .child(icon(name, 15., if b.view == view { c.accent } else { c.muted }));
            modes = modes.child(button(node, ("view", i), c, cx, move |s, w, cx| s.set_view(view, w, cx)));
        }
        let selection = !b.selection.indices.is_empty();
        let author=b.route==Route::Authors;
        let work = outline(c)
            .h(px(30.))
            .gap(px(5.))
            .when(selection, |n| n.bg(rgb(c.accent)))
            .child(icon(if author {"Pencil"} else {"Wrench"}, 15., if selection { c.button } else { c.edge }))
            .when(!compact, |n| n.child(label(if author {"저자 편집"} else {"파일 작업"}, 11.5, 610., if selection { c.button } else { c.edge })));
        bar.child(modes)
            .child(button(square("Ellipsis", c), "more", c, cx, |s, w, cx| s.pop(Menu::More, w, cx)))
            .child(button(
                center().size(px(30.)).rounded(c.round(6.)).when(self.detail, |n| n.bg(rgb(c.tint))).child(icon(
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
            Some(_) => self.pop(Menu::Folders, w, cx),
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
        if b.route.recent().is_some() {
            tags = tags.child(self.period_buttons(cx));
        } else if b.filter_on() {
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
        if self.show_initials {
            for (i, &ch) in b.letters.iter().enumerate().take(108) {
                tags = tags.child(button(
                    center().flex_none().w(px(22.)).h(px(23.)).rounded(px(5.)).child(label(
                        library::initial_label(ch),
                        11.,
                        620.,
                        c.ink,
                    )),
                    ("pick-initial", i),
                    c,
                    cx,
                    move |s, w, cx| {
                        s.browser.initial_filter = (s.browser.initial_filter != Some(ch)).then_some(ch);
                        s.show_initials = false;
                        s.refresh(w, cx);
                    },
                ));
            }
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
        if b.route==Route::Authors {
            desc=interface::translated!("저자 {}명",number(b.entries.len()));
        } else {
            desc.push_str(&interface::translated!("파일 {}개",number(b.files)));
            desc.push_str(&format!(" · {total}"));
        }
        if selected > 0 && b.route!=Route::Authors {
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
        bar = bar
            .child(button(selection, "select-all", c, cx, move |s, _, _| {
                if selected > 0 {
                    s.browser.selection = Selection::default();
                } else {
                    s.browser.all(&s.lib);
                }
            }))
            .child(grow());
        if !self.browser.entries.is_empty() && let Some(status)=self.directory_notice(true,cx) {
            bar=bar.child(status);
        } else if let Some((id,text))=self.changed_folder() {
            bar=bar.child(button(chip("RefreshCw",text,c),"disk-delta",c,cx,
                move|s,w,cx|s.select_scan(id,false,w,cx)));
        }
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

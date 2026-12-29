use super::*;
use crate::shell::BarButton;

mod status;
pub(crate) mod exclusions;

pub(crate) fn search_shortcut(c: Colors, notes: bool) -> Div {
    let size = interface::size(11.) - 0.5;
    let key = center().flex_none().h(px(6. + size * 1.2)).rounded(px(5.))
        .px(px(if notes { 5. } else { 6. })).border_1().border_color(rgb(c.line))
        .when(!notes, |n| n.mx(px(4.)).bg(rgb(c.card)));
    if cfg!(target_os = "macos") {
        key.child(icon("Command", size, c.muted)).child(label(" F", 10.5, 550., c.muted))
    } else {
        key.child(label("Ctrl F", 10.5, 550., c.muted))
    }
}

pub(crate) fn textarea_grip(c: Colors, drag: impl Fn(f32) -> Drag + 'static, cx: &Context<Desk>) -> Div {
    let marks = canvas(|_,_,_|(), move |bounds,_,w,_| {
        let corner = bounds.bottom_right() - point(px(2.),px(2.));
        for distance in [4.,7.] {
            let mut path = PathBuilder::stroke(px(1.));
            path.move_to(corner - point(px(distance),px(0.)));
            path.line_to(corner - point(px(0.),px(distance)));
            if let Ok(path) = path.build() { w.paint_path(path,rgb(c.muted)); }
        }
    }).size_full();
    div().absolute().bottom_0().right_0().size(px(14.)).occlude().cursor(CursorStyle::ResizeUpDown)
        .child(marks)
        // The grip occludes its panel even for small motions within the corner.
        .on_mouse_move(cx.listener(Desk::drag_in_panel))
        .on_mouse_down(MouseButton::Left, cx.listener(move |s,e:&MouseDownEvent,_,cx| {
            cx.stop_propagation();
            s.drag = Some(drag(e.position.y.into()));
        }))
}

#[derive(Debug, PartialEq)]
enum Crumb {
    Location(Route),
    Directory(PathBuf),
    Virtual(String),
}

fn virtual_trail(location: &str) -> (bool, Vec<Crumb>) {
    let mut names = location.rsplit(['/', '\\']).map(str::trim).filter(|s| !s.is_empty());
    let mut parts = names.by_ref().take(3).map(|name| Crumb::Virtual(name.to_owned())).collect::<Vec<_>>();
    parts.reverse();
    (names.next().is_some(), parts)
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
    // The native search cancel affordance belongs to the input. It should
    // not become another stop between the field and the next control.
    pub(crate) fn inline_search(&self, id: &'static str, input: &Entity<TextInput>, points: f32, w: &Window, cx: &Context<Self>) -> Div {
        let focus = input.focus_handle(cx);
        let active = focus.is_focused(w);
        let mut field = row().group(id).flex_1().min_w_0().overflow_hidden().cursor_text()
            .child(div().flex_1().min_w_0().overflow_hidden().child(input.clone()));
        if !input.read(cx).content.is_empty() {
            let color = if self.c.dark { self.c.accent } else { 0x2b5eac };
            let input = input.clone();
            let size = interface::size(points);
            let clear = center().size(px(size + 3.)).flex_none().cursor_pointer().id(id)
                .when(!active, |n| n.opacity(0.).group_hover(id, |n| n.opacity(1.)))
                .child(icon("ToolXmark", size, color))
                .on_mouse_down(MouseButton::Left, |_, w, cx| { w.prevent_default(); cx.stop_propagation(); })
                .on_click(cx.listener(move |_, _, w, cx| {
                    input.update(cx, |field, cx| field.reset(w, cx));
                    focus.focus(w, cx);
                    cx.stop_propagation();
                }));
            field = field.child(clear);
        }
        field
    }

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
    fn stacked_search(&self) -> bool {
        self.browse_width() <= 760.
    }

    pub(crate) fn path_bar_height(&self) -> f32 {
        let search = header_hit().max(40.);
        if self.stacked_search() { 6. + header_hit().max(38.) + 5. + search } else { 11. + search }
    }

    pub(crate) fn browse_padding(&self) -> Pixels {
        px((self.width * 0.0135).clamp(10., 24.))
    }

    pub fn path_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let avail = self.browse_width();
        let action = |name, text: &str| if avail < 680. { square(name, c).bg(rgb(c.tint)) } else { chip(name, text, c) };
        let wrap = self.stacked_search();
        let hit = header_hit();
        let search_h = px(hit.max(40.));
        let padding = self.browse_padding();
        let inner = avail - 2. * f32::from(padding);
        let tools_width = if wrap { inner } else { (inner * 0.56).clamp(300., 680.) };
        let small = tools_width <= 425_f32.max(24. * interface::size(13.));
        let tag_title = !small;
        let narrow = tools_width <= 545.;
        let along = if small { 24. } else { 28. };
        let floating = self.floating_address();
        let mut bar = if floating {
            row().absolute().left(px(self.left())).right_0().top(px(workspace_header_height()))
                .h(px(hit.max(38.))).bg(rgb(c.card)).shadow(c.floating_shadow()).occlude()
                .on_mouse_down_out(cx.listener(|s, _, w, cx| {
                    if s.menu == Menu::Address {
                        s.menu = Menu::None;
                        s.focus.focus(w, cx);
                        cx.notify();
                    }
                }))
        } else {
            row().w_full().flex_none().px(padding)
                .h(px(if wrap { hit.max(38.) + 6. } else { 11. + hit.max(40.) })).pt(px(if wrap { 6. } else { 11. }))
        }.gap(px(3.));
        let route = self.browser.route;
        let list = route.reading_list();
        let virtual_path = self.virtual_path();
        let collections = matches!(route, Route::Collections | Route::Collection(_));
        for (i, name) in ["ChevronLeft", "ChevronRight", "ChevronUp"].into_iter().enumerate() {
            let parent = matches!(route, Route::Author(_) | Route::Finished | Route::Collection(_));
            let enabled = match i {
                0 => parent || !list && !self.browser.back.is_empty(),
                1 => !list && !self.browser.forward.is_empty(),
                _ => self.can_go_up(),
            };
            if enabled {
                bar = bar.child(button(square(name, c).size(px(hit)).rounded(px(6.)), ("nav", i), c, cx, move |s, w, cx| match i {
                    0 => s.browse_history(false, w, cx),
                    1 => s.browse_history(true, w, cx),
                    _ => s.go_up(w, cx),
                }));
            } else {
                bar = bar.child(square(name, c).size(px(hit)).opacity(0.4));
            }
        }
        bar = bar.child(rule(c.line, if floating { hit } else { hit.max(38.) }).mx(px(4.)));
        let editing = self.menu == Menu::Address && (!floating || self.address.focus_handle(cx).is_focused(w));
        let mut path = row().relative().h(px(hit.max(34.))).ml(px(2.)).flex_1().min_w_0().rounded(px(7.)).border_1()
            .border_color(if editing { rgb(c.accent) } else { rgba(0) })
            .when(editing, |n| n.bg(rgb(c.card)).shadow(vec![BoxShadow {
                color: rgb(c.accent).opacity(0.18).into(), inset: false, offset: point(px(0.), px(0.)),
                blur_radius: px(0.), spread_radius: px(3.),
            }]));
        if editing {
            path = path.child(self.address_field(cx));
        } else {
            let (hidden, parts) = virtual_path.as_deref().map(virtual_trail)
                .unwrap_or_else(|| trail(&self.lib, &self.crumbs(route), 3));
            let last = parts.len().saturating_sub(1);
            let mut trail = row().flex_1().min_w_0().gap(px(6.)).overflow_hidden();
            if hidden { trail = trail.child(line("…", 12., 500., c.muted)); }
            for (i, part) in parts.into_iter().enumerate() {
                if i > 0 || hidden { trail = trail.child(icon("ChevronRight", 12., c.muted)); }
                let caption = match part {
                    Crumb::Virtual(name) => name,
                    Crumb::Location(loc) => loc.title(&self.lib).to_owned(),
                    Crumb::Directory(p) => p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned(),
                };
                trail = trail.child(line(caption, 12., if i == last { interface::list_weight(680.) } else { 500. },
                    if i == last { c.ink } else { c.muted }).flex_shrink(if i == last { 0.35 } else { 1. }));
            }
            let target = row().h_full().flex_1().min_w_0()
                .child(center().w(px(29.)).flex_none().child(icon("FolderOpen", 16., c.muted)))
                .child(trail.ml(px(3.))).when_else(virtual_path.is_none(),
                    |n| n.child(center().w(px(22.)).flex_none().child(icon("ChevronDown", interface::size(12.), c.muted))),
                    |n| n.pr(px(30.)));
            let field = click(target, "choose-path", cx, Self::focus_folder_address).cursor_text();
            let key = BarButton::Browse("choose-path", 0);
            let hover = self.bar_hover.amount(key);
            path = path.bg(rgba((c.hover << 8) | (255. * hover).round() as u32))
                .child(self.bar_button(field, key, cx));
        }
        if let Route::Folder(i) = route {
            let fav = self.lib.favorites.contains(&i);
            let star = center().size(px(24.)).flex_none().mr(px(3.)).rounded(px(3.))
                .child(icon(if fav { "StarFill" } else { "Star" }, 15., if fav { 0xde9c16 } else { c.muted }));
            let button = button(star, "fav", c, cx, move |s,_,cx| s.toggle_favorite(i, cx));
            path = path.child(button.when(editing, |n| n.absolute().right_0().w(px(0.)).overflow_hidden().opacity(0.)));
        }
        bar = bar.child(path);
        if list {
            bar = bar.child(button(center().size(px(hit)).flex_none().rounded(px(6.)).ml(px(6.)).when(!floating, |n| n.mr(px(1.)))
                .child(icon("ToolRotateRight", interface::size(12.), c.muted)), "rescan", c, cx, Self::rescan));
            if floating { return bar; }
            if route == Route::Notes {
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
            let hint = self.changed_folder().map_or_else(|| interface::tr("새로고침").to_owned(),
                |(_, state)| format!("{} · {}", interface::tr(state), interface::tr("새로고침")));
            let refresh = button(center().size(px(hit)).flex_none().rounded(px(6.)).ml(px(6.)).mr(px(1.))
                .child(icon("ToolRotateRight", interface::size(12.), c.muted)), "rescan", c, cx, Desk::refresh_listing);
            bar = bar.child(explain(refresh, hint, c));
        }
        let collection_action = (collections && self.lib.local).then_some({
            if self.lib.collections.is_empty() { ("ToolPlus", "컬렉션 등록") } else { ("ReaderGear", "컬렉션 관리") }
        });
        let count = self.browser.tags.selected.len();
        let tag_ink = if count > 0 { c.accent } else { c.ink };
        let tag_label = (!list && tag_title).then(|| Lettering::workspace(13., 560., tag_ink).shape(interface::tr("태그"), w));
        let list_label = collection_action.map(|(_, text)| (text, c.ink))
            .or_else(|| (route == Route::Recent).then_some(("최근 기록 전체 삭제", c.danger)))
            .map(|(text, ink)| Lettering::workspace(12., 560., ink).shape(interface::tr(text), w));
        let action_icon = interface::size(if route == Route::Recent { 11. } else { 12. });
        let mut show_clear_label = false;
        let accessory = if let Some(label) = &list_label {
            let base = 9. + 22. + action_icon;
            let full = base + 6. + f32::from(label.width);
            show_clear_label = tools_width >= 180. + full;
            if show_clear_label { full } else { base }
        } else if list { 0. } else {
                let tag = tag_label.as_ref().map_or(0., |line| 6. + f32::from(line.width));
                let badge = if count > 0 { 6. + plain_width(w, &number(count), 11., 700.).max(16.) } else { 0. };
                9. + 2. + 15. + tag + badge + if narrow { 18. } else { 28. }
            };
        let search_size = (tools_width - accessory).max(180.);
        let focused = self.query_focused(w, cx);
        let mut search = row()
            .h(search_h)
            .when_else(wrap, |n| n.flex_1(), |n| n.w(px(search_size)).flex_none())
            .rounded(c.round(8.))
            .px(px(6.))
            .bg(rgb(if focused { c.card } else { c.soft }))
            .border_1()
            .border_color(rgb(if focused { c.accent } else { c.line }))
            .when(focused, |n| n.shadow(vec![BoxShadow {
                color: rgb(c.accent).opacity(0.18).into(), inset: false, offset: point(px(0.), px(0.)),
                blur_radius: px(0.), spread_radius: px(3.),
            }]))
            .ml(px(if wrap || collection_action.is_some() { 0. } else { 17. }));
        if !list {
            let targets = self.browser.global_search && self.browser.can_search_all() && self.lib.local;
            let target = if targets { self.browser.target.label() } else { "파일 정보" };
            for (i, text) in [interface::search_scope(self.browser.global_search), target]
                .into_iter()
                .enumerate()
            {
                if i == 0 && !self.browser.can_search_all() {
                    search = search.child(label("목록 내 검색", 12., 570., c.muted).mx(px(10.))).child(rule(c.line, 15.));
                    continue;
                }
                if i == 1 && !targets { continue; }
                let menu = if i == 0 { Menu::Scope } else { Menu::Target };
                let key = BarButton::Browse("search-scope", i);
                let hover = self.bar_hover.amount(key);
                let ink = mix(c.ink, c.muted, 0.41);
                let mut face = Lettering::workspace(if narrow { 12. } else { 13. }, 500., ink);
                if !narrow {
                    // Subtract the fixed half-pixel after scaling the CSS base size.
                    face.size -= 0.5;
                    face.spacing = -0.018 * interface::size(13.) / face.size;
                }
                let caption = interface::tr(text);
                let padding = if narrow { 6. } else { 10. };
                let title = if small {
                    let room = (search_size - 14.) * 0.29 - 17. - 2. * padding;
                    face.truncate(caption, px(room.max(1.)), w)
                } else {
                    face.shape(caption, w)
                };
                let node = row().gap(px(5.)).h(px(footer_hit().max(30.))).rounded(px(6.))
                    .relative().px(px(padding)).flex_none()
                    .bg(rgba((c.hover << 8) | (255. * hover) as u32))
                    .child(shaped_caption(title, face.size))
                    .child(icon("ChevronDown", 12., c.muted))
                    .child(rule(mix(c.bg, c.ink, 0.17), 14.).absolute().right_0());
                let trigger = click(node, ("search-scope", i), cx, move |s, w, cx| s.pop(menu, w, cx));
                search = search.child(self.bar_button(trigger, key, cx));
            }
        }
        let mut form = row().h(px(footer_hit().max(30.))).flex_1().min_w_0().gap(px(3.)).pl(px(5.))
            .child(self.query_button("search-go", "Search", along, cx, |s, w, cx| {
                s.submit_query(s.search.read(cx).content.to_string(), w, cx);
            }))
            .child(div().flex_1().min_w_0().overflow_hidden().px(px(3.)).text_color(rgb(c.ink))
                .font(interface::ui_font(450.)).text_size(px(interface::size(13.))).on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx|{
                    if s.menu==Menu::None {s.start_search(w,cx);}
                })).child(self.search.clone()));
        if !self.search.read(cx).content.is_empty() {
            form = form.child(self.query_button("search-clear", "X", along, cx, |s, w, cx| {
                s.submit_query(String::new(), w, cx)
            }));
        } else if list || !self.browser.global_search || tools_width > 465_f32.max(28. * interface::size(13.)) {
            form = form.child(search_shortcut(c, false));
        }
        form = form.child(self.query_button("search-history", "History", along, cx, Self::toggle_query_history));
        search = search.child(form);
        if !list && self.lib.local {
            let busy = self.find.index.busy();
            let key = BarButton::Browse("search-db", 0);
            let (ink, background) = self.bar_colors(key, false);
            let mut action = center().w(px(along)).h(px(footer_hit().max(28.))).flex_none().rounded(px(6.)).bg(background);
            if busy && !cx.global::<settings::Motion>().reduced(cx) {
                action = action.child(icon("SupportSpinner", 14., c.accent).with_animation("content-index-busy",
                    Animation::new(Duration::from_millis(800)).repeat().with_max_fps(30.),
                    |n,t| n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))));
            } else {
                action = action.child(icon("Database", 14., if busy { c.accent } else { ink }));
            }
            search = search.child(title_hint(self.bar_button(click(action, "search-db", cx, Self::open_index), key, cx), "내용 검색 인덱스 관리", c));
        }
        let (path, mut tools) = if wrap { (Some(bar), row().flex_none().h(search_h).w_full().px(padding)) }
            else { (None, bar) };
        let list_button = |key, name, ink| {
            let hover = self.bar_hover.amount(key);
            outline(c).h(px(hit.max(34.))).gap(px(6.)).rounded(px(7.)).shadow(c.card_shadow())
                .bg(rgb(mix(c.card, c.hover, hover))).child(icon(name, action_icon, ink))
                .when_some(list_label.as_ref().filter(|_| show_clear_label), |n, label| {
                    n.child(shaped_caption(label.clone(), interface::size(12.)))
                })
        };
        if let Some((name, text)) = collection_action {
            let key = BarButton::Browse("new-list", 0);
            let node = list_button(key, name, c.ink).ml(px(if wrap { 0. } else { 17. })).mr(px(if wrap { 9. } else { 6. }));
            let trigger = self.bar_button(click(node, "new-list", cx, Self::new_collection), key, cx);
            tools = tools.child(trigger.when(!show_clear_label, |n| explain(n, text, c)));
        }
        tools = tools.child(self.query_form(search, cx));
        if !list {
            let tags = outline(c).h(search_h).gap(px(6.)).ml(px(if wrap { 9. } else { 6. })).px(px(if narrow { 9. } else { 14. }))
                .when(count > 0, |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                .child(icon("Tags", 15., tag_ink))
                .when_some(tag_label, |e, text| e.child(shaped_caption(text, interface::size(13.))))
                .when(count > 0, |n| n.child(label(number(count), 11., 700., tag_ink).min_w(px(16.)).text_center()));
            tools = tools.child(button(tags, "genres", c, cx, Self::open_tags));
        } else if route == Route::Recent {
            let key = BarButton::Browse("clear-history", 0);
            let clear = list_button(key, "ContextTrash", c.danger).ml(px(if wrap { 9. } else { 6. }));
            if self.lib.recent.is_empty() || !self.editable_history() {
                tools = tools.child(clear.opacity(0.45));
            } else {
                let trigger = self.bar_button(click(clear, "clear-history", cx, Self::confirm_history), key, cx);
                tools = tools.child(explain(trigger, "최근 기록 전체 삭제", c));
            }
        }
        if let Some(path) = path { col().flex_none().w_full().gap(px(5.)).child(path).child(tools) } else { tools }
    }

    fn stacked_filters(&self) -> bool {
        let width = self.browse_width() - 2. * f32::from(self.browse_padding());
        let b = &self.browser;
        if b.route.recent().is_some() { return b.recent_layout.views_below; }
        let mut target = if self.has_detail_panel() { 536. } else { 500. };
        if b.initial_choices.len() < 2 && b.initial_filter.is_none() { target -= 42.; }
        if b.group == Group::AuthorSeries { target += 40.; }
        if self.browser.route == Route::Collections { target += 22.; }
        if interface::current() != 0 { target += 62.; }
        b.route.browse_filters() && width < target + 210. * (interface::scale() - 1.)
    }

    pub(crate) fn filter_bar_height(&self) -> f32 {
        let compact = self.stacked_search();
        let base = if matches!(self.browser.route, Route::Authors | Route::Author(_)) {
            return if compact { 4. } else { 9. };
        } else if compact { 12. } else { 17. };
        let controls = header_hit().max(interface::size(24.).max(26.) + 6.);
        let fields = if self.browser.route.recent().is_some() { self.browser.recent_layout.controls_height }
            else { footer_hit().max(29.) };
        base + controls + if self.stacked_filters() { 7. + fields } else { 0. }
    }

    pub fn filter_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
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
        bar.child(self.view_controls(width, w, cx))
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
        let filter = if interface::current() == 1 { "Filter" } else { interface::tr("필터") };
        let group = if b.group == Group::Off { ["그룹화", "Grouped", "グループ化"][interface::current()] }
            else { interface::tr(b.group.label()) };
        for (name, menu, caption, glyph, selected) in [
            ("filters", Menu::Filter, filter, Some("SlidersHorizontal"), filtered),
            ("groups", Menu::Group, group, Some("Layers"), b.group != Group::Off),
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
                .h(px(footer_hit().max(29.))).px(px(padding)).rounded(px(6.))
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

    fn action_caption(&self, ink: u32, w: &Window) -> ShapedLine {
        let text = if self.browser.route == Route::Collections { "컬렉션 관리" } else { "파일 작업" };
        Lettering::listing(11., 560., ink).shape(interface::tr(text), w)
    }

    pub(crate) fn recent_view_width(&self, w: &Window, width: f32) -> f32 {
        let narrow = width <= 480.;
        let gap = if narrow { 4. } else { 6. };
        let modes = 8. + 3. * if narrow { 28. } else { 31. };
        let detail = if self.has_detail_panel() { 30. + gap } else { 0. };
        let work = 2. + 15. + 6. + f32::from(self.action_caption(self.c.muted, w).width) + if narrow { 12. } else { 20. };
        modes + detail + gap + work
    }

    fn view_controls(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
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
            let node = center().flex_none().w(px(header_hit())).h(px(header_hit().max(31.)))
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
        let view_height = interface::size(24.).max(26.);
        let mut modes = row().flex_none().gap(px(1.)).h(px(view_height + 6.)).rounded(c.round(8.))
            .bg(rgb(c.panel)).p(px(2.)).border_1().border_color(rgb(c.line));
        for (i, (view, name, title)) in [
            (View::Table, "List", "자세히"),
            (View::Grid, "LayoutGrid", "썸네일"),
            (View::Tile, "Rows3", "타일"),
        ].into_iter().enumerate() {
            let key = BarButton::Browse("view", i);
            let hover = self.bar_hover.amount(key);
            let node = center().w(px(if narrow { 28. } else { 31. })).h(px(view_height)).rounded(c.round(5.))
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
            let symbol = if self.right_detail { "PanelRight" } else { "PanelBottom" };
            let trigger = self.detail_button("detail", symbol, self.detail, cx, |s, _, _| s.detail = !s.detail);
            bar = bar.child(explain(trigger,
                if self.detail { "상세 패널 접기" } else { "상세 패널 열기" }, c));
        }
        let enabled = !b.selection.indices.is_empty();
        let collection = b.route == Route::Collections;
        let key = BarButton::Browse("actions", 0);
        let ink = if enabled { c.button } else { c.muted };
        let work = center().h(px(footer_hit().max(30.))).gap(px(6.)).px(px(if narrow { 6. } else { 10. })).rounded(px(7.))
            .border_1().border_color(rgb(c.line)).bg(rgb(if enabled {
                mix(c.accent, c.ink, self.bar_hover.amount(key) * 0.14)
            } else { c.card }))
            .child(icon(if collection { "Layers" } else { "Wrench" }, 15., ink))
            .child(shaped_caption(self.action_caption(ink, w), interface::size(11.)));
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

    pub fn fold_groups(&mut self, idx: Option<usize>, close: bool, w: &mut Window, cx: &mut Context<Self>) {
        let scroll = self.grid_scroll.0.borrow().base_handle.clone();
        let position = self.shelf_rows().offset(&scroll);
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
        let rows = self.shelf_rows();
        rows.set_offset(&scroll, position, self.grid.height);
        cx.on_next_frame(w, |_,_,cx| cx.notify());
        cx.notify();
    }

    pub(crate) fn detail_button(&self, name: &'static str, symbol: &'static str, active: bool, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Stateful<Div> {
        let key = BarButton::Browse(name, 0);
        let hover = self.bar_hover.amount(key);
        let c = self.c;
        let bg = if active { rgb(mix(c.tint, c.hover, hover)) } else { rgba((c.hover << 8) | (255. * hover) as u32) };
        let ink = if active { c.accent } else { mix(c.muted, c.accent, hover) };
        let height = if matches!(name, "detail" | "toggle-side") { footer_hit().max(30.) } else { 30. };
        let node = center().w(px(30.)).h(px(height)).flex_none().rounded(px(7.)).bg(bg)
            .child(icon(symbol, if symbol == "X" { 16. } else { 17. }, ink));
        self.bar_button(click(node, name, cx, action), key, cx)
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
    fn virtual_locations_show_the_last_three_names_without_changing_the_text_for_copy() {
        assert_eq!(super::virtual_trail("컬렉션 / 밤의 서재"), (false, vec![
            Crumb::Virtual("컬렉션".into()), Crumb::Virtual("밤의 서재".into()),
        ]));
        assert_eq!(super::virtual_trail(r"컬렉션 / A\B / / C"), (true, vec![
            Crumb::Virtual("A".into()), Crumb::Virtual("B".into()), Crumb::Virtual("C".into()),
        ]));
    }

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

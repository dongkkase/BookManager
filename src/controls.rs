use super::*;
use crate::shell::BarButton;

mod status;
pub(crate) mod exclusions;

#[derive(Default)]
pub(crate) struct FilterLayout {
    buttons: Vec<FilterButton>,
    views_below: bool,
    rows: usize,
}

struct FilterButton {
    name: &'static str,
    menu: Menu,
    caption: ShapedLine,
    glyph: Option<&'static str>,
    active: bool,
}

impl FilterLayout {
    fn fit(&mut self, room: f32, views: f32, gap: f32, widths: &[f32]) {
        if widths.is_empty() { return; }
        self.rows = 1;
        let mut used = 0.;
        for &width in widths {
            if used > 0. && used + gap + width > room {
                self.rows += 1;
                used = 0.;
            }
            if used > 0. { used += gap; }
            used += width;
        }
        self.views_below = self.rows > 1 || used + 7. + views > room;
    }
}

fn wrap_search_input(width: f32, em: f32) -> bool {
    width <= 350_f32.max(21. * em)
}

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

const TRAIL_LENGTH: usize = 3;

pub(crate) fn path_trail(location: &str) -> (bool, Vec<String>) {
    let mut names = location.rsplit(['/', '\\']).map(str::trim).filter(|s| !s.is_empty());
    let mut parts = names.by_ref().take(TRAIL_LENGTH).map(str::to_owned).collect::<Vec<_>>();
    parts.reverse();
    (names.next().is_some(), parts)
}

pub(crate) fn path_frame(c: Colors, height: f32, focused: bool) -> Div {
    row().relative().h(px(height)).flex_1().min_w_0().rounded(px(7.)).border_1()
        .border_color(if focused { rgb(c.accent) } else { rgba(0) })
        .when(focused, |n| n.bg(rgb(c.card)).shadow(vec![BoxShadow {
            color: rgb(c.accent).opacity(0.18).into(), inset: false, offset: point(px(0.), px(0.)),
            blur_radius: px(0.), spread_radius: px(3.),
        }]))
}

pub(crate) fn breadcrumbs(hidden: bool, parts: Vec<String>, c: Colors, w: &Window) -> Div {
    let last = parts.len().saturating_sub(1);
    let mut trail = row().flex_1().min_w_0().gap(px(6.)).overflow_hidden();
    let ancestor = Lettering::workspace(12., 500., c.muted);
    if hidden { trail = trail.child(ancestor.breadcrumb("…".into(), w)); }
    for (i, caption) in parts.into_iter().enumerate() {
        if i > 0 || hidden { trail = trail.child(icon("ChevronRight", 12., c.muted)); }
        let face = if i == last { Lettering::listing(12., 680., c.ink) } else { ancestor };
        trail = trail.child(face.breadcrumb(caption, w).flex_shrink(if i == last { 0.35 } else { 1. }));
    }
    trail
}

// A shelf can be the destination of Back/Up without being a component of the disk path.
fn disk_trail(lib: &Library, route: Route) -> Option<(bool, Vec<String>)> {
    let Route::Folder(id) = route else { return None };
    let path = &lib.folders[id].path;
    (lib.local && path.is_absolute()).then(|| path_trail(&path.to_string_lossy()))
}

// Chromium keeps the same editing width with and without a search term. The
// cancel glyph has a 1px leading and 3px trailing margin, and no Tab stop.
fn cancel_size(points: f32) -> f32 {
    (interface::size(points) * 11. / 16.).round().clamp(5., 21.)
}

#[cfg(feature = "visual-checks")]
pub(crate) fn cancel_point(input: &TextInput, points: f32) -> Point<Pixels> {
    let bounds = input.rendered_bounds().unwrap();
    point(bounds.right() + px(1. + cancel_size(points) * 0.5), bounds.center().y)
}

pub(crate) fn search_entry(id: &'static str, input: &Entity<TextInput>, points: f32, padding: f32, c: Colors, w: &Window, cx: &App) -> Div {
    let side = cancel_size(points);
    let editor = row().flex_1().min_w_0().h_full().pl(px(padding)).pr(px(padding + side + 4.)).overflow_hidden();
    let field = row().relative().group(id).flex_1().min_w_0().h_full().overflow_hidden()
        .child(TextInput::padded(input, editor));
    if input.read(cx).content.is_empty() { return field; }
    let focus = input.focus_handle(cx);
    let active = focus.is_focused(w);
    let editor = input.clone();
    let color = if c.dark { c.accent } else { 0x36558a };
    let clear = center().absolute().right(px(padding + 3.)).size(px(side)).cursor_default().id(id)
        .when(!active, |n| n.opacity(0.).group_hover(id, |n| n.opacity(1.)))
        .child(canvas(|_, _, _| (), move |area, _, w, _| {
            let at = area.center();
            let r = px(side * 0.36);
            let mut path = PathBuilder::stroke(px(side * 0.21));
            for dx in [r, -r] {
                path.move_to(point(at.x - dx, at.y - r));
                path.line_to(point(at.x + dx, at.y + r));
            }
            if let Ok(path) = path.build() { w.paint_path(path, rgb(color)); }
        }).size_full())
        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
            w.prevent_default();
            focus.focus(w, cx);
        })
        .on_click(move |_, w, cx| {
            if editor.read(cx).marked_range.is_none() {
                editor.update(cx, |field, cx| field.reset(w, cx));
            }
            cx.stop_propagation();
        });
    field.child(clear)
}

impl Desk {
    pub(crate) fn inline_search(&self, id: &'static str, input: &Entity<TextInput>, points: f32, w: &Window, cx: &Context<Self>) -> Div {
        search_entry(id, input, points, 0., self.c, w, cx)
    }

    fn crumbs(&self, route: Route) -> (bool, Vec<String>) {
        if let Some(parts) = disk_trail(&self.lib, route) { return parts; }
        let mut out = vec![route];
        let mut next = self.parent_route(route);
        while next != Route::Dashboard && !out.contains(&next) && out.len() <= TRAIL_LENGTH {
            out.push(next);
            next = self.parent_route(next);
        }
        let hidden = out.len() > TRAIL_LENGTH;
        let parts = out.into_iter().take(TRAIL_LENGTH).rev().map(|loc| loc.title(&self.lib).to_owned()).collect();
        (hidden, parts)
    }
    fn stacked_search(&self) -> bool {
        self.browse_width() <= 760.
    }

    fn search_tools_width(&self) -> f32 {
        let inner = self.browse_width() - 2. * f32::from(self.browse_padding());
        if self.stacked_search() { inner } else { (inner * 0.56).clamp(300., 680.) }
    }

    fn split_search(&self) -> bool {
        self.browser.can_search_all() && wrap_search_input(self.search_tools_width(), interface::size(13.))
    }

    fn search_height(&self) -> f32 {
        if self.split_search() { 8. + footer_hit().max(30.) + header_hit() }
        else { header_hit().max(40.) }
    }

    pub(crate) fn path_bar_height(&self) -> f32 {
        let search = self.search_height();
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
        let search_h = px(self.search_height());
        let padding = self.browse_padding();
        let tools_width = self.search_tools_width();
        let split = self.split_search();
        let small = tools_width <= 425_f32.max(24. * interface::size(13.));
        let tag_title = !small;
        let narrow = tools_width <= 545.;
        let along = if small { 24. } else { 28. };
        let floating = self.floating_address();
        let tight_path = avail <= 480. && !floating;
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
                .h(px(if wrap { hit.max(38.) + 6. } else { 11. + self.search_height() })).pt(px(if wrap { 6. } else { 11. }))
        }.gap(px(if tight_path { 0. } else { 3. }));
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
                let hint = ["뒤로 가기", "앞으로 가기", "상위 폴더로 이동"][i];
                let key = BarButton::Browse("nav", i);
                let area = square(name, c).size(px(hit)).rounded(px(6.))
                    .bg(rgba((c.hover << 8) | (255. * self.bar_hover.amount(key)).round() as u32));
                let nav = click(area, ("nav", i), cx, move |s, w, cx| match i {
                    0 => s.browse_history(false, w, cx),
                    1 => s.browse_history(true, w, cx),
                    _ => s.go_up(w, cx),
                });
                bar = bar.child(title_hint(self.bar_button(nav, key, cx), hint, c));
            } else {
                bar = bar.child(square(name, c).size(px(hit)).opacity(0.4));
            }
        }
        bar = bar.child(rule(c.line, hit).ml(px(if tight_path { 3. } else { 4. }))
            .mr(px(if tight_path || floating { 4. } else { 6. })));
        let editing = self.menu == Menu::Address && (!floating || self.address.focus_handle(cx).is_focused(w));
        let read_only = virtual_path.is_some();
        let value = virtual_path.unwrap_or_else(|| self.address_value());
        let favorite = match route {
            Route::Folder(i) if self.lib.folders[i].path.to_string_lossy().trim() == value.trim() => Some(i),
            _ => None,
        };
        let path_focused = editing || favorite.is_some() && keyboard::was_focused("fav", w);
        let mut path = path_frame(c, hit.max(34.), path_focused);
        if editing {
            path = path.child(self.address_field(w, cx));
        } else {
            let (hidden, parts) = if read_only || matches!(route, Route::Folder(_)) && favorite.is_none() {
                path_trail(&value)
            } else { self.crumbs(route) };
            let trail = breadcrumbs(hidden, parts, c, w);
            let target = row().h_full().flex_1().min_w_0()
                .child(center().w(px(29.)).flex_none().child(icon("FolderOpen", 16., c.muted)))
                .child(trail.ml(px(3.))).when_else(!read_only,
                    |n| {
                        let favorite = favorite.is_some();
                        n.child(row().w(px(if favorite { 28. } else { 30. })).pr(px(if favorite { 9. } else { 10. }))
                            .justify_end().flex_none().child(icon("ToolAngleDown", 10. * interface::scale(), c.muted)))
                    },
                    |n| n.pr(px(30.)));
            let field = keyboard::inline_input(target, "choose-path", &self.address, cx, Self::focus_folder_address);
            let key = BarButton::Browse("choose-path", 0);
            let mut hover = self.bar_hover.amount(key);
            if favorite.is_some() { hover = hover.max(self.bar_hover.amount(BarButton::Browse("fav", 0))); }
            path = path.when(!path_focused, |n| n.bg(rgba((c.hover << 8) | (255. * hover).round() as u32)))
                .child(title_hint(self.bar_button(field, key, cx), value, c));
        }
        if let Some(i) = favorite {
            let fav = self.lib.favorites.contains(&i);
            let key = BarButton::Browse("fav", 0);
            let star = center().size(px(24.)).flex_none().mr(px(3.)).rounded(px(3.))
                .bg(rgba((c.hover << 8) | (255. * self.bar_hover.amount(key)).round() as u32))
                .child(icon(if fav { "PathFavoriteFill" } else { "PathFavorite" }, 16., if fav { c.gold } else { c.muted }));
            let button = self.bar_button(click(star, "fav", cx, move |s,_,cx| s.toggle_favorite(i, cx)), key, cx);
            let button = title_hint(button, if fav { "즐겨찾기 제거" } else { "즐겨찾기 추가" }, c);
            path = path.child(button.when(editing, |n| n.absolute().right_0().w(px(0.)).overflow_hidden().opacity(0.)));
            if let Some((position, _)) = &self.keys.favorite_return && position.is_focused(w) {
                path = path.child(div().absolute().size(px(0.)).track_focus(position));
            }
        }
        bar = bar.child(path);
        if list {
            let refresh = button(center().size(px(hit)).flex_none().rounded(px(6.)).ml(px(if tight_path { 4. } else { 6. })).when(!floating && !tight_path, |n| n.mr(px(1.)))
                .child(icon("ToolRotateRight", 12. * interface::scale(), c.muted)), "rescan", c, cx, Self::rescan);
            bar = bar.child(title_hint(refresh, format!("{} (F5)", interface::tr("새로고침")), c));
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
            let refresh_label = format!("{} (F5)", interface::tr("새로고침"));
            let hint = self.changed_folder().map(|(_, state)| format!("{} · {refresh_label}", interface::tr(state)))
                .unwrap_or(refresh_label);
            let refresh = button(center().size(px(hit)).flex_none().rounded(px(6.)).ml(px(if tight_path { 4. } else { 6. })).when(!tight_path, |n| n.mr(px(1.)))
                .child(icon("ToolRotateRight", 12. * interface::scale(), c.muted)), "rescan", c, cx, Desk::refresh_listing);
            bar = bar.child(title_hint(refresh, hint, c));
        }
        let collection_action = (collections && self.lib.local).then_some({
            if self.lib.collections.is_empty() { ("ToolPlus", "컬렉션 등록") } else { ("ReaderGear", "컬렉션 관리") }
        });
        // In FolderTab the filter row comes between the path and search in
        // the DOM, even when search is displayed next to the path.
        bar = bar.relative().child(self.filter_bar(w, cx).absolute().top(px(self.path_bar_height())).left_0());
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
        let mut search = row().when(split, |n| n.flex_col().items_start().py(px(3.)))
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
            let mut options = row().flex_none().max_w_full();
            let targets = self.browser.global_search && self.browser.can_search_all() && self.lib.local;
            let target = if targets { self.browser.target.label() } else { "파일 정보" };
            for (i, text) in [interface::search_scope(self.browser.global_search), target]
                .into_iter()
                .enumerate()
            {
                if i == 0 && !self.browser.can_search_all() {
                    options = options.child(label("목록 내 검색", 12., 570., c.muted).mx(px(10.))).child(rule(c.line, 15.));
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
                let max_fraction = if split { 0.5 } else { 0.29 };
                let room = px(((search_size - 14.) * max_fraction - 17. - 2. * padding).max(1.));
                let title = face.shape(caption, w);
                let title = if small && title.width > room {
                    shaped_caption(face.truncate(caption, room, w), face.size).w(room).overflow_hidden()
                } else { shaped_caption(title, face.size) };
                let node = row().gap(px(5.)).h(px(footer_hit().max(30.))).rounded(px(6.))
                    .relative().px(px(padding)).flex_none()
                    .bg(rgba((c.hover << 8) | (255. * hover) as u32))
                    .child(title)
                    .child(icon("ChevronDown", 12., c.muted))
                    .child(rule(mix(c.bg, c.ink, 0.17), 14.).absolute().right_0());
                let trigger = click(node, ("search-scope", i), cx, move |s, w, cx| s.pop(menu, w, cx));
                options = options.child(self.bar_button(trigger, key, cx));
            }
            search = search.child(options);
        }
        let mut form = row().h(px(hit)).flex_1().min_w_0().gap(px(3.)).pl(px(5.))
            .child(self.query_button("search-go", "Search", along, cx, |s, w, cx| {
                s.submit_query(s.search.read(cx).content.to_string(), w, cx);
            }))
            .child(TextInput::padded(&self.search, row().flex_1().min_w_0().h(px(hit)).overflow_hidden()
                .px(px(3.)).text_color(rgb(c.ink)).font(interface::ui_font(450.)).text_size(px(interface::size(13.)))
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    if s.menu == Menu::None { s.start_search(w, cx); }
                }))));
        if !self.search.read(cx).content.is_empty() {
            form = form.child(self.query_button("search-clear", "X", 28., cx, |s, w, cx| {
                s.submit_query(String::new(), w, cx)
            }));
        } else if !wrap_search_input(tools_width, interface::size(13.))
            && (list || !self.browser.global_search || tools_width > 465_f32.max(28. * interface::size(13.))) {
            form = form.child(search_shortcut(c, false));
        }
        form = form.child(self.query_button("search-history", "History", along, cx, Self::toggle_query_history));
        let mut entry = row().when_else(split, |n| n.w_full().flex_none(), |n| n.flex_1()).child(form);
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
            entry = entry.child(title_hint(self.bar_button(click(action, "search-db", cx, Self::open_index), key, cx), "내용 검색 인덱스 관리", c));
        }
        search = search.child(entry);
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
            let tags = outline(c).h(px(hit.max(40.))).gap(px(6.)).ml(px(if wrap { 9. } else { 6. })).px(px(if narrow { 9. } else { 14. }))
                .when(count > 0, |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                .child(icon("Tags", 15., tag_ink))
                .when_some(tag_label, |e, text| e.child(shaped_caption(text, interface::size(13.))))
                .when(count > 0, |n| n.child(label(number(count), 11., 700., tag_ink).min_w(px(16.)).text_center()));
            tools = tools.child(title_hint(button(tags, "genres", c, cx, Self::open_tags), "메타데이터 태그 검색", c));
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
        let toolbar = if let Some(path) = path {
            col().flex_none().w_full().gap(px(5.)).child(path).child(tools)
        } else { tools };
        toolbar.mb(px(self.filter_bar_height()))
    }

    fn stacked_filters(&self) -> bool {
        if self.browser.route.recent().is_some() { self.browser.recent_layout.views_below }
        else { self.filters.views_below }
    }

    pub(crate) fn filter_bar_height(&self) -> f32 {
        let compact = self.stacked_search();
        let base = if matches!(self.browser.route, Route::Authors | Route::Author(_)) {
            return if compact { 4. } else { 9. };
        } else if compact { 12. } else { 17. };
        let controls = header_hit().max(interface::size(24.).max(26.) + 6.);
        let fields = if self.browser.route.recent().is_some() { self.browser.recent_layout.controls_height }
            else {
                let rows = self.filters.rows.max(1) as f32;
                rows * footer_hit().max(29.) + 2. * (rows - 1.)
            };
        base + controls + if self.stacked_filters() { 7. + fields } else { 0. }
    }

    fn filter_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let width = self.browse_width();
        let stacked = self.stacked_filters();
        let mut bar = (if stacked { col().justify_center().gap(px(7.)) } else { row().gap(px(7.)) })
            .w_full().flex_none().h(px(self.filter_bar_height())).px(self.browse_padding())
            .border_b_1().border_color(rgb(c.line));
        if matches!(b.route, Route::Authors | Route::Author(_)) { return bar; }
        if b.route.recent().is_some() {
            bar = bar.child(self.recent_toolbar(cx));
        } else if b.route.browse_filters() {
            bar = bar.child(self.browse_tools(width, w, cx));
        } else { bar = bar.child(grow()); }
        bar.child(self.view_controls(width, w, cx))
    }

    // Use the same text runs for fitting and painting. A longer group or
    // translated sort caption can move the view controls to the next line.
    pub(crate) fn measure_filters(&self, w: &Window) -> FilterLayout {
        let b = &self.browser;
        let mut layout = FilterLayout::default();
        if !b.route.browse_filters() || matches!(b.route, Route::Authors | Route::Author(_)) {
            return layout;
        }
        let width = self.browse_width();
        let narrow = width <= 890.;
        let compact = width <= 1080.;
        let padding = if narrow { 4. } else if compact { 5. } else { 8. };
        let inside = if compact { 4. } else { 6. };
        let mut widths = [0.; 4];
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
            let active = self.menu == menu || selected;
            let ink = if active { self.c.accent } else { self.c.ink };
            let caption = Lettering::listing(11., if active { 650. } else { 550. }, ink).shape(caption, w);
            let mut size = f32::from(caption.width) + 2. * (padding + 1.);
            if glyph.is_some() {
                size += inside + 15.;
                if !narrow { size += inside + 12.; }
            } else if menu == Menu::Sort {
                // The sort button has an arrow and a separate 11px divider.
                size += inside + 15. + 11.;
            } else {
                size = size.max(3.6 * interface::size(11.));
            }
            widths[layout.buttons.len()] = size;
            layout.buttons.push(FilterButton { name, menu, caption, glyph, active });
        }
        let gap = if compact { 2. } else { 4. };
        let room = width - 2. * f32::from(self.browse_padding());
        let views = self.view_controls_width(w, width);
        layout.fit(room, views, gap, &widths[..layout.buttons.len()]);
        layout
    }

    fn browse_tools(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let b = &self.browser;
        let compact = width <= 1080.;
        let narrow = width <= 890.;
        let gap = if compact { 2. } else { 4. };
        let padding = if narrow { 4. } else if compact { 5. } else { 8. };
        let mut tools = row().gap(px(gap)).when_else(self.stacked_filters(),
            |n| n.w_full().flex_none(), |n| n.flex_1());
        if self.filters.rows > 1 { tools = tools.flex_wrap().gap_y(px(2.)); }
        for &FilterButton { name, menu, ref caption, glyph, active } in &self.filters.buttons {
            let key = BarButton::Browse(name, 0);
            let focus = !active && keyboard::was_focus_visible(name, w);
            let hover = if focus { 1. } else { self.bar_hover.amount(key) };
            let ink = if active { c.accent } else { c.ink };
            let boxed = menu == Menu::Filter && !active;
            let bg = if boxed || active {
                rgb(mix(if active { c.tint } else { c.card }, c.hover, hover))
            } else { rgba((c.hover << 8) | (255. * hover) as u32) };
            let node = center().flex_none().gap(px(if compact { 4. } else { 6. }))
                .h(px(footer_hit().max(29.))).px(px(padding)).rounded(px(6.))
                .border_1().border_color(if boxed { rgb(c.line) } else { rgba(0) }).bg(bg)
                .when(menu == Menu::Initials, |n| n.min_w(px(interface::size(11.) * 3.6)))
                .when_some(glyph, |n, name| n.child(icon(name, 15., ink)))
                .child(shaped_caption(caption.clone(), interface::size(11.) * 1.4))
                .when(glyph.is_some() && !narrow, |n| n.child(icon("ChevronDown", 12., mix(c.card, ink, 0.6))))
                .when(menu == Menu::Sort, |n| n.child(icon(if b.descending { "ArrowDown" } else { "ArrowUp" }, 15., ink)));
            let trigger = self.bar_button(click(node, name, cx, move |s, w, cx| s.pop(menu, w, cx)), key, cx);
            let tip = match menu {
                Menu::Sort if b.descending => Some("내림차순"),
                Menu::Sort => Some("오름차순"),
                Menu::Initials => Some("초성 필터"),
                _ => None,
            };
            let trigger = if let Some(text) = tip && self.menu != menu {
                explain(trigger, text, c)
            } else { trigger };
            tools = if menu == Menu::Sort {
                tools.child(row().flex_none().pl(px(4.)).gap(px(6.)).child(rule(c.line, 15.)).child(trigger))
            } else { tools.child(trigger) };
        }
        let formats = b.format_choices.len() >= 2 || !b.formats.is_empty();
        if formats && width > 960_f32.max(72. * interface::size(13.)) {
            let mut quick = row().id("quick-formats").flex_1().min_w_0().gap(px(4.)).ml(px(7. - gap)).overflow_x_scroll();
            for (i, (format, count)) in b.format_choices.iter().enumerate() {
                let active = b.formats.contains(format);
                let key = format.clone();
                let id = BarButton::Browse("format", i);
                let hover = self.bar_hover.amount(id);
                let node = center().flex_none().px(px(5.)).min_w(px(24.)).h(px((4. + 1.2 * interface::size(11.)).max(23.))).rounded(px(4.))
                    .bg(if active { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) })
                    .child(shaped_caption(Lettering::listing(11., if active { 660. } else { 540. }, if active { c.accent } else { c.muted })
                        .shape(format, w), interface::size(11.) * 1.4));
                let button = click(node, ("format", i), cx, move |s, w, cx| s.filter_format(&key, w, cx));
                quick = quick.child(title_hint(self.bar_button(button, id, cx), format!("{} · {}", format, number(*count)), c));
            }
            if !b.formats.is_empty() {
                quick = quick.child(title_hint(button(center().size(px(24.)).rounded(px(4.)).child(icon("X", 13., c.muted)),
                    "clear-formats", c, cx, |s, w, cx| {
                        s.browser.formats.clear();
                        s.refresh(w, cx);
                    }), "선택 해제", c));
            }
            tools = tools.child(crate::style::scroll::Area(quick));
        }
        tools
    }

    fn action_caption(&self, ink: u32, w: &Window) -> ShapedLine {
        let text = if self.browser.route == Route::Collections { "컬렉션 관리" } else { "파일 작업" };
        Lettering::listing(11., 560., ink).shape(interface::tr(text), w)
    }

    pub(crate) fn view_controls_width(&self, w: &Window, width: f32) -> f32 {
        let narrow = width <= 480.;
        let gap = if narrow { 4. } else { 6. };
        let modes = 8. + 3. * if narrow { 28. } else { 31. };
        let detail = if self.has_detail_panel() { 30. + gap } else { 0. };
        let work = 2. + 15. + 6. + f32::from(self.action_caption(self.c.muted, w).width) + if narrow { 12. } else { 20. };
        let menus = if self.browser.route.browse_filters() { 2. * (header_hit() + gap) } else { 0. };
        modes + menus + detail + gap + work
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
                .rounded(if menu == Menu::Layouts { c.round(7.) } else { px(7.) })
                .bg(if active { rgb(c.tint) } else { rgba((c.hover << 8) | (255. * hover) as u32) })
                .child(icon(name, 16., ink))
                .when(menu == Menu::More && (self.checking_matches() || self.lib.detecting_gaps), |n| {
                    n.relative().child(div().absolute().top(px(3.)).right(px(3.)).size(px(6.)).rounded_full().bg(rgb(c.accent)))
                });
            let trigger = click(node, id, cx, move |s, w, cx| s.pop(menu, w, cx));
            self.bar_button(trigger, key, cx)
        };
        if b.route.browse_filters() {
            let layout = dropdown("view-options", "Columns3", Menu::Layouts, false);
            bar = bar.child(if self.menu == Menu::Layouts { layout } else { explain(layout, "표시할 열과 목록 레이아웃을 관리합니다.", c) });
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
            let more = dropdown("more", "Ellipsis", Menu::More, self.matching_enabled());
            bar = bar.child(if self.menu == Menu::More { more } else { explain(more, "보기 옵션 및 CSV 내보내기", c) });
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
        let Some(&target) = self.browser.entries.get(ix) else { return; };
        if !self.browser.selection.indices.contains(&ix) {
            self.choose(ix, false, false, w, cx);
        } else if !self.shelf_tab_stop() {
            self.browser.selection.active = Some(ix);
        }
        // The clicked file determines the available commands, even when a
        // different item remains active in a multi-selection.
        self.entry_context(Some(target), w, cx);
    }

    pub fn show_context(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let target = self.browser.selection.active.and_then(|ix| self.browser.entries.get(ix)).copied();
        self.entry_context(target, w, cx);
    }

    fn entry_context(&mut self, target: Option<Entry>, w: &mut Window, cx: &mut Context<Self>) {
        match target {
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
        let active = b.selection.active.and_then(|i| b.entries.get(i).copied());
        b.project_groups(&self.lib);
        self.letter_at = None;
        self.jump.update(cx, |t,cx| t.reset(w,cx));
        let rows = self.shelf_rows();
        rows.set_offset(&scroll, position, self.grid.height);
        if let Some(i) = self.browser.selection.active
            && self.browser.entries.get(i) != active.as_ref() {
            self.reveal_selection(i, w, cx);
        }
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
        let height = footer_hit().max(30.);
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
    use super::{Library, PathBuf, Route, disk_trail, path_trail};

    #[test]
    fn search_field_moves_below_the_scope_buttons_at_350_pixels_or_21_em() {
        assert!(super::wrap_search_input(350., 13.));
        assert!(!super::wrap_search_input(350.5, 13.));
        assert!(!super::wrap_search_input(394.47, 13.));
        assert!(super::wrap_search_input(394.47, 20.));
        assert!(super::wrap_search_input(420., 20.));
        assert!(!super::wrap_search_input(420.5, 20.));
    }

    #[test]
    fn folder_tools_wrap_at_the_measured_button_boundary() {
        let mut layout = super::FilterLayout::default();
        let widths = [67.9, 95.7, 85.6];
        layout.fit(633.5, 369.5, 2., &widths);
        assert_eq!(layout.rows, 1);
        assert!(!layout.views_below);
        layout.fit(629., 369.5, 2., &widths);
        assert!(layout.views_below);
        layout.fit(249., 369.5, 2., &widths);
        assert_eq!(layout.rows, 2);
        layout.fit(633.5, 369.5, 2., &[67.9, 95.7, 85.6, 61.2]);
        assert_eq!(layout.rows, 1);
        assert!(layout.views_below);
    }

    #[test]
    fn virtual_locations_show_the_last_three_names_without_changing_the_text_for_copy() {
        assert_eq!(path_trail("컬렉션 / 밤의 서재"), (false, vec!["컬렉션".into(), "밤의 서재".into()]));
        assert_eq!(path_trail(r"컬렉션 / A\B / / C"), (true, vec!["A".into(), "B".into(), "C".into()]));
        assert_eq!(path_trail("/Volumes/도서"), (false, vec!["Volumes".into(), "도서".into()]));
        assert_eq!(path_trail(r"C:\Books\Title"), (false, vec!["C:".into(), "Books".into(), "Title".into()]));
    }

    #[test]
    fn an_open_favorite_uses_the_disk_path_while_the_list_uses_its_own_name() {
        let root = if cfg!(windows) { PathBuf::from(r"C:\") } else { PathBuf::from("/") };
        let path = root.join("disk").join("books").join("서재").join("주말");
        let mut lib = Library { local: true, ..Library::default() };
        lib.folders.push(crate::library::Folder { path, ..Default::default() });
        lib.favorites.push(0);
        let route = Route::Folder(0);
        assert_eq!(disk_trail(&lib, route), Some((true, vec!["books".into(), "서재".into(), "주말".into()])));
        assert_eq!(disk_trail(&lib, Route::Favorites), None);
        lib.local = false;
        assert_eq!(disk_trail(&lib, route), None);
    }
}

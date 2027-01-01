use super::*;
pub(crate) mod support;
mod hover;
pub(crate) use hover::{BarButton,BarHover};

#[derive(Clone, Copy)]
pub(crate) enum Strip {
    Tree,
    Topics,
    Support,
    Pages,
    Sections,
    Versions,
    MetadataTabs,
    MetadataActions,
    MetadataFooter,
    ArchiveFiles,
    ArchivePages,
    EpubAssets,
    EpubComparison,
    CoverFiles,
    RenamePreview,
}

pub(crate) fn tree_row_height() -> f32 {
    (interface::size(24.) + 4.).max(29.)
}

impl Desk {
    pub fn header(&self, w:&Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (tabs, brand_width, wordmark) = self.work_tabs(w, cx);
        let named = wordmark.is_some();
        let folder = self.work.folder();
        let home = row().flex_none().gap(px(7.)).rounded(px(6.)).child(self.art.logo(26., c.dark))
            .children(wordmark);
        let brand = row().justify_between().pl(px(18.)).pr(px(8.)).gap(px(8.)).w(px(brand_width)).flex_none()
            .child(click(home, "brand-home", cx, Self::brand_home))
            .when(folder, |n| {
                let control = self.bar_icon(if self.sidebar_open { "PanelLeftClose" } else { "PanelLeftOpen" }, BarButton::Panel, self.sidebar_open);
                let node = click(control, "panel", cx, |s, _, _| s.sidebar_open = !s.sidebar_open);
                n.child(explain(self.bar_button(node, BarButton::Panel, cx),
                    if self.sidebar_open { "탐색 패널 접기" } else { "탐색 패널 펼치기" }, c))
            });
        let (ink, bg) = self.bar_colors(BarButton::Commands, true);
        let command = center().flex_none().h(px(header_hit())).mr(px(5.)).px(px(11.)).gap(px(7.))
            .rounded(c.round(8.)).bg(bg).child(icon("Grid2X2", 14., ink))
            .when(named, |n| n.child(label("전체 메뉴", 12., 580., ink)));
        let shortcut = if cfg!(target_os = "macos") { "Cmd+K" } else { "Ctrl+K" };
        let trigger = click(command, "menu", cx, |s, w, cx| s.pop(Menu::Commands, w, cx));
        let mut controls = row().flex_none().gap(px(3.)).pr(px(18.)).child(explain(
            self.bar_button(trigger, BarButton::Commands, cx), format!("{} · {shortcut}", interface::tr("화면 찾기")), c));
        for (i, (name, description, active)) in [
            ("RefreshCw", ["새로고침", "Refresh", "再読み込み"][interface::current()], false),
            ("Palette", "화면 꾸미기", self.menu == Menu::Palette),
            if c.dark { ("Sun", "라이트 모드로 전환", false) } else { ("Moon", "다크 모드로 전환", false) },
            ("Keyboard", interface::workspace_shortcuts(), false),
            ("Languages", "언어", self.menu == Menu::Language),
            ("Settings", interface::workspace_settings(), self.menu == Menu::Preferences),
        ].into_iter().enumerate() {
            if i == 0 && !folder { continue; }
            let control = self.bar_icon(name, BarButton::Utility(i), active);
            if self.menu==Menu::Preferences && matches!(i,1|2|4) {
                controls=controls.child(control.opacity(0.45));
                continue;
            }
            let hint = match i {
                0 => format!("{} · F5", interface::tr(description)),
                4 => format!("{} · {}", interface::tr("언어 변경"), interface::LANGUAGES[interface::current()].1),
                _ => interface::tr(description).to_owned(),
            };
            let node = click(control, ("toolbar", i), cx, move |s, w, cx| match i {
                0 => s.refresh_listing(w, cx),
                1 if s.menu == Menu::Palette => s.close_appearance(w, cx),
                1 => s.pop(Menu::Palette, w, cx),
                2 => s.toggle_appearance(w, cx),
                3 => s.pop(Menu::Help, w, cx),
                4 => s.open_language(w, cx),
                _ => s.pop(Menu::Preferences, w, cx),
            });
            let node = self.bar_button(node, BarButton::Utility(i), cx);
            controls = controls.child(if matches!(i, 1 | 4) && active { node } else { explain(node, hint, c) });
        }
        row()
            .w_full()
            .flex_none()
            .h(px(workspace_header_height()))
            .bg(c.surface(c.panel))
            .border_b_1()
            .border_color(rgb(c.line))
            .child(brand)
            .child(tabs.when(matches!(self.menu,Menu::Preferences|Menu::Help|Menu::Commands|Menu::About|Menu::Update), |n|n.opacity(0.45)))
            .child(controls)
    }

    fn sidebar_tool(&self, id: (&'static str, usize), node: Div, symbol: &'static str, size: f32,
        cx: &Context<Self>, action: impl Fn(&mut Desk, &mut Window, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let c = self.c;
        let size = if matches!(symbol, "SidebarPlus" | "SidebarMore" | "SyncLibrary" | "SyncTree") {
            size * interface::scale()
        } else { size };
        let key = BarButton::SidebarTool(id.0, id.1);
        let row_action = matches!(id.0, "root-menu" | "scan-root");
        let id = if id.0 == "library-add" { ElementId::from(id.0) } else { id.into() };
        let node = node.flex_none().rounded(px(5.));
        // FolderTab.css keeps buttons in .nav-header transparent on hover.
        if !row_action {
            return click(node.child(icon(symbol, size, c.muted)), id, cx, action);
        }
        if !self.sections[1] { return node.id(id).child(icon(symbol, size, c.muted)); }
        let amount = self.bar_hover.amount(key);
        let node = node.bg(self.bar_colors(key, false).1)
            .child(icon(symbol, size, mix(c.muted, c.accent, amount)));
        self.bar_button(click(node, id, cx, action), key, cx)
    }

    fn sidebar_content_width(&self) -> f32 {
        let gutter = if self.sidebar_scroll.max_offset().y > px(0.) { 10. } else { 0. };
        sidebar::visible_width(self.sidebar, self.width) - 20. - gutter
    }

    fn section_title(&self, i: usize, openness: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let section = ["모아보기", "라이브러리", interface::folder_section()][i];
        let title = interface::format(if self.sections[i] { "{} 접기" } else { "{} 펼치기" }, &[interface::tr(section)]);
        let text = Lettering::listing(11., 650., c.muted);
        let natural = f32::from(text.shape(interface::tr(section), w).width);
        let small = interface::size(24.).clamp(24., 30.);
        // Keep the folder shortcuts together while the heading contracts.
        let available = self.sidebar_content_width() - 6. - 8.;
        let tool_width = ((available - 24. - natural) / 5.).clamp(18., 22.);
        let caption = match i {
            0 => available - 34. - small,
            1 => available - 34. - small * 2. - 4.,
            _ => available - 24. - 5. * tool_width,
        };
        // The folder heading has flex-shrink: 0. A fractional remainder in
        // the five action widths must not split the final letter.
        let lines = if i == 2 { vec![text.shape(interface::tr(section), w)] }
            else { text.normal_lines(interface::tr(section), px(caption.max(1.)), None, w) };
        let ink = if self.sections[i] { c.muted } else { c.ink };
        let toggle = click(
            row()
                .flex_1()
                .min_w_0()
                .min_h(px(interface::size(24.).max(24.)))
                .px(px(if i == 2 { 1. } else { 5. }))
                .gap(px(if i == 2 { 6. } else { 8. }))
                .rounded(px(5.))
                .child(center().w(px(16.)).flex_none().child(icon("ChevronRight", interface::size(13.).clamp(13., 20.), ink)
                    .with_transformation(Transformation::rotate(radians(openness * std::f32::consts::FRAC_PI_2)))))
                .child(shaped_paragraph(lines, caption, leading(text.size, 1.25))),
            ("section", i), cx, move |s, _, cx| s.toggle_section(i, cx),
        );
        let mut bar = row().w_full().min_h(px(interface::size(28.).max(27.) + 8.)).pt(px(4.)).px(px(3.)).flex_none()
            .child(explain(toggle, title, c)).child(div().w(px(8.)).flex_none());
        if i == 2 {
            let loading = self.pending || matches!(self.browser.route, Route::Folder(id) if self.directories.busy(id));
            for (j, (name, title)) in [
                ("Monitor", "바탕화면"), ("FileText", "문서"), ("Download", "다운로드"), ("House", "홈"), ("SyncTree", "폴더 및 목록 새로고침 (F5)"),
            ].into_iter().enumerate() {
                let mut action = center().w(px(tool_width)).h(px(interface::size(24.).max(24.)));
                let size = if j == 4 { 12. } else { 15. };
                if j == 4 && (loading || self.saving_catalog || self.work_busy()) {
                    let glyph = icon(name, size * interface::scale(), c.muted);
                    action = action.opacity(0.52);
                    if loading && !cx.global::<settings::Motion>().reduced(cx) {
                        bar = bar.child(action.child(glyph.with_animation("tree-refresh",
                            Animation::new(std::time::Duration::from_millis(800)).repeat().with_max_fps(24.),
                            |n, t| n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU))))));
                    } else { bar = bar.child(action.child(glyph)); }
                    continue;
                }
                bar = bar.child(explain(self.sidebar_tool(("folders-tools", j), action, name, size, cx, move |s, w, cx| match j {
                    0 => s.quick_path("Desktop", w, cx),
                    1 => s.quick_path("Documents", w, cx),
                    2 => s.quick_path("Downloads", w, cx),
                    3 => s.quick_path("", w, cx),
                    _ => s.refresh_listing(w, cx),
                }), title, c));
            }
        } else {
            let hit = size(px(small), px(interface::size(24.).max(24.)));
            if i == 1 {
                let add = self.sidebar_tool(("library-add", 0), center().w(hit.width).h(hit.height), "SidebarPlus", 12., cx, Desk::open_library_settings);
                bar = bar.child(explain(add, "라이브러리 관리", c)).child(div().w(px(4.)).flex_none());
            }
            let menu = if i == 0 { Menu::Section } else { Menu::LibraryDisplay };
            let trigger = self.sidebar_tool(("section-more", i), center().w(hit.width).h(hit.height), "SidebarMore", 12., cx,
                move |s, w, cx| s.pop(menu, w, cx));
            bar = bar.child(if self.menu == menu { trigger } else {
                explain(trigger, if i == 0 { "모아보기 표시 설정" } else { "라이브러리 표시 설정" }, c)
            });
        }
        bar
    }

    fn shortcuts(&self, (openness, opacity): (f32, f32), w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let lib = &self.lib;
        let block = col()
            .w_full()
            .flex_none()
            .pb(px(6.))
            .border_b_1()
            .border_color(rgb(c.line))
            .child(self.section_title(0, openness, w, cx));
        let route = Route::Dashboard;
        let selected = self.browser.route == route;
        let dashboard = BarButton::Reading(0);
        let link_height = interface::size(28.).max(27.);
        let text_width = self.sidebar_content_width() - 10. - 9. - 15. - 9.;
        let mut edge = 0.;
        let mut reading = |key, name, title: &str, active, count: Option<usize>, missing: bool| {
            let ink = if active { c.ink } else { c.muted };
            let count = count.map(|n| Lettering::listing(11., if active { 600. } else { 500. }, ink)
                .shape(&n.to_string(), w));
            let room = text_width - count.as_ref().map_or(0., |n| f32::from(n.width) + 3. + if missing { 11. } else { 0. });
            let text = Lettering::listing(12., if active { 680. } else { 500. }, c.ink);
            let lines = text.normal_lines(title, px(room.max(1.)), None, w);
            let step = leading(text.size, 1.35);
            let height = snapped_height(&mut edge, (lines.len() as f32 * step + 4.).max(link_height), w.scale_factor());
            row().w_full().flex_none().h(px(height)).rounded(c.round(6.)).gap(px(3.)).pl(px(10.)).pr(px(9.))
                .bg(if active { rgb(mix(c.panel, c.tint, 0.72)) } else { self.bar_colors(key, false).1 })
                .child(row().flex_1().min_w_0().gap(px(9.))
                    .child(icon(name, 15., if active { c.accent } else { c.muted }))
                    .child(shaped_paragraph(lines, room, step)))
                .when_some(count, |n, number| n.child(row().flex_none().gap(px(4.))
                    .when(missing, |n| n.child(dot(7., ink)))
                    .child(shaped_caption(number, interface::size(11.)))))
        };
        let link = reading(dashboard, "LayoutDashboard", route.title(lib), selected, None, false);
        let link = click(link, ("shortcut", 0usize), cx, move |s, w, cx| s.go(route, w, cx));
        let block = block.child(self.bar_button(link, dashboard, cx));
        if openness <= 0. {
            return block;
        }
        let mut links = col().w_full().flex_none().mt(px(2.));
        for (i,route,name) in self.links().visible() {
            let count = match route {
                Route::Favorites => lib.favorites.len(),
                Route::Collections => lib.collections.len(),
                Route::Recent => lib.recent.len().min(50),
                Route::Added => lib.added.len(),
                Route::Updated => lib.updated.len(),
                Route::Want => lib.wishes(),
                Route::Authors => lib.authors.len(),
                Route::Notes => lib.annotation_count,
                Route::Missing if lib.local => lib.gaps.as_ref().map_or(0, |g| g.len()),
                Route::Missing if self.browser.route != Route::Dashboard => 3,
                _ => 0,
            };
            let checking = route == Route::Missing && lib.detecting_gaps;
            let blocked = route == Route::Missing && (checking || self.pending || self.checking_matches());
            let active = self.browser.route == route || route == Route::Collections && matches!(self.browser.route, Route::Collection(_));
            let key = BarButton::Reading(i);
            let title = if checking { interface::tr("분석 중...") } else { route.title(lib) };
            let missing = route == Route::Missing;
            let count = (!checking && (count > 0 || !missing)).then_some(count);
            let node = reading(key, name, title, active, count, missing);
            links = if !self.sections[0] {
                links.child(node)
            } else if blocked {
                links.child(node.opacity(0.55))
            } else {
                let button = click(node, ("shortcut", i), cx, move |s, w, cx| {
                    if route == Route::Missing { s.check_missing_volumes(w, cx); } else { s.go(route, w, cx); }
                });
                links.child(self.bar_button(button, key, cx))
            };
        }
        // The list can wrap in narrow panels. Animate its natural height, including wrapped lines.
        let measured = self.shortcut_height.clone();
        let full = if measured.get() > 0. { measured.get() } else { self.links().visible().count() as f32 * link_height + 2. };
        block.child(col().w_full().flex_none().opacity(opacity).overflow_hidden()
            .when(openness < 1., |n| n.max_h(px(full * openness)))
            .on_children_prepainted(move |rows, _, _| {
                if let Some(bounds) = rows.first() { measured.set(f32::from(bounds.size.height) + 2.); }
            })
            .child(links))
    }

    pub(crate) fn open_library_root(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.roots.contains(&id) { return; }
        self.remember_library(id);
        self.browser.expanded.insert(id);
        self.go(Route::Folder(id), w, cx);
    }

    pub(crate) fn remember_library(&mut self, id: usize) {
        if self.lib.local {
            let slot = usize::from(self.lib.snapshot.is_some());
            self.workspace.last_library[slot] = Some(self.lib.folders[id].path.clone());
            self.workspace.changed = true;
        }
    }

    fn libraries(&self, (openness, opacity): (f32, f32), w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let block = col()
            .w_full()
            .flex_none()
            .pb(px(6.))
            .border_b_1()
            .border_color(rgb(c.line))
            .child(self.section_title(1, openness, w, cx));
        if openness <= 0. {
            return block;
        }
        let settings=self.library_display();
        let roots = sidebar::libraries::grouped_roots(&self.lib);
        let visible = roots.len().min(settings.limit());
        let children = visible + roots[..visible].iter().filter(|r| r.header).count();
        let max_h = sidebar::libraries::viewport(&self.libs_scroll, children)
            .unwrap_or_else(|| settings.max_height(&roots).ceil());
        let scroll = self.libs_scroll.clone();
        let extent = scroll.max_offset().y;
        let entity = cx.entity_id();
        let mut list = col().id("libraries").w_full().flex_none().h(px(max_h)).overflow_y_scroll()
            .when(visible < roots.len(), |n| n.pr(px(10.)))
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).smooth_scroll(&self.libs_scroll);
        if roots.is_empty() {
            list = list.child(row().h(px(max_h)).px(px(8.)).child(
                line("라이브러리가 없습니다", 12., 500., c.muted).italic()));
        }
        let mut edge = 0.;
        for sidebar::libraries::LibraryRow { slot: idx, id, header } in roots {
            let dir = &self.lib.folders[id];
            let active = self.browser.route == Route::Folder(id);
            if header {
                list = list.child(row().flex_none().pl(px(14.)).pr(px(5.)).pt(px(3.)).h(px(snapped_height(&mut edge, sidebar::libraries::group_height(), w.scale_factor())))
                    .child(line(dir.group.clone(), 11., 660., c.muted)));
            }
            let [folders,files,updated]=settings.info;
            let state=self.lib.scan_states.get(idx);
            let tone = match state {
                Some(s) if s.running => c.accent,
                Some(s) if matches!(s.label, "오류" | "연결 끊김") => c.danger,
                Some(s) if s.retry => c.gold,
                _ => c.muted,
            };
            let row_height = snapped_height(&mut edge, settings.height(), w.scale_factor());
            let line_height = sidebar::libraries::Libraries::status_height();
            let name_height = if settings.info.contains(&true) {
                row_height - 8. - (line_height * w.scale_factor()).round() / w.scale_factor()
            } else { sidebar::libraries::Libraries::name_height() };
            let info = Lettering::workspace(10., 560., tone);
            let count_cell = |name, n, tip: &'static str| {
                let cell = row().min_w_0().gap(px(3.)).h(px(line_height)).overflow_hidden()
                    .child(icon(name, 11., tone))
                    .child(shaped_caption(info.shape(&number(n), w), line_height))
                    .id((name, id));
                title_hint(cell, tip, c)
            };
            let mut desc = row().w_full().min_w_0().flex_none().flex_wrap().gap_x(px(7.)).gap_y(px(2.));
            if folders {
                desc = desc.child(count_cell("Folder", dir.children.len(), "하위 폴더 수"));
            }
            if files {
                desc = desc.child(count_cell("File", state.map_or(dir.count, |s| s.indexed), "파일 수"));
            }
            if updated {
                let text = if self.lib.local {
                    state.map(|s| s.text(false)).unwrap_or_default()
                } else {
                    ["2시간 전", "12.16", "12.15", "12.14"].get(idx).map_or(String::new(), |t| interface::tr(t).to_owned())
                };
                desc = desc.child(info.ellipsis(text, line_height).flex_1());
            }
            let show = folders || files || updated;
            let count = state.map_or(dir.count, |s| if s.indexed == 0 { s.total } else { s.indexed });
            let time = state.map_or_else(|| interface::tr("인덱스 없음").to_owned(), |s| s.text(true));
            let metadata = interface::format("폴더: {} · items: {} · {}", &[&dir.children.len().to_string(), &count.to_string(), &time]);
            let tooltip = format!("{}\n{}", dir.path.display(), metadata);
            let key = BarButton::Library(id);
            let face = Lettering::listing(12., if active { 670. } else { 500. }, if active { c.accent } else { c.ink });
            let name = face.ellipsis(dir.name.clone(), name_height).w_full().flex_none().id(("library-name", id));
            let item = col().relative().flex_1().min_w_0().pl(px(25.)).py(px(3.)).gap(px(2.)).justify_center()
                .min_h(px(row_height))
                .child(dot(5., if active { c.accent } else { mix(c.line, c.accent, 0.35) })
                    .absolute().left(px(14.)).top(px(interface::size(12.) * 0.7 + 1.)))
                .child(title_hint(name, dir.name.clone(), c))
                .when(show, |n| n.child(title_hint(desc.id(("library-state", id)), metadata, c)));
            let bind = || click(item, ("root", id), cx, move |s, w, cx| s.open_library_root(id, w, cx));
            let main = if self.sections[1] { bind() } else { keyboard::passive(bind) };
            let node = row().relative().id(("library-row", id))
                .when(self.sections[1], |n| n.on_mouse_down(MouseButton::Right,cx.listener(move|s,_,w,cx|{
                    let focus = s.keys.library_pointer_focus(id, w);
                    s.root_actions(id, w, cx);
                    if s.menu == Menu::Root(id) && let Some(focus) = focus {
                        s.keys.pointer_context = true;
                        focus.focus(w, cx);
                    }
                    cx.stop_propagation();
                })))
                .pr(px(2.)).flex_none().rounded(c.round(6.)).w_full().bg(self.bar_colors(key, false).1)
                .child(title_hint(main, tooltip, c))
                .when(self.lib.shared.is_some() && state.is_none_or(|v|v.retry), |n| {
                    let scan = self.sidebar_tool(("scan-root", id), center().size(px(interface::size(24.))).ml(px(6.)),
                        "SyncLibrary", 11., cx, move |s, w, cx| s.select_scan(id, false, w, cx));
                    n.child(title_hint(scan, "라이브러리 수동 스캔", c))
                });
            let menu = self.sidebar_tool(("root-menu", id), center().w(px(22.)).h(px(interface::size(24.))).ml(px(2.)), "SidebarMore", 12.,
                cx, move |s, w, cx| s.root_actions(id, w, cx));
            let node = node.child(explain(menu, "메뉴 열기", c));
            list = list.child(if self.sections[1] { self.bar_button(node, key, cx) } else { node });
        }
        block.child(col().relative().w_full().flex_none().max_h(px(max_h * openness)).opacity(opacity).overflow_hidden()
            .on_children_prepainted(move |_, w, _| {
                if scroll.max_offset().y != extent || sidebar::libraries::viewport(&scroll, children).is_some_and(|h| h != max_h) {
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            })
            .child(list).child(self.scroll_thumb(&self.libs_scroll, max_h, 9, cx)))
    }

    fn tree_nodes(&self) -> Vec<sidebar::tree::Branch> {
        self.directories.rows(&self.lib, &self.browser.expanded)
    }
    pub fn quick_path(&mut self, name: &str, w: &mut Window, cx: &mut Context<Self>) {
        use crate::sidebar::places::Shortcut;
        let shortcut=match name {
            "Desktop"=>Shortcut::Desktop,"Documents"=>Shortcut::Documents,
            "Downloads"=>Shortcut::Downloads,_=>Shortcut::Home,
        };
        if let Some(path)=shortcut.location() {
            if self.lib.local {self.browse_here(path,w,cx);}
            else {self.edit_path(w,cx);self.goto(path,w,cx);}
        } else {self.message("이 폴더의 시스템 경로를 확인하지 못했습니다.",cx);}
    }
    pub(crate) fn focus_visible_folder(&mut self, w: &Window, cx: &mut App) {
        let rows = self.tree_nodes();
        let scroll = self.tree_scroll.0.borrow().base_handle.clone();
        let top = -f32::from(scroll.offset().y);
        let height = tree_row_height();
        let bottom = top + f32::from(scroll.bounds().size.height);
        let visible = (top / height).floor() as usize..(bottom / height).ceil() as usize;
        if let Some(ix) = sidebar::tree::tab_stop(&rows, self.tree_cursor, self.browser.route, visible) {
            self.tree_cursor = rows[ix].route();
            style::scroll::reveal_row(&self.tree_scroll, ix, px(height), w, cx);
            let before = self.sidebar_scroll.offset();
            keyboard::reveal_navigation(&self.sidebar_scroll, scroll.bounds());
            style::scroll::reveal(&self.sidebar_scroll, before, w, cx);
        }
    }

    pub fn tree_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        use sidebar::tree::{cursor, neighbor};
        if !self.sidebar_open || !self.sections[2]
            || !matches!(key, "home"|"end"|"up"|"down"|"left"|"right"|"enter"|"space") {
            return false;
        }
        let rows = self.tree_nodes();
        let Some(ix) = cursor(&rows, self.tree_cursor, self.browser.route) else {
            self.tree_cursor = None;
            return true;
        };
        let id = rows[ix].id;
        let open = self.browser.expanded.contains(&id);
        let target = match key {
            "left" if open => {
                self.expand_directory(id, false, w, cx);
                None
            }
            "right" if !open => {
                if self.directories.can_expand(&self.lib, id) {
                    self.expand_directory(id, true, w, cx);
                }
                None
            }
            "right" if self.directories.failed(id) => {
                self.expand_directory(id, true, w, cx);
                None
            }
            "enter" | "space" => {
                self.select_tree_folder(id, false, w, cx);
                return true;
            }
            _ => neighbor(&rows, ix, key),
        };
        self.tree_cursor = Some(target.unwrap_or(Route::Folder(id)));
        if let Some(route) = target && let Some(row) = rows.iter().position(|r| r.route() == Some(route)) {
            style::scroll::reveal_row(&self.tree_scroll, row, px(tree_row_height()), w, cx);
        }
        cx.notify();
        true
    }

    fn select_tree_folder(&mut self, id: usize, double: bool, w: &mut Window, cx: &mut Context<Self>) {
        let route = Route::Folder(id);
        if !double || self.browser.route != route { self.go(route, w, cx); }
        if double {
            let open = self.browser.expanded.contains(&id);
            if open || self.directories.can_expand(&self.lib, id) {
                self.expand_directory(id, !open, w, cx);
            }
        }
        self.tree_cursor = Some(route);
        self.tree_focus.focus(w, cx);
        cx.notify();
    }

    fn tree(&mut self, openness: f32, w: &Window, cx: &Context<Self>) -> Div {
        let block = col().w_full().flex_1().overflow_hidden().pb(px(6.)).child(self.section_title(2, openness, w, cx));
        if !self.sections[2] {
            return block;
        }
        let nodes = self.tree_nodes();
        let handle = self.tree_scroll.0.borrow().base_handle.clone();
        // Measure the visible range before GPUI computes the scroll extent.
        // Retain the widest row while it is offscreen, but remeasure it on
        // font changes and forget it as soon as its branch is collapsed.
        let tall = f32::from(handle.bounds().size.height);
        let height = tree_row_height();
        let viewport = &mut self.directories.viewport;
        let mut reveal = viewport.selection(&nodes, self.browser.route);
        if tall <= 0. && self.tree_focus.is_focused(w) && let Some(cursor) = self.tree_cursor {
            // A renamed row may have changed sort position without opening that folder.
            reveal = nodes.iter().position(|row| row.route() == Some(cursor)).or(reveal);
        }
        let old_height = std::mem::replace(&mut viewport.height, height);
        let top = -f32::from(handle.offset().y);
        let keep_visible = viewport.selected_index().filter(|&i| {
            old_height == height && i as f32 * height >= top && (i + 1) as f32 * height <= top + tall
        });
        if tall > 0. && old_height > 0. && height != old_height {
            // Keep the same partial row at the top when the UI scale changes.
            let offset = handle.offset();
            handle.set_offset(point(offset.x, offset.y * (height / old_height)));
            reveal = reveal.or_else(|| viewport.selected_index().filter(|&i| {
                i as f32 * old_height < top + tall && (i + 1) as f32 * old_height > top
            }));
        }
        if (tall <= 0. || height != old_height) && let Some(i) = reveal.take() {
            self.tree_scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        // FolderTree uses the full width until 200 rows, then measures
        // eight extra rows on either side of the viewport.
        let view = if tall > 0. { tall.max(height) } else { 280. };
        let y = (-f32::from(handle.offset().y)).clamp(0., (nodes.len() as f32 * height - view).max(0.));
        let page = (view / height).ceil() as usize + 8;
        let visible = if nodes.len() < 200 {
            0..nodes.len()
        } else {
            let start = ((y / height) as usize).saturating_sub(8);
            start..(((y + view) / height).ceil() as usize + 8).min(nodes.len())
        };
        let last = self.directories.widest.and_then(|(id, kind)| {
            nodes.iter().position(|n| n.id == id && n.kind == kind)
        });
        let mut width = 0.;
        self.directories.widest = None;
        let target = reveal.or_else(|| self.tree_scroll.0.borrow().deferred_scroll_to_item.map(|t| t.item_index));
        let around = target.map(|i| i.saturating_sub(page)..i.saturating_add(page).min(nodes.len()));
        let extra = around.into_iter().flatten().chain(last).filter(|i| !visible.contains(i));
        for idx in visible.clone().chain(extra) {
            let node = nodes[idx];
            let size = self.tree_width(node, w);
            if size > width {
                width = size;
                self.directories.widest = Some((node.id, node.kind));
            }
        }
        let viewport = f32::from(handle.bounds().size.width);
        let need = nodes.len() as f32 * height > tall && tall > 0.;
        let width = width.ceil();
        let focusable = !nodes.is_empty() && !keyboard::is_passive();
        let items = uniform_list("tree-nodes", nodes.len(), cx.processor(move |s,range: std::ops::Range<usize>,w,cx| {
            let focus = if s.tree_focus.is_focused(w) && w.last_input_was_keyboard() {
                sidebar::tree::cursor(&nodes, s.tree_cursor, s.browser.route)
            } else { None };
            range.map(|idx| {
                s.tree_row(nodes[idx], &nodes, focus == Some(idx), w, cx).min_w(px(width))
            }).collect::<Vec<_>>()
        })).size_full().smooth_scroll(&self.tree_scroll)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        let tree = col().size_full().id("folder-tree")
            .when(focusable, |n| n.track_focus(&self.tree_focus)).child(items);
        // The scrollbar gutter stays outside the scrolling rows, even without overflow.
        let mut area = col().relative().flex_1().overflow_hidden().pr(px(10.)).child(tree);
        if let Some(index) = reveal.or(keep_visible) {
            // Visiting a folder may expand its ancestors in this frame. Wait
            // for their full extent before calculating the nearest edge.
            let scroll = self.tree_scroll.clone();
            area = area.on_children_prepainted(move |_, w, cx| {
                let handle = scroll.0.borrow().base_handle.clone();
                // Wrapping library labels can shrink the tree a second time.
                // Preserve a visible selection only while the viewport shrinks.
                if reveal.is_none() && handle.bounds().size.height >= px(tall) { return; }
                let before = handle.offset();
                style::scroll::reveal_row(&scroll, index, px(height), w, cx);
                if handle.offset() != before { w.request_animation_frame(); }
            });
        }
        if need { area = area.child(self.scroll_thumb(&handle, tall, 2, cx)); }
        if viewport > 16. && width > viewport {
            area = area.pb(px(10.)).child(self.horizontal_bar(Strip::Tree, &handle, viewport, width - viewport, cx));
        }
        block.child(area)
    }

    pub(crate) fn horizontal_strip(&self, strip: Strip, body: Stateful<Div>, cx: &Context<Self>) -> Div {
        let scroll = self.strip_handle(strip);
        let geometry = |s: &ScrollHandle| (s.bounds().size.width, s.max_offset().x, s.offset().x);
        let measured = geometry(&scroll);
        let check = scroll.clone();
        let entity = cx.entity_id();
        let mut region = col().relative().w_full().min_w_0().flex_none()
            .on_children_prepainted(move |_, w, _| {
                if geometry(&check) != measured { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .child(body.overflow_x_scroll().smooth_scroll(&scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify())));
        if measured.0 > px(16.) && measured.1 > px(0.) {
            region = region.pb(px(10.)).child(self.horizontal_bar(strip, &scroll, measured.0.into(), measured.1.into(), cx));
        }
        region
    }

    fn strip_handle(&self, strip: Strip) -> ScrollHandle {
        match strip {
            Strip::Tree => self.tree_scroll.0.borrow().base_handle.clone(),
            Strip::Topics => self.guide_topics(),
            Strip::Support => self.guide_scroll(),
            Strip::Pages => self.preference_scroll(true),
            Strip::Sections => self.preference_sections(),
            Strip::Versions => self.version_scroll(),
            Strip::MetadataTabs | Strip::MetadataActions | Strip::MetadataFooter => self.metadata_strip(strip),
            Strip::ArchiveFiles | Strip::ArchivePages => self.renamer_strip(matches!(strip, Strip::ArchivePages)),
            Strip::EpubAssets => self.tool_scroll(82),
            Strip::EpubComparison => self.tool_scroll(83),
            Strip::CoverFiles => self.tool_scroll(84),
            Strip::RenamePreview => self.files.rename_columns(),
        }
    }

    pub(crate) fn horizontal_bar(&self, strip: Strip, handle: &ScrollHandle, width: f32, extent: f32, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let track = width - 4.;
        let size = if matches!(strip, Strip::Tree) {
            (width * width / (width + extent) - 4.).max(11.)
        } else {
            (track * width / (width + extent)).max(12.)
        };
        let travel = track - size;
        let offset = -f32::from(handle.offset().x);
        let left = 2. + travel * (offset / extent).clamp(0., 1.);
        div().absolute().bottom(px(2.)).left(px(left)).w(px(size)).h(px(6.)).rounded_full()
            .id(("horizontal-scroll", strip as usize)).bg(rgb(c.edge)).hover(move |e| e.bg(rgb(c.muted)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                let ratio = extent / travel.max(1.);
                s.drag = Some(Drag::Horizontal(strip, f32::from(e.position.x) - offset / ratio, ratio));
                cx.stop_propagation();
            }))
    }

    fn tree_text(&self, active: bool) -> Lettering {
        Lettering { size: 12.5 * interface::scale(), weight: if active { interface::list_weight(650.) } else { 510. },
            spacing: -0.02, ink: if active { self.c.accent } else { self.c.ink } }
    }

    fn tree_width(&self, node: sidebar::tree::Branch, w: &Window) -> f32 {
        use sidebar::tree::Kind;
        let content = if node.kind == Kind::Folder {
            let face = self.tree_text(self.browser.route == Route::Folder(node.id));
            let icons = if node.depth == 0 { 47. } else { 39. };
            icons + f32::from(face.shape(&self.lib.folders[node.id].name, w).width)
        } else {
            let face = self.tree_text(false);
            let extra = match node.kind {
                Kind::Loading => 12. + 6.,
                Kind::Failed => 12. + f32::from(face.shape(interface::tr("다시 시도"), w).width),
                _ => 0.,
            };
            18. + f32::from(face.shape(interface::tr(node.status()), w).width) + 6. + extra
        };
        node.indent() + content + 6.
    }

    fn tree_row(&self, node: sidebar::tree::Branch, rows: &[sidebar::tree::Branch], focused: bool, w: &Window, cx: &Context<Self>) -> Div {
        use sidebar::tree::Kind;
        let c = self.c;
        let i = node.id;
        let route = Route::Folder(i);
        let active = self.browser.route == route && node.kind == Kind::Folder;
        let height = tree_row_height();
        let entry = row().h(px(height)).w_full().flex_none();
        let open = self.browser.expanded.contains(&i);
        let toggle = node.kind == Kind::Folder && (open || self.directories.can_expand(&self.lib, i));
        let key = BarButton::Folder(i);
        let hover = if c.dark { c.hover } else { 0xe7eff1 };
        let mut item = row().h_full().relative().flex_1().rounded(c.round(7.))
            .when(focused, |n| n.child(div().absolute().inset(px(1.)).rounded(c.round(7.)).border_1().border_color(rgb(c.accent))))
            .when(active, |n| n.bg(rgb(c.tint)))
            .when(!active && node.kind == Kind::Folder, |n| {
                n.bg(rgba((hover << 8) | (255. * self.bar_hover.amount(key)).round() as u32))
            });
        if node.depth > 0 {
            let indent = node.indent();
            let ink = if active { c.accent } else { c.edge };
            let mut branch = div().relative().w(px(indent)).h_full().flex_none();
            for x in node.guides(rows) {
                branch = branch.child(rule(c.edge, height).absolute().left(px(x)).top_0());
            }
            branch = branch
                .child(rule(ink, if node.last { height * 0.5 + 1. } else { height }).absolute().left(px(indent)).top_0())
                .child(div().absolute().left(px(indent)).top(px(height * 0.5))
                    .w(px(if toggle { 3. } else { 9. })).h(px(1.)).bg(rgb(ink)));
            item = item.child(branch);
        }
        if node.kind != Kind::Folder {
            let mut face = self.tree_text(false);
            face.ink = if node.kind == Kind::Failed { c.gold } else { c.muted };
            let line_height = leading(face.size, 1.2);
            let mut status = row().ml(px(18.)).mr(px(6.)).flex_1();
            if node.kind == Kind::Loading {
                let spinner = icon("SupportSpinner", 12., c.muted);
                status = status.gap(px(6.));
                status = if cx.global::<settings::Motion>().reduced(cx) {
                    status.child(spinner)
                } else {
                    status.child(spinner.with_animation(("folder-pending", i),
                        Animation::new(Duration::from_millis(900)).repeat().with_max_fps(30.),
                        |n,t| n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))))
                };
            }
            status = status.child(shaped_caption(face.shape(interface::tr(node.status()), w), line_height));
            item = item.child(status);
            if node.kind == Kind::Failed {
                face.ink = c.ink;
                let retry = center().px(px(6.)).py(px(2.)).flex_none().bg(rgb(c.soft)).rounded(px(4.))
                    .hover(move |n| n.bg(rgb(c.hover)))
                    .child(shaped_caption(face.shape(interface::tr("다시 시도"), w), line_height));
                item = item.child(click(retry, ("tree-retry", i), cx, move |s, w, cx| {
                    s.tree_cursor = Some(route);
                    s.tree_focus.focus(w, cx);
                    s.expand_directory(i, true, w, cx);
                }));
            }
            return entry.child(item);
        }
        let dir = &self.lib.folders[i];
        let button_width = if node.depth == 0 { 24. } else { 18. };
        if toggle {
            let action = BarButton::SidebarTool("tree-toggle", i);
            let t = self.bar_hover.amount(action);
            let toggle = click(
                center().w(px(button_width)).h(px(24.)).flex_none().rounded(px(3.))
                    .bg(rgba(0xd6e6f000 | (31. * t).round() as u32))
                    .child(icon(if open { "ChevronDown" } else { "ChevronRight" },
                        14., mix(c.muted, c.ink, t))),
                ("tree-toggle", i), cx, move |s, w, cx| {
                    s.tree_cursor = Some(route);
                    s.tree_focus.focus(w, cx);
                    s.expand_directory(i, !open, w, cx);
                },
            );
            item = item.child(self.bar_button(toggle, action, cx));
        } else {
            item = item.child(div().w(px(button_width)).flex_none());
        }
        let name = if dir.transient && node.depth == 0 { "TreeMonitor" }
            else if open { "TreeFolderOpen" } else { "TreeFolder" };
        let path = dir.path.to_string_lossy();
        let hint = if dir.name == path { path.into_owned() } else { format!("{}\n{}", dir.name, path) };
        let face = self.tree_text(active);
        let item = item
            .child(icon(name, if node.depth == 0 { 16. } else { 14. },
                if node.depth == 0 { if c.dark { 0xebbc6e } else { 0xb97a19 } } else if active { c.accent } else { c.muted }))
            .child(shaped_caption(face.shape(&dir.name, w), leading(face.size, 1.2)).ml(px(7.)))
            .id(("tree", i)).cursor_pointer()
            .when(keyboard::pointer_hints_enabled(), |n| n.tooltip(move |_, cx| style::explanation(hint.clone(), c, cx)))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                s.select_tree_folder(i, e.click_count() == 2, w, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                s.popup_origin = e.position;
                if s.lib.roots.contains(&i) {
                    s.root_actions(i, w, cx);
                } else {
                    s.pop(Menu::FolderContext(i, true), w, cx);
                }
                if matches!(s.menu, Menu::Root(_) | Menu::FolderContext(_, true)) {
                    s.keys.pointer_context = true;
                    s.tree_cursor = Some(Route::Folder(i));
                    s.tree_focus.focus(w, cx);
                }
            }));
        entry.child(self.bar_button(item, key, cx))
    }
    pub fn sidebar_view(&mut self, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let [reading, libraries, folders] = self.section_frame(w, cx);
        let sections = col().flex_none().child(self.shortcuts(reading, w, cx)).child(self.libraries(libraries, w, cx));
        let sidebar_scroll = self.sidebar_scroll.clone();
        let previous = sidebar_scroll.max_offset();
        let entity = cx.entity_id();
        let manage_key = BarButton::SidebarTool("manage", 0);
        let manage = row()
            .w_full()
            .py(px(6.))
            .flex_none()
            .border_t_1()
            .border_color(rgb(c.line))
            .gap(px(6.))
            .child(self.bar_button(click(
                row().min_h(px(header_hit())).flex_1().min_w_0().py(px(5.)).px(px(6.)).rounded(px(6.)).gap(px(8.))
                    .bg(self.bar_colors(manage_key, false).1)
                    .child(icon("FolderPlus", 15., c.ink))
                    .child(label("라이브러리 관리", 12., 550., c.ink).min_w_0().flex_1()
                        .whitespace_normal().line_height(px(interface::size(12.) * 1.25))),
                "manage", cx, Self::open_library_settings,
            ), manage_key, cx))
            .child(explain(self.bar_button(click(self.bar_icon("CircleHelp", BarButton::SidebarHelp, false), "help", cx,
                |s, w, cx| s.pop(Menu::About, w, cx)), BarButton::SidebarHelp, cx),
                "도움말·문의", c));
        col()
            .relative()
            .h_full()
            .w(px(sidebar::visible_width(self.sidebar, self.width)))
            .ml(px(self.left() - sidebar::visible_width(self.sidebar, self.width)))
            .flex_none()
            .bg(c.surface(c.panel))
            .pl(px(10.)).pr(px(9.))
            .border_r_1()
            .border_color(rgb(c.line))
            .child(col().relative().w_full().min_h_0().flex_1()
                .child(col().id("sidebar-contents").w_full().min_h_0().flex_1().overflow_y_scroll()
                    .when(previous.y > px(0.), |n| n.pr(px(10.)))
                    .smooth_scroll(&self.sidebar_scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .child(sections)
                    .child(self.tree(folders.0, w, cx).min_h(px(if self.sections[2] { 120. } else { interface::size(28.).max(27.) + 12. }))))
                .child(self.scroll_thumb(&self.sidebar_scroll, f32::from(self.sidebar_scroll.bounds().size.height), 11, cx)
                    .right(px(-10.)))
                .on_children_prepainted(move |_, w, _| {
                    if sidebar_scroll.max_offset() != previous { w.on_next_frame(move |_, cx| cx.notify(entity)); }
                }))
            .child(manage)
            .when(!self.sidebar_open, |n| n.child(div().absolute().inset_0().occlude()))
    }
    pub(crate) fn footer_height(&self) -> f32 {
        let padding = if self.menu == Menu::About { 7. } else { 11. };
        (footer_hit() + padding).max(if self.mini_visible() { 52. } else { 34. })
    }

    pub fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let audio = self.mini_visible();
        let services = self.running_services();
        let hit = footer_hit();
        let standby = 14. * interface::scale();
        let show_support = self.menu != Menu::About;
        let (version, version_width) = self.footer_version(w, cx);
        let available = self.width - 28. - 12. - standby - version_width
            - if audio { if self.width <= 1260. { 332. } else { 352. } } else { 0. };
        let (named, support_named) = support::footer_labels(w, self.width, available, show_support);
        let job = self.job_footer(cx).or_else(|| {
            (self.pending && self.files.path_result.as_ref().is_some_and(|r| r.library_move))
                .then(|| (interface::tr("목록 갱신 중...").to_owned(), 0.94))
        });
        let busy = job.is_some() || self.pending || self.saving_catalog || self.find.index.busy();
        let mut status = row().flex_1().min_w_0().overflow_hidden().gap(px(10.));
        if !services.is_empty() {
            let text = services.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(" · ");
            let tip = services.iter().map(|(name, url)| format!("{name}: {url}")).collect::<Vec<_>>().join("\n");
            let item = row().gap(px(interface::size(11.) * 0.4)).h(px(hit)).rounded(px(6.))
                .child(icon("SupportTowerBroadcast", 14., c.good))
                .when(self.width > 1060., |n| n.child(line(text, 11., 500., c.good)));
            status = status.child(explain(keyboard::focusable(item, "active-servers", cx), tip, c))
                .child(label("·", 11., 500., c.muted));
        }
        let spinner = if busy { icon("SupportSpinner", standby, c.muted) } else { icon("Standby", standby, c.accent) };
        let indicator = center().id("workspace-status").size(px(standby)).flex_none();
        let indicator = if busy && !cx.global::<settings::Motion>().reduced(cx) {
            indicator.child(spinner.with_animation("status-busy",
                Animation::new(std::time::Duration::from_secs(1)).repeat().with_max_fps(30.),
                |n, t| n.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))))
        } else {
            indicator.child(spinner)
        };
        status = status.child(title_hint(indicator, if busy { "작업을 진행 중입니다..." } else { "대기 중..." }, c));
        if let Some((message, progress)) = job {
            status = status.child(line(message, 11., 500., c.muted))
                .child(div().w(px(150.)).min_w_0().h(px(10.)).rounded_full().overflow_hidden().bg(rgb(c.line))
                    .child(div().w(relative(progress)).h_full().rounded_full().bg(rgb(c.accent))));
        } else if !busy && self.work.folder() && self.browser.route == Route::Dashboard {
            status = status.child(line(interface::library_summary(self.lib.registered().len(), self.lib.roots.len()), 11., 500., c.muted));
        } else if !busy && let Some(message) = self.archive_analysis_status() {
            status = status.child(line(message, 11., 500., c.muted));
        } else if !busy && self.work.tab == work::Tab::Metadata && self.task_counts()[2] != 0 {
            status = status.child(line(interface::tr(self.metadata_operation_status()).to_owned(), 11., 500., c.muted).min_w_0());
        }
        let mut support = row().flex_none().gap(px(4.)).child(version);
        for (kind, id, name, title, url) in [
            (BarButton::Support, "status-support", "Discord", "버그 신고 및 건의", "https://discord.gg/DRVUbPewaV"),
            (BarButton::Manual, "status-manual", "BookOpen", "사용방법", "https://github.com/dongkkase/BookManager/wiki"),
        ] {
            let (ink, bg) = self.bar_colors(kind, false);
            let glyph = if kind == BarButton::Support { 15. * interface::scale() } else { 15. };
            let item = row().h(px(hit)).px(px(7.)).gap(px(5.)).rounded(px(6.)).bg(bg)
                .child(icon(name, glyph, ink))
                .when(named, |n| n.child(support::footer_text(title, 500., ink, w)));
            let tip = if kind == BarButton::Support {format!("{} · Discord", interface::tr(title))}
                else {interface::tr(title).to_owned()};
            let node = click(item, id, cx, move |s, _, cx| s.open_help_link(url, cx));
            support = support.child(explain(self.bar_button(node, kind, cx), tip, c));
        }
        if show_support {
            support = support.child(self.support_actions(support_named, support::SupportBar::Footer, w, cx)
                .border_l_1().border_color(rgb(c.line)).pl(px(8.)).ml(px(10.)).mr(px(3.)).mb(px(4.)));
        }
        row().h(px(self.footer_height())).w_full().flex_none()
            .bg(c.surface(c.panel)).border_t_1().border_color(rgb(c.line)).px(px(14.)).gap(px(12.))
            .child(status).child(support).when(audio, |n| n.child(self.audio_bar(w, cx)))
    }
}

pub(crate) fn thumb_metrics(y: Pixels, height: f32, max: f32) -> (f32, f32) {
    let h = ((height - 4.) * height / (height + max).max(1.)).clamp(11., (height - 4.).max(11.));
    let offset = (-f32::from(y) / max.max(1.)).clamp(0., 1.);
    (2. + (height - h - 4.).max(0.) * offset, h)
}

impl Desk {
    pub(crate) fn scroll_region(&self, body:Stateful<Div>, scroll:&ScrollHandle, index:usize, cx:&Context<Self>)->Div {
        let body = body.smooth_scroll(scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        self.scroll_layer(body, scroll, index, cx)
    }

    pub(crate) fn scroll_layer(&self, body: impl IntoElement, scroll: &ScrollHandle, index: usize, cx: &Context<Self>) -> Div {
        let geometry=|s:&ScrollHandle|(s.bounds().size.height,s.max_offset().y,s.offset().y);
        let measured=geometry(scroll);
        let check=scroll.clone();
        let entity=cx.entity_id();
        let owner = cx.entity();
        let handle = scroll.clone();
        // A tab switch can reuse a handle still measured for the previous
        // panel. Build both the thumb and its drag target after the new body.
        let track = canvas(move |bounds, w, cx| {
            // The organizer's sticky header shares the list's scrollbar.
            let height = f32::from(if index == 19 { bounds.size.height } else { handle.bounds().size.height });
            if height <= 12. || handle.max_offset().y <= px(0.) { return None; }
            let mut node = owner.update(cx, |desk, cx| {
                desk.scroll_thumb(&handle, height, index, cx).relative().into_any_element()
            });
            node.layout_as_root(bounds.size.map(gpui::AvailableSpace::Definite), w, cx);
            node.prepaint_at(bounds.origin, w, cx);
            Some(node)
        }, |_, mut track, w, cx| {
            if let Some(node) = track.as_mut() { node.paint(w, cx); }
        });
        div().relative().w_full().flex_1().min_h_0().min_w_0()
            .on_children_prepainted(move|_,w,_|{
                if geometry(&check)!=measured {w.on_next_frame(move|_,cx|cx.notify(entity));}
            })
            .child(body)
            .child(track.absolute().right_0().top_0().h_full().w(px(10.)))
    }

    pub fn scroll_thumb(&self, handle: &ScrollHandle, height: f32, index: usize, cx: &Context<Self>) -> Div {
        // Switching layouts creates a new handle. Show the thumb on the
        // first frame as well, before GPUI has measured that handle.
        let max = if index == 1 && handle.bounds().size.height <= px(0.) {
            (self.shelf_rows().physical_height() as f32 - height).max(0.)
        } else {
            f32::from(handle.max_offset().y).max(0.)
        };
        let (top, h) = thumb_metrics(handle.offset().y, height, max);
        let c = self.c;
        let scroll = handle.clone();
        let visible = max > 0. && height > 12.;
        let mut track = div().absolute().right_0().top_0().h_full().w(px(10.));
        if visible {
            track = track.child(
                div()
                    .absolute()
                    .top(px(top))
                    .right(px(2.))
                    .h(px(h))
                    .w(px(6.))
                    .rounded_full()
                    .bg(rgb(c.edge))
                    .id(("thumb", index))
                    .hover(move |e| e.bg(rgb(c.muted)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            let grab = f32::from(e.position.y - scroll.bounds().origin.y) - top;
                            if index == 87 && s.menu.flyout() {
                                s.restore_control(true, w, cx);
                                cx.notify();
                            }
                            s.drag = Some(match index {
                                0 => Drag::HomeThumb(grab),
                                98 => Drag::DayThumb(grab),
                                99 => Drag::PassageThumb(grab),
                                1 => Drag::GridThumb(grab),
                                3 => {s.interrupt_release_scroll();Drag::ReleaseThumb(grab)}
                                4 => Drag::GuideThumb(grab),
                                5 => Drag::ResultThumb(grab),
                                6 => Drag::AppearanceThumb(grab),
                                7 => Drag::WriterToolbarThumb(grab),
                                8 => Drag::DetailThumb(grab),
                                9 => Drag::LibraryThumb(grab),
                                10 => Drag::CommandThumb(grab),
                                11 => Drag::SidebarThumb(grab),
                                12 => Drag::LayoutThumb(grab),
                                13 => Drag::PreferenceThumb(grab),
                                14 => Drag::PreferencePagesThumb(grab),
                                15 => Drag::VersionThumb(grab),
                                16 | 82 => Drag::MetadataThumb(grab, index == 82),
                                17 | 18 => Drag::SearchResultsThumb(grab, index == 18),
                                19..=21 | 78 | 79 => Drag::ArchiveThumb(grab, index),
                                22 => Drag::CatalogThumb(grab),
                                23 => Drag::WelcomeThumb(grab),
                                24..=29 => Drag::CleanerThumb(grab, index),
                                31..=66 | 80..=81 | 85..=86 | 88 | 91..=93 => Drag::ToolThumb(grab, index),
                                67..=71 => Drag::DailyThumb(grab, index),
                                72 => Drag::NotesThumb(grab),
                                73..=75 => Drag::TagThumb(grab, index - 73),
                                76 => Drag::HistoryThumb(grab),
                                30 | 77 | 87 | 90 | 94..=97 => Drag::DialogThumb(grab, index),
                                89 => Drag::AuthorDirectoryThumb(grab),
                                _ => Drag::TreeThumb(grab),
                            });
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        track
    }
    // An occluding panel owns pointer motion even while the mouse is held.
    // Only forward drags originating in these panels to the window handler.
    pub(crate) fn drag_in_panel(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.drag, Some(Drag::OmittedThumb(..) | Drag::Shortcut { .. } | Drag::LayoutColumn { .. } | Drag::LayoutThumb(_) | Drag::EpubQuality(..) | Drag::WriterStyle(..) | Drag::WriterNote(..) | Drag::WriterVoice(..) | Drag::HistoryThumb(_) | Drag::DialogThumb(..) | Drag::TagThumb(..) | Drag::NotesThumb(_) | Drag::DailyThumb(..) | Drag::ToolThumb(..) | Drag::CleanerThumb(..) | Drag::SearchResultsThumb(..) | Drag::SearchResultsSize(..) |
            Drag::PreferenceSlider(_) | Drag::PreferenceRules(..) | Drag::AuthorBiography(..) | Drag::MetadataField(..) | Drag::AppearanceSlider(..) | Drag::AppearanceThumb(_) |
            Drag::Horizontal(Strip::Pages | Strip::Sections | Strip::Topics | Strip::Support, ..) | Drag::GuideThumb(_) | Drag::PreferenceThumb(_) | Drag::PreferencePagesThumb(_))) {
            self.dragging(e, w, cx);
        }
    }

    pub fn dragging(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.organizer_motion(e,cx) || self.pointer_motion(e,w,cx) {return;}
        if self.work.tab == work::Tab::Organizer && e.pressed_button.is_none() { self.organizer_pointer(e.position,w,cx); }
        let Some(drag) = self.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            if self.cancel_table_drag() { cx.notify(); }
            self.drag = None;
            return;
        }
        let x = f32::from(e.position.x);
        let y = f32::from(e.position.y);
        match drag {
            Drag::OmittedThumb(grab, slot) => self.drag_omitted(slot, y, grab),
            Drag::ServiceLogThumb(grab) => self.drag_service_log(y, grab),
            Drag::Mini(id,bounds,_)=>self.preview_mini(id,bounds,e.position.x),
            Drag::ToolHeight(start,height)=>self.resize_tool_height(height+y-start),
            Drag::RenameWidth(slot,start,width)=>self.files.resize(slot,width+x-start),
            Drag::ColumnWidth(slot, start, width) => self.resize_column(slot, width + x - start),
            Drag::LayoutColumn { .. } => self.drag_layout_column(e.position, w, cx),
            Drag::ColumnOrder { slot, start, target, .. } => {
                if (e.position.x - start.x).abs() > px(4.) || (e.position.y - start.y).abs() > px(4.) {
                    let target = self.table.column_at(e.position).or(target);
                    self.drag = Some(Drag::ColumnOrder { slot, start, target, position: e.position });
                }
            }
            Drag::Horizontal(strip, start, ratio) => {
                let scroll = self.strip_handle(strip);
                let offset = ((x - start) * ratio).clamp(0., f32::from(scroll.max_offset().x).max(0.));
                scroll.set_offset(point(px(-offset), scroll.offset().y));
            }
            Drag::TableScroll(start, base) => {
                let width = self.table.track_width(self.grid.width);
                let thumb = self.table.thumb(width);
                self.table.offset = base + (x - start) * self.table.max(self.grid.width) / (width - thumb).max(1.);
                self.table.clamp(self.grid.width);
            }
            Drag::SearchResultsSize(x0, y0, width, height) => {
                self.resize_metadata_results(width + x - x0, height + y - y0);
            }
            Drag::Shortcut { from, start, .. } => self.drag_link(from, start, e.position),
            Drag::Chapter { .. } => self.drag_chapter(e.position, w, cx),
            Drag::Letters => self.letter_pointer(y, w, cx),
            Drag::Sidebar(offset, _) => self.drag = Some(Drag::Sidebar(offset, sidebar::width(x + offset, self.width))),
            Drag::Detail { side, anchor, .. } => {
                let pending = self.detail_resize(side, anchor, e.position);
                self.drag = Some(Drag::Detail { side, anchor, pending });
            }
            Drag::Zoom(start, span) => self.scale_from_pointer(x, start, span, cx),
            Drag::WriterStyle(field, left, width) => self.slide_writer_style(field, (x - left) / width, w, cx),
            Drag::EpubQuality(left, width) => self.epub_quality_slide(x, left, width, cx),
            Drag::PreferenceSlider(slider) => self.slide_preference(slider, x, w, cx),
            Drag::WriterNote(start, height) => self.resize_writer_note(height + y - start, cx),
            Drag::WriterVoice(index, start, height) => self.resize_writer_voice(index, height + y - start, cx),
            Drag::PreferenceRules(start, height) => self.resize_preference_rules(height + y - start, cx),
            Drag::AuthorBiography(start, height) => self.resize_biography(height + y - start, cx),
            Drag::MetadataField(key, bulk, start, height) => self.resize_metadata_field(key, bulk, height + y - start, cx),
            Drag::AppearanceSlider(control, left, width) => self.appearance_slide(control, x, left, width, w, cx),
            Drag::AuthorDirectoryThumb(grab) | Drag::HistoryThumb(grab) | Drag::DialogThumb(grab, _) | Drag::TagThumb(grab, _) | Drag::NotesThumb(grab) | Drag::DailyThumb(grab, _) | Drag::ToolThumb(grab, _) | Drag::CleanerThumb(grab, _) | Drag::WelcomeThumb(grab) | Drag::CatalogThumb(grab) | Drag::ArchiveThumb(grab, _) | Drag::SearchResultsThumb(grab, _) | Drag::LayoutThumb(grab) | Drag::SidebarThumb(grab) | Drag::CommandThumb(grab) | Drag::LibraryThumb(grab) | Drag::WriterToolbarThumb(grab) | Drag::AppearanceThumb(grab) | Drag::HomeThumb(grab) | Drag::DayThumb(grab) | Drag::PassageThumb(grab) | Drag::GridThumb(grab) | Drag::DetailThumb(grab) | Drag::TreeThumb(grab) | Drag::ReleaseThumb(grab) | Drag::VersionThumb(grab) | Drag::MetadataThumb(grab, _) | Drag::GuideThumb(grab) | Drag::PreferenceThumb(grab) | Drag::PreferencePagesThumb(grab) | Drag::ResultThumb(grab) => {
                let scroll = match drag {
                    Drag::DialogThumb(_, index @ 94..=96) if self.menu == Menu::MetaFilters =>
                        self.metadata_term_scroll(index - 94),
                    Drag::DialogThumb(_, 30) => self.keys.select_scroll.clone(),
                    Drag::DialogThumb(_, 97) => self.preference_choice_scroll(),
                    Drag::DialogThumb(_, index @ 94..=96) => self.preference_term_scroll(index - 94),
                    Drag::DialogThumb(_, 90) => self.keys.inner.clone(),
                    Drag::DialogThumb(_, 77) if self.menu == Menu::Rename => self.files.rename_scroll(),
                    Drag::DialogThumb(_, 77) if self.menu == Menu::Address => self.navigation.address.scroll.clone(),
                    Drag::DialogThumb(..) if self.menu == Menu::MoveFiles =>
                        self.move_preview_scroll().unwrap_or_else(|| self.keys.scroll.clone()),
                    Drag::DialogThumb(..) => self.keys.scroll.clone(),
                    Drag::HomeThumb(_) => self.home_scroll.clone(),
                    Drag::DayThumb(_) => self.day_scroll.clone(),
                    Drag::PassageThumb(_) => self.notebook.quote_scroll.clone(),
                    Drag::LibraryThumb(_) => self.libs_scroll.clone(),
                    Drag::CommandThumb(_) => self.command_scroll(),
                    Drag::LayoutThumb(_) => self.keys.inner.clone(),
                    Drag::SidebarThumb(_) => self.sidebar_scroll.clone(),
                    Drag::GridThumb(_) => self.grid_scroll.0.borrow().base_handle.clone(),
                    Drag::DetailThumb(_) => self.detail_scroll.clone(),
                    Drag::ReleaseThumb(_) => self.release_scroll(),
                    Drag::VersionThumb(_) => self.version_scroll(),
                    Drag::MetadataThumb(_, false) => self.metadata_scroll(),
                    Drag::MetadataThumb(_, true) => self.metadata_tree_scroll(),
                    Drag::ArchiveThumb(_, index) => self.archive_scroll(index),
                    Drag::CatalogThumb(_) => self.keys.catalog_scroll.clone(),
                    Drag::WelcomeThumb(_) => self.welcome_scroll().clone(),
                    Drag::CleanerThumb(_, index) => self.cleaner_scroll(index).clone(),
                    Drag::ToolThumb(_, index) => self.tool_scroll(index),
                    Drag::DailyThumb(_, index) => self.recommendation_scroll(index),
                    Drag::TagThumb(_, index) => self.find.tags.scroll[index].clone(),
                    Drag::HistoryThumb(_) => self.keys.scroll.clone(),
                    Drag::NotesThumb(_) => self.notebook.scroll.clone(),
                    Drag::AuthorDirectoryThumb(_) => self.author_directory_scroll(),
                    Drag::SearchResultsThumb(_, preview) => self.metadata_results_scroll(preview),
                    Drag::GuideThumb(_)=>self.guide_scroll(),
                    Drag::PreferenceThumb(_)=>self.preference_scroll(false),
                    Drag::PreferencePagesThumb(_)=>self.preference_scroll(true),
                    Drag::ResultThumb(_)=>self.result_scroll(),
                    Drag::AppearanceThumb(_) => self.appearance.scroll.clone(),
                    Drag::WriterToolbarThumb(_) => self.writer_toolbar_scroll(),
                    _ => self.tree_scroll.0.borrow().base_handle.clone(),
                };
                let mut height = f32::from(scroll.bounds().size.height);
                if matches!(drag, Drag::GridThumb(_)) && self.browser.shelf_view() == View::Table {
                    height += columns::table::header_height() - 1.;
                } else if matches!(drag, Drag::DialogThumb(_, 77)) && self.menu == Menu::MoveFiles {
                    height += self.move_preview_header();
                } else if matches!(drag, Drag::DialogThumb(_, 77)) && self.menu == Menu::Rename {
                    height += self.rename_preview_header();
                } else if matches!(drag, Drag::ArchiveThumb(_, 19)) {
                    height += self.organizer_header_height();
                } else if let Drag::ArchiveThumb(_, index @ 20..=21) = drag {
                    height = height.max(f32::from(self.renamer_strip(index == 21).bounds().size.height));
                }
                let (_, h) = thumb_metrics(scroll.offset().y, height, f32::from(scroll.max_offset().y).max(0.));
                let pct =
                    ((y - grab - 2. - f32::from(scroll.bounds().origin.y)) / (height - h - 4.).max(1.)).clamp(0., 1.);
                let max = scroll.max_offset().y;
                scroll.set_offset(point(scroll.offset().x, -max * pct));
            }
        }
        cx.notify();
    }
}

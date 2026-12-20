use super::*;

impl Desk {
    pub fn header(&self, w:&Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (tabs,brand_width,show_menu_title)=self.work_tabs(w,cx);
        let brand = row()
            .pl(px(18.))
            .pr(px(10.))
            .gap(px(7.))
            .w(px(brand_width))
            .flex_none()
            .child(self.brand_button(self.footer_space(self.running_services().len()).0<580.,cx))
            .child(grow())
            .child(explain(button(
                square(if self.sidebar_open { "PanelLeftClose" } else { "PanelLeftOpen" }, c).bg(rgb(c.tint)),
                "panel",
                c,
                cx,
                |s, _, _| s.sidebar_open = !s.sidebar_open,
            ),if self.sidebar_open {"사이드바 숨기기"}else{"사이드바 표시"},c));
        let command=if show_menu_title {chip("Grid2X2","전체 메뉴",c).mr(px(5.)).px(px(12.))}
            else{square("Grid2X2",c).bg(rgb(c.tint))};
        let mut controls = row().flex_none().gap(px(3.)).pr(px(18.)).child(explain(button(
            command,
            "menu",
            c,
            cx,
            |s, w, cx| s.pop(Menu::Commands, w, cx),
        ),"전체 메뉴",c));
        for (i, (name,description)) in
            [("RefreshCw","새로고침"),("Palette","화면 꾸미기"),if c.dark {("Sun","라이트 모드")}else{("Moon","다크 모드")},
                ("Keyboard","단축키"),("Info","BookManager 정보"),("Languages","언어"),("Settings","설정")]
                .into_iter()
                .enumerate()
        {
            controls = controls.child(explain(button(square(name, c), ("toolbar", i), c, cx, move |s, w, cx| match i {
                0 if s.work.tab==work::Tab::Releases => s.refresh_releases(cx),
                0 => s.refresh_listing(w,cx),
                1 => s.pop(Menu::Palette, w, cx),
                2 => s.toggle_appearance(w, cx),
                3 => s.pop(Menu::Help, w, cx),
                4 => s.pop(Menu::About, w, cx),
                5 => s.open_language(w,cx),
                _ => s.pop(Menu::Preferences, w, cx),
            }),description,c));
        }
        row()
            .w_full()
            .flex_none()
            .h(px(56.))
            .bg(c.surface(c.panel))
            .border_b_1()
            .border_color(rgb(c.line))
            .child(brand)
            .child(tabs)
            .child(controls)
    }

    fn section_title(&self, i: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut bar = row().w_full().h(px(36.)).flex_none().child(button(
            row()
                .flex_1()
                .h(px(28.))
                .px(px(if i == 2 { 5. } else { 9. }))
                .gap(px(9.))
                .rounded(c.round(6.))
                .child(icon(if self.sections[i] { "ChevronDown" } else { "ChevronRight" }, 13., c.muted))
                .child(line(["모아보기", "라이브러리", "폴더"][i], 11., 690., c.muted)),
            ("section", i),
            c,
            cx,
            move |s, _, _| s.sections[i] = !s.sections[i],
        ));
        if i == 2 {
            for (j, name) in ["Monitor", "FileText", "ArrowDownToLine", "House", "RefreshCw"].into_iter().enumerate()
            {
                bar = bar.child(button(
                    center().w(px(22.)).h(px(26.)).rounded(c.round(6.)).child(icon(name, 14., c.muted)),
                    ("folders-tools", j),
                    c,
                    cx,
                    move |s, w, cx| match j {
                        0 => s.quick_path("Desktop", w, cx),
                        1 => s.quick_path("Documents", w, cx),
                        2 => s.quick_path("Downloads", w, cx),
                        3 => s.quick_path("", w, cx),
                        _ => s.refresh_listing(w,cx),
                    },
                ));
            }
        } else {
            if i == 1 {
                bar = bar.child(button(square("Plus", c).w(px(26.)), "library-add", c, cx, Desk::library_setup));
            }
            bar = bar.child(button(
                square("EllipsisVertical", c).w(px(26.)),
                ("section-more", i),
                c,
                cx,
                move |s, w, cx| {
                    s.pop(if i == 0 { Menu::Section } else { Menu::LibraryDisplay }, w, cx);
                },
            ));
        }
        bar
    }

    fn shortcuts(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let lib = &self.lib;
        let block = col()
            .w_full()
            .flex_none()
            .pb(px(6.))
            .border_b_1()
            .border_color(rgb(c.line))
            .child(self.section_title(0, cx));
        let route = Route::Dashboard;
        let selected = self.browser.route == route;
        let link_height=interface::row_height(28.);
        let link = row().w_full().h(px(link_height)).flex_none().pl(px(10.)).gap(px(9.)).rounded(c.round(6.))
            .when(selected,|n|n.bg(rgb(c.tint)))
            .child(icon("LayoutDashboard",14.,if selected {c.accent} else {c.muted}))
            .child(label("대시보드",12.,if selected {680.} else {550.},c.ink));
        let block = block.child(button(link,("shortcut",0usize),c,cx,move |s,w,cx|s.go(route,w,cx)));
        if !self.sections[0] {
            return block;
        }
        let mut links = col().flex_none();
        for (i,route,name) in self.links().visible() {
            let count = match route {
                Route::Favorites => lib.favorites.len(),
                Route::Collections => lib.collections.len(),
                Route::Recent => lib.recent.len().min(50),
                Route::Added => lib.added.len(),
                Route::Updated => lib.updated.len(),
                Route::Want => lib.wishes(),
                Route::Authors => lib.authors.len(),
                Route::Notes => lib.notes.len(),
                Route::Missing if lib.local => lib.gaps.as_ref().map_or(0, |g| g.len()),
                Route::Missing if self.browser.route != Route::Dashboard => 3,
                _ => 0,
            };
            let active = self.browser.route == route;
            let mut node = row()
                .h(px(link_height))
                .w_full()
                .rounded(c.round(6.))
                .gap(px(9.))
                .pl(px(10.))
                .pr(px(9.))
                .when(active, |n| n.bg(rgb(c.tint)))
                .child(icon(name, 14., if active { c.accent } else { c.muted }))
                .child(line(route.title(lib).to_owned(), 12., if active { 680. } else { 550. }, c.ink))
                .child(grow());
            if count > 0 {
                node = node.child(label(count.to_string(), 11., 530., c.muted));
            }
            links = links.child(button(node, ("shortcut", i), c, cx, move |s, w, cx| s.go(route, w, cx)));
        }
        let rows = (((self.height - 440.) * 0.61 / link_height).floor()).clamp(3., 10.);
        block.child(
            col()
                .id("short-links")
                .mt(px(2.)).max_h(px((rows - 1.) * link_height))
                .overflow_y_scroll()
                .track_scroll(&self.sidebar_scroll)
                .child(links),
        )
    }

    fn libraries(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let block = col()
            .w_full()
            .flex_none()
            .pb(px(6.))
            .border_b_1()
            .border_color(rgb(c.line))
            .child(self.section_title(1, cx));
        if !self.sections[1] {
            return block;
        }
        let settings=self.library_display();
        let max_h=settings.max_height(&self.lib);
        let mut list = col().id("libraries").max_h(px(max_h)).overflow_y_scroll().track_scroll(&self.libs_scroll);
        let mut prev = "";
        for (idx, &id) in self.lib.roots.iter().enumerate() {
            let dir = &self.lib.folders[id];
            let active = self.browser.route == Route::Folder(id);
            if prev != dir.group {
                prev = &dir.group;
                list = list.child(row().flex_none().pl(px(14.)).h(px(22.)).child(line(
                    if self.lib.snapshot.is_none() && dir.group == "로컬 폴더" { interface::tr("로컬 폴더").to_owned() } else { dir.group.clone() },
                    11.,
                    700.,
                    c.muted,
                )));
            }
            let [folders,files,updated]=settings.info;
            let state=self.lib.scan_states.get(idx);
            let mut desc = row().gap(px(2.)).h(px(interface::row_height(16.)));
            if folders {
                desc=desc.child(icon("Folder",10.,c.muted))
                    .child(label(number(dir.children.len()),10.,540.,c.muted));
            }
            if files {
                let count=state.map_or(dir.count,|s|s.indexed);
                desc=desc.child(icon("File",10.,c.muted).when(folders,|n|n.ml(px(5.))))
                    .child(label(number(count),10.,540.,c.muted));
            }
            if updated && !self.lib.local {
                if let Some(text)=["2시간 전","12.16","12.15","12.14"].get(idx) {
                    desc=desc.child(label(*text,10.,530.,c.muted).ml(px(6.)));
                }
            } else if updated && let Some(st)=state {
                desc=desc.child(line(st.text(),10.,530.,if st.retry {c.accent} else {c.muted}).ml(px(5.)));
            }
            let show=folders || files || updated;
            let node = row()
                .on_mouse_down(MouseButton::Right,cx.listener(move|s,_,w,cx|{
                    s.root_actions(id,w,cx);
                    cx.stop_propagation();
                }))
                .h(px(settings.height()))
                .flex_none()
                .rounded(c.round(6.))
                .w_full()
                .child(button(
                    row()
                        .flex_1()
                        .h_full()
                        .rounded(c.round(6.))
                        .pl(px(14.))
                        .gap(px(6.))
                        .child(dot(5., if active { c.accent } else { mix(c.panel, c.accent, 0.44) }).when(show,|n|n.mb(px(15.))))
                        .child(
                            col()
                                .flex_1()
                                .child(line(dir.name.clone(), 11.5, 630., if active { c.accent } else { c.ink }))
                                .when(show,|n|n.child(desc)),
                        ),
                    ("root", id),
                    c,
                    cx,
                    move |s, w, cx| s.go(Route::Folder(id), w, cx),
                ))
                .when(state.is_some_and(|v|v.retry),|n|n.child(button(square("RefreshCw",c).w(px(21.)),("scan-root",id),c,cx,
                    move|s,w,cx|s.select_scan(id,false,w,cx))))
                .child(button(
                    square("EllipsisVertical", c).w(px(25.)),
                    ("root-menu", id),
                    c,
                    cx,
                    move |s, w, cx|s.root_actions(id,w,cx),
                ));
            list = list.child(node);
        }
        block.child(list)
    }

    fn tree_nodes(&self) -> Vec<(Route, usize)> {
        fn collect(s: &Desk, nodes: &mut Vec<(Route, usize)>, i: usize, depth: usize) {
            nodes.push((Route::Folder(i), depth));
            if s.browser.expanded.contains(&i) {
                for &child in &s.lib.folders[i].children {
                    if s.lib.folders[i].transient && !s.lib.folders[child].transient {continue;}
                    collect(s, nodes, child, depth + 1);
                }
            }
        }
        let mut nodes = Vec::new();
        for &i in self.lib.roots.iter().chain(&self.directories.roots) {
            collect(self, &mut nodes, i, 0);
        }
        nodes.push((Route::Libraries, 0));
        nodes.push((Route::All, 0));
        nodes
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
    pub fn tree_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.sidebar_open || !self.sections[2] { return false; }
        let nodes = self.tree_nodes();
        let current = self.tree_cursor.unwrap_or(self.browser.route);
        let ix = nodes.iter().position(|(route,_)| *route == current).unwrap_or(0);
        let current = nodes[ix].0;
        let target = match key {
            "home" => nodes.first().map(|n| n.0),
            "end" => nodes.last().map(|n| n.0),
            "up" => Some(nodes[ix.saturating_sub(1)].0),
            "down" => nodes.get(ix + 1).map(|n| n.0),
            "left" | "right" => {
                let Route::Folder(id) = current else { return true };
                let dir = &self.lib.folders[id];
                if key == "left" {
                    if self.browser.expanded.contains(&id) && (!dir.children.is_empty() || self.directories.busy(id)) {
                        self.expand_directory(id,false,w,cx);
                        None
                    } else {dir.parent.map(Route::Folder)}
                } else if !self.browser.expanded.contains(&id) || self.directories.failed(id) {
                    self.expand_directory(id,true,w,cx);
                    None
                } else {dir.children.first().copied().map(Route::Folder)}
            }
            "enter" | "space" => {
                self.go(current,w,cx);
                self.tree_cursor = Some(current);
                self.tree_focus.focus(w,cx);
                return true;
            }
            _ => return false,
        };
        self.tree_cursor = Some(target.unwrap_or(current));
        if let Some(route) = target && let Some(row) = nodes.iter().position(|(r,_)| *r == route) {
            self.tree_scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        cx.notify();
        true
    }
    pub fn reveal_folder(&mut self, id: usize) {
        if let Some(ix) = self.tree_nodes().iter().position(|(r, _)| *r == Route::Folder(id)) {
            self.tree_scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }
    fn tree(&self, cx: &Context<Self>) -> Div {
        let block = col().w_full().flex_1().overflow_hidden().child(self.section_title(2, cx));
        if !self.sections[2] {
            return block;
        }
        let nodes = self.tree_nodes();
        let handle = self.tree_scroll.0.borrow().base_handle.clone();
        let tall = f32::from(handle.bounds().size.height);
        let need = nodes.len() as f32 * interface::row_height(29.) > tall && tall > 0.;
        let items = uniform_list("tree-nodes", nodes.len(), cx.processor(move |s,range: std::ops::Range<usize>,w,cx| {
            let focus = s.tree_focus.is_focused(w).then_some(s.tree_cursor.unwrap_or(s.browser.route));
            range.map(|idx| {
                let (route,depth) = nodes[idx];
                s.tree_row(idx,route,depth,need,focus == Some(route),cx)
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&self.tree_scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        let tree = col().size_full().id("folder-tree").track_focus(&self.tree_focus).child(items);
        let mut area = col().relative().flex_1().overflow_hidden().child(tree);
        if need { area = area.child(self.scroll_thumb(&handle, tall, 2, cx)); }
        block.child(area)
    }

    fn tree_row(&self, idx: usize, route: Route, depth: usize, need: bool, focused: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let active = self.browser.route == route;
        let mut entry = row().h(px(interface::row_height(29.))).w_full().flex_none().pr(px(if need { 10. } else { 0. }));
        let mut item = row()
            .h_full()
            .flex_1()
            .rounded(c.round(6.))
            .pl(px(3. + (depth.min(5) as f32) * 25.))
            .when(focused, |n| n.border_1().border_color(rgb(c.accent)))
            .when(active, |n| n.bg(rgb(c.tint)));
        let (name, title) = match route {
            Route::Folder(i) => {
                let dir = &self.lib.folders[i];
                let open = self.browser.expanded.contains(&i);
                let busy=self.directories.busy(i);
                let failed=self.directories.failed(i);
                if dir.children.is_empty() && !(dir.transient && (self.directories.unknown(i) || busy || failed)) {
                    item = item.child(row().w(px(21.)).flex_none().justify_end().when(depth > 0, |n| {
                        n.child(rule(c.edge, interface::row_height(29.))).child(div().w(px(11.)).h(px(1.)).bg(rgb(c.edge)))
                    }));
                } else {
                    item = item.child(button(
                        center().w(px(21.)).h(px(26.)).rounded(px(5.)).child(icon(
                            if busy || failed {"RefreshCw"} else if open {"ChevronDown"} else {"ChevronRight"},
                            12.,
                            c.muted,
                        )),
                        ("tree-toggle", i),
                        c,
                        cx,
                        move |s, w, cx| {
                            s.tree_cursor = Some(route);
                            s.tree_focus.focus(w,cx);
                            s.expand_directory(i,failed || !open,w,cx);
                        },
                    ));
                }
                (if failed {"AlertCircle"} else if dir.transient && depth==0 {"Monitor"}
                    else if open {"FolderOpen"} else {"Folder"},dir.name.clone())
            }
            _ => {
                item = item.child(div().w(px(21.)).flex_none());
                ("Monitor", format!("/{}", route.title(&self.lib)))
            }
        };
        item = item.child(icon(name, 15., if depth > 0 { c.muted } else { 0xd08711 })).child(
            line(title, 12., if active { 680. } else { 550. }, if active { c.accent } else { c.ink }).ml(px(7.)),
        );
        entry = entry.child(button(item, ("tree", idx), c, cx, move |s, w, cx| {
            s.go(route, w, cx);
            s.tree_cursor = Some(route);
            s.tree_focus.focus(w, cx);
        }).on_mouse_down(MouseButton::Right,cx.listener(move|s,e:&MouseDownEvent,w,cx|{
            if matches!(route,Route::Folder(_)) {
                cx.stop_propagation();
                s.go(route,w,cx);
                s.browser.selection=Selection::default();
                s.popup_origin=e.position;
                s.pop(Menu::Folders,w,cx);
            }
        })));
        entry
    }
    pub fn sidebar_view(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let sections = col().flex_none().child(self.shortcuts(cx)).child(self.libraries(cx));
        let manage = row()
            .w_full()
            .h(px(43.))
            .flex_none()
            .border_t_1()
            .border_color(rgb(c.line))
            .child(button(
                row()
                    .h(px(30.))
                    .flex_1()
                    .pl(px(6.))
                    .rounded(px(7.))
                    .gap(px(8.))
                    .child(icon("FolderPlus", 14., c.ink))
                    .child(line("라이브러리 관리", 12., 580., c.ink)),
                "manage",
                c,
                cx,
                |s, w, cx| s.pop(Menu::Libraries, w, cx),
            ))
            .child(button(square("CircleHelp", c), "help", c, cx, |s, w, cx| s.pop(Menu::Help, w, cx)));
        col()
            .relative()
            .h_full()
            .w(px(self.left()))
            .flex_none()
            .bg(c.surface(c.panel))
            .px(px(10.))
            .border_r_1()
            .border_color(rgb(c.line))
            .child(col().id("sidebar-contents").w_full().min_h_0().flex_1().overflow_y_scroll()
                .child(sections)
                .child(self.tree(cx).min_h(px(if self.sections[2] {120.} else {36.}))))
            .child(manage)
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(px(4.))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            cx.stop_propagation();
                            s.drag = Some(Drag::Sidebar);
                        }),
                    ),
            )
    }
    fn footer_space(&self,servers:usize)->(f32,bool,bool) {
        let scale=interface::scale().max(1.);
        let room=(self.width-if self.audio.is_some() {360.}else{0.})/scale;
        let compact=room<420.;
        let named=room>=420.+56.*servers as f32;
        let space=room-if servers==0 {0.}else if named {38.+56.*servers as f32}else{143.};
        (space,compact,named)
    }

    pub fn footer(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let audio=self.audio.is_some();
        let services=self.running_services();
        let servers=services.len();
        let (space,compact,named)=self.footer_space(servers);
        let mut bottom = row()
            .h(px(if audio {53.}else{35.}))
            .w_full()
            .flex_none()
            .bg(c.surface(c.panel))
            .border_t_1()
            .border_color(rgb(c.line))
            .px(px(14.))
            .gap(px(10.))
            .child(button(
                row()
                    .gap(px(5.))
                    .child(icon(if self.lib.local { "ShieldCheck" } else { "Monitor" }, 13., c.good))
                    .child(label(if self.lib.shared.is_some() { "기존 DB 공유 중" } else if self.lib.snapshot.is_some() { "서재 사본" } else if self.lib.local { "로컬 서재" } else { "가상 서재" }, 11., 530., c.good)),
                "source",
                c,
                cx,
                |s, w, cx| s.pop(Menu::Libraries, w, cx),
            ))
            .when(!compact,|bar|bar.child(dot(2., c.ink))
            .child(icon("CircleCheck", 15., c.accent))
            .child(line(
                interface::library_summary(self.lib.registered().len(),self.lib.roots.len()),
                11.,
                630.,
                c.muted,
            )))
            .child(grow())
            .when(servers>0,|n|{
                let text=if named {services.iter().map(|(name,_)|*name).collect::<Vec<_>>().join(" · ")}
                    else if compact {servers.to_string()}
                    else {interface::format("서버 {}개 실행 중",&[&servers.to_string()])};
                let tip=services.iter().map(|(name,url)|format!("{name}   {url}")).collect::<Vec<_>>().join("\n");
                let item=row().gap(px(6.)).px(px(5.)).h(px(25.)).rounded(px(5.))
                    .child(icon("Server",14.,c.good)).child(label(text,11.,620.,c.good));
                n.child(explain(button(item,"active-servers",c,cx,Self::open_services),tip,c))
            })
            .when(space>=580.,|n|n.child(self.version_button(true,cx)))
            .when(space>=700.,|n|n.child(explain(button(row().h(px(25.)).px(px(6.)).gap(px(6.)).rounded(px(5.))
                .child(icon("MessageCircle",14.,c.muted)).child(label("버그 신고 및 건의",11.,600.,c.muted)),
                "status-support",c,cx,|s,_,cx|s.open_help_link("https://discord.gg/DRVUbPewaV",cx)),"Discord",c)));
        for (i, (name, title, menu, min)) in [
            ("Keyboard", "단축키", Menu::Help, 940.),
            ("BookOpen", "사용방법", Menu::Help, 770.),
            ("Palette", "화면 설정", Menu::Settings, 1050.),
            ("FolderOpen", "폴더 열기", Menu::Libraries, 980.),
        ]
        .into_iter()
        .enumerate()
        {
            if space < min {
                continue;
            }
            bottom = bottom.child(button(
                row()
                    .px(px(7.))
                    .gap(px(7.))
                    .h(px(25.))
                    .rounded(px(5.))
                    .child(icon(name, 14., c.muted))
                    .child(label(title, 11., 600., c.muted)),
                ("footer", i),
                c,
                cx,
                move |s, w, cx|if i==1{s.open_help_link("https://github.com/dongkkase/BookManager/wiki",cx);}else{s.pop(menu,w,cx);},
            ));
        }
        if audio {bottom.child(self.audio_bar(cx))}
        else {bottom.child(rule(c.line, 14.)).child(icon("Monitor", 15., c.muted))}
    }
}

fn thumb_metrics(handle: &ScrollHandle, height: f32) -> (f32, f32) {
    let max = f32::from(handle.max_offset().y).max(0.);
    let h = ((height - 4.) * height / (height + max).max(1.)).clamp(11., (height - 4.).max(11.));
    let offset = (-f32::from(handle.offset().y) / max.max(1.)).clamp(0., 1.);
    (2. + (height - h - 4.).max(0.) * offset, h)
}

impl Desk {
    pub fn scroll_thumb(&self, handle: &ScrollHandle, height: f32, index: usize, cx: &Context<Self>) -> Div {
        let (top, h) = thumb_metrics(handle, height);
        let c = self.c;
        let scroll = handle.clone();
        let visible = f32::from(handle.max_offset().y) > 0. && height > 12.;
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
                        cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                            let grab = f32::from(e.position.y - scroll.bounds().origin.y) - top;
                            s.drag = Some(match index {
                                0 => Drag::HomeThumb(grab),
                                1 => Drag::GridThumb(grab),
                                3 => {s.interrupt_release_scroll();Drag::ReleaseThumb(grab)}
                                4 => Drag::GuideThumb(grab),
                                5 => Drag::ResultThumb(grab),
                                6 => Drag::AppearanceThumb(grab),
                                7 => Drag::WriterToolbarThumb(grab),
                                _ => Drag::TreeThumb(grab),
                            });
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        track
    }
    pub fn dragging(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.organizer_motion(e,cx) || self.pointer_motion(e,w,cx) {return;}
        let Some(drag) = self.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let x = f32::from(e.position.x);
        let y = f32::from(e.position.y);
        match drag {
            Drag::ToolHeight(start,height)=>self.resize_tool_height(height+y-start),
            Drag::ToolWidth(start,width)=>self.resize_tool(width+x-start),
            Drag::RenameWidth(slot,start,width)=>self.files.resize(slot,width+x-start),
            Drag::ColumnWidth(slot, start, width) => {
                if let Some(column) = self.table.saved.columns.get_mut(slot) {
                    column.width = (width + x - start).round().clamp(40., 600.) as u16;
                }
                self.table.clamp(self.grid.width);
            }
            Drag::ColumnOrder(slot, start, _) => {
                if (x-start).abs() > 4. {
                    let target = self.table.hit(x - self.left());
                    self.drag = Some(Drag::ColumnOrder(slot, start, Some(target)));
                }
            }
            Drag::TableScroll(start, base) => {
                let width = (self.grid.width - 16.).max(1.);
                let thumb = self.table.thumb(width);
                self.table.offset = base + (x - start) * self.table.max(self.grid.width) / (width - thumb).max(1.);
                self.table.clamp(self.grid.width);
            }
            Drag::Shortcut(slot, start, _) => self.drag_link(slot,start,y),
            Drag::Chapter(slot,start,_)=>self.drag_chapter(slot,start,y),
            Drag::Registration(slot,start,_,group)=>self.drag_registration(slot,start,y,group),
            Drag::Letters => self.letter_pointer(y, w, cx),
            Drag::Sidebar => self.sidebar = x.clamp(195., (self.width * 0.4).clamp(195., 520.)),
            Drag::Detail => {
                self.detail_size = if self.right_detail {
                    (self.width - x).clamp(230., ((self.width - self.left()) * 0.5).clamp(230., 640.))
                } else {
                    (self.height - 35. - y).clamp(112., (self.height - 300.).clamp(120., 420.))
                };
                self.detail_sizes[usize::from(self.right_detail)] = self.detail_size;
            }
            Drag::Zoom(start) => self.scale_to(x - start, w, cx),
            Drag::AppearanceSlider(control, left, width) => self.appearance_slide(control, x, left, width, w, cx),
            Drag::WriterToolbarThumb(grab) | Drag::AppearanceThumb(grab) | Drag::HomeThumb(grab) | Drag::GridThumb(grab) | Drag::TreeThumb(grab) | Drag::ReleaseThumb(grab) | Drag::GuideThumb(grab) | Drag::ResultThumb(grab) => {
                let scroll = match drag {
                    Drag::HomeThumb(_) => self.home_scroll.clone(),
                    Drag::GridThumb(_) => self.grid_scroll.0.borrow().base_handle.clone(),
                    Drag::ReleaseThumb(_) => self.release_scroll(),
                    Drag::GuideThumb(_)=>self.guide_scroll(),
                    Drag::ResultThumb(_)=>self.result_scroll(),
                    Drag::AppearanceThumb(_) => self.appearance.scroll.clone(),
                    Drag::WriterToolbarThumb(_) => self.writer_toolbar_scroll(),
                    _ => self.tree_scroll.0.borrow().base_handle.clone(),
                };
                let height = f32::from(scroll.bounds().size.height);
                let (_, h) = thumb_metrics(&scroll, height);
                let pct =
                    ((y - grab - 2. - f32::from(scroll.bounds().origin.y)) / (height - h - 4.).max(1.)).clamp(0., 1.);
                let max = scroll.max_offset().y;
                scroll.set_offset(point(px(0.), -max * pct));
            }
        }
        cx.notify();
    }
}

//! Shelf menus share the same actions as the keyboard, but a tree or library
//! command always belongs to that node, even when the shelf has a selection.
use super::*;
use crate::shell::BarButton;

pub(super) fn row_height() -> f32 {
    (12. + interface::size(12.) * 1.25).max(28.)
}

pub(crate) struct Items<'a, 'app> {
    window: &'a Window,
    width: f32,
    height: f32,
    c: Colors,
    cx: &'a Context<'app, Desk>,
    body: Div,
    desk: &'a Desk,
    menu: Menu,
}

impl<'a, 'app> Items<'a, 'app> {
    fn new(desk: &'a Desk, menu: Menu, window: &'a Window, cx: &'a Context<'app, Desk>) -> Self {
        Self { desk, menu, c: desk.c, cx, body: col().w_full().flex_none(), window, width: 0., height: 0. }
    }

    fn separator(&mut self) {
        self.height += 9.;
        self.push(hairline(self.c.line).my(px(4.)));
    }

    fn push(&mut self, child: impl IntoElement) {
        self.body = std::mem::replace(&mut self.body, div()).child(child);
    }

    fn add(&mut self, id: usize, text: (&'static str, &'static str, &'static str), enabled: bool, danger: bool,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) {
        self.command(("option", id), text, enabled, danger, action);
    }

    pub(crate) fn command(&mut self, id: (&'static str, usize), text: (&'static str, &'static str, &'static str),
        enabled: bool, danger: bool, action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) {
        let c = self.c;
        let (symbol, title, shortcut) = text;
        let button = BarButton::Context(self.menu, id.0, id.1);
        let root = matches!(self.menu, Menu::Root(_));
        let t = if enabled { self.desk.bar_hover.amount(button) } else { 0. };
        let ink = if danger { c.danger } else if !enabled { c.disabled }
            else if root { mix(c.ink, c.accent, t) } else { c.ink };
        let more = shortcut == "›";
        let chevron = 10. * interface::scale();
        let height = if root { (10. + interface::size(13.) * 1.25).max(32.) } else { row_height() };
        // Round the two edges, so fractional line heights do not add a pixel per row.
        let top = self.height.round();
        self.height += height;
        let height = self.height.round() - top;
        // The shelf inherits the app's spacing in pixels. Portals mount outside the app.
        let spacing = if self.menu.flyout() || matches!(self.menu, Menu::DetailActions(_)) {
            0.
        } else { -0.018 * interface::size(13.) };
        let shape = |text, size, weight, ink| {
            let size = interface::size(size);
            Lettering { size, weight, spacing: spacing / size, ink }.shape(interface::tr(text), self.window)
        };
        let item = if root {
            let fixed = 16. + 20. + 16. + 11. + if more { 11. + chevron } else { 0. };
            let label = shape(title, 13., 415., ink);
            let text = if f32::from(label.width) + fixed > interface::size(246.).clamp(246., 330.) {
                line(title, 13., 415., ink).line_height(px(interface::size(13.) * 1.25)).flex_1()
            } else { row().flex_1().child(shaped_caption(label, interface::size(13.) * 1.25)) };
            row().w_full().flex_none().h(px(height)).gap(px(11.)).px(px(10.)).rounded(px(6.))
                .child(center().w(px(16.)).flex_none().child(icon(symbol, 15., ink)))
                .child(text)
        } else {
            let symbol = if danger && symbol.is_empty() { "ContextTrash" } else { symbol };
            let mark = if danger { c.danger } else { c.ink };
            let label = shape(title, 12., 400., ink);
            let key = (!more && !shortcut.is_empty()).then(|| shape(shortcut, 11., 400., mark));
            // Include both 20px insets, the frame and the gap before each extra cell.
            let end = if more { 8. + chevron } else { key.as_ref().map_or(0., |k| f32::from(k.width).max(48.) + 8.) };
            let fixed = 42. + if symbol.is_empty() { 0. } else { 24. } + end;
            self.width = self.width.max(fixed + f32::from(label.width));
            row().w_full().flex_none().h(px(height)).px(px(20.)).gap(px(8.))
                .when(!symbol.is_empty(), |n| n.child(center().w(px(16.)).flex_none().child(icon(symbol, 12. * interface::scale(), mark))))
                .child(row().flex_1().overflow_hidden().child(shaped_caption(label, interface::size(12.) * 1.25)))
                .when_some(key, |n, key| n.child(row().min_w(px(48.)).flex_none().justify_end()
                    .child(shaped_caption(key, interface::size(11.) * 1.25))))
        }.when(more, |n| n.child(icon("ContextChevronRight", chevron, ink)));
        if !enabled { self.push(item.opacity(0.5)); return; }
        let hover = if root { c.hover } else if danger { mix(c.card, c.danger, 0.11) } else { c.tint };
        let item = item.when(t > 0., |n| n.bg(rgba((hover << 8) | (255. * t).round() as u32)));
        let command = click(item, id, self.cx, move |s, w, cx| {
            if !more || !s.keys.pointer_context {
                s.menu = Menu::None;
                s.focus.focus(w, cx);
            }
            action(s, w, cx);
        });
        self.push(if keyboard::is_passive() { command } else { self.desk.bar_button(command, button, self.cx) });
    }

    fn submenu(&mut self, id: usize, symbol: &'static str, title: &'static str) {
        let menu = self.menu.shelf_branch(id).expect("submenu on a shelf command");
        self.add(id, (symbol, title, "›"), true, false, move |s, _, _| s.menu = menu);
    }

    fn progress(&mut self, target: Entry, single: bool, enabled: bool) {
        self.separator();
        for (id, name, change) in [(10, "읽음으로 표시", shared::Update::Read), (11, "읽기 진행률 초기화", shared::Update::Reset)] {
            self.add(id, ("", name, ""), enabled, false, move |s, w, cx| {
                let entries = if single { vec![target] } else { catalog::Picker::selected(target, &s.browser, &s.lib) };
                s.set_reading_progress(entries, change, w, cx);
            });
        }
        self.separator();
    }
}

impl Desk {
    pub(crate) fn reveal_current_folder(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Route::Folder(id) = self.browser.route {
            self.folder_in_explorer(id, true, w, cx);
        }
    }

    fn folder_in_explorer(&mut self, id: usize, select: bool, w: &mut Window, cx: &mut Context<Self>) {
        let path = self.lib.folders[id].path.clone();
        if self.automated {
            #[cfg(feature = "visual-checks")]
            {
                if select { self.keys.revealed_folder = Some(id); }
                else { self.keys.folder_requested = Some(id); }
            }
            return;
        }
        self.open_explorer_directory(path, select, w, cx);
    }

    pub(crate) fn open_explorer_directory(&self, path: PathBuf, select: bool, w: &mut Window, cx: &mut Context<Self>) {
        let check = cx.background_spawn(async move {
            // A stale or manually edited path must never launch a file or an app bundle.
            let bundle = cfg!(target_os = "macos") && path.extension().is_some_and(|v| v.eq_ignore_ascii_case("app"));
            (path.is_absolute() && !bundle && path.symlink_metadata().is_ok_and(|m| m.is_dir())).then_some(path)
        });
        cx.spawn_in(w, async move |view, cx| {
            let directory = check.await;
            let _ = view.update(cx, |s, cx| {
                if let Some(path) = directory {
                    if select { cx.reveal_path(&path); } else { cx.open_with_system(&path); }
                } else {
                    s.notice(notice::Tone::Error, "폴더를 열 수 없습니다.", cx);
                }
            });
        }).detach();
    }

    fn root_options(&self, id: usize, window: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut items = Items::new(self, Menu::Root(id), window, cx);
        let shared = self.lib.shared.is_some();
        let name = self.lib.folders[id].name.clone();
        let heading = line(name.clone(), 12., 650., c.muted).id("root-heading")
            .mx(px(11.)).mt(px(8.)).mb(px(5.)).line_height(px(interface::size(12.) * 1.4));
        items.push(title_hint(heading, name, c));
        items.separator();
        items.add(1, ("RefreshCw", "인덱스 색인 갱신", ""), shared, false, move |s, w, cx| s.select_scan(id, false, w, cx));
        items.add(2, ("Tags", "메타데이터 최적화", ""), shared, false, move |s, w, cx| s.select_scan(id, true, w, cx));
        items.separator();
        items.add(3, ("SlidersHorizontal", "라이브러리 관리", ""), true, false, Self::open_library_settings);
        items.separator();
        items.submenu(8, "Plus", "추가");
        items.submenu(9, "FileText", "파일 도구");
        items.add(6, ("FolderOpen", "탐색기에서 열기", ""), self.lib.local, false,
            move |s, w, cx| s.folder_in_explorer(id, false, w, cx));
        items.separator();
        items.add(7, ("Trash2", "라이브러리 제거", ""), self.lib.local, true, move |s, w, cx| {
            if s.lib.shared.is_some() { s.unregister_library(id, w, cx); }
            else { s.detach_folder(id, w, cx); }
        });
        items.body
    }

    pub(super) fn context_rows(&self, menu: Menu, window: &Window, cx: &Context<Self>) -> (Div, f32) {
        let mut items = Items::new(self, menu, window, cx);
        match menu {
            Menu::Root(id) => return (self.root_options(id, window, cx), interface::size(246.).clamp(246., 330.)),
            Menu::Context(id) => self.shelf_context(Entry::Book(id), false, &mut items),
            Menu::FolderContext(id, single) => self.shelf_context(Entry::Folder(id), single, &mut items),
            Menu::RootLists(id) => self.add_options(Entry::Folder(id), true, &mut items),
            Menu::AddTo(target, single) => self.add_options(target, single, &mut items),
            Menu::RootTools(id) => self.root_tool_options(id, &mut items),
            Menu::SendTo(target, single) => self.folder_tools(target, single, &mut items),
            Menu::Collection(id) => self.collection_actions(id, &mut items),
            Menu::DetailActions(id) => self.detail_actions(id, &mut items),
            _ => unreachable!(),
        }
        // Scrollable menus keep a 10px gutter in addition to their content width.
        let gutter = if items.height.round() > self.height - 26. { 10. } else { 0. };
        (items.body, items.width + gutter)
    }

    fn add_options(&self, target: Entry, single: bool, items: &mut Items<'_, '_>) {
        let (n, total) = if single {
            let wanted = match target {
                Entry::Folder(id) => self.lib.folder_wishes.contains(&id),
                Entry::Book(id) => self.lib.books[id].want,
                _ => false,
            };
            (usize::from(wanted), 1)
        } else { self.wish_count(target) };
        let available = self.lib.local || matches!(target, Entry::Book(_));
        for (id, name, include) in [(0, "읽고 싶은 책 추가", true), (2, "읽고 싶은 책 삭제", false)] {
            let enabled = available && if include { n < total } else { n > 0 };
            items.add(id, ("", name, ""), enabled, !include && !single, move |s, w, cx| {
                if !s.lib.local && let Entry::Book(id) = target { s.toggle_want(id, w, cx); }
                else if single { s.save_wish_entries(vec![target], include, w, cx); }
                else { s.save_wishes(target, include, w, cx); }
            });
        }
        if !single && let Route::Collection(i) = self.browser.route {
            items.add(1, ("", "컬렉션에서 제외", ""), self.lib.local, true,
                move |s, w, cx| s.exclude_members(i, target, w, cx));
        } else {
            items.add(1, ("", "컬렉션에 추가", ""), self.lib.local, false, move |s, w, cx| {
                if !single { s.pick_collection(target, w, cx); return; }
                s.pick_entries(vec![target], w, cx);
            });
        }
    }

    fn collection_actions(&self, i: usize, items: &mut Items<'_, '_>) {
        let list = &self.lib.collections[i];
        let imported = list.imported() && self.lib.shared.is_none();
        items.add(0, ("ContextFolderOpen", "컬렉션 열기", ""), true, false, move |s, w, cx| s.go(Route::Collection(i), w, cx));
        items.add(1, ("", "이름 변경", ""), true, false, move |s, w, cx| s.edit_collection(Some(i), w, cx));
        let label = super::collections::delete_label(imported);
        items.add(2, ("", label, ""), !imported || list.original.is_some(), true,
            move |s, w, cx| s.prompt_collection_delete(i, w, cx));
    }

    fn detail_actions(&self, id: usize, items: &mut Items<'_, '_>) {
        let book = Entry::Book(id);
        let want = self.lib.books[id].want;
        for (row, symbol, title, add) in [(0, "ReaderBookmark", "읽고 싶은 책 추가", true), (6, "ContextTrash", "읽고 싶은 책 삭제", false)] {
            items.add(row, (symbol, title, ""), !self.saving_catalog && add != want, !add, move |s, w, cx| {
                if s.lib.local { s.save_wish_entries(vec![book], add, w, cx); }
                else { s.toggle_want(id, w, cx); }
            });
        }
        let can_collect = self.lib.local && !self.saving_catalog;
        items.add(1, ("DetailLayers", "컬렉션에 추가", ""), can_collect, false, move |s, w, cx| {
            s.pick_entries(vec![book], w, cx);
        });
        // The original menu focuses the collection command while it checks
        // wishlist membership. Keep that initial focus even with a warm index.
        keyboard::checked(can_collect && !keyboard::is_passive());
        items.separator();
        let path = self.lib.path(id);
        let available = self.lib.local && path.as_ref().is_some_and(|p| reading::supported(p));
        for (row, symbol, title, change) in [(10, "ReaderBookOpen", "읽음으로 표시", shared::Update::Read),
            (11, "DetailReset", "읽기 진행률 초기화", shared::Update::Reset)] {
            items.add(row, (symbol, title, ""), available, false,
                move |s, w, cx| s.set_reading_progress(vec![book], change, w, cx));
        }
        items.separator();
        let editable = self.lib.local && id < self.lib.registered().len();
        items.add(3, ("SupportStar", "평점 수정", ""), editable, false, move |s, w, cx| s.rate_book(id, w, cx));
        items.add(4, ("ContextFileLines", "메타데이터 수정", ""), self.lib.local && path.is_some(), false, move |s, w, cx| {
            if let Some(p) = &path { s.receive_work(work::Tab::Metadata, vec![p.clone()], false, w, cx); }
        });
        items.add(5, ("ContextImage", "표지 수정", ""), self.can_edit_cover(id), false,
            move |s, w, cx| s.edit_single_cover(id, w, cx));
    }

    fn shelf_context(&self, target: Entry, single: bool, items: &mut Items<'_, '_>) {
        let shared = self.lib.shared.is_some();
        let local = self.lib.local;
        let list = self.browser.route.reading_list();
        let folder = matches!(target, Entry::Folder(_));
        items.submenu(8, "SidebarPlus", "추가");
        items.separator();
        items.add(101_014, ("", "리디브로 전송", ""), shared, false, move |s, w, cx| {
            let paths = s.work_target_paths(target, single);
            s.deliver_paths(paths, w, cx);
        });
        match target {
            Entry::Folder(id) => {
                let dir = &self.lib.folders[id];
                let editable = shared && !dir.transient;
                items.add(0, ("ContextFolderOpen", "폴더 열기", ""), true, false, move |s, w, cx| s.enter_folder(id, w, cx));
                items.progress(target, single, local);
                let favorite = self.lib.favorites.contains(&id);
                let favorites = self.browser.route == Route::Favorites && !single;
                let label = if favorite { "즐겨찾기 제거" } else { "즐겨찾기 추가" };
                items.add(1, (if favorite { "SupportStar" } else { "Pin" }, label, if favorites { "Del" } else { "" }),
                    true, favorite && !single, move |s, _, cx| {
                        if favorites { s.remove_favorites(cx); } else { s.toggle_favorite(id, cx); }
                    });
                items.separator();
                items.add(2, ("ContextFolderOpen", "탐색기에서 열기", ""), local, false,
                    move |s, w, cx| s.folder_in_explorer(id, false, w, cx));
                items.add(101_001, ("", "폴더 이름 변경", "Shift+R"), editable, false, move |s, w, cx| {
                    // Closing the context menu moves focus to the shelf before the command runs.
                    if single { s.tree_focus.focus(w, cx); }
                    s.rename_target(target, false, w, cx);
                });
                if !self.lib.roots.is_empty() && !self.lib.roots.contains(&id) {
                    items.add(101_004, ("", "라이브러리 폴더로 폴더 이동", ""), self.can_move_folder(id), false, move |s, w, cx| {
                        if single { s.move_entries(vec![target], true, false, w, cx); }
                        else { s.move_target(target, false, w, cx); }
                    });
                }
                items.separator();
            }
            Entry::Book(id) => {
                let path = self.lib.path(id);
                let readable = path.as_ref().is_some_and(|p| reading::supported(p));
                items.add(5, ("", "뷰어로 보기", ""), readable, false, move |s, w, cx| {
                    if w.modifiers().shift { s.read_internal(id, w, cx); }
                    else { s.read(id, w, cx); }
                });
                items.progress(target, single, local && readable);
                if id < self.lib.registered().len() && local {
                    items.add(14, ("SupportStar", "평점 수정", ""), true, false, move |s, w, cx| s.rate_book(id, w, cx));
                    items.separator();
                }
            }
            _ => return,
        }
        if local && (folder || !list) {
            self.work_destinations(target, single, items);
        }
        if local { items.submenu(100_003, "ContextFileLines", "파일 도구"); }
        match target {
            Entry::Folder(id) => {
                items.separator();
                let multiple = !single && self.browser.selection.indices.len() > 1;
                let editable = shared && self.can_trash_folder(id, single);
                let favorites = self.browser.route == Route::Favorites && !single;
                let title = if multiple { "선택한 항목 삭제" }
                    else if favorites { "폴더 삭제" } else { "폴더 삭제 (Del)" };
                items.add(101_003, ("", title, if favorites { "" } else { "Del" }), editable, true,
                    move |s, w, cx| s.confirm_delete(Some(target), single, w, cx));
            }
            Entry::Book(id) => {
                if !list && shared && id < self.lib.registered().len() {
                    let mixed = self.browser.selection.indices.iter()
                        .any(|&i| matches!(self.browser.entries.get(i), Some(Entry::Folder(_))));
                    if !mixed {
                        items.add(101_006, ("", "파일 강제 업데이트", ""), true, false,
                            move |s, w, cx| s.refresh_selected(id, w, cx));
                        items.separator();
                        items.add(101_005, ("", "책 제목 기반 시리즈 분류", ""), true, false,
                            move |s, w, cx| s.move_target(target, true, w, cx));
                        items.add(101_004, ("", "라이브러리 폴더로 파일 이동", ""), true, false,
                            move |s, w, cx| s.move_target(target, false, w, cx));
                    }
                    items.separator();
                    items.add(101_003, ("", if mixed { "선택한 항목 삭제" } else { "파일 삭제" }, "Del"), true, true,
                        move |s, w, cx| s.delete_target(Some(target), w, cx));
                    items.add(101_001, ("", if mixed { "파일 이름 변경" } else { "이름 바꾸기" }, "Shift+R"), true, false,
                        move |s, w, cx| s.rename_target(target, true, w, cx));
                    items.add(101_002, ("", "최근 이름 변경 취소", if cfg!(target_os = "macos") { "Cmd+Z" } else { "Ctrl+Z" }),
                        true, false, Self::undo_files);
                }
                if let Some(path) = self.lib.path(id) {
                    items.add(1, ("ContextFolderOpen", "탐색기에서 열기", ""), true, false,
                        move |s, w, cx| s.reveal_book(path.clone(), w, cx));
                }
                if self.browser.route == Route::Recent && self.editable_history() {
                    items.add(12, ("ContextTrash", "최근 목록에서 제거", ""), true, true,
                        move |s, w, cx| s.forget_recent(target, w, cx));
                }
                if !single {
                    items.separator();
                    items.add(101_018, ("", "전체 선택", if cfg!(target_os = "macos") { "Cmd+A" } else { "Ctrl+A" }),
                        true, false, |s, w, cx| s.select_shelf(false, w, cx));
                    items.add(101_019, ("", "선택 반전", ""), true, false, |s, w, cx| s.select_shelf(true, w, cx));
                }
            }
            _ => {}
        }
        if let Entry::Folder(id) = target {
            items.separator();
            items.add(101_020, ("", "새로고침", "F5"), true, false, move |s, w, cx| s.refresh_context_folder(id, w, cx));
        } else if !single {
            items.add(101_020, ("", "새로고침", "F5"), true, false, Self::refresh_listing);
        }
    }
}

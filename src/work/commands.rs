use super::*;
use crate::shell::BarButton;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone,Copy)]
enum Action {
    Tab(Tab),
    Tool(tools::Tool),
    Go(Route),
    Preference(usize),
    Shortcuts,
    Web(&'static str),
}

#[derive(Clone)]
struct Command {
    id: usize,
    title:String,
    icon:&'static str,
    group:&'static str,
    action:Action,
}

fn normalized(text: &str) -> String {
    text.nfkc().flat_map(char::to_lowercase).filter(|ch| !ch.is_whitespace()).collect()
}

fn commands(text: &str, lib: &Library) -> Vec<Command> {
    let query = normalized(text);
    let mut result = Vec::with_capacity(34);
    let mut ordinal = 0;
    let mut add = |group: &'static str, icon: &'static str, title: &str, action: Action| {
        let id = ordinal;
        ordinal += 1;
        let group = interface::tr(group);
        let title = interface::tr(title);
        let keyword = match action {
            Action::Tool(tools::Tool::Writer) => interface::tr("EPUB 에디터"),
            Action::Tab(Tab::Organizer) => interface::tr(Tab::Organizer.full_caption()),
            _ => "",
        };
        if query.is_empty() || normalized(&format!("{group}{title}{keyword}")).contains(&query) {
            result.push(Command { id, group, icon, title: title.to_owned(), action });
        }
    };
    for tab in ORDER {
        let title = if tab == Tab::Releases { tab.full_caption() } else { tab.caption() };
        add("작업 탭", tab.icon(), title, Action::Tab(tab));
    }
    for (route, icon) in [
        (Route::Dashboard, "LayoutDashboard"), (Route::Favorites, "FolderHeart"), (Route::Recent, "Clock3"),
        (Route::Added, "History"), (Route::Updated, "RefreshCw"), (Route::Want, "Bookmark"),
        (Route::Collections, "Layers"), (Route::Authors, "Users"), (Route::Notes, "TextQuote"),
    ] {
        add(interface::folder_section(), icon, route.title(lib), Action::Go(route));
    }
    for tool in tools::ACTIVE {
        let icon = if tool == tools::Tool::Writer { "NotebookPen" } else { "Wrench" };
        add("파일 도구", icon, tool.title(), Action::Tool(tool));
    }
    for page in [0, 2, 1, 3, 4, 5, 6, 7] {
        add(interface::workspace_settings(), "Settings", preferences::PAGES[page].1, Action::Preference(page));
    }
    add("도움말·문의", "Keyboard", interface::workspace_shortcuts(), Action::Shortcuts);
    add("도움말·문의", "BookOpen", "사용방법", Action::Web("https://github.com/dongkkase/BookManager/wiki"));
    add("Discord", "CircleHelp", "버그 신고 및 건의", Action::Web("https://discord.gg/DRVUbPewaV"));
    result
}

impl Desk {
    pub(crate) fn shell_shortcut(&self,event:&KeyDownEvent,w:&Window)->bool {
        let m=event.keystroke.modifiers;
        !event.is_held && !event.prefer_character_input && !m.alt && !m.shift && m.platform!=m.control
            && m.platform == cfg!(target_os = "macos")
            && self.menu==Menu::None && self.splash.is_none() && !self.pending && !self.work_busy()
            && !self.find.index.busy() && !self.saving_catalog && !self.lifting() && self.drag.is_none()
            && (self.keys.focused(w) || [&self.focus,&self.work.command_return,&self.tree_focus,&self.calendar_focus,&self.letter_focus].into_iter().any(|h|h.is_focused(w)))
    }

    fn command_list(&self, cx: &App) -> Vec<Command> {
        commands(&self.work.command.read(cx).content, &self.lib)
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn command_report(&self, cx: &App) -> Vec<(&'static str, String, &'static str)> {
        if self.menu != Menu::Commands { return vec![]; }
        self.command_list(cx).into_iter().map(|c| (c.group, c.title, c.icon)).collect()
    }

    fn execute_command(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(command) = self.command_list(cx).get(index).cloned() else { return };
        let dialog = matches!(command.action, Action::Preference(_) | Action::Shortcuts);
        if dialog {
            // A new modal replaces the search input. When it closes, Tab
            // starts at the window edge, even if the file list is focusable.
            self.close_commands(w, cx);
            if self.shelf_tab_stop() { self.work.command_return.focus(w, cx); }
            else { self.focus.focus(w, cx); }
        } else {
            self.menu = Menu::None;
        }
        match command.action {
            Action::Tab(t) => self.open_workspace_tab(t, w, cx),
            Action::Tool(t) => self.open_tool(t, vec![], w, cx),
            Action::Go(to) => self.go(to, w, cx),
            Action::Preference(page) => self.open_preference_page(page, w, cx),
            Action::Shortcuts => self.pop(Menu::Help, w, cx),
            Action::Web(url) => self.open_help_link(url, cx),
        }
        // Unmounting the command dialog returns focus to its trigger after
        // the destination changes. A newly opened dialog owns its own focus.
        if !dialog && self.menu == Menu::None {
            self.close_commands(w, cx);
        }
    }

    pub fn command_focus(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.command.update(cx,|input,cx|input.reset(w,cx));
        self.work.command.focus_handle(cx).focus(w,cx);
        self.work.command_query=SharedString::default();
        self.work.cursor=0;
        self.work.commands.set_offset(Default::default());
    }

    pub fn command_key(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.command.read(cx).marked_range.is_some() {return;}
        if !self.work.command.focus_handle(cx).is_focused(w) && key!="escape" {return;}
        let at=self.work.cursor;
        match key {
            "escape"=>self.close_commands(w,cx),
            "enter"=>self.execute_command(at,w,cx),
            "up" | "down" | "home" | "end" => {
                let list = self.command_list(cx);
                let n = list.len();
                if n == 0 { return; }
                let next = match key { "home" => 0, "end" => n - 1, "up" => (at + n - 1) % n, _ => (at + 1) % n };
                if let Some(old) = list.get(at) {
                    self.bar_hover.select_command(old.id, list[next].id);
                }
                self.work.cursor = next;
                crate::style::scroll::reveal_item(&self.work.commands, next, w, cx);
            }
            _=>return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn command_scroll(&self) -> ScrollHandle {
        self.work.commands.clone()
    }

    pub fn command_screen(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let list = self.command_list(cx);
        let width = (self.width - 40.).min(600.);
        let limit = (self.height * 0.76).min(680.);
        let field_height = interface::size(28.) + 10.;
        let small = interface::size(11.);
        let base = interface::size(13.);
        let leading = small * 1.45;
        let caption = |text: &str, weight: f32| {
            let face = Lettering::workspace(11., weight, c.muted);
            shaped_caption(face.shape(text, w), leading)
        };
        let key = |text: &'static str| center().flex_none().h(px(leading + 7.)).px(px(6.)).rounded(px(5.))
            .border_1().border_b_2().border_color(rgb(c.line)).bg(rgb(c.card)).child(caption(text, 520.));
        let close = click(self.bar_icon("X", BarButton::GuideClose, false), "command-close", cx, Self::close_commands)
            .active(|n| n.bg(rgb(c.tint)));
        let title = row().w_full().flex_none().gap(px(9.)).pl(px(22.)).pr(px(16.)).pt(px(14.)).pb(px(12.))
            .child(icon("Grid2X2", 18., c.accent))
            .child(shaped_caption(Lettering::workspace(16., 740., c.ink)
                .shape(interface::tr("전체 메뉴"), w), interface::size(16.) * 1.44))
            .child(grow()).child(self.bar_button(close, BarButton::GuideClose, cx));
        let focused = self.work.command.focus_handle(cx).is_focused(w);
        let field = row().h(px(field_height)).flex_none().mx(px(18.)).mb(px(10.)).px(px(12.)).gap(px(10.))
            .rounded(c.round(8.)).border_1().border_color(rgb(if focused { c.accent } else { c.edge })).bg(rgb(c.soft))
            .when(focused, |node| node.shadow(vec![BoxShadow {
                color: rgb(c.tint).into(), offset: Default::default(), blur_radius: px(0.), spread_radius: px(3.), inset: false,
            }]))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| s.work.command.focus_handle(cx).focus(w,cx)))
            .when(!list.is_empty(), |n| n
                .capture_action(cx.listener(|s, _: &input::Home, w, cx| s.command_key("home", w, cx)))
                .capture_action(cx.listener(|s, _: &input::End, w, cx| s.command_key("end", w, cx)))
                .capture_key_down(cx.listener(|s, event: &KeyDownEvent, w, cx| {
                    let key = event.keystroke.key.as_str();
                    if !event.prefer_character_input && matches!(key, "home" | "end" | "up" | "down") {
                        s.command_key(key, w, cx);
                    }
                })))
            .child(icon("Search", 18., c.muted))
            .child(TextInput::padded(&self.work.command, row().flex_1().min_w_0().h(px(interface::size(28.)))
                .text_size(px(interface::size(14.))).font(interface::ui_font(400.)).text_color(rgb(c.ink))))
            .child(key(if cfg!(target_os = "macos") { "Cmd+K" } else { "Ctrl+K" }));
        let mut body = col().w(px(width)).max_h(px(limit))
            .bg(rgb(c.card)).rounded(c.card_radius()).border_1().border_color(rgb(c.line))
            .shadow(c.floating_shadow()).overflow_hidden().occlude().child(title).child(field);
        if list.is_empty() {
            body = body.child(center().w_full().pt(px(52.)).pb(px(62.)).child(label("일치하는 메뉴가 없습니다", 13., 400., c.muted)));
        } else {
            // The header, field and keycaps grow independently of the result rows.
            let height = header_hit().max(42.);
            let header = header_hit() + 26.;
            let footer = leading + 7. + 25.;
            let room = (limit - 2. - header - field_height - 10. - footer).max(height);
            let layout = |gutter: f32| {
                let mut total = 14.;
                let items = list.iter().enumerate().map(|(i, action)| {
                    let active = self.bar_hover.command_amount(action.id, self.work.cursor == i);
                    let over = self.bar_hover.amount(BarButton::CommandRow(action.id));
                    let ink = mix(c.ink, c.accent, active);
                    let symbol = mix(c.muted, c.accent, active);
                    let weight = 540. + 160. * active;
                    let group = Lettering::workspace(11., weight, c.muted).shape(action.group, w);
                    // Outer borders and insets, two icons, three gaps, and the trailing group.
                    let space = (width - 2. - 12. - gutter - 24. - 30. - 36. - f32::from(group.width)).max(1.);
                    let lines = Lettering::workspace(13., weight, ink).wrap_lines(&action.title, px(space), None, w);
                    let h = height.max(16. + base * 1.25 * lines.len() as f32);
                    total += h;
                    let background = mix(c.hover, c.tint, active);
                    let alpha = over + (1. - over) * active;
                    let entry = row().w_full().flex_none().h(px(h)).gap(px(12.))
                        .pr(px(12.)).pl(px(9.)).rounded(c.round(8.))
                        .bg(rgba((background << 8) | (alpha * 255.).round() as u32))
                        .border_l(px(3.)).border_color(rgba((c.accent << 8) | (active * 255.).round() as u32))
                        .child(icon(action.icon, 16., symbol))
                        .child(grow().child(shaped_paragraph(lines, space, base * 1.25)))
                        .child(shaped_caption(group, small * 1.25)).child(icon("ChevronRight", 14., symbol));
                    // Result rows belong to the combobox. Only the input and close button are tab stops.
                    let pick = entry.id(("cmd", action.id)).cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.execute_command(i, w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }));
                    self.bar_button(pick, BarButton::CommandRow(action.id), cx)
                }).collect::<Vec<_>>();
                let content = col().size_full().pt(px(2.)).pb(px(12.)).pl(px(12.)).pr(px(gutter))
                    .id("workspace-commands").overflow_y_scroll().children(items);
                (content, total)
            };
            let scrolls = list.len() as f32 * height + 14. > room;
            let (items, total) = if scrolls { layout(22.) } else {
                let measured = layout(12.);
                if measured.1 > room { layout(22.) } else { measured }
            };
            body = body.child(col().w_full().h(px(total.min(room))).min_h_0()
                .child(self.scroll_region(items, &self.work.commands, 10, cx)));
        }
        let go = ["이동", "Go to", "移動"][interface::current()];
        body.child(row().w_full().flex_none().px(px(20.)).py(px(12.)).gap(px(6.)).bg(rgb(c.panel))
            .border_t_1().border_color(rgb(c.line)).rounded_b((c.card_radius() - px(1.)).max(px(0.)))
            .child(key("↑")).child(key("↓")).child(caption(go, 400.))
            .child(key("Enter").ml(px(10.))).child(caption(interface::tr("선택"), 400.))
            .child(key("Esc").ml(px(10.))).child(caption(interface::tr("닫기"), 400.)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Library, Route, Tab, commands, tools};

    #[test]
    fn command_names_and_groups_are_searchable_in_the_workspace_language() {
        let lib = Library::default();
        crate::interface::with_language(1, || {
            assert_eq!(commands("archive organizer", &lib)[0].title, "Archive Organizer");
            let settings = commands("settings", &lib);
            assert_eq!(settings.len(), 8);
            assert_eq!(settings[0].id, 23);
            assert!(matches!(commands("folders dashboard", &lib)[0].action, Action::Go(Route::Dashboard)));
            assert!(matches!(commands("keyboard shortcuts", &lib)[0].action, Action::Shortcuts));
            assert!(matches!(commands("updates & release", &lib)[0].action, Action::Tab(Tab::Releases)));
        });
        crate::interface::with_language(2, || {
            assert_eq!(commands("フラット化", &lib)[0].title, "アーカイブ構成整理");
            assert!(matches!(commands("フォルダ ダッシュボード", &lib)[0].action, Action::Go(Route::Dashboard)));
            assert!(matches!(commands("アップデート &", &lib)[0].action, Action::Tab(Tab::Releases)));
        });
    }

    #[test]
    fn workspace_search_keeps_legacy_targets_and_order() {
        let lib = Library::default();
        let all = commands("", &lib);
        assert_eq!(all.len(), 34);
        assert!(matches!(all[0].action, Action::Tab(Tab::Folder)));
        crate::interface::with_language(0, || {
            let found = commands("평탄화", &lib);
            assert_eq!(found[0].title, "압축 파일 구조 정리");
            assert!(matches!(found[0].action, Action::Tab(Tab::Organizer)));
            assert_eq!(Tab::Organizer.full_caption(), "압축 파일 구조 정리(평탄화)");
        });
        assert!(matches!(all[7].action, Action::Go(Route::Dashboard)));
        assert!(matches!(all[24].action, Action::Preference(2)));
        assert!(matches!(all[25].action, Action::Preference(1)));
        assert!(matches!(all[31].action, Action::Shortcuts));
        assert!(matches!(all[33].action, Action::Web("https://discord.gg/DRVUbPewaV")));
        assert!(matches!(commands("ＥＰＵＢ 에 디터", &lib)[0].action, Action::Tool(tools::Tool::Writer)));
        assert!(commands("책 열기", &lib).is_empty());
        assert!(commands("화면 설정", &lib).is_empty());
    }
}

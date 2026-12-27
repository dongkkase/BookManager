use super::*;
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
    let mut add = |group: &'static str, icon: &'static str, title: &str, action: Action| {
        let group = interface::tr(group);
        let title = interface::tr(title);
        let keyword = if matches!(action, Action::Tool(tools::Tool::Writer)) { interface::tr("EPUB 에디터") } else { "" };
        if query.is_empty() || normalized(&format!("{group}{title}{keyword}")).contains(&query) {
            result.push(Command { group, icon, title: title.to_owned(), action });
        }
    };
    for tab in ORDER {
        let title = if tab == Tab::Releases { "업데이트 및 릴리즈 노트" } else { tab.caption() };
        add("작업 탭", tab.icon(), title, Action::Tab(tab));
    }
    for (route, icon) in [
        (Route::Dashboard, "LayoutDashboard"), (Route::Favorites, "FolderHeart"), (Route::Recent, "Clock3"),
        (Route::Added, "History"), (Route::Updated, "RefreshCw"), (Route::Want, "Bookmark"),
        (Route::Collections, "Layers"), (Route::Authors, "Users"), (Route::Notes, "TextQuote"),
    ] {
        add("폴더", icon, route.title(lib), Action::Go(route));
    }
    for tool in tools::ACTIVE {
        let icon = if tool == tools::Tool::Writer { "NotebookPen" } else { "Wrench" };
        add("파일 도구", icon, tool.title(), Action::Tool(tool));
    }
    for page in [0, 2, 1, 3, 4, 5, 6, 7] {
        add("환경 설정", "Settings", preferences::PAGES[page].1, Action::Preference(page));
    }
    add("도움말·문의", "Keyboard", "단축키", Action::Shortcuts);
    add("도움말·문의", "BookOpen", "사용방법", Action::Web("https://github.com/dongkkase/BookManager/wiki"));
    add("Discord", "CircleHelp", "버그 신고 및 건의", Action::Web("https://discord.gg/DRVUbPewaV"));
    result
}

impl Desk {
    pub(crate) fn shell_shortcut(&self,event:&KeyDownEvent,w:&Window)->bool {
        let m=event.keystroke.modifiers;
        !event.is_held && !event.prefer_character_input && !m.alt && !m.shift && m.platform!=m.control
            && self.menu==Menu::None && self.splash.is_none() && !self.pending && !self.work_busy()
            && !self.find.index.busy() && !self.saving_catalog && !self.lifting() && self.drag.is_none()
            && (self.keys.focused(w) || [&self.focus,&self.tree_focus,&self.calendar_focus,&self.letter_focus].into_iter().any(|h|h.is_focused(w)))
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
        self.menu = Menu::None;
        self.focus.focus(w, cx);
        match command.action {
            Action::Tab(t) => self.select_tab(t, w, cx),
            Action::Tool(t) => self.open_tool(t, vec![], w, cx),
            Action::Go(to) => self.go(to, w, cx),
            Action::Preference(page) => self.open_preference_page(page, w, cx),
            Action::Shortcuts => self.pop(Menu::Help, w, cx),
            Action::Web(url) => self.open_help_link(url, cx),
        }
    }

    pub fn command_focus(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.command.update(cx,|input,cx|input.reset(w,cx));
        self.work.command.focus_handle(cx).focus(w,cx);
        self.work.command_query=SharedString::default();
        self.work.cursor=0;
        self.work.commands.set_offset(Default::default());
    }

    pub fn command_key(&mut self,key:&str,cmd:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.command.read(cx).marked_range.is_some() {return;}
        if !self.work.command.focus_handle(cx).is_focused(w) && key!="escape" && !(key=="k" && cmd) {return;}
        let n=self.command_list(cx).len();
        let at=self.work.cursor;
        match key {
            "escape"|"k" if key=="escape" || cmd=>{
                self.menu=Menu::None;
                self.focus.focus(w,cx);
            }
            "enter"=>self.execute_command(at,w,cx),
            "up"|"down"|"home"|"end" if n>0=>{
                self.work.cursor=match key { "home"=>0, "end"=>n-1, "up"=>(at+n-1)%n, _=>(at+1)%n };
                self.work.commands.scroll_to_item(self.work.cursor);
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
        let key = |text: &'static str| center().h(px(interface::row_height(23.))).px(px(6.)).rounded(px(5.))
            .border_1().border_b_2().border_color(rgb(c.line)).bg(rgb(c.card)).child(label(text, 11., 520., c.muted));
        let title = row().w_full().flex_none().gap(px(9.)).pl(px(22.)).pr(px(16.)).pt(px(14.)).pb(px(12.))
            .child(icon("Grid2X2", 18., c.accent)).child(c.heading("전체 메뉴", 16., 740.)).child(grow())
            .child(explain(button(square("X", c), "close", c, cx, |s, w, cx| {
                s.menu = Menu::None;
                s.focus.focus(w, cx);
            }), "닫기", c));
        let focused = self.work.command.focus_handle(cx).is_focused(w);
        let field = row().h(px(interface::row_height(38.))).flex_none().mx(px(18.)).mb(px(10.)).px(px(12.)).gap(px(10.))
            .rounded(c.round(8.)).border_1().border_color(rgb(if focused { c.accent } else { c.edge })).bg(rgb(c.soft))
            .when(focused, |node| node.shadow(vec![BoxShadow {
                color: rgb(c.tint).into(), offset: Default::default(), blur_radius: px(0.), spread_radius: px(3.), inset: false,
            }]))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| s.work.command.focus_handle(cx).focus(w,cx)))
            .capture_action(cx.listener(|s, _: &input::Home, w, cx| s.command_key("home", false, w, cx)))
            .capture_action(cx.listener(|s, _: &input::End, w, cx| s.command_key("end", false, w, cx)))
            .child(icon("Search", 18., c.muted))
            .child(div().flex_1().min_w_0().child(self.work.command.clone()))
            .child(key(if cfg!(target_os = "macos") { "Cmd+K" } else { "Ctrl+K" }));
        let mut body = col().w(px((self.width - 40.).min(600.))).max_h(px((self.height * 0.76).min(680.)))
            .bg(rgb(c.card)).rounded(c.card_radius()).border_1().border_color(rgb(c.line))
            .shadow(c.floating_shadow()).overflow_hidden().occlude().child(title).child(field);
        if list.is_empty() {
            body = body.child(center().w_full().py(px(57.)).child(label("일치하는 메뉴가 없습니다", 13., 400., c.muted)));
        } else {
            let len = list.len();
            let height = interface::row_height(42.);
            let room = ((self.height * 0.76).min(680.) - 154. - 2. * (height - 42.)).max(height);
            let view = room.min(len as f32 * height + 14.);
            let gutter = if view < len as f32 * height + 14. { 22. } else { 12. };
            let mut items = col().size_full().pt(px(2.)).pb(px(12.)).pl(px(12.)).pr(px(gutter))
                .id("workspace-commands").overflow_y_scroll();
            // Results belong to the combobox. Only its input and the close
            // button are tab stops, even when all commands fit the window.
            for (i, action) in list.into_iter().enumerate() {
                let active = self.work.cursor == i;
                let ink = if active { c.accent } else { c.ink };
                let symbol = if active { c.accent } else { c.muted };
                let entry = row().w_full().flex_none().min_h(px(height)).py(px(8.)).gap(px(12.))
                    .pr(px(12.)).pl(px(9.)).rounded(c.round(8.))
                    .border_l(px(3.)).border_color(gpui::transparent_black())
                    .when(active, |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                    .child(icon(action.icon, 16., symbol))
                    .child(label(action.title, 13., if active { 700. } else { 540. }, ink)
                        .flex_1().min_w_0().whitespace_normal())
                    .child(label(action.group, 11., if active { 700. } else { 540. }, c.muted))
                    .child(icon("ChevronRight", 14., symbol));
                let pick = entry.id(("cmd", i)).cursor_pointer()
                    .when(!active, |n| n.hover(move |n| n.bg(rgb(c.hover))))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.execute_command(i, w, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }));
                items = items.child(pick);
            }
            body = body.child(col().w_full().h(px(view)).min_h_0()
                .child(self.scroll_region(items, &self.work.commands, 10, cx)));
        }
        body.child(row().w_full().flex_none().px(px(20.)).py(px(12.)).gap(px(6.)).bg(rgb(c.panel))
            .border_t_1().border_color(rgb(c.line)).rounded_b((c.card_radius() - px(1.)).max(px(0.)))
            .child(key("↑")).child(key("↓")).child(label("이동", 11., 400., c.muted))
            .child(key("Enter").ml(px(10.))).child(label("선택", 11., 400., c.muted))
            .child(key("Esc").ml(px(10.))).child(label("닫기", 11., 400., c.muted)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Library, Route, Tab, commands, tools};

    #[test]
    fn workspace_search_keeps_legacy_targets_and_order() {
        let lib = Library::default();
        let all = commands("", &lib);
        assert_eq!(all.len(), 34);
        assert!(matches!(all[0].action, Action::Tab(Tab::Folder)));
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

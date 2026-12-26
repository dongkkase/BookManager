use super::*;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone,Copy)]
enum Action {
    Tab(Tab),
    Tool(tools::Tool),
    Go(Route),
    File,
    Directory,
    Rename,
    Libraries,
    Refresh(usize),
    Undo,
    Cleanup,
    Move(bool),
    Search,
    Location,
    Index,
    Duplicates,
    Popup(Menu),
    Web(&'static str),
}

#[derive(Clone)]
struct Command {
    title:String,
    icon:&'static str,
    group:&'static str,
    action:Action,
}

impl Desk {
    pub(crate) fn shell_shortcut(&self,event:&KeyDownEvent,w:&Window)->bool {
        let m=event.keystroke.modifiers;
        !event.is_held && !event.prefer_character_input && !m.alt && !m.shift && m.platform!=m.control
            && self.menu==Menu::None && self.splash.is_none() && !self.pending && !self.work_busy()
            && !self.find.index.busy() && !self.saving_catalog && !self.lifting() && self.drag.is_none()
            && (self.keys.focused(w) || [&self.focus,&self.tree_focus,&self.calendar_focus,&self.letter_focus].into_iter().any(|h|h.is_focused(w)))
    }

    fn command_list(&self,cx:&App)->Vec<Command> {
        let mut commands=Vec::new();
        let query:String=self.work.command.read(cx).content.nfc().collect::<String>().to_lowercase();
        let mut add=|group:&'static str,icon:&'static str,text:&str,action:Action|{
            let translated=interface::tr(text);
            let target=format!("{group} {text} {} {translated}",interface::tr(group)).to_lowercase();
            if query.split_whitespace().all(|token|target.contains(token)) {
                commands.push(Command {group,icon,title:translated.into(),action});
            }
        };
        if self.lib.shared.is_some() && self.work.folder() {
            add("라이브러리","LibraryBig","라이브러리 설정",Action::Libraries);
            add("검사","Trash2","저장한 중복 검사 결과 비우기",Action::Popup(Menu::ClearDuplicates));
            if let Some(id)=self.browser.selection.active.and_then(|i|self.browser.entries.get(i)?.book(&self.lib)) {
                add("서재 파일","RefreshCw","선택한 파일 강제 업데이트",Action::Refresh(id));
            }
            add("서재 파일","Pencil","이름 바꾸기    ⇧ R",Action::Rename);
            add("서재 파일","Trash2","삭제 기록 정리",Action::Cleanup);
            if self.browser.selection.active.is_some() {
                add("서재 파일","FolderInput","라이브러리로 이동",Action::Move(false));
                add("서재 파일","Folders","책 제목으로 시리즈 분류",Action::Move(true));
            }
            add("서재 파일","RotateCcw","최근 이름 변경·이동 취소    ⌘ Z",Action::Undo);
        }
        for tab in ORDER.into_iter().filter(|t|t.available()) {
            add("작업 화면",tab.icon(),tab.name(),Action::Tab(tab));
        }
        for tool in tools::ACTIVE {add("파일 도구",tool.icon(),tool.title(),Action::Tool(tool));}
        for (icon,route) in [("LayoutDashboard",Route::Dashboard),("Folders",Route::Libraries),
            ("LibraryBig",Route::All),("Star",Route::Favorites),("Layers",Route::Collections),
            ("History",Route::Recent),("Clock3",Route::Added),("RefreshCw",Route::Updated),
            ("BookOpen",Route::Reading),("BookCheck",Route::Finished),("Bookmark",Route::Want),
            ("Users",Route::Authors),("NotebookPen",Route::Notes),("BookDashed",Route::Missing)] {
            add("모아보기",icon,route.title(&self.lib),Action::Go(route));
        }
        add("서재","Search","검색",Action::Search);
        add("서재","FolderSearch","경로로 이동",Action::Location);
        add("서재","BookOpen","책 열기",Action::File);
        add("서재","FolderOpen","로컬 폴더 열기",Action::Directory);
        add("서재","Database","서재 연결 관리",Action::Popup(Menu::Libraries));
        if self.lib.local && !self.lib.roots.is_empty() {
            add("검사","Database","내용 검색 인덱스",Action::Index);
        }
        if self.lib.local && !self.lib.registered().is_empty() {
            add("검사","FileCheck","서재 파일 연결 검사",Action::Popup(Menu::FileCheck));
            let home=self.browser.route==Route::Dashboard;
            if home || self.browser.entries.iter().any(|e|e.book(&self.lib).is_some()) {
                add("검사","FolderSearch",if home {"전체 도서 중복 검사"} else {"현재 목록 중복 검사"},Action::Duplicates);
            }
        }
        for (name,icon,menu) in [("환경 설정","Settings",Menu::Preferences),("화면 설정","Palette",Menu::Settings),("화면 꾸미기","Palette",Menu::Palette),
            ("단축키 및 사용방법","Keyboard",Menu::Help),("BookManager 정보","Info",Menu::About)] {
            add("설정 및 도움말",icon,name,Action::Popup(menu));
        }
        for (name,url) in [
            ("사용 설명서","https://github.com/dongkkase/BookManager/wiki"),
            ("버그 신고 및 건의","https://github.com/dongkkase/BookManager/issues"),
            ("Discord","https://discord.gg/DRVUbPewaV"),
            ("스타로 응원하기","https://github.com/dongkkase/BookManager"),
            ("개발자 후원하기","https://buymeacoffee.com/dongkkase"),
            ("Readive","https://dongkkase.github.io/BookManager/readive/"),
        ] {add("외부 링크","ArrowUpRight",name,Action::Web(url));}
        commands
    }

    fn execute_command(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(command)=self.command_list(cx).get(index).cloned() else {return;};
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        if !matches!(command.action,Action::Tab(_)|Action::Tool(_)|Action::Web(_)|Action::Popup(Menu::Help|Menu::About|Menu::Palette|Menu::Settings|Menu::Preferences)) {
            self.return_folder(w,cx);
        }
        match command.action {
            Action::Tab(t)=>self.select_tab(t,w,cx),
            Action::Tool(t)=>self.open_tool(t,vec![],w,cx),
            Action::Go(to)=>self.go(to,w,cx),
            Action::Popup(menu)=>self.pop(menu,w,cx),
            Action::Web(url)=>self.open_help_link(url,cx),
            Action::Libraries=>self.open_library_settings(w,cx),
            Action::Refresh(id)=>self.refresh_selected(id,w,cx),
            Action::Rename=>self.rename_selection(w,cx),
            Action::Move(series)=>{
                if let Some(&entry)=self.browser.selection.active.and_then(|i|self.browser.entries.get(i)) {
                    self.move_target(entry,series,w,cx);
                }
            }
            Action::Cleanup=>self.reconcile_deletions(w,cx),
            Action::Undo=>self.undo_files(w,cx),
            Action::File=>self.pick_book(w,cx),
            Action::Directory=>self.pick(w,cx),
            Action::Location=>self.edit_path(w,cx),
            Action::Search=>self.start_search(w,cx),
            Action::Index=>self.open_index(w,cx),
            Action::Duplicates=>self.duplicate_dialog(None,w,cx),
        }
    }

    pub fn command_focus(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.command.update(cx,|input,cx|input.reset(w,cx));
        self.work.command.focus_handle(cx).focus(w,cx);
        self.work.cursor=0;
        self.work.commands.scroll_to_item(0,ScrollStrategy::Top);
    }

    pub fn command_key(&mut self,key:&str,cmd:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.command.read(cx).marked_range.is_some() {return;}
        let n=self.command_list(cx).len();
        let at=self.work.cursor;
        match key {
            "escape"|"k" if key=="escape" || cmd=>{
                self.menu=Menu::None;
                self.focus.focus(w,cx);
            }
            "enter"=>self.execute_command(at,w,cx),
            "up"|"down" if n>0=>{
                self.work.cursor=if key=="up" {(at+n-1)%n} else {(at+1)%n};
                self.work.commands.scroll_to_item(self.work.cursor,ScrollStrategy::Nearest);
            }
            _=>return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub fn command_screen(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let list=self.command_list(cx);
        let mut body=col().w_full().p(px(7.)).gap(px(9.)).child(
            row().w_full().gap(px(9.)).px(px(11.)).h(px(40.)).rounded(px(8.)).border_1().border_color(rgb(c.accent))
                .child(icon("Search",16.,c.accent))
                .child(div().flex_1().min_w_0().child(self.work.command.clone()))
                .child(label(if cfg!(target_os="macos") {"⌘ K"} else {"Ctrl K"},11.,560.,c.muted)));
        if list.is_empty() {
            body=body.child(center().h(px(115.)).child(label("일치하는 화면이나 명령이 없습니다.",13.,540.,c.muted)));
        } else {
            let len=list.len();
            let items=uniform_list("workspace-commands",len,cx.processor(move |s,range:std::ops::Range<usize>,_,cx|{
                range.map(|i|{
                    let action=&list[i];
                    let active=s.work.cursor==i;
                    let ink=if active {c.accent} else {c.ink};
                    let entry=row().w_full().h(px(39.)).gap(px(10.)).px(px(11.)).rounded(px(7.))
                        .when(active,|n|n.bg(rgb(c.tint)))
                        .child(icon(action.icon,16.,ink)).child(line(action.title.clone(),13.5,590.,ink))
                        .child(grow()).child(label(action.group,11.,520.,c.muted));
                    div().child(button(entry,("cmd",i),c,cx,move |s,w,cx|s.execute_command(i,w,cx)))
                }).collect::<Vec<_>>()
            })).track_scroll(&self.work.commands).w_full().h(px((self.height-230.).min(429.).min(len as f32*39.)));
            body=body.child(items);
        }
        body.child(hairline(c.line)).child(row().w_full().child(label("↑ ↓   이동       Enter   열기       Esc   닫기",11.,540.,c.muted))
            .child(grow()).child(label(crate::interface::translated!("{}개",number(self.command_list(cx).len())),11.,550.,c.muted)))
    }
}

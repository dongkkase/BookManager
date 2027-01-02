//! File tools share one toolbar and one visible queue. Hiding the entire tab
//! retains the workspace. Changing tools goes through the leave check.
use super::*;
use std::collections::VecDeque;
mod catalog;
mod welcome;
mod layout;
pub(crate) use layout::ToolChoice;
mod targets;
mod covers;

pub(crate) fn google_images(query:&str)->anyhow::Result<Vec<covers::web::Hit>> {
    covers::web::Engine::Google.search(query,1)
}
mod optimizer;
mod tags;
mod epub;
mod cleaner;
mod writer;
mod receive;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Default,Clone,Copy,PartialEq,Eq,Debug)]
pub(super) enum Tool {
    #[default]
    Home,
    Names,
    Cover,
    Epub,
    Cleaner,
    Writer,
    RemoveTags,
    AddTags,
}

pub(super) const ACTIVE:[Tool;7]=[Tool::Cleaner,Tool::Writer,Tool::Names,Tool::Cover,Tool::Epub,Tool::RemoveTags,Tool::AddTags];
const SLOT:usize=3;

impl Tool {
    pub(super) fn title(self)->&'static str {
        match self {
            Self::Home=>"파일 도구",
            Self::Cleaner=>"텍본 정리기",
            Self::Writer=>"EPUB 제작",
            Self::Names=>"파일명 최적화",
            Self::RemoveTags=>"장르/태그 일괄 제거",
            Self::AddTags=>"장르/태그 일괄 추가",
            Self::Cover=>"표지 추가 및 교체",
            Self::Epub=>"EPUB 용량 최적화",
        }
    }

    pub(super) fn icon(self)->&'static str {
        match self {Self::Home=>"Wrench",Self::Cleaner=>"FileText",Self::Writer=>"BookOpen",Self::Names=>"FilePenLine",Self::Cover=>"ImageOutline",
            Self::Epub=>"SlidersHorizontal",Self::RemoveTags|Self::AddTags=>"Tags"}
    }

    fn cbz(self)->bool {matches!(self,Self::RemoveTags|Self::AddTags)}

    pub(super) fn accepts_files(self)->bool {self!=Self::Home}
}

const COVER_ADD_BUTTONS: [&str; 3] = ["취소", "기존 목록에 추가", "기존 목록 전체 비우고 추가"];
const COVER_ADD_MESSAGE: &str = "표지 작업 목록에 기존 파일이 있습니다. 폴더 탭에서 선택한 파일을 어떻게 추가할까요?";

struct Launch {
    tool:Tool,
    paths:Vec<PathBuf>,
    replace:bool,
    folder:bool,
}

pub(super) struct Bench {
    pub(super) current:Tool,
    queue:VecDeque<Launch>,
    choosing_covers: bool,
    receive:Option<(Batch,Option<PathBuf>)>,
    height:f32,
    welcome: ScrollHandle,
    file_actions: [FocusHandle; 3],
    covers:covers::Editor,
    optimizer:optimizer::Optimizer,
    tags:tags::Editor,
    epub:epub::Editor,
    cleaner:cleaner::Editor,
    writer:Box<writer::Editor>,
}

impl Bench {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        Self{current:Tool::Home,queue:VecDeque::new(),receive:None,choosing_covers:false,height:0.,welcome:ScrollHandle::new(),
            file_actions: std::array::from_fn(|_| cx.focus_handle()),
            covers:covers::Editor::new(cx),optimizer:optimizer::Optimizer::new(cx),tags:tags::Editor::new(cx),epub:epub::Editor::new(cx),cleaner:cleaner::Editor::new(cx),
            writer:Box::new(writer::Editor::new(cx))}
    }

    pub(super) fn guide_draft(&self,cx:&App)->bool {self.cleaner.dirty(cx) || self.writer.draft_for_guide()}

    pub(super) fn waiting_for_quit(&self,menu:Menu)->bool {self.writer.closing_for_quit(menu)}

    pub(super) fn waiting(&self)->bool {self.covers.busy() || self.optimizer.checking || self.cleaner.waiting() || self.writer.waiting()}

    pub(super) fn remap(&mut self,map:&crate::files::engine::Remap) {
        self.covers.remap(map);
        self.optimizer.remap(map);
        self.tags.remap(map);
        self.epub.remap(map);
        self.cleaner.remap(map);
        self.writer.remap(map);
    }
}

impl Desk {
    fn finish_tool_batch(&mut self, changed: bool, cancelled: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !changed { return; }
        // A stopped batch still needs to refresh the files already written.
        self.rescan(w, cx);
        if !cancelled { self.work_sound(); }
    }

    pub(super) fn tools_screen(&mut self,w:&Window,cx:&Context<Self>)->Div {
        match self.work.tools.current {
            Tool::Home => self.tool_catalog(w, cx),
            tool => self.controls(keyboard::Area::Toolbar, |s| match tool {
                Tool::Names => s.optimizer_workspace(w, cx),
                Tool::Cover => s.cover_workspace(w, cx),
                Tool::Epub => s.epub_workspace(w, cx),
                Tool::RemoveTags | Tool::AddTags => s.tag_workspace(w, cx),
                Tool::Writer => s.writer_workspace(w, cx),
                Tool::Cleaner => s.cleaner_workspace(w, cx),
                Tool::Home => unreachable!(),
            }),
        }
    }

    pub(super) fn tool_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.optimizer_tick(w, cx);
        self.cbz_tick(w, cx);
        if self.menu!=Menu::ToolReceive {self.work.tools.receive=None;}
        if !self.work.tools.choosing_covers && !self.work_busy() && !self.pending && !self.saving_catalog && !self.find.index.busy()
            && self.menu==Menu::None && let Some(launch)=self.work.tools.queue.pop_front() {
            self.launch_tool(launch,w,cx);
        }
        self.cover_tool_tick(w,cx);
        self.cover_drop_tick(w,cx);
        self.epub_tool_tick(w,cx);
        self.cleaner_tick(w,cx);
        self.writer_tick(w,cx);
    }

    pub(crate) fn tool_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.menu==Menu::TxtConfirm {return self.cleaner_key(event,w,cx);}
        if self.menu==Menu::Writer {return self.writer_key(event,w,cx);}
        if self.work.tab!=Tab::Tools {return false;}
        let key=event.keystroke.key.as_str();
        if self.menu == Menu::ToolReceive {
            if !event.is_held {
                match key {
                    "escape"=>self.dismiss_tool_menu(w,cx),
                    "enter"=>self.receive_choice(false,w,cx),
                    _=>{}
                }
            }
            cx.stop_propagation();
            return true;
        }
        match self.work.tools.current {
            Tool::Names=>self.optimizer_key(event,w,cx),
            Tool::RemoveTags|Tool::AddTags=>self.cbz_key(event,w,cx),
            Tool::Cover=>self.cover_tool_key(event,w,cx),
            Tool::Epub=>self.epub_key(event,w,cx),
            Tool::Cleaner=>self.cleaner_key(event,w,cx),
            Tool::Writer=>self.writer_key(event,w,cx),
            Tool::Home=>self.menu==Menu::None && !(key=="k" && (event.keystroke.modifiers.platform || event.keystroke.modifiers.control)),
        }
    }

    fn dismiss_tool_menu(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(crate) fn tool_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        if menu==Menu::ToolReceive {
            let c = self.c;
            let [cancel, append, replace] = COVER_ADD_BUTTONS;
            let action = |title, ink| outline(c).min_h(px(36.)).child(label(title, 12., 600., ink));
            return col().gap(px(20.)).p(px(10.))
                .child(label(COVER_ADD_MESSAGE, 13., 450., c.ink).whitespace_normal().line_height(px(interface::size(20.))))
                .child(row().justify_end().gap(px(8.)).flex_wrap()
                    .child(crate::style::primary_button(action(append, c.button).border_color(rgb(c.accent)),
                        "tool-append", c, cx, |s, w, cx| s.receive_choice(false, w, cx)))
                    .child(button(action(replace, c.ink), "tool-replace", c, cx, |s, w, cx| s.receive_choice(true, w, cx)))
                    .child(button(action(cancel, c.ink), "tool-cancel", c, cx, Self::dismiss_tool_menu)));
        }
        self.cover_tool_dialog(menu,cx)
    }
}

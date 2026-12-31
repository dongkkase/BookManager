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

struct Launch {
    tool:Tool,
    paths:Vec<PathBuf>,
    replace:bool,
    folder:bool,
}

pub(super) struct Bench {
    pub(super) current:Tool,
    queue:VecDeque<Launch>,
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
        Self{current:Tool::Home,queue:VecDeque::new(),receive:None,height:0.,welcome:ScrollHandle::new(),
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
        if self.menu!=Menu::ToolReceive {self.work.tools.receive=None;self.work.tools.optimizer.offer=None;self.work.tools.epub.offer=None;}
        if !self.work_busy() && !self.pending && !self.saving_catalog && !self.find.index.busy()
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
        let c=self.c;
        let names=self.work.tools.current==Tool::Names;
        let epub=self.work.tools.current==Tool::Epub;
        let n=if epub {self.work.tools.epub.count()} else if names {self.work.tools.optimizer.paths.len()} else {self.work.queues[SLOT].files.len()};
        let cancel=button(outline(c).child(label("취소",13.,590.,c.muted)),"tool-cancel",c,cx,Self::dismiss_tool_menu);
        let body=col().w_full().gap(px(12.)).p(px(10.));
        if menu==Menu::ToolReceive {
            let next=if epub {self.work.tools.epub.offer.as_ref().map_or(0,Vec::len)} else if names {self.work.tools.optimizer.offer.as_ref().map_or(0,Vec::len)} else {self.work.tools.receive.as_ref().map_or(0,|v|v.0.items.len())};
            return body.child(label(crate::interface::translated!("대상 {}개를 기존 목록에 추가할까요?",number(next)),14.,640.,c.ink))
                .child(line(crate::interface::translated!("현재 {}개 · 목록을 비워도 원본 파일은 유지됩니다.",number(n)),12.,510.,c.muted))
                .child(row().w_full().gap(px(8.)).mt(px(10.)).child(grow()).child(cancel)
                    .child(button(outline(c).child(label("전체 비우고 추가",12.5,600.,c.ink)),"tool-replace",c,cx,|s,w,cx|s.receive_choice(true,w,cx)))
                    .child(button(chip("Plus","추가",c),"tool-append",c,cx,|s,w,cx|s.receive_choice(false,w,cx))));
        }
        self.cover_tool_dialog(menu,cx)
    }
}

//! File tools share one toolbar and one visible queue. Hiding the entire tab
//! retains the workspace. Changing tools goes through the leave check.
use super::*;
use std::collections::VecDeque;
mod catalog;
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
        match self {Self::Home=>"Wrench",Self::Cleaner=>"FileText",Self::Writer=>"BookOpen",Self::Names=>"FilePenLine",Self::Cover=>"Image",
            Self::Epub=>"FileArchive",Self::RemoveTags=>"Tags",Self::AddTags=>"Plus"}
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
    leave:Option<Launch>,
    queue:VecDeque<Launch>,
    receive:Option<(Batch,Option<PathBuf>)>,
    width:f32,
    height:f32,
    covers:covers::Editor,
    optimizer:optimizer::Optimizer,
    tags:tags::Editor,
    epub:epub::Editor,
    cleaner:cleaner::Editor,
    writer:Box<writer::Editor>,
}

impl Bench {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        Self{current:Tool::Home,leave:None,queue:VecDeque::new(),receive:None,width:0.,height:0.,
            covers:covers::Editor::new(cx),optimizer:optimizer::Optimizer::new(cx),tags:tags::Editor::new(cx),epub:epub::Editor::new(cx),cleaner:cleaner::Editor::new(cx),
            writer:Box::new(writer::Editor::new(cx))}
    }

    pub(super) fn guide_draft(&self,cx:&App)->bool {self.cleaner.dirty(cx) || self.writer.draft_for_guide()}

    pub(super) fn waiting_for_quit(&self,menu:Menu)->bool {self.writer.closing_for_quit(menu)}

    pub(super) fn waiting(&self)->bool {self.covers.busy() || self.epub.loading() || self.cleaner.waiting() || self.writer.waiting()}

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
    pub(super) fn tools_screen(&self,cx:&Context<Self>)->Div {
        match self.work.tools.current {
            Tool::Home=>self.tool_catalog(cx),
            Tool::Names=>self.optimizer_workspace(cx),
            Tool::RemoveTags|Tool::AddTags=>self.tag_workspace(cx),
            Tool::Cover=>self.cover_workspace(cx),
            Tool::Epub=>self.epub_workspace(cx),
            Tool::Cleaner=>self.cleaner_workspace(cx),
            Tool::Writer=>self.writer_workspace(cx),
        }
    }

    pub(crate) fn resize_tool(&mut self,width:f32) {
        self.work.tools.width=width.clamp(195.,(self.width*0.44).max(195.));
    }

    pub(crate) fn resize_tool_height(&mut self,height:f32) {
        self.work.tools.height=height.clamp(178.,(self.height-382.).max(178.));
    }

    fn tool_width(&self)->f32 {
        let x=self.work.tools.width;
        if x==0. {(self.width*0.192).clamp(222.,330.)} else {x.min((self.width*0.44).max(195.))}
    }

    fn tool_divider(&self,cx:&Context<Self>)->impl IntoElement {
        let width=self.tool_width();
        let c=self.c;
        center().w(px(9.)).flex_none().h_full().id("tool-divider").cursor_col_resize()
            .hover(move |s|s.bg(rgb(c.tint))).child(div().w(px(2.)).h(px(32.)).rounded_full().bg(rgb(c.edge)))
            .on_mouse_down(MouseButton::Left,cx.listener(move |s,e:&MouseDownEvent,_,cx|{
                s.drag=Some(Drag::ToolWidth(f32::from(e.position.x),width));
                cx.stop_propagation();
            }))
    }

    pub(super) fn tool_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::ToolLeave {self.work.tools.leave=None;}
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
        if matches!(self.menu,Menu::ToolLeave|Menu::ToolReceive) {
            if !event.is_held {
                match key {
                    "escape"=>self.dismiss_tool_menu(w,cx),
                    "enter" if self.menu==Menu::ToolReceive=>self.receive_choice(false,w,cx),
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
        let mut body=col().w_full().gap(px(12.)).p(px(10.));
        if menu==Menu::ToolLeave {
            body=body.child(label("현재 작업 목록과 저장하지 않은 변경을 닫을까요?",14.,620.,c.ink))
                .child(line("다른 탭으로 이동하면 작업을 유지할 수 있습니다.",12.,520.,c.muted));
            return body.child(row().gap(px(8.)).mt(px(8.)).child(grow()).child(cancel)
                .child(button(chip("Check","닫기",c),"tool-leave",c,cx,Self::confirm_leave)));
        }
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

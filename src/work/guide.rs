//! The same guide opens in the release workspace and as a keyboard dialog.
use super::*;

use std::{cell::Cell,rc::Rc};
use view::{pill,paragraph};

mod help;
mod keys;
mod view;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Clone,Copy,PartialEq,Eq,Debug,Default)]
pub(super) enum Page {#[default] News, Keys, Support}

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
enum Action{
    Page(Page),Close,Search,Platform(bool),Topic(usize),Results,
    Manage,Shortcut,History,Question(usize),Follow(usize),Link(usize),Library,
}

const LINKS:[(&str,&str,&str);6]=[
    ("사용방법","Wiki","https://github.com/dongkkase/BookManager/wiki"),
    ("버그 신고 및 건의","Discord","https://discord.gg/DRVUbPewaV"),
    ("스타로 응원하기","GitHub","https://github.com/dongkkase/BookManager"),
    ("개발자 후원하기","Buy Me a Coffee","https://buymeacoffee.com/dongkkase"),
    ("Readive","Readive","https://dongkkase.github.io/BookManager/readive/"),
    ("이슈 목록","GitHub","https://github.com/dongkkase/BookManager/issues"),
];

pub(super) struct Guide {
    pub page:Page,
    search:Entity<TextInput>,
    last_query:String,
    reveal:Rc<Cell<Option<Action>>>,
    mac:bool,
    section:usize,
    expanded:[bool;9],
    highlight:Option<Action>,
    previous:Option<FocusHandle>,
    results:ScrollHandle,
    support:ScrollHandle,
}

impl Guide {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let search=cx.new(|cx|TextInput::new("기능 이름 또는 키 검색",cx));
        cx.observe(&search,|s,input,cx|{
            if s.guide_page()!=Page::Keys{return;}
            let g=&mut s.work.guide;
            if g.query_changed(&input.read(cx).content){
                g.results.set_offset(point(px(0.),px(0.)));
            }
            cx.notify();
        }).detach();
        let mut expanded=[false;9];
        expanded[0]=true;
        Self{page:Page::News,search,mac:cfg!(target_os="macos"),section:0,highlight:None,
            expanded,previous:None,results:ScrollHandle::new(),support:ScrollHandle::new(),last_query:String::new(),reveal:Default::default()}
    }

    fn query_changed(&mut self,query:&str)->bool{
        if self.last_query==query{return false;}
        query.clone_into(&mut self.last_query);
        true
    }

    fn order(&self,page:Page,dialog:bool)->Vec<Action> {
        let mut actions=if dialog {vec![]}else{vec![Action::Page(Page::News),Action::Page(Page::Keys),Action::Page(Page::Support)]};
        match page{
            Page::Keys=>{
                actions.extend([Action::Search,Action::Platform(true),Action::Platform(false)]);
                actions.extend((0..=keys::SECTIONS.len()).map(Action::Topic));
                actions.push(Action::Results);
            }
            Page::Support=>{
                actions.extend([Action::Manage,Action::Shortcut,Action::History]);
                for (i,&open) in self.expanded.iter().take(7).enumerate(){
                    actions.push(Action::Question(i));
                    if open{actions.push(Action::Follow(i));}
                }
                actions.extend([Action::Link(0),Action::Link(1),Action::Question(7),Action::Question(8)]);
                actions.extend((2..LINKS.len()).map(Action::Link));
                actions.push(Action::Library);
            }
            Page::News=>{}
        }
        if dialog {actions.push(Action::Close);}
        actions
    }
}

impl Desk {
    fn guide_page(&self)->Page{
        match self.menu{
            Menu::Help=>Page::Keys,Menu::About=>Page::Support,
            Menu::None if self.work.tab==Tab::Releases=>self.work.guide.page,
            _=>Page::News,
        }
    }

    // The dialog and the update tab share one text input and two scroll handles.
    // Do not mount a second instance over an already visible guide.
    pub(crate) fn show_inline_guide(&mut self,menu:Menu,w:&mut Window,cx:&mut Context<Self>)->bool{
        if self.work.tab!=Tab::Releases || self.work.guide.page==Page::News{return false;}
        let page=match menu{Menu::Help=>Page::Keys,Menu::About=>Page::Support,_=>return false};
        self.menu=Menu::None;
        self.work.guide.page=page;
        self.begin_guide(page,w,cx);
        true
    }

    pub(crate) fn open_guide(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.work.guide.previous=w.focused(cx);
        self.begin_guide(self.guide_page(),w,cx);
    }

    fn begin_guide(&mut self,page:Page,w:&mut Window,cx:&mut Context<Self>){
        let g=&mut self.work.guide;
        g.reveal.set(None);
        g.highlight=None;
        self.status=None;
        if page==Page::Keys{
            g.section=0;
            g.search.update(cx,|q,cx|q.reset(w,cx));
            g.results.set_offset(point(px(0.),px(0.)));
            self.focus_guide(Action::Search,w,cx);
        }else{
            g.support.set_offset(point(px(0.),px(0.)));
            self.focus_guide(Action::Manage,w,cx);
        }
    }

    fn focus_guide(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>){
        let g=&mut self.work.guide;
        g.highlight=Some(action);
        if action==Action::Search {g.search.focus_handle(cx).focus(w,cx);}
        else {self.focus.focus(w,cx);}
        cx.notify();
    }

    pub(crate) fn close_guide(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.work.guide.highlight=None;
        self.menu=Menu::None;
        if let Some(previous)=self.work.guide.previous.take(){previous.focus(w,cx);}
        else{self.focus.focus(w,cx);}
        cx.notify();
    }

    pub(crate) fn guide_scroll(&self)->ScrollHandle{
        if self.guide_page()==Page::Keys{self.work.guide.results.clone()}else{self.work.guide.support.clone()}
    }

    pub(in crate::work) fn can_follow_guide(&mut self,cx:&mut Context<Self>)->bool {
        if self.transfer_locked(){return false;}
        if self.work.metadata_draft() || self.work.tools.guide_draft(cx){
            self.message("편집 중인 내용을 먼저 저장하거나 정리한 뒤 이동하세요.",cx);
            return false;
        }
        true
    }

    fn guide_target(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>){
        if !self.can_follow_guide(cx){return;}
        let dialog=matches!(self.menu,Menu::About|Menu::Help);
        if let Action::Link(i)=action{
            if let Some((_,_,url))=LINKS.get(i){self.open_help_link(url,cx);}
            return;
        }
        let action=match action {
            Action::Shortcut=>Action::Page(Page::Keys),
            Action::History=>Action::Page(Page::News),
            other=>other,
        };
        if action==Action::Page(Page::Keys) && dialog{
            self.menu=Menu::Help;
            self.begin_guide(Page::Keys,w,cx);
            return;
        }
        if dialog{self.close_guide(w,cx);}
        self.work.guide.highlight=None;
        match action{
            Action::Follow(0)|Action::Manage=>{
                if self.lib.shared.is_some(){self.edit_libraries(None,false,w,cx);}
                else {self.pop(Menu::Libraries,w,cx);}
            }
            Action::Follow(1|3|4)=>self.return_folder(w,cx),
            Action::Follow(2)=>self.go(Route::Dashboard,w,cx),
            Action::Follow(5)=>self.select_tab(Tab::Organizer,w,cx),
            Action::Follow(6)=>self.select_tab(Tab::Renamer,w,cx),
            Action::Library=>self.go(Route::All,w,cx),
            Action::Page(next)=>{
                self.select_tab(Tab::Releases,w,cx);
                self.work.guide.page=next;
                if next!=Page::News{self.begin_guide(next,w,cx);}
            }
            _=>{}
        }
    }

    fn activate_guide(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>){
        if self.transfer_locked(){return;}
        self.focus_guide(action,w,cx);
        let g=&mut self.work.guide;
        match action{
            Action::Close=>self.close_guide(w,cx),
            Action::Search|Action::Results=>{}
            Action::Platform(mac)=>{g.mac=mac;g.results.set_offset(point(px(0.),px(0.)));}
            Action::Topic(i)=>{g.section=i;g.results.set_offset(point(px(0.),px(0.)));}
            Action::Question(i)=>{if let Some(item)=g.expanded.get_mut(i){*item = !*item;}}
            _=>self.guide_target(action,w,cx),
        }
        cx.notify();
    }

    pub(crate) fn guide_keys(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let page=self.guide_page();
        if page==Page::News{return false;}
        let g=&self.work.guide;
        let in_search=g.search.focus_handle(cx).is_focused(w);
        if event.prefer_character_input || (in_search && g.search.read(cx).marked_range.is_some()){return true;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let dialog=matches!(self.menu,Menu::Help|Menu::About);
        let cmd=mods.control || mods.platform;
        if mods.alt || (cmd && key!="f"){return dialog || in_search;}
        let current=g.highlight;
        match key{
            "escape" if dialog=>self.close_guide(w,cx),
            "escape" if in_search && !g.search.read(cx).content.is_empty()=>{
                let input=g.search.clone();
                input.update(cx,|q,cx|q.reset(w,cx));
            }
            "escape"=>{self.work.guide.page=Page::News;self.focus.focus(w,cx);}
            "f" if cmd && page==Page::Keys=>self.focus_guide(Action::Search,w,cx),
            "tab"=>{
                let items=g.order(page,dialog);
                let at=items.iter().position(|a|Some(*a)==current);
                let next=if mods.shift {at.unwrap_or(0)+items.len()-1}else{at.map_or(0,|n|n+1)};
                let target=items[next%items.len()];
                self.work.guide.reveal.set(Some(target));
                self.focus_guide(target,w,cx);
            }
            "enter" if in_search=>self.focus_guide(Action::Results,w,cx),
            "space"|"enter" if !in_search && current.is_some_and(|a|a!=Action::Results)=>{
                if !event.is_held && let Some(a)=current {self.activate_guide(a,w,cx);}
            }
            "up"|"down"|"pageup"|"pagedown"|"home"|"end"|"space" if !in_search=>{
                let scroll=self.guide_scroll();
                let max=f32::from(scroll.max_offset().y).max(0.);
                let step=(f32::from(scroll.bounds().size.height)-50.).max(60.);
                let pos=-f32::from(scroll.offset().y);
                let target=match key{"home"=>0.,"end"=>max,"up"=>pos-44.,"down"=>pos+44.,"pageup"=>pos-step,_=>pos+step};
                scroll.set_offset(point(px(0.),px(-target.clamp(0.,max))));
            }
            _=>return true,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

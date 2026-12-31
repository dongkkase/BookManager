//! The same guide opens in the release workspace and as a keyboard dialog.
use super::*;

use std::{cell::Cell,rc::Rc};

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
    Region,Manage,Shortcut,History,Question(usize),Follow(usize),Link(usize),
}

const LINKS:[(&str,&str,&str);2]=[
    ("사용방법","Wiki","https://github.com/dongkkase/BookManager/wiki"),
    ("버그 신고 및 건의","Discord","https://discord.gg/DRVUbPewaV"),

];

pub(super) struct Guide {
    pub page:Page,
    dialog:bool,
    search:Entity<TextInput>,
    last_query:String,
    reveal:Rc<Cell<Option<Action>>>,
    mac:bool,
    section:usize,
    expanded:[bool;9],
    highlight:Option<Action>,
    previous:Option<FocusHandle>,
    news_button: FocusHandle,
    topics:ScrollHandle,
    results:ScrollHandle,
    layout: std::cell::RefCell<keys::layout::Layout>,
    support:ScrollHandle,
    link_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Guide {
    pub(super) fn new(dialog:bool,cx:&mut Context<Desk>)->Self {
        let search=cx.new(|cx|TextInput::menu_search("기능 이름 또는 키 검색",cx));
        cx.observe(&search,move|s,input,cx|{
            let g=if dialog {&mut s.work.guide_dialog}else{&mut s.work.guide};
            if g.query_changed(&input.read(cx).content){
                g.results.set_offset(point(px(0.),px(0.)));
            }
            cx.notify();
        }).detach();
        let mut expanded=[false;9];
        expanded[0]=true;
        Self{page:Page::News,dialog,search,mac:cfg!(target_os="macos"),section:0,highlight:None,
            news_button: cx.focus_handle().tab_stop(true),
            layout: Default::default(), link_bounds: Default::default(), expanded,previous:None,topics:ScrollHandle::new(),results:ScrollHandle::new(),support:ScrollHandle::new(),last_query:String::new(),reveal:Default::default()}
    }

    fn query_changed(&mut self,query:&str)->bool{
        if self.last_query==query{return false;}
        query.clone_into(&mut self.last_query);
        true
    }

    fn order(&self,page:Page,dialog:bool)->Vec<Action> {
        let mut actions=if dialog {vec![Action::Close]}else{vec![Action::Page(Page::News),Action::Page(Page::Keys),Action::Page(Page::Support)]};
        match page{
            Page::Keys=>{
                actions.extend([Action::Search,Action::Platform(true),Action::Platform(false)]);
                actions.extend((0..=keys::SECTIONS.len()).map(Action::Topic));
                actions.push(Action::Results);
            }
            Page::Support=>{
                actions.extend([Action::Region,Action::Manage,Action::Shortcut,Action::History]);
                for (i,&open) in self.expanded.iter().take(7).enumerate(){
                    actions.push(Action::Question(i));
                    if open{actions.push(Action::Follow(i));}
                }
                actions.extend([Action::Link(0),Action::Link(1),Action::Question(7),Action::Question(8)]);
                actions.extend((0..shell::support::ACTIONS.len()).map(|i| Action::Link(i + LINKS.len())));
            }
            Page::News=>{}
        }
        actions
    }
}

impl Desk {
    pub(crate) fn support_in_guide(&self) -> bool {
        self.guide_page() == Page::Support
    }

    pub(crate) fn guide_support_focus(&self) -> Option<usize> {
        if let Some(Action::Link(i)) = self.active_guide().highlight {
            i.checked_sub(LINKS.len())
        } else { None }
    }

    pub(crate) fn guide_support_hint(&self, w: &Window) -> Option<Anchored> {
        let action = shell::support::ACTIONS.get(self.guide_support_focus()?)?;
        let g = self.active_guide();
        let bounds = g.link_bounds.get()?;
        if !g.support.bounds().contains(&bounds.center()) { return None; }
        Some(placed_tooltip(bounds, action.hint().into(), self.c, w))
    }

    pub(crate) fn guide_support_button(&self, dialog: bool, i: usize, item: Div, cx: &Context<Self>) -> Stateful<Div> {
        let guide = if dialog { &self.work.guide_dialog } else { &self.work.guide };
        let action = Action::Link(i + LINKS.len());
        let item = item.when(guide.highlight == Some(action), |node| {
            // The guide keeps a single focus handle. Measure the active link
            // after revealing it, including after horizontal scrolling.
            let anchor = guide.link_bounds.clone();
            let entity = cx.entity_id();
            node.child(canvas(move |bounds, w, _| {
                if anchor.replace(Some(bounds)) != Some(bounds) {
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            }, |_, _, _, _| {}).absolute().inset_0())
        });
        self.guide_button(guide, action, 70 + LINKS.len() + i, item, cx)
    }

    fn guide_page(&self)->Page{
        match self.menu{
            Menu::Help=>Page::Keys,Menu::About=>Page::Support,
            Menu::None if self.work.tab==Tab::Releases=>self.work.guide.page,
            _=>Page::News,
        }
    }

    // The update page remains mounted while the header opens the modal guide.
    fn active_guide(&self) -> &Guide {
        if matches!(self.menu,Menu::Help|Menu::About) {&self.work.guide_dialog} else {&self.work.guide}
    }

    fn active_guide_mut(&mut self) -> &mut Guide {
        if matches!(self.menu,Menu::Help|Menu::About) {&mut self.work.guide_dialog} else {&mut self.work.guide}
    }

    pub(crate) fn open_guide(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.work.guide_dialog.previous=w.focused(cx);
        self.begin_guide(self.guide_page(),w,cx);
    }

    fn begin_guide(&mut self,page:Page,w:&mut Window,cx:&mut Context<Self>){
        self.status=None;
        let g=self.active_guide_mut();
        g.reveal.set(None);
        g.highlight=None;
        g.page=page;
        if page==Page::Keys{
            g.section=0;
            g.mac=cfg!(target_os="macos");
            g.last_query.clear();
            g.topics.set_offset(Default::default());
            g.search.update(cx,|q,cx|q.reset(w,cx));
            g.results.set_offset(point(px(0.),px(0.)));
            self.focus_guide(if self.menu==Menu::Help {Action::Search}else{Action::Page(page)},w,cx);
        }else{
            g.expanded.fill(false);
            g.expanded[0]=true;
            g.support.set_offset(point(px(0.),px(0.)));
            self.focus_guide(if self.menu==Menu::About {Action::Close}else{Action::Page(page)},w,cx);
        }
    }

    fn focus_guide(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>){
        if self.active_guide().highlight != Some(action) {
            self.keys.hints = Default::default();
            self.active_guide().link_bounds.set(None);
        }
        let g=self.active_guide_mut();
        g.highlight=Some(action);
        if action==Action::Search {g.search.focus_handle(cx).focus(w,cx);}
        else {self.focus.focus(w,cx);}
        cx.notify();
    }

    pub(crate) fn close_guide(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.work.guide_dialog.highlight=None;
        self.work.guide_dialog.layout.take();
        self.menu=Menu::None;
        if let Some(previous)=self.work.guide_dialog.previous.take(){previous.focus(w,cx);}
        else{self.focus.focus(w,cx);}
        cx.notify();
    }

    pub(crate) fn guide_topics(&self)->ScrollHandle {self.active_guide().topics.clone()}

    pub(crate) fn guide_scroll(&self)->ScrollHandle{
        let g=self.active_guide();
        if self.guide_page()==Page::Keys{g.results.clone()}else{g.support.clone()}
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
        let dialog=matches!(self.menu,Menu::About|Menu::Help);
        if let Action::Link(i)=action{
            if dialog && i < LINKS.len() { self.close_guide(w, cx); }
            if let Some((_, _, url)) = LINKS.get(i) {
                self.open_help_link(url, cx);
            } else if let Some(action) = shell::support::ACTIONS.get(i - LINKS.len()) {
                self.open_help_link(action.url, cx);
            }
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
        if !dialog && self.work.tab == Tab::Releases && action == Action::Page(self.work.guide.page) {
            // Clicking an already selected section preserves its search, topic and scroll.
            if self.work.guide.page == Page::News {
                self.work.guide.highlight = None;
                self.work.guide.news_button.focus(w, cx);
            }
            return;
        }
        if !self.can_follow_guide(cx){return;}
        if dialog{self.close_guide(w,cx);}
        self.work.guide.highlight=None;
        match action{
            Action::Follow(0)|Action::Manage=>{
                self.open_library_settings(w,cx);
            }
            Action::Follow(1|3|4)=>self.return_folder(w,cx),
            Action::Follow(2)=>self.go(Route::Dashboard,w,cx),
            Action::Follow(5)=>self.select_tab(Tab::Organizer,w,cx),
            Action::Follow(6)=>self.select_tab(Tab::Renamer,w,cx),
            Action::Page(next)=>{
                self.select_tab(Tab::Releases,w,cx);
                self.work.guide.page=next;
                if next == Page::News {
                    self.work.guide.news_button.focus(w, cx);
                } else {
                    self.begin_guide(next, w, cx);
                }
            }
            _=>{}
        }
    }

    fn activate_guide(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>){
        if self.transfer_locked(){return;}
        self.focus_guide(action,w,cx);
        let g=self.active_guide_mut();
        match action{
            Action::Close=>self.close_guide(w,cx),
            Action::Search|Action::Region|Action::Results=>{}
            Action::Platform(mac)=>if mac!=g.mac{g.mac=mac;g.results.set_offset(point(px(0.),px(0.)));}
            Action::Topic(i)=>if i!=g.section{g.section=i;g.results.set_offset(point(px(0.),px(0.)));}
            Action::Question(i)=>{if let Some(item)=g.expanded.get_mut(i){*item = !*item;}}
            _=>self.guide_target(action,w,cx),
        }
        cx.notify();
    }

    pub(crate) fn enter_embedded_guide(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let g = &self.work.guide;
        let target = if reverse {
            g.order(g.page, false).last().copied().unwrap_or(Action::Page(Page::News))
        } else { Action::Page(Page::News) };
        g.reveal.set(Some(target));
        self.focus_guide(target, w, cx);
    }

    pub(crate) fn clear_guide_highlight(&mut self) {
        let g = &mut self.work.guide;
        g.highlight = None;
        g.reveal.set(None);
        g.link_bounds.set(None);
    }

    pub(crate) fn guide_keys(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let page=self.guide_page();
        if page==Page::News{return false;}
        let g=self.active_guide();
        let in_search=g.search.focus_handle(cx).is_focused(w);
        if event.prefer_character_input || (in_search && g.search.read(cx).marked_range.is_some()){return true;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let dialog=matches!(self.menu,Menu::Help|Menu::About);
        let cmd=mods.control || mods.platform;
        if mods.alt || (cmd && key!="f"){return dialog || in_search;}
        if !dialog && self.keys.focused(w) && !(cmd && key == "f") { return false; }
        let current=g.highlight;
        match key{
            "escape" if dialog=>self.close_guide(w,cx),
            "escape" if in_search && !g.search.read(cx).content.is_empty()=>{
                let input=g.search.clone();
                input.update(cx,|q,cx|q.reset(w,cx));
            }
            "escape" => return true,
            "f" if cmd && page==Page::Keys=>self.focus_guide(Action::Search,w,cx),
            "tab"=>{
                let items=g.order(page,dialog);
                // The legacy dialog trap treats native summary elements as
                // outside its button list. The embedded page uses DOM order.
                let at=if dialog && matches!(current, Some(Action::Question(_))) {
                    None
                } else { items.iter().position(|a|Some(*a)==current) };
                if !dialog && (mods.shift && at == Some(0) || !mods.shift && at == Some(items.len() - 1)) {
                    self.clear_guide_highlight();
                    self.focus_beside_guide(mods.shift, w, cx);
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
                let next=if mods.shift {at.unwrap_or(0)+items.len()-1}else{at.map_or(0,|n|n+1)};
                let target=items[next%items.len()];
                g.reveal.set(Some(target));
                self.focus_guide(target,w,cx);
            }
            "space"|"enter" if !in_search && current.is_some_and(|a|!matches!(a,Action::Region|Action::Results))=>{
                if !event.is_held && let Some(a)=current {self.activate_guide(a,w,cx);}
            }
            "left"|"right"|"up"|"down"|"pageup"|"pagedown"|"home"|"end"|"space" if !in_search=>{
                let inside = match page {
                    Page::Keys => current == Some(Action::Results),
                    Page::Support => matches!(current, Some(Action::Region | Action::Manage | Action::Shortcut |
                        Action::History | Action::Question(_) | Action::Follow(_) | Action::Link(_))),
                    Page::News => false,
                };
                if !inside { return true; }
                let scroll=self.guide_scroll();
                let mut offset = scroll.offset();
                let max = scroll.max_offset();
                let step = crate::keyboard::page_step(scroll.bounds().size.height);
                match key {
                    "left" | "right" if page != Page::Support || max.x == px(0.) => return true,
                    "left" => offset.x += px(40.),
                    "right" => offset.x -= px(40.),
                    "home" => offset.y = px(0.),
                    "end" => offset.y = -max.y,
                    "up" => offset.y += px(40.),
                    "down" => offset.y -= px(40.),
                    "pageup" => offset.y += step,
                    "space" if mods.shift => offset.y += step,
                    _ => offset.y -= step,
                }
                scroll.set_offset(point(offset.x.clamp(-max.x, px(0.)), offset.y.clamp(-max.y, px(0.))));
            }
            _=>return true,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

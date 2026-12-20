use super::*;
use crate::{cleaner as txt,manuscript::{Manuscript,Signal,QUOTES},work::panel::check};
use std::{ops::Range,rc::Rc};
use anyhow::{Result,ensure};
use ropey::Rope;

mod actions;
mod search;
mod review;
mod panel;
mod dialogs;
mod symbols;
#[cfg(feature="visual-checks")]
mod probe;

enum Request {
    Open(PathBuf),
    Reanalyze(txt::Options),
    Home,
    Close,
}

struct Session {
    file:txt::Source,
    docs:[Entity<Manuscript>;2],
    changes:Vec<txt::Change>,
    count:usize,
    protected:usize,
    review:txt::Review,
    manual:bool,
    cursor:Option<usize>,
    quote:bool,
    filter:Option<txt::Kind>,
    visible:Rc<Vec<usize>>,
    scroll:UniformListScrollHandle,
}

impl Session {
    fn filter(&mut self) {
        self.cursor=None;
        self.scroll=UniformListScrollHandle::new();
        self.visible=Rc::new(if self.quote {(0..self.review.issues.len()).collect()} else {
            self.changes.iter().enumerate().filter(|(_,r)|self.filter.is_none_or(|k|r.kind==k)).map(|(i,_)|i).collect()
        });
    }
    fn highlight(&self,cx:&mut Context<Desk>) {
        let ranges=self.review.issues.iter().map(|i|i.range.clone()).collect();
        self.docs[1].update(cx,|m,cx|m.issues(ranges,cx));
    }
}

pub(super) struct Editor {
    prefs:txt::Preferences,
    loaded:bool,
    name:Entity<TextInput>,
    backup:bool,
    sync:bool,
    session:Option<Session>,
    pending:Option<Request>,
    review:Option<Arc<AtomicBool>>,
    inspect:bool,
    searches:[search::Search;2],
    replace:bool,
    symbols:symbols::Picker,
    status:String,
    find_focus:FocusHandle,
}

fn stop(token:&mut Option<Arc<AtomicBool>>) {
    if let Some(old)=token.take() {old.store(true,Ordering::Release);}
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let name=cx.new(|cx|TextInput::new("설정 이름 (1~40자)",cx));
        cx.observe(&name,|_,_,cx|cx.notify()).detach();
        Self{prefs:txt::Preferences::default(),loaded:false,name,backup:true,sync:true,session:None,pending:None,
            review:None,inspect:false,searches:std::array::from_fn(|_|search::Search::new(cx)),replace:false,
            symbols:symbols::Picker::new(cx),status:String::new(),find_focus:cx.focus_handle()}
    }
    pub(super) fn active(&self)->bool {self.session.is_some()}
    pub(super) fn waiting(&self)->bool {self.inspect || self.review.is_some() || self.searches.iter().any(search::Search::busy)}
    pub(super) fn dirty(&self,cx:&App)->bool {self.session.as_ref().is_some_and(|s|s.docs[1].read(cx).dirty())}
    fn doc(&self,i:usize)->Option<Entity<Manuscript>> {self.session.as_ref().map(|s|s.docs[i].clone())}

    pub(super) fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        stop(&mut self.review);
        self.inspect=false;
        self.session=None;
        self.pending=None;
        self.status.clear();
        self.replace=false;
        for f in &mut self.searches {f.clear(w,cx);}
    }
    pub(super) fn remap(&mut self,map:&crate::files::engine::Remap) {
        if let Some(s)=&mut self.session {map.update(&mut s.file.path);}
        for item in &mut self.prefs.recent {map.update(&mut item.file_path);}
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        stop(&mut self.review);
        for f in &mut self.searches {f.abort();}
    }
}

impl Desk {
    fn txt(&self)->&Editor {&self.work.tools.cleaner}
    fn txt_mut(&mut self)->&mut Editor {&mut self.work.tools.cleaner}

    pub(super) fn cleaner_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::TxtConfirm {self.txt_mut().pending=None;}
        if self.work.tools.current!=Tool::Cleaner || self.work_busy() {return;}
        if !self.txt().loaded && !self.pending && !self.saving_catalog && !self.find.index.busy() {
            self.load_cleaner_prefs(w,cx);
            return;
        }
        if self.txt().inspect {self.inspect_txt(cx);}
        for i in 0..2 {self.txt_search_tick(i,w,cx);}
    }

    pub(crate) fn confirm_text_quit(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        if !self.txt().dirty(cx) {return false;}
        self.txt_mut().pending=Some(Request::Close);
        self.menu=Menu::TxtConfirm;
        self.focus.focus(w,cx);
        cx.notify();
        true
    }
}

fn hint(value:impl crate::interface::Caption,c:Colors)->Div {
    div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(c.muted)).child(value.caption())
}

fn toggle(on:bool,title:impl crate::interface::Caption,c:Colors)->Div {
    outline(c).px(px(7.)).h(px(26.)).rounded(px(6.))
        .when(on,|d|d.bg(rgb(mix(c.good,c.card,0.9))).border_color(rgb(mix(c.good,c.card,0.6))))
        .child(label(title,11.5,600.,if on {c.good} else {c.ink}))
}

struct Tip(String,Colors);

impl Render for Tip {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        card(self.1).max_w(px(342.)).p(px(9.)).child(hint(self.0.clone(),self.1))
    }
}

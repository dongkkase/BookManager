use super::*;
use crate::{cleaner as txt,manuscript::{Manuscript,Signal,QUOTES}};
use std::{ops::Range,rc::Rc};
use anyhow::{Result,ensure};
use ropey::Rope;

mod actions;
mod search;
mod review;
mod panel;
mod rules;
mod dialogs;
mod find;
mod symbols;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Clone, Copy)]
enum PresetAction { Keep, Load, Reset }

struct PresetMessage {
    text: &'static str,
    name: SharedString,
    error: bool,
}

enum Request {
    Open(PathBuf),
    Reanalyze(txt::Options, PresetAction),
    Home,
    Switch(Launch),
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
    cursor: [usize; 2],
    quote: bool,
}

impl Session {
    fn active_index(&self) -> usize { self.cursor[usize::from(self.quote)] }
    fn items(&self) -> usize { if self.quote { self.review.issues.len() } else { self.changes.len() } }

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
    presets: bool,
    preset: Option<usize>,
    preset_status: Option<PresetMessage>,
    scroll: [ScrollHandle; 7],
    search_focus: Option<(usize, usize)>,
    search_button: Option<(usize, usize)>,
    focused: Option<usize>,
    session:Option<Session>,
    pending:Option<Request>,
    asking: bool,
    review:Option<Arc<AtomicBool>>,
    inspect:bool,
    searches:[search::Search;2],
    replace:bool,
    dialog_replace: bool,
    symbols:symbols::Picker,
    status:String,
}

fn stop(token:&mut Option<Arc<AtomicBool>>) {
    if let Some(old)=token.take() {old.store(true,Ordering::Release);}
}

impl Editor {
    pub(super) fn new(cx:&mut Context<Desk>)->Self {
        let name = cx.new(|cx| {
            let mut input = TextInput::new("설정 이름", cx);
            input.max_length = Some(40);
            input
        });
        cx.observe(&name,|_,_,cx|cx.notify()).detach();
        Self{prefs:txt::Preferences::default(),loaded:false,name,backup:true,presets:false,preset:None,preset_status:None,
            scroll:std::array::from_fn(|_| ScrollHandle::new()),focused:None,search_focus:None,search_button:None,session:None,pending:None,asking:false,
            review:None,inspect:false,searches:std::array::from_fn(|_|search::Search::new(cx)),replace:true,dialog_replace:true,
            symbols:symbols::Picker::new(cx),status:String::new()}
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
        self.asking=false;
        self.status.clear();
        self.replace = true;
        self.presets = false;
        self.preset = None;
        self.preset_status = None;
        self.name.update(cx, |input, cx| input.set("", w, cx));
        self.scroll = std::array::from_fn(|_| ScrollHandle::new());
        self.focused = None;
        self.search_focus = None;
        self.search_button = None;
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
    pub(crate) fn cleaner_scroll(&self, index: usize) -> &ScrollHandle { &self.txt().scroll[index - 24] }

    pub(crate) fn cleaning_text(&self) -> bool {
        self.work.tab == Tab::Tools && self.work.tools.current == Tool::Cleaner && self.txt().active()
    }

    fn txt(&self)->&Editor {&self.work.tools.cleaner}
    fn txt_mut(&mut self)->&mut Editor {&mut self.work.tools.cleaner}

    pub(super) fn cleaner_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::TxtConfirm {self.txt_mut().pending=None;}
        if self.work.tools.current!=Tool::Cleaner || self.work_busy() {return;}
        if !self.txt().loaded && !self.pending && !self.saving_catalog && !self.find.index.busy() {
            self.load_cleaner_prefs(w,cx);
            return;
        }
        self.txt_mut().focused = self.txt().session.as_ref().and_then(|s| s.docs.iter().position(|doc| doc.focus_handle(cx).is_focused(w)));
        if self.txt().preset_status.as_ref().is_some_and(|status| status.name != self.txt().name.read(cx).content) {
            self.txt_mut().preset_status = None;
        }
        self.txt_mut().search_button = self.focused_cleaner_row(w);
        self.txt_mut().search_focus = self.txt().searches.iter().enumerate().find_map(|(i, f)| {
            [&f.term, &f.fill].into_iter().position(|field| field.focus_handle(cx).is_focused(w)).map(|j| (i, j))
        });
        if self.txt().inspect {self.inspect_txt(cx);}
        for i in 0..2 {self.txt_search_tick(i,w,cx);}
    }

    pub(in crate::work::tools) fn switch_from_txt(&mut self, launch: Launch, w: &mut Window, cx: &mut Context<Self>) {
        self.request_txt(Request::Switch(launch), w, cx);
    }

    pub(crate) fn confirm_text_quit(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.txt().asking { return true; }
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

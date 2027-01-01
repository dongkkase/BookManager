//! Virtual GPUI editor shared by the local file tools.
use gpui::{App,Bounds,ClipboardItem,Context,CursorStyle,Div,ElementId,ElementInputHandler,Entity,
    EntityInputHandler,EventEmitter,FocusHandle,Focusable,GlobalElementId,InspectorElementId,KeyDownEvent,LayoutId,
    MouseButton,MouseDownEvent,MouseMoveEvent,MouseUpEvent,Pixels,Point,ScrollEvent,SharedString,Style,TextAlign,
    TextRun,UTF16Selection,Window,WrappedLine,ShapedLine,div,fill,point,prelude::*,px,relative,rgb,rgba,size};
use ropey::Rope;
use std::{ops::Range,rc::Rc};
use crate::style::{Colors,row,center,label};
mod document;
mod code;
pub(crate) use code::CodeState;
mod chapter;
pub(crate) use chapter::ChapterPosition;
mod layout;
mod paint;
pub(crate) use paint::divider;
mod paper;
mod sheet;
pub(crate) use paper::register_font;
mod picture;
mod video;
mod insertion;
mod typeset;
mod ime;
mod actions;
mod quotes;
mod reorder;
#[cfg(test)]
mod tests;
use document::Document;
pub(crate) use document::Edit;
use layout::{Layout,Jump,STEP};

pub(crate) const QUOTES:[(char,char);6]=[('"','"'),('\'','\''),('“','”'),('‘','’'),('「','」'),('『','』')];
pub(crate) const CLEANER_QUOTES: [usize; 6] = [2, 3, 0, 1, 4, 5];

fn pair(c:char)->Option<(char,char)> {
    match c {
        '('=>Some(('(',')')),'{'=>Some(('{','}')),'['=>Some(('[',']')),
        _=>QUOTES.iter().copied().find(|&(open,_)|open==c),
    }
}

pub(crate) struct Revision {
    pub edit:Edit,
    pub text:Rope,
    pub range:Range<usize>,
    pub composing:bool,
    pub pair:Option<(char,char)>,
}

#[derive(Clone,Copy)]
pub(crate) enum Quick {Mark(&'static str),Color(bool),Marker,Paragraph,Clear,Footnote,Caption(usize,Point<Pixels>),Video{at:usize,open:bool}}
pub(crate) enum Signal {
    Edited(Edit),Revision(Revision),History(bool),Quick(Quick),Committed,Scroll(f64),Limit,
    Paste(Range<usize>,crate::writer::selection::Fragment),
    Resize(usize,usize,usize),Scale(usize,f32,f32),
    Element(usize,crate::writer::elements::Change),
}
impl EventEmitter<Signal> for Manuscript {}

#[derive(Clone,Copy)]
enum Drag {Text(crate::input::SelectionDrag),Bar(Pixels),Column{at:usize,col:usize,start:Pixels,width:Pixels},Block(reorder::Move),Image(picture::Grip),Video(video::Hit)}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextStyle {
    Numbered,
    Cleaner,
    Preview,
}

pub(crate) struct Manuscript {
    focus:FocusHandle,
    doc:Document,
    locked:bool,
    layout:Rc<Layout>,
    staged_sheet: std::cell::RefCell<std::rc::Weak<Layout>>,
    jump:Jump,
    delta:Pixels,
    wheel_motion:crate::style::scroll::Wheel,
    sync:bool,
    drag:Option<Drag>,
    handle:Option<usize>,
    hovered_block: Option<usize>,
    grip_focus: FocusHandle,
    column:Option<Pixels>,
    floating:bool,
    automated: bool,
    selection_visible: bool,
    whole_chapter: bool,
    matches:Rc<Vec<Range<usize>>>,
    issues:Rc<Vec<Range<usize>>>,
    dark:bool,
    navigation:Option<chapter::Navigation>,
    code:Option<crate::writer::css::Code>,
    author:bool,
    text_style: TextStyle,
    over_scrollbar: bool,
    escape_tab:bool,
    at_divider:bool,
    over_video:Option<video::Hit>,
    page:Option<paper::Page>,
    sheet:Option<sheet::Sheet>,
    paired:Option<(char,char)>,
}

impl Focusable for Manuscript {
    fn focus_handle(&self,_:&App)->FocusHandle {self.focus.clone()}
}

impl Manuscript {
    pub fn new(text:Rope,locked:bool,dirty:bool,cx:&mut Context<Self>)->Self {
        Self{focus:cx.focus_handle(),doc:Document::new(text,dirty),locked,layout:Rc::default(),staged_sheet:Default::default(),
            jump:Jump::None,delta:px(0.),wheel_motion:Default::default(),sync:false,drag:None,handle:None,hovered_block:None,grip_focus:cx.focus_handle().tab_stop(true),column:None,floating:false,automated:false,selection_visible:true,whole_chapter:false,
            matches:Rc::default(),issues:Rc::default(),dark:false,navigation:None,code:None,author:false,text_style:TextStyle::Numbered,over_scrollbar:false,escape_tab:false,at_divider:false,over_video:None,page:None,sheet:None,paired:None}
    }
    fn line_step(&self) -> Pixels {
        match self.text_style {
            TextStyle::Cleaner => px(crate::interface::size(13.) * 1.75),
            TextStyle::Preview => px(crate::interface::size(13.) * 1.55),
            TextStyle::Numbered if self.code.is_some() => px(crate::style::leading(crate::interface::size(13.), 1.7)),
            TextStyle::Numbered => px(STEP),
        }
    }

    pub(crate) fn cleaner(text: Rope, locked: bool, dirty: bool, automated: bool, cx: &mut Context<Self>) -> Self {
        Self { text_style: TextStyle::Cleaner, automated, focus: cx.focus_handle().tab_stop(true), ..Self::new(text, locked, dirty, cx) }
    }

    pub(crate) fn text_preview(text: Rope, cx: &mut Context<Self>) -> Self {
        Self { text_style: TextStyle::Preview, focus: cx.focus_handle().tab_stop(true), ..Self::new(text, true, false, cx) }
    }

    pub(crate) fn viewport(&self) -> Bounds<Pixels> {
        self.layout.bounds
    }
    fn is_template(&self) -> bool {
        self.page.is_some() && self.sheet.is_none()
    }

    pub fn template(cx: &mut Context<Self>) -> Self {
        Self { focus: cx.focus_handle().tab_stop(true), ..Self::author(cx) }
    }
    pub fn author(cx:&mut Context<Self>)->Self {
        Self{author:true,..Self::new(Rope::new(),false,false,cx)}
    }
    pub fn load(&mut self,text:Rope,selection:Range<usize>,w:&mut Window,cx:&mut Context<Self>) {
        self.doc=Document::new(text,false);
        self.escape_tab = false;
        if self.code.is_some() { self.doc.max_utf16 = Some(100_000); }
        self.drag=None;
        self.handle=None;
        self.hovered_block = None;
        self.layout=Rc::default();
        *self.staged_sheet.get_mut() = std::rc::Weak::new();
        self.over_video=None;
        self.paired=None;
        self.matches=Rc::default();
        self.issues=Rc::default();
        self.parse_code();
        self.show(selection,false,w,cx);
        w.notify_text_input_changed(&self.focus);
    }
    pub fn read_only(&mut self,locked:bool) {self.locked=locked;}
    #[cfg(feature="visual-checks")]
    pub(crate) fn position_check(&self)->Option<bool> {
        let end=self.text().len_bytes();
        if end==0 || end>1024 || self.layout.parts.is_empty() {return None;}
        Some((0..=self.text().len_chars()).map(|i|self.text().char_to_byte(i)).all(|i|{
            self.layout.position(i).is_some_and(|p|self.layout.hit(p+point(px(0.15),px(2.)))==i)
        }))
    }
    pub fn text(&self)->&Rope {self.doc.text()}
    pub fn dirty(&self)->bool {self.doc.dirty()}
    pub fn mark_saved(&mut self) {self.doc.mark_saved();}
    pub fn revision(&self)->u64 {self.doc.revision}
    pub(crate) fn code_caret(&self) -> Bounds<Pixels> {
        self.layout.code_caret(self.head()).unwrap_or(self.layout.bounds)
    }
    #[cfg(feature="visual-checks")]
    pub(crate) fn code_bounds(&self) -> Bounds<Pixels> { self.layout.bounds }
    pub fn range(&self)->Range<usize> {self.doc.selection().range()}
    pub fn head(&self)->usize {self.doc.selection().head}
    pub fn composing(&self)->bool {self.doc.marked.is_some()}
    pub fn scroll_to(&mut self,fraction:f64,cx:&mut Context<Self>) {
        if matches!(self.jump,Jump::Center) {return;}
        self.wheel_motion.stop();
        self.jump=Jump::Fraction(fraction);
        self.sync=false;
        cx.notify();
    }
    pub fn highlight(&mut self,hits:Rc<Vec<Range<usize>>>,cx:&mut Context<Self>) {
        self.matches=hits;
        cx.notify();
    }
    pub(crate) fn display_selection(&mut self, show: bool, cx: &mut Context<Self>) {
        if self.selection_visible != show {
            self.selection_visible = show;
            cx.notify();
        }
    }
    fn visible_selection(&self) -> Range<usize> {
        if self.selection_visible { self.range() } else { 0..0 }
    }
    pub(crate) fn center_text(&mut self, at: usize, cx: &mut Context<Self>) {
        self.wheel_motion.stop();
        self.jump = Jump::Position(at, (self.layout.bounds.size.height - self.line_step()).max(px(0.)) * 0.5);
        self.sync = false;
        cx.notify();
    }
    pub fn show(&mut self,range:Range<usize>,sync:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.doc.select(range.start,range.end);
        self.moved(self.text_style == TextStyle::Cleaner,w,cx);
        self.jump=Jump::Center;
        self.sync=sync;
    }
    pub fn reveal_match(&mut self, range: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        self.doc.select(range.start, range.end);
        self.moved(false, w, cx);
        self.sync = false;
    }

    fn moved(&mut self,popup:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.wheel_motion.stop();
        self.whole_chapter = false;
        self.column=None;
        self.floating=popup && !self.locked && !self.range().is_empty() && !self.composing();
        self.jump=Jump::Reveal;
        self.sync=true;
        w.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn changed(&mut self,edit:Edit,w:&mut Window,cx:&mut Context<Self>) {
        self.matches=Rc::default();
        self.issues=Rc::default();
        self.parse_code();
        self.moved(self.text_style == TextStyle::Cleaner,w,cx);
        w.notify_text_input_changed(&self.focus);
        if self.author {
            cx.emit(Signal::Revision(Revision{edit,text:self.doc.text().clone(),range:self.range(),composing:self.composing(),
                pair:self.paired.take()}));
            self.doc.discard_history();
        } else {cx.emit(Signal::Edited(edit));}
    }
    pub fn history(&mut self,redo:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.locked || self.composing() {return;}
        if self.author {cx.emit(Signal::History(redo));return;}
        if let Some(edit)=self.doc.history(redo) {self.changed(edit,w,cx);}
    }
    pub fn replace(&mut self,range:Range<usize>,text:&str,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.locked || self.composing() {return false;}
        if let Some(edit)=self.doc.replace(range,text) {
            self.changed(edit,w,cx);
            true
        } else {
            if !text.is_empty() {cx.emit(Signal::Limit);}
            false
        }
    }
    pub fn replace_all(&mut self,text:Rope,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.locked || self.composing() || text.len_bytes()>crate::cleaner::MAX_OUTPUT {return false;}
        if self.doc.max_utf16.is_some_and(|max| text.len_utf16_cu() > max) { cx.emit(Signal::Limit); return false; }
        let edit=self.doc.replace_all(text);
        self.changed(edit,w,cx);
        true
    }
    pub fn wrap(&mut self,pair:(char,char),skip:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.locked || self.composing() {return;}
        if let Some(edit)=self.doc.wrap(pair.0,pair.1,skip) {
            if self.author {self.paired=Some(pair);}
            self.changed(edit,w,cx);
        }
        else {self.moved(false,w,cx);}
    }
    pub fn insert(&mut self,text:&str,w:&mut Window,cx:&mut Context<Self>) {
        if !self.range().is_empty() && text.chars().count()==1 && let Some(pair)=text.chars().next().and_then(pair) {
            self.wrap(pair,false,w,cx);
        } else {
            self.replace(self.range(),text,w,cx);
        }
    }

    fn popup(&self,cx:&Context<Self>)->Option<Div> {
        if self.sheet.is_some() || !self.floating || self.locked || self.composing() || self.range().is_empty() {return None;}
        if self.text_style == TextStyle::Cleaner { return None; }
        let bounds=self.layout.bounds;
        let pos=self.layout.position(self.head())?;
        if pos.y<bounds.top()-px(STEP) || pos.y>bounds.bottom() {return None;}
        let local=pos-bounds.origin;
        let c=Colors::new(self.dark,5);
        let width=if self.author {270.} else {184.};
        let x=(local.x-px(width*0.5)).min(bounds.size.width-px(width)).max(px(0.));
        let y=if local.y<px(36.) {local.y+px(STEP)} else {local.y-px(35.)};
        let mut panel=row().absolute().left(x).top(y.min(bounds.size.height-px(34.)).max(px(0.)))
            .h(px(33.)).px(px(3.)).border_1().border_color(rgb(c.line)).rounded(px(8.)).bg(rgb(c.card)).shadow_md();
        if self.author {
            for (i,(name,command)) in [("B",Quick::Mark("bold")),("I",Quick::Mark("italic")),("U",Quick::Mark("underline")),
                ("가",Quick::Color(false)),("배경",Quick::Color(true)),("강조",Quick::Marker),("문단",Quick::Paragraph),("지움",Quick::Clear)]
                .into_iter().enumerate() {
                panel=panel.child(center().w(px(if i<4 {25.} else {39.})).h(px(26.)).rounded(px(5.)).id(("body-quick",i)).cursor_pointer()
                    .hover(move|v|v.bg(rgb(c.hover))).child(label(name,12.,if i==0 {760.} else {590.},c.ink)
                        .when(i==1,|d|d.italic()).when(i==2,|d|d.underline()))
                    .on_mouse_down(MouseButton::Left,cx.listener(move|s,_,_,cx|{
                        cx.stop_propagation();
                        s.floating=false;
                        cx.emit(Signal::Quick(command));
                    })));
            }
            return Some(panel);
        }
        for (i,pair) in QUOTES.into_iter().enumerate() {
            panel=panel.child(center().w(px(29.)).h(px(26.)).rounded(px(6.)).id(("quote",i)).cursor_pointer()
                .hover(move|v|v.bg(rgb(c.hover))).child(label(format!("{}{}",pair.0,pair.1),14.,630.,c.ink))
                .on_mouse_down(MouseButton::Left,cx.listener(move|s,_,w,cx|{
                    cx.stop_propagation();
                    s.focus.focus(w,cx);
                    s.wrap(pair,false,w,cx);
                })));
        }
        Some(panel)
    }
}

impl Render for Manuscript {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        if self.drag.is_some() || !matches!(self.jump, Jump::None) { self.wheel_motion.stop(); }
        if let Some(delta) = self.wheel_motion.advance(w, cx) {
            self.delta += delta;
            self.sync = true;
        }
        if !self.focus.is_focused(w) { self.escape_tab = false; }
        div().relative().size_full().overflow_hidden().cursor(if self.over_scrollbar {CursorStyle::Arrow}
            else if self.over_video.is_some() {CursorStyle::PointingHand}
            else if self.at_divider {CursorStyle::ResizeLeftRight} else {CursorStyle::IBeam})
            .track_focus(&self.focus).key_context("Manuscript")
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left,cx.listener(Self::press))
            .on_mouse_down_out(cx.listener(|s,_,_,cx|{if s.floating {s.floating=false;cx.notify();}}))
            .on_mouse_move(cx.listener(Self::motion))
            .on_mouse_up(MouseButton::Left,cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left,cx.listener(Self::release))
            .on_scroll(cx.listener(Self::wheel))
            .text_size(px(if self.text_style == TextStyle::Numbered && self.code.is_none() { 14. } else { crate::interface::size(13.) })).line_height(self.line_step()).id("manuscript")
            .when(self.code.is_some(), |n| n.font_family(crate::interface::code_family()))
            .when(self.text_style == TextStyle::Cleaner, |n| n.font_family(if cfg!(windows) { "Consolas" } else { "Courier New" }))
            .when(self.text_style != TextStyle::Numbered || self.code.is_some() || self.sheet.is_some(), |n| n.on_hover(cx.listener(|s, over: &bool, _, cx| {
                    if !over && (s.over_scrollbar || s.hovered_block.is_some()) {
                    s.hovered_block = None;
                        s.over_scrollbar = false;
                        cx.notify();
                    }
                })))
            .child(paint::Area{editor:cx.entity()}).children(self.popup(cx))
    }
}

use super::*;
use crate::writer::wheel::Gesture;
use std::time::Instant;

pub(super) struct Navigation {
    pub(super) player: Option<video::Player>,
    pub(super) video: video::Controls,
    zoom:f32,
    zooming:Gesture,
    turning:Gesture,
    turn:Option<bool>,
    pub(super) boundaries: [FocusHandle; 2],
    pub(super) hover: Option<bool>,
    pub(super) fades: [std::cell::RefCell<crate::style::Visibility>; 2],
}

#[derive(Clone,Copy)]
pub(crate) struct ChapterPosition {
    anchor:layout::Anchor,
    scale:f32,
}

impl Navigation {
    fn new(boundaries: [FocusHandle; 2], buttons: [FocusHandle; 2]) -> Self {
        Self { video: video::Controls::new(buttons), player: None, zoom: 100., zooming: Gesture::default(), turning: Gesture::default(), turn: None, boundaries,
            hover: None, fades: Default::default() }
    }
}

impl Manuscript {
    pub fn chapter(cx: &mut Context<Self>) -> Self {
        let buttons = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
        Self { focus: cx.focus_handle().tab_stop(true), navigation: Some(Navigation::new(buttons, std::array::from_fn(|_| cx.focus_handle()))), ..Self::author(cx) }
    }

    pub fn reset_chapter(&mut self) {
        if let Some(nav) = &mut self.navigation { *nav = Navigation::new(nav.boundaries.clone(), nav.video.buttons.clone()); }
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn boundary_moving(&self) -> bool {
        self.wheel_motion.moving() || self.navigation.as_ref().is_some_and(|nav| nav.fades.iter().any(|fade| fade.borrow().running()))
    }

    pub(crate) fn focused_boundary(&self, w: &Window) -> Option<bool> {
        self.navigation.as_ref()?.boundaries.iter().position(|button| button.is_focused(w)).map(|i| i == 1)
    }

    pub(crate) fn focus_boundary(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(nav) = &self.navigation {
            nav.boundaries[usize::from(forward)].focus(w, cx);
            self.scroll_to(if forward { 1. } else { 0. }, cx);
        }
    }

    pub fn chapter_zoom(&self)->f32 {self.navigation.as_ref().map_or(100.,|n|n.zoom)}
    pub fn chapter_turn(&self)->Option<bool> {self.navigation.as_ref()?.turn}
    pub(super) fn ask_turn(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.composing() || self.drag.is_some() { return; }
        if let Some(nav) = &mut self.navigation {
            nav.turn = Some(forward);
            self.focus.focus(w, cx);
            cx.notify();
        }
    }

    pub fn end_turn(&mut self) {if let Some(n)=&mut self.navigation {n.turn=None;}}

    pub fn chapter_position(&self)->ChapterPosition {
        ChapterPosition{anchor:self.layout.anchor,scale:self.chapter_zoom()}
    }

    pub(crate) fn select_search_result(&mut self, range: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        self.reveal_match(range, w, cx);
        // The find panel owns focus. Moving the selection in the document
        // should not bring an off-screen match into view.
        self.jump = Jump::None;
    }

    pub(crate) fn position_after_replacement(&self, next: &Rope) -> ChapterPosition {
        let mut position = self.chapter_position();
        // A replacement above the viewport can change the byte length even
        // when the number of lines is unchanged. Anchor to the same line.
        let row = self.text().byte_to_line(self.doc.clip(position.anchor.at));
        position.anchor.at = next.line_to_byte(row.min(next.len_lines() - 1));
        position
    }

    pub fn reload_chapter(&mut self, text: Rope, selection: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let anchor = self.layout.anchor;
        let whole = self.whole_chapter && selection == (0..text.len_bytes()) && !selection.is_empty();
        self.load(text, selection, w, cx);
        self.whole_chapter = whole;
        // The text may have changed length. Keep just the viewport anchor
        // until the new lines have been shaped and the caret can be revealed.
        self.layout = Rc::new(Layout { anchor, ..Layout::default() });
        self.jump = if whole { Jump::None } else { Jump::Reveal };
    }

    pub fn restore_position(&mut self,position:ChapterPosition,cx:&mut Context<Self>) {
        self.wheel_motion.stop();
        self.jump=Jump::Bookmark(layout::Anchor{at:position.anchor.at,dy:position.anchor.dy*(self.chapter_zoom()/position.scale)});
        self.delta=px(0.);
        cx.notify();
    }

    pub fn enter_chapter(&mut self,forward:bool,w:&mut Window,cx:&mut Context<Self>) {
        let at=if forward {0} else {self.text().len_bytes()};
        self.show(at..at,false,w,cx);
        self.jump=if forward {Jump::Fraction(0.)} else {Jump::ChapterEnd};
        self.delta=px(0.);
    }

    pub fn chapter_edge(&self,forward:bool)->bool {
        self.layout.bar.size.height==px(0.) ||
            if forward {self.layout.fraction>=1.} else {self.layout.fraction<=0.}
    }

    pub fn set_zoom(&mut self,zoom:f32,at:Option<Point<Pixels>>,cx:&mut Context<Self>) {
        self.wheel_motion.stop();
        if self.composing() || self.drag.is_some() {return;}
        let Some(n)=self.navigation.as_mut() else {return;};
        let zoom=zoom.round().clamp(50.,200.);
        if n.zoom==zoom {return;}
        n.zoom=zoom;
        let bounds=self.layout.bounds;
        let pos=at.unwrap_or_else(||bounds.center());
        let index=self.doc.clip(self.layout.hit(pos));
        if let Some(p)=self.layout.position(index) {self.jump=Jump::Position(index,p.y-bounds.top());}
        self.delta=px(0.);
        self.floating=false;
        cx.notify();
    }

    pub(super) fn chapter_wheel(&mut self,e:&ScrollEvent,cx:&mut Context<Self>)->bool {
        let v=e.delta.pixel_delta(px(16.));
        let (x,y)=(f32::from(v.x),-f32::from(v.y));
        let now=Instant::now();
        let boundary=self.chapter_edge(y>0.) && self.delta==px(0.) && !self.composing() && self.drag.is_none();
        let Some(n)=self.navigation.as_mut() else {return false;};
        if e.modifiers.platform || e.modifiers.control {
            if !e.modifiers.alt && !e.modifiers.shift && x.abs()<=y.abs() {
                let next=n.zooming.zoom(y,n.zoom,50.,now);
                self.set_zoom(next,Some(e.position),cx);
            }
            return true;
        }
        n.zooming=Gesture::default();
        if e.modifiers.alt || e.modifiers.shift || x.abs()>y.abs() {return false;}
        if n.turning.turn(y,boundary,now) {n.turn=Some(y>0.);cx.notify();}
        boundary
    }

    #[cfg(feature="visual-checks")]
    pub fn top_position(&self)->usize {self.layout.anchor.at}

    #[cfg(feature="visual-checks")]
    pub fn zoom_sample(&self)->Option<(usize,f32,bool)> {
        let at=self.doc.clip(self.layout.hit(self.layout.bounds.center()));
        let p=self.layout.position(at)?;
        let y=f32::from(p.y-self.layout.bounds.top());
        Some((self.text().byte_to_line(at),y,self.layout.hit(p+point(px(0.2),px(2.)))==at))
    }

    #[cfg(feature="visual-checks")]
    pub fn scroll_test(&mut self,delta:f32,zoom:bool,cx:&mut Context<Self>) {
        let event=ScrollEvent{delta:gpui::ScrollDelta::Pixels(point(px(0.),px(-delta))),
            modifiers:gpui::Modifiers{platform:zoom,..Default::default()},position:self.layout.bounds.center(),..Default::default()};
        if !self.chapter_wheel(&event,cx) {self.delta+=px(delta);self.jump=Jump::None;cx.notify();}
    }
}

impl paper::Format {
    pub(super) fn magnified(mut self,scale:f32)->Self {
        if scale==1. {return self;}
        for field in [&mut self.size,&mut self.step,&mut self.width,&mut self.first,&mut self.indent,&mut self.gap,&mut self.before] {
            *field*=scale;
        }
        for item in &mut self.metrics {
            item.size*=scale;
            item.shift*=scale;
        }
        if let Some(obj)=&mut self.object {
            obj.width*=scale;
            obj.height*=scale;
        }
        self
    }
}

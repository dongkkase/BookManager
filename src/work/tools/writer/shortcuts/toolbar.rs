use super::*;
use std::cell::Cell;
use std::rc::Rc;

pub(in crate::work::tools::writer) struct Toolbar {
    controls:Vec<FocusHandle>,
    count:Cell<usize>,
    return_to:Option<FocusHandle>,
    pub query: Entity<TextInput>,
    pub tab_help: bool,
    pub rack:ScrollHandle,
    reveal:Rc<Cell<Option<usize>>>,
    #[cfg(feature="visual-checks")]
    pub state:(Option<usize>,bool),
}

impl Toolbar {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let query = cx.new(|cx| TextInput::single_line("기능 찾기", cx));
        let mut previous = SharedString::default();
        cx.observe(&query, move |d, input, cx| {
            let text = &input.read(cx).content;
            if previous == *text { return; }
            previous = text.clone();
            if d.writer_help_open() {
                d.keys.inner.set_offset(Point::default());
                cx.notify();
            }
        }).detach();
        Self{controls:(0..72).map(|_|cx.focus_handle().tab_stop(true)).collect(),count:Cell::new(0),return_to:None,query,tab_help:true,
            rack:ScrollHandle::new(),reveal:Rc::default(),
            #[cfg(feature="visual-checks")] state:(None,false)}
    }

    pub fn start(&self) {self.count.set(0);}

    pub fn button(&self,node:Div,id:impl Into<ElementId>,c:Colors,cx:&Context<Desk>,
        action:impl Fn(&mut Desk,&mut Window,&mut Context<Desk>)+'static)->Stateful<Div> {
        let index=self.count.get();
        let reveal=self.reveal.clone();
        let scroll=self.rack.clone();
        let entity=cx.entity_id();
        let item=keyboard::click_with_focus(node.on_children_prepainted(move |children, w, cx| {
            if reveal.get() != Some(index) { return; }
            reveal.set(None);
            // The focus canvas fills the inside of the button's 1px border.
            let Some(control) = children.last() else { return; };
            let before = scroll.offset();
            let moved = keyboard::reveal_navigation(&scroll, control.dilate(px(1.)));
            crate::style::scroll::reveal(&scroll, before, w, cx);
            if moved != px(0.) {
                w.on_next_frame(move |_, cx| cx.notify(entity));
            }
        }), id.into(), self.controls.get(index), cx, action)
            .active(move |n| n.bg(rgb(c.tint)));
        if index >= self.controls.len() { return item; }
        self.count.set(index+1);
        item
    }

    pub fn active(&self,w:&Window)->Option<usize> {
        self.controls[..self.count.get()].iter().position(|h|h.is_focused(w))
    }

    pub fn save(&mut self,w:&Window,cx:&App) {self.return_to=w.focused(cx);}
    pub fn take(&mut self)->Option<FocusHandle> {self.return_to.take()}

    pub(in crate::work::tools::writer) fn focus(&self,index:usize,w:&mut Window,cx:&mut Context<Desk>) {
        self.reveal.set(Some(index));
        self.controls[index].focus(w,cx);
        cx.notify();
    }

    pub(super) fn navigation(&self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Desk>)->bool {
        let Some(i)=self.active(w) else {return false;};
        let count=self.count.get();
        let next=match e.keystroke.key.as_str() {
            "home"=>0,
            "end"=>count-1,
            "left"=>(i+count-1)%count,
            "right"=>(i+1)%count,
            _=>return false,
        };
        self.focus(next,w,cx);
        true
    }
}

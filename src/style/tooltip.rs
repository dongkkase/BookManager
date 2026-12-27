//! Position pointer and keyboard hints on the same side of their control.
//! The pointer stays attached to the control when the bubble reaches an edge.
use super::*;
use std::{cell::Cell,rc::Rc,time::Duration};

type Target=Rc<Cell<Option<Bounds<Pixels>>>>;

struct Explanation {
    text:SharedString,
    colors:Colors,
    anchor:Option<Bounds<Pixels>>,
}

impl Render for Explanation {
    fn render(&mut self,w:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        if let Some(bounds)=self.anchor {
            if w.last_input_was_keyboard() {return div().into_any_element();}
            placed_tooltip(bounds,self.text.clone(),self.colors,w).into_any_element()
        }else{
            tooltip_body(self.text.clone(),self.colors,w).into_any_element()
        }
    }
}

fn tooltip_body(text:SharedString,c:Colors,w:&Window)->Div {
    label(text,11.,500.,c.card).whitespace_normal().text_center()
        .line_height(px(crate::interface::size(15.4)))
        .max_w((w.viewport_size().width-px(16.)).min(px(280.)))
        .px(px(10.)).py(px(7.)).rounded(px(6.)).bg(rgb(c.ink))
        .shadow(shadow(0x0000003d,4.,12.))
}

pub(crate) fn placed_tooltip(bounds:Bounds<Pixels>,text:SharedString,c:Colors,w:&Window)->Anchored {
    let arrow=canvas(|_,_,_|(),move|bubble,_,w,_|{
        let (base,tip)=if bubble.bottom()<bounds.top() {
            (bubble.bottom()-px(1.),bubble.bottom()+px(5.66))
        }else if bubble.top()>bounds.bottom() {
            (bubble.top()+px(1.),bubble.top()-px(5.66))
        }else{return;};
        let inset=px(10.).min(bubble.size.width/2.);
        let center=bounds.center().x.clamp(bubble.left()+inset,bubble.right()-inset);
        let mut path=PathBuilder::fill();
        path.move_to(point(center-px(6.66),base));
        path.line_to(point(center,tip));
        path.line_to(point(center+px(6.66),base));
        path.close();
        if let Ok(path)=path.build() {w.paint_path(path,rgb(c.ink));}
    }).absolute().size_full().left_0().top_0();
    anchored().anchor(Anchor::BottomCenter).attach(bounds,Anchor::TopCenter)
        .offset(point(px(0.),px(-8.))).snap_to_window_with_margin(px(8.))
        .child(tooltip_body(text,c,w).relative().child(arrow))
}

pub(crate) fn explanation(text:String,c:Colors,cx:&mut App)->AnyView {
    cx.new(|_|Explanation{text:text.into(),colors:c,anchor:None}).into()
}

pub(crate) fn explain(mut node:Stateful<Div>,text:impl crate::interface::Caption,c:Colors)->Stateful<Div> {
    if crate::keyboard::is_passive() {return node;}
    let content=text.caption();
    let tracked=node.interactivity().element_id.as_ref().and_then(|id|crate::keyboard::describe(id,&content));
    let target=if let Some(bounds)=tracked {bounds}else{
        let target=Target::default();
        let rect=target.clone();
        node=node.child(canvas(move|b,_,_|rect.set(Some(b)),|_,_,_,_|{}).absolute().size_full().left_0().top_0());
        target
    };
    node.tooltip_show_delay(Duration::ZERO).tooltip(move|_,cx|{
        cx.new(|_|Explanation{text:content.clone(),colors:c,anchor:target.get()}).into()
    })
}

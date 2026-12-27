use super::*;
use super::window::{Action,Panel,Sheet};
use crate::keyboard::{Controls, is_passive, passive};
use crate::style::explain;
mod sheets;
mod scroll;
mod navigation;
mod stage;
pub(super) use navigation::{Choice, range};
pub(super) use scroll::Thumb;

#[derive(Clone,Copy)]
pub(super) struct Drag {
    bounds:Bounds<Pixels>,
    volume:bool,
    value:f32,
}

fn ratio(x:Pixels,bounds:Bounds<Pixels>)->f32 {
    (f32::from(x-bounds.origin.x)/f32::from(bounds.size.width).max(1.)).clamp(0.,1.)
}

fn tap(cx:&Context<Panel>,id:impl Into<ElementId>,action:Action,node:Div)->Stateful<Div> {
    Controls::target(node, id, cx).cursor_pointer()
        .hover(|n| n.bg(rgba(0x8398b324)))
        .on_click(cx.listener(move |s, _, w, cx| {
            cx.stop_propagation();
            if let Action::Choose(field) = action && let Some((open, i)) = s.choice && field == open {
                s.act(Action::Apply(field, i), w, cx);
            } else {
                s.act(action, w, cx);
            }
        }))
}

impl Panel {
    pub(super) fn scrub(&mut self,position:Point<Pixels>,end:bool,cx:&mut Context<Self>) {
        if self.scroll_thumb(position.y,end,cx) {return;}
        let x=position.x;
        let Some(drag)=&mut self.drag else {return;};
        drag.value=ratio(x,drag.bounds);
        if end {
            let cmd=if drag.volume {
                Command::Volume((drag.value*100.).round() as i32-i32::from(self.now.status.prefs.volume))
            } else {Command::Seek(f64::from(drag.value)*self.now.status.duration)};
            if !self.now.busy {let _=self.now.commands.try_send(cmd);}
            self.drag=None;
        }
        cx.notify();
    }

    fn value(&self,volume:bool)->f32 {
        if let Some(drag)=self.drag.filter(|d|d.volume==volume) {return drag.value;}
        let s=&self.now.status;
        if volume {f32::from(s.prefs.volume)/100.}else{(s.position/s.duration.max(0.001)).clamp(0.,1.) as f32}
    }

    fn slider(&self,id:&'static str,volume:bool,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let value=self.value(volume);
        let s=&self.now.status;
        let area=std::rc::Rc::new(std::cell::Cell::new(None));
        let measure=area.clone();
        let settings = id == "settings-volume";
        let thickness = if settings { 8. } else { 5. };
        let mut rail = row().w_full().h(px(thickness)).bg(rgb(c.edge)).rounded_full().relative()
            .child(div().h_full().rounded_full().w(relative(value)).bg(rgb(c.accent)));
        if !volume {
            let ticks = canvas(|_,_,_| (), move |b,_,w,_| {
                for i in 0..40 {
                    let at = point(b.left() + b.size.width * (i as f32 / 40.), b.top() - px(11.));
                    w.paint_quad(gpui::fill(Bounds::new(at, size(px(1.), px(6.))), rgb(c.disabled)));
                }
            }).absolute().inset_0();
            rail = rail.child(ticks);
        }
        if !volume && s.duration>0. {
            let mut last=-1.;
            for time in s.marks.iter() {
                let pos=(*time/s.duration).clamp(0.,1.) as f32;
                if pos-last<0.001 {continue;}
                last=pos;
                rail=rail.child(div().absolute().left(relative(pos)).top(px(-4.))
                    .w(px(2.)).h(px(13.)).bg(rgb(c.gold)));
            }
        }
        let thumb = if settings { 15. } else { 18. };
        rail = rail.child(div().absolute().left(relative(value)).ml(px(-thumb / 2.)).size(px(thumb)).rounded_full()
            .bg(rgb(c.accent)).when(!settings, |n| n.border_2().border_color(rgb(c.bg)).shadow(shadow(0x00000022,2.,4.))));
        let host = row().w_full().pl(px(if settings { 0. } else { 7. })).pr(px(7.)).min_w(px(50.)).h(px(if volume { 24. } else { 32. })).child(rail)
            .on_children_prepainted(move |b,_,_|measure.set(b.first().copied()));
        Controls::target(host,id,cx).cursor_pointer()
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|{
                s.controls.focus(id, w, cx);
                if s.now.busy || (!volume && s.now.status.duration<=0.) {return;}
                if let Some(bounds)=area.get() {
                    s.drag=Some(Drag{bounds,volume,value:ratio(e.position.x,bounds)});
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
    }

    fn select(&self, field: Choice, cx: &Context<Self>) -> Div {
        let c = self.c;
        let index = field.index(self.now.status.prefs);
        let width = if field == Choice::Speed { 76. } else { 59. };
        let field_box = row().h(px(31.)).w_full().bg(rgb(c.card)).px(px(6.)).pl(px(11.))
            .border_1().border_color(rgb(c.edge)).rounded(px(7.))
            .child(label(field.label(index), 13., if self.sheet == Sheet::Settings { 600. } else { 400. }, c.ink)).child(grow())
            .child(icon("ReaderChevronDown", 11., c.ink));
        let mut host = div().relative().flex_none().w(px(width))
            .child(tap(cx, field.name(), Action::Choose(field), field_box).hover(move |n| n.bg(rgb(c.card))));
        if let Some((open, cursor)) = self.choice && open == field && !is_passive() {
            let mut list = col().w(px(width + 18.)).p(px(4.)).border_1().border_color(rgb(c.edge))
                .rounded(px(8.)).bg(rgb(c.card)).shadow(c.floating_shadow()).occlude()
                .on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if s.controls.bounds(field.name()).is_some_and(|r| r.contains(&e.position)) { return; }
                    s.choice = None;
                    cx.notify();
                }));
            for i in 0..field.len() {
                let item = row().w_full().h(px(26.)).px(px(5.)).gap(px(6.)).rounded(px(5.))
                    .when(i == cursor, |n| n.bg(rgb(c.tint)))
                    .child(center().w(px(12.)).when(i == index, |n| n.child(icon("Check", 13., c.accent))))
                    .child(label(field.label(i), 13., 500., c.ink)).id(("audio-option", i)).cursor_pointer()
                    .hover(move |n| n.bg(rgb(c.hover)))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.act(Action::Apply(field, i), w, cx);
                        cx.stop_propagation();
                    }));
                list = list.child(item);
            }
            host = host.child(div().absolute().top(relative(1.)).left_0().child(gpui::deferred(
                gpui::anchored().snap_to_window_with_margin(px(6.)).child(list))));
        }
        host
    }
}

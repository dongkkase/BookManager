//! Position pointer and keyboard hints on the same side of their control.
//! The pointer stays attached to the control when the bubble reaches an edge.
use super::*;
use std::{cell::Cell,rc::Rc,time::Duration};

type Target=Rc<Cell<Option<Bounds<Pixels>>>>;

struct Explanation {
    text:SharedString,
    colors:Colors,
    anchor:Option<Bounds<Pixels>>,
    window_fonts:bool,
}

impl Render for Explanation {
    fn render(&mut self,w:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        let _fonts = self.window_fonts.then(crate::interface::window_fonts);
        if let Some(bounds)=self.anchor {
            if w.last_input_was_keyboard() {return div().into_any_element();}
            placed_tooltip(bounds,self.text.clone(),self.colors,w).into_any_element()
        }else{
            tooltip_body(&self.text, self.colors, w).0.into_any_element()
        }
    }
}

fn tooltip_body(text: &str, c: Colors, w: &Window) -> (Div, Size<Pixels>) {
    // TooltipLayer is mounted outside .app-container. It preserves explicit
    // newlines, uses the target's font size and has no inherited tracking.
    let face = Lettering { size: crate::interface::size(11.), weight: 500., spacing: 0., ink: c.card };
    let step = px(face.size * 1.4);
    let room = (w.viewport_size().width - px(36.)).clamp(px(1.), px(260.));
    let available = w.viewport_size().height - crate::titlebar::height(w) - px(30.);
    let limit = (available / step).floor().max(1.) as usize;
    let mut lines = Vec::new();
    let mut width = px(1.);
    for part in text.lines() {
        if lines.len() == limit { break; }
        let line = face.shape(part.trim(), w);
        width = width.max(line.width.min(room));
        if line.width <= room {
            lines.push(line);
        } else {
            lines.extend(face.wrap_lines(part, room, Some(limit - lines.len()), w));
        }
    }
    let bubble = size(width + px(20.), step * lines.len() as f32 + px(14.));
    let body = div().flex_none().w(bubble.width).h(bubble.height)
        .rounded(px(6.)).bg(rgb(c.ink)).shadow(shadow(0x0000003d, 4., 6.))
        .child(canvas(|_, _, _| (), move |bounds, _, w, cx| {
            let mut origin = bounds.origin;
            origin.y += px(7.);
            for line in lines {
                let _ = line.paint(origin, step, TextAlign::Center, Some(bounds.size.width), w, cx);
                origin.y += step;
            }
        }).size_full());
    (body, bubble)
}

// GPUI's snap margin applies only once a bubble crosses the edge. TooltipLayer
// also reserves the inset when the text would fit flush against the window.
fn tooltip_origin(
    target: Bounds<Pixels>, bubble: Size<Pixels>, viewport: Size<Pixels>, titlebar: Pixels,
) -> Point<Pixels> {
    let margin = px(8.);
    let top = titlebar + margin;
    let left = (target.center().x - bubble.width / 2.)
        .min(viewport.width - bubble.width - margin).max(margin);
    let above = target.top() - bubble.height - margin;
    let y = if above >= top {
        above
    } else {
        (target.bottom() + margin).min(viewport.height - bubble.height - margin).max(top)
    };
    point(left, y)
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
    let (body, bubble) = tooltip_body(&text, c, w);
    let origin = tooltip_origin(bounds, bubble, w.viewport_size(), crate::titlebar::height(w));
    anchored().position(origin).snap_to_window()
        .child(body.relative().child(arrow))
}

pub(crate) fn explanation(text:String,c:Colors,cx:&mut App)->AnyView {
    cx.new(|_|Explanation{text:text.into(),colors:c,anchor:None,window_fonts:crate::interface::using_window_fonts()}).into()
}

// HTML title hints follow the pointer after the standard delay. Only
// data-tooltip controls use an immediate, anchored bubble on hover and focus.
pub(crate) fn title_hint(node: Stateful<Div>, text: impl crate::interface::Caption, c: Colors) -> Stateful<Div> {
    if crate::keyboard::is_passive() || !crate::keyboard::pointer_hints_enabled() { return node; }
    let content = text.caption();
    if content.is_empty() { return node; }
    let window_fonts = crate::interface::using_window_fonts();
    node.tooltip(move |_, cx| {
        cx.new(|_| Explanation { text: content.clone(), colors: c, anchor: None, window_fonts }).into()
    })
}

pub(crate) fn explain(mut node:Stateful<Div>,text:impl crate::interface::Caption,c:Colors)->Stateful<Div> {
    if crate::keyboard::is_passive() {return node;}
    let content=text.caption();
    let tracked=node.interactivity().element_id.as_ref().and_then(|id|crate::keyboard::describe(id,&content));
    if !crate::keyboard::pointer_hints_enabled() {return node;}
    let target=if let Some(bounds)=tracked {bounds}else{
        let target=Target::default();
        let rect=target.clone();
        node=node.child(canvas(move|b,_,_|rect.set(Some(b)),|_,_,_,_|{}).absolute().size_full().left_0().top_0());
        target
    };
    let window_fonts = crate::interface::using_window_fonts();
    node.tooltip_show_delay(Duration::ZERO).tooltip(move|_,cx|{
        cx.new(|_|Explanation{text:content.clone(),colors:c,anchor:target.get(),window_fonts}).into()
    })
}

#[cfg(test)]
mod tests {
    use super::tooltip_origin;
    use gpui::{Bounds, point, px, size};

    #[test]
    fn hints_keep_the_inset_even_when_the_bubble_barely_fits() {
        let origin = |x, y| tooltip_origin(
            Bounds::new(point(px(x), px(y)), size(px(30.), px(30.))),
            size(px(64.), px(30.)), size(px(1280.), px(752.)), px(32.),
        );
        assert_eq!(origin(1232., 101.), point(px(1208.), px(63.)));
        assert_eq!(origin(19., 77.), point(px(8.), px(115.)));
        assert_eq!(origin(300., 78.), point(px(283.), px(40.)));
    }
}

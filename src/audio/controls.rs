use super::*;
use super::window::{Action,Panel,Sheet};
use crate::keyboard::{Controls, is_passive, passive};
use crate::style::title_hint;
mod sheets;
mod choices;
pub(super) use choices::Popup;
mod buttons;
mod scroll;
mod navigation;
mod stage;
pub(super) use navigation::{Choice, range};
pub(super) use scroll::Thumb;
pub(super) use crate::style::ButtonHover as Buttons;

// These labels also occur in the library with different wording.
fn audio_text(key: &'static str) -> &'static str {
    match (crate::interface::current(), key) {
        (1, "파일 정보") => "File information",
        (1, "삭제") => "Delete",
        (1, "앨범 아티스트") => "Album artist",
        (1, "샘플레이트") => "Sample rate",
        (1, "파일명") => "Filename",
        _ => crate::interface::tr(key),
    }
}

fn sleep_minutes(minutes: u8) -> String {
    match crate::interface::current() {
        1 => format!("{minutes} min"),
        2 => format!("{minutes}分"),
        _ => format!("{minutes}분"),
    }
}

#[derive(Clone,Copy)]
pub(super) struct Drag {
    bounds:Bounds<Pixels>,
    volume:bool,
    value:f64,
}

fn ratio(x:Pixels,bounds:Bounds<Pixels>)->f32 {
    (f32::from(x-bounds.origin.x)/f32::from(bounds.size.width).max(1.)).clamp(0.,1.)
}

fn tap(c: Colors, cx: &Context<Panel>, id: impl Into<ElementId>, action: Action, node: Div) -> Stateful<Div> {
    let radius = f32::from(c.round(8.));
    let target = match action {
        Action::Send(Command::Continuous) => Controls::rounded_target(node, id, 3., cx),
        Action::Send(Command::Toggle) => Controls::rounded_target(node, id, 29., cx),
        Action::Choose(_) => Controls::focus_target(node, id, false, cx),
        Action::Sheet(Sheet::List | Sheet::Bookmarks | Sheet::Info | Sheet::Settings)
        | Action::Full | Action::Timer(_) | Action::Send(Command::Sleep(_)) => {
            Controls::bordered_target(node, id, radius, cx)
        }
        _ => Controls::rounded_target(node, id, if radius > 0. { radius + 3. } else { 0. }, cx),
    };
    target.cursor_pointer()
        .when(matches!(action, Action::Choose(_)), |n| n.on_mouse_down(MouseButton::Left,
            cx.listener(move |s, _, w, cx| {
                w.prevent_default();
                s.act(action, w, cx);
                cx.stop_propagation();
            })))
        .on_click(cx.listener(move |s, e, w, cx| {
            cx.stop_propagation();
            if let Action::Choose(field) = action {
                if !matches!(e, gpui::ClickEvent::Keyboard(_)) { return; }
                if let Some((open, i)) = s.active_choice() && field == open {
                    s.act(Action::Apply(field, i), w, cx);
                    return;
                }
            }
            s.act(action, w, cx);
        }))
}

impl Panel {
    pub(super) fn scrub(&mut self,position:Point<Pixels>,end:bool,cx:&mut Context<Self>) {
        if self.scroll_thumb(position.y,end,cx) {return;}
        let x=position.x;
        let Some(drag)=&mut self.drag else {return;};
        let part = f64::from(ratio(x, drag.bounds));
        let previous = drag.value;
        drag.value = if drag.volume { (part * 100.).round() }
            else { (part * self.now.status.duration * 10.).round() / 10. };
        if previous == drag.value && !end { return; }
        let command = if drag.volume {
            Some(Command::SetVolume { percent: drag.value as u8, preview: !end })
        } else {
            end.then_some(Command::Seek(drag.value))
        };
        if let Some(command) = command && !self.now.busy && self.now.commands.try_send(command).is_err() && end {
            self.now.error = Some("재생 작업을 확인하세요.".into());
        }
        if end { self.drag = None; }
        cx.notify();
    }

    fn value(&self,volume:bool)->f32 {
        let s=&self.now.status;
        let drag = self.drag.filter(|d| d.volume == volume);
        if volume { return drag.map_or(s.prefs.volume as f32, |d| d.value as f32) / 100.; }
        (drag.map_or(s.position, |d| d.value) / s.duration.max(0.001)).clamp(0., 1.) as f32
    }

    fn player_slider(&self, id: &'static str, volume: bool, w: &Window) -> Div {
        let c=self.c;
        let value=self.value(volume);
        let s=&self.now.status;
        let focused = !is_passive() && crate::keyboard::was_focused(id, w);
        let mut rail = row().w_full().h(px(5.)).bg(rgb(c.edge)).rounded_full().relative()
            .when(focused, |n| n.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                w.paint_quad(gpui::outline(bounds.inset(px(-5.)), rgb(c.accent), BorderStyle::default())
                    .border_widths(px(2.)).corner_radii(px(7.5)));
            }).absolute().inset_0()))
            .child(div().h_full().rounded_full().w(relative(value)).bg(rgb(c.accent)));
        if !volume {
            let marks = s.marks.clone();
            let duration = s.duration;
            let ticks = canvas(|_,_,_| (), move |b,_,w,_| {
                for i in 0..40 {
                    let at = point(b.left() + b.size.width * (i as f32 / 40.), b.top() - px(11.));
                    w.paint_quad(gpui::fill(Bounds::new(at, size(px(1.), px(6.))), rgba((c.disabled << 8) | 0x99)));
                }
                if duration <= 0. { return; }
                // The bookmark flags sit above the rail, independent of the thumb.
                // Skip only flags that would land on the same pixel in a long book.
                let bottom = b.bottom() - px(10.);
                let mut previous = None;
                for &time in marks.iter() {
                    let x = b.left() + b.size.width * (time / duration).clamp(0., 1.) as f32;
                    let pixel = (f32::from(x) * w.scale_factor()).round() as i32;
                    if previous == Some(pixel) { continue; }
                    previous = Some(pixel);
                    let mut flag = PathBuilder::fill();
                    flag.move_to(point(x - px(4.), bottom - px(12.)));
                    flag.line_to(point(x + px(4.), bottom - px(12.)));
                    flag.line_to(point(x + px(4.), bottom));
                    flag.line_to(point(x, bottom - px(3.24)));
                    flag.line_to(point(x - px(4.), bottom));
                    flag.close();
                    if let Ok(path) = flag.build() { w.paint_path(path, rgb(c.accent)); }
                }
            }).absolute().inset_0();
            rail = rail.child(ticks);
        }
        let thumb = 14.;
        let mut shadows = shadow(0x00000022, 2., 2.);
        shadows.push(crate::style::outline_ring(c.bg, 2.));
        rail = rail.child(div().absolute().left(relative(value)).ml(px(-thumb / 2.)).size(px(thumb)).rounded_full()
            .bg(rgb(c.accent)).shadow(shadows));
        row().w_full().px(px(thumb / 2.)).min_w(px(50.)).h(px(if volume { 24. } else { 32. })).child(rail)
    }

    fn slider(&self, id: &'static str, volume: bool, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let area = std::rc::Rc::new(std::cell::Cell::new(None));
        let measure = area.clone();
        let settings = id == "settings-volume";
        let host = if settings {
            let pressed = self.drag.is_some_and(|d| d.volume);
            native_slider(self.c, self.value(true), pressed, "volume-thumb", move |bounds| measure.set(Some(bounds)))
                .w_full().min_w(px(50.))
        } else {
            self.player_slider(id, volume, w)
                .on_children_prepainted(move |b, _, _| measure.set(b.first().copied()))
        };
        Controls::focus_target(host, id, settings, cx).cursor_pointer()
            .when(settings, |n| n.on_hover(cx.listener(|_, _, _, cx| cx.notify())))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,w,cx|{
                s.controls.focus(id, w, cx);
                if s.now.busy || (!volume && s.now.status.duration<=0.) {return;}
                if let Some(bounds)=area.get() {
                    s.drag=Some(Drag{bounds,volume,value:-1.});
                    s.scrub(e.position, false, cx);
                    cx.stop_propagation();
                }
            }))
    }

    fn select(&self, field: Choice, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let index = field.index(self.now.status.prefs);
        let width = if field == Choice::Speed {
            if self.sheet == Sheet::Settings { 77. } else { 76. }
        } else { 59. };
        let field_box = row().h(px(31.)).w_full().bg(rgb(c.card)).px(px(6.)).pl(px(11.))
            .border_1().border_color(rgb(c.edge)).rounded(px(7.))
            .child(label(field.label(index), 13., if self.sheet == Sheet::Settings { 600. } else { 400. }, c.ink)).child(grow())
            .child(icon("ReaderChevronDown", 11., c.ink))
            .when(!is_passive() && crate::keyboard::was_focused(field.name(), w), |n| n.child(visible_ring(c.accent, 10., 4.)));
        div().relative().flex_none().w(px(width))
            .child(tap(c, cx, field.name(), Action::Choose(field), field_box))
    }
}

#[cfg(test)]
mod tests {
    use super::{audio_text, sleep_minutes};
    use crate::interface::{tr, with_language};

    #[test]
    fn audiobook_labels_keep_their_own_wording_and_timer_units() {
        with_language(0, || assert_eq!(sleep_minutes(30), "30분"));
        with_language(1, || {
            assert_eq!(audio_text("파일 정보"), "File information");
            assert_eq!(tr("파일 정보"), "File info");
            assert_eq!(audio_text("삭제"), "Delete");
            assert_eq!(tr("삭제"), "Remove");
            assert_eq!(tr("되감기 간격"), "Rewind interval");
            assert_eq!(sleep_minutes(30), "30 min");
        });
        with_language(2, || {
            assert_eq!(audio_text("재생목록"), "プレイリスト");
            assert_eq!(tr("북마크"), "ブックマーク");
            assert_eq!(sleep_minutes(30), "30分");
        });
    }
}

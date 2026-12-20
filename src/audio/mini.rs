use super::*;

pub(super) struct Hint(pub &'static str,pub Colors);
impl Render for Hint {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        label(self.0,12.,560.,self.1.ink).px(px(10.)).py(px(5.)).rounded(px(6.))
            .bg(rgb(self.1.card)).border_1().border_color(rgb(self.1.line)).shadow(shadow(0x10213d24,4.,10.))
    }
}

impl Desk {
    pub fn audio_bar(&self,cx:&Context<Self>)->Div {
        let now=&self.audio.as_ref().unwrap().now;
        let c=self.c;
        let s=&now.status;
        let id=now.id;
        let details=&now.details;
        let art=center().flex_none().size(px(37.)).bg(rgb(c.soft)).rounded(px(5.)).overflow_hidden()
            .border_1().border_color(rgb(c.line))
            .when_some(details.cover.clone(),|n,cover|n.child(img(cover).size_full().object_fit(ObjectFit::Cover)))
            .when(details.cover.is_none(),|n|n.child(icon("Headphones",18.,c.accent)));
        let area=std::rc::Rc::new(std::cell::Cell::new(None));
        let measure=area.clone();
        let ratio=(s.position/s.duration.max(0.001)).clamp(0.,1.) as f32;
        let timeline=row().flex_1().h(px(16.)).min_w(px(32.)).cursor_pointer()
            .on_children_prepainted(move |b,_,_|measure.set(b.first().copied()))
            .child(row().w_full().h(px(4.)).bg(rgb(c.line)).rounded(px(2.))
                .child(div().h_full().w(relative(ratio)).bg(rgb(c.accent)).rounded(px(2.))))
            .id("mini-seek").on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
            .on_mouse_up(MouseButton::Left,cx.listener(move |desk,e:&MouseUpEvent,_,cx|{
                cx.stop_propagation();
                let Some(a)=desk.audio.as_ref().filter(|a|a.now.id==id && !a.now.busy) else {return;};
                let Some(bounds)=area.get() else {return;};
                let ratio=f32::from(e.position.x-bounds.origin.x)/f32::from(bounds.size.width).max(1.);
                let end=a.now.status.duration;
                if end>0. {let _=a.now.commands.try_send(Command::Seek(f64::from(ratio.clamp(0.,1.))*end));}
            }));
        let play=button(center().size(px(29.)).rounded_full().bg(rgb(c.accent))
            .child(icon(if s.playing {"Pause"}else{"Play"},14.,c.button)),
            "mini-play",c,cx,move |d,_,_|{
                if let Some(a)=d.audio.as_ref().filter(|a|a.now.id==id && !a.now.busy) {
                    let _=a.now.commands.try_send(Command::Toggle);
                }
            }).hover(move|n|n.bg(rgb(mix(c.accent,c.ink,0.14))));
        let restore=button(square("ArrowUpRight",c).size(px(26.)),"mini-restore",c,cx,move |d,w,cx|{
            if let Some(a)=d.audio.as_ref().filter(|a|a.now.id==id) {
                if let Some(window)=a.window {let _=window.update(cx,|_,w,cx|{w.activate_window();cx.activate(true);});}
                else {let _=d.show_audio_window(w,cx);}
            }
        }).tooltip(move|_,cx|cx.new(|_|Hint("전체 플레이어로 돌아가기",c)).into());
        row().flex_none().w(px(if self.width>1260. {340.}else{320.})).h(px(45.)).gap(px(5.)).px(px(5.))
            .rounded(px(7.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card)).shadow(shadow(0x1d2b4512,2.,8.))
            .child(art)
            .child(col().flex_1().min_w_0().gap(px(1.))
                .child(row().w_full().min_w_0().gap(px(4.))
                    .child(line(details.title.clone(),12.,690.,c.ink).max_w(relative(0.72)))
                    .child(line(details.artist.clone(),10.,500.,c.muted).flex_1()))
                .child(row().w_full().gap(px(5.)).child(timeline)
                    .child(label(format!("{} / {}",clock(s.position),clock(s.duration)),10.,540.,c.muted))))
            .child(play).child(restore)
            .child(button(square("X",c).size(px(24.)),"mini-close",c,cx,move |d,w,cx|{
                if d.audio.as_ref().is_some_and(|a|a.now.id==id) {d.stop_audio(w,cx);}
            }).tooltip(move|_,cx|cx.new(|_|Hint("재생 중지 및 미니 플레이어 닫기",c)).into()))
    }
}

use super::*;
use super::window::{Action,Panel,Sheet};
mod sheets;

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
    node.id(id).cursor_pointer()
        .hover(|n|n.bg(rgba(0x8398b324)))
        .on_click(cx.listener(move|s,_,w,cx|{
            cx.stop_propagation();
            s.act(action,w,cx);
        }))
}

fn tip(node:Stateful<Div>,text:&'static str,c:Colors)->Stateful<Div> {
    node.tooltip(move|_,cx|cx.new(|_|mini::Hint(text,c)).into())
}

impl Panel {
    pub(super) fn scrub(&mut self,x:Pixels,end:bool,cx:&mut Context<Self>) {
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
        let mut rail=row().w_full().h(px(5.)).bg(rgb(c.edge)).rounded(px(3.)).relative()
            .child(div().h_full().rounded(px(3.)).w(relative(value)).bg(rgb(c.accent)));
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
        rail=rail.child(div().absolute().left(relative(value)).ml(px(-7.)).size(px(14.)).rounded_full()
            .bg(rgb(c.accent)).border_2().border_color(rgb(c.card)).shadow(shadow(0x00000030,2.,4.)));
        row().flex_1().px(px(7.)).min_w(px(66.)).h(px(24.)).child(rail)
            .on_children_prepainted(move |b,_,_|measure.set(b.first().copied()))
            .id(id).cursor_pointer().on_mouse_down(MouseButton::Left,cx.listener(move|s,e:&MouseDownEvent,_,cx|{
                if s.now.busy || (!volume && s.now.status.duration<=0.) {return;}
                if let Some(bounds)=area.get() {
                    s.drag=Some(Drag{bounds,volume,value:ratio(e.position.x,bounds)});
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
    }

    fn toolbar(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut bar=row().w_full().flex_none().h(px(56.)).px(px(22.)).gap(px(6.)).bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(icon("Headphones",18.,c.accent))
            .child(label("오디오북",15.,700.,c.ink).ml(px(4.))).child(grow());
        for (id,image,title,action) in [
            ("playlist","List","재생목록",Action::Sheet(Sheet::List)),
            ("bookmarks","Bookmark","북마크  B",Action::Sheet(Sheet::Bookmarks)),
            ("info","Info","파일 정보",Action::Sheet(Sheet::Info)),
            ("fullscreen","full_screen","전체 화면  Enter",Action::Full),
            ("settings","Settings","재생 설정",Action::Sheet(Sheet::Settings)),
        ] {
            let active=matches!(action,Action::Sheet(sheet) if self.sheet==sheet);
            let node=center().flex_none().h(px(34.)).px(px(10.)).rounded(px(7.)).gap(px(7.))
                .when(active,|n|n.bg(rgb(c.tint)))
                .child(icon(image,16.,if active {c.accent}else{c.ink}))
                .when(id=="settings",|n|n.child(label(title,13.,640.,c.ink)));
            bar=bar.child(tip(tap(cx,id,action,node),title,c));
        }
        bar
    }

    fn controls(&self,small:bool,wide:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let s=&self.now.status;
        let size=if small {42.}else{52.};
        let mut buttons=center().gap(px(if small {8.}else{16.}));
        for (id,image,help,action) in [
            ("prev","previous_page","이전 트랙  [",Action::Adjacent(-1)),
            ("back","RotateCcw","되감기  ←",Action::Send(Command::Skip(false))),
            ("toggle",if s.playing {"Pause"}else{"Play"},"재생 / 일시정지  Space",Action::Send(Command::Toggle)),
            ("ahead","RotateCw","앞으로 감기  →",Action::Send(Command::Skip(true))),
            ("next","next_page","다음 트랙  ]",Action::Adjacent(1)),
        ] {
            let main=id=="toggle";
            let disabled=self.now.busy || matches!(action,Action::Adjacent(n) if self.now.playlist.adjacent(n).is_none());
            let mut node=center().flex_none().gap(px(5.)).h(px(38.)).min_w(px(34.)).rounded(px(7.))
                .when(main,|n|n.size(px(size)).rounded_full().bg(rgb(c.accent)))
                .child(icon(image,if main {21.}else{17.},if main {c.button}else{c.ink}));
            if let Action::Send(Command::Skip(forward))=action {
                let skip=if forward {s.prefs.forward}else{s.prefs.back};
                node=node.child(label(skip.to_string(),12.,660.,c.ink));
            }
            buttons=if disabled {buttons.child(node.opacity(0.38))}else{
                let item=tap(cx,id,action,node).when(main,|v|v.hover(move|n|n.bg(rgb(mix(c.accent,c.ink,0.12)))));
                buttons.child(tip(item,help,c))
            };
        }
        let rate=tap(cx,"rate",Action::Sheet(Sheet::Rates),outline(c)
            .child(label(format!("{}×",s.rate()),13.,650.,c.ink)).child(icon("ChevronDown",12.,c.muted)));
        let volume=row().w(px(148.)).gap(px(4.)).child(tip(tap(cx,"mute",Action::Send(Command::Mute),
            square(if s.volume()==0. {"SoundOff"}else{"SoundOn"},c)),"음소거  M",c))
            .child(self.slider("volume",true,cx));
        if wide {row().justify_between().child(rate).child(buttons).child(volume)}
        else {col().w_full().gap(px(5.)).child(buttons).child(row().justify_between().child(rate).child(volume))}
    }

    fn stage(&self,width:f32,height:f32,cx:&Context<Self>)->Div {
        let c=self.c;
        let s=&self.now.status;
        let info=&self.now.details;
        let small=height<=700. || width<=820.;
        let wide=width>1250.;
        let inset=if small {16.}else{(width*0.06).clamp(22.,100.)};
        let padding=if small {16.}else{(height*0.04).clamp(24.,52.)};
        let cover_width=if small {(width*0.22).min(170.).min((height-265.).max(176.)/1.5)}
            else {(width*0.24).min(height*0.27).clamp(160.,300.)};
        let mut identity=col().flex_1().min_w_0().justify_center()
            .child(row().gap(px(7.)).child(icon("Headphones",14.,c.accent))
                .child(line(info.artist.clone(),14.,620.,c.muted)))
            .child(line(info.title.clone(),if small {23.}else{(width*0.032).min(40.)},748.,c.ink)
                .my(px(if small {3.}else{7.})))
            .child(line(track::name(self.now.playlist.path()),12.,510.,c.muted));
        if let Some(err)=&self.now.error {
            identity=identity.child(line(err.clone(),12.,600.,0xd05252));
        } else if self.now.busy {identity=identity.child(line("오디오북을 불러오는 중입니다.",12.,550.,c.muted));}
        let shown=if self.drag.is_some_and(|d|!d.volume) {s.duration*f64::from(self.value(false))}else{s.position};
        identity=identity.child(col().w_full().mt(px(if small {7.}else{24.})).gap(px(7.))
            .child(self.slider("position",false,cx))
            .child(row().justify_between().child(label(clock(shown),12.,550.,c.muted))
                .child(label(clock(s.duration),12.,550.,c.muted)))
            .child(self.controls(small,wide,cx)));
        if s.sleep!=Sleep::Off {
            let text=s.sleep.remaining(Instant::now()).map_or_else(||"현재 트랙 끝".to_owned(),|n|crate::interface::translated!("{} 후 정지",clock(n as f64)));
            identity=identity.child(center().mt(px(4.)).gap(px(5.)).child(icon("Clock3",13.,c.accent))
                .child(label(text,12.,600.,c.accent)));
        }
        let cover=center().w(px(cover_width)).h(px(1.5*cover_width)).flex_none()
            .when_some(info.cover.clone(),|n,p|n.child(img(p).size_full().object_fit(ObjectFit::Contain)))
            .when(info.cover.is_none(),|n|n.child(center().size_full().rounded(px(8.)).bg(rgb(c.tint))
                .border_1().border_color(rgb(c.line)).child(icon("Headphones",cover_width*0.31,c.accent))));
        row().relative().w_full().flex_none().overflow_hidden().rounded(px(14.)).border_1().border_color(rgb(c.line))
            .bg(linear_gradient(120.,linear_color_stop(rgb(c.soft),0.),linear_color_stop(rgb(mix(c.card,c.accent,0.05)),1.)))
            .when_some(info.backdrop.clone(),|node,art|node.child(div().absolute().inset_0().rounded(px(13.)).overflow_hidden()
                .child(img(art).h_full().w(relative(0.58)).object_fit(ObjectFit::Fill))))
            .px(px(inset)).py(px(padding)).gap(px(if small {20.}else{(width*0.055).min(92.)}))
            .child(cover).child(identity)
    }

    pub(super) fn body(&self,width:f32,height:f32,cx:&Context<Self>)->Div {
        let gap=if height<570. {9.}else{(height*0.025).clamp(12.,28.)};
        let inset=(width*0.03).max((width-1220.)/2.);
        let c=self.c;
        let list=&self.now.playlist;
        let tracks=col().flex_1().min_h_0().rounded(px(14.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.card)).overflow_hidden().px(px(14.)).pb(px(10.)).shadow(shadow(0x1b25370c,1.,5.))
            .child(row().w_full().flex_none().h(px(if height<565. {36.}else{51.})).justify_between()
                .child(label("재생목록",16.,690.,c.ink))
                .child(label(crate::interface::translated!("트랙 {}/{}",list.index+1,list.queue.len()),12.,560.,c.muted)))
            .child(self.playlist(false,cx));
        col().relative().size_full().bg(rgb(c.bg)).text_color(rgb(c.ink))
            .child(self.toolbar(cx))
            .child(col().flex_1().w_full().py(px(gap)).px(px(inset)).gap(px(gap))
                .child(self.stage(width,height,cx)).child(tracks))
            .when(self.sheet!=Sheet::None,|n|n.child(self.dialog(height,cx)))
    }
}

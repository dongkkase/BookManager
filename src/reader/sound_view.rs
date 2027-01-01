use super::*;
use super::super::sound::Cmd;
use crate::audio::embedded::State;

const LIT:u32=0x8dd7ff;
const TEXT:u32=0xe7eef4;
const HINT:u32=0xb5c3ce;

fn key(cx:&Context<Reader>,id:&'static str,name:&'static str,cmd:Cmd,on:bool,allowed:bool)->Div {
    let d=center().size(px(28.)).rounded(px(4.)).bg(rgb(0x30383f)).border_1().border_color(rgb(0x555f68))
        .child(icon(name,14.,if on {LIT}else{TEXT}));
    if allowed {div().flex_none().child(tap(cx,id,Action::Sound(cmd),d).hover(|n|n.bg(rgb(0x41505c))))}
    else {d.opacity(0.5)}
}

impl Reader {
    pub(super) fn sound_inline(&self,c:&leaf::epub::Cue,dx:f32,dy:f32)->Div {
        let r=c.rect;
        let track=&c.tracks[0];
        let active=self.soundtrack.active(track.id);
        let ink=self.layout.ink;
        at(r.x*dx,r.y*dy,r.w*dx,r.h*dy).flex().items_center().overflow_hidden()
            .rounded(px(5.*dx)).bg(rgba(0x30608022)).border_1().border_color(rgb(0x6c8fa4)).cursor_pointer()
            .px(px(10.*dx)).gap(px(6.*dx)).child(icon(if active {"Pause"}else{"Play"},12.*dx,ink))
            .child(label(track.title.clone(),12.*dy,500.,ink).truncate())
    }

    pub(super) fn sound_controls(&self,mut root:Div,cx:&Context<Self>)->Div {
        let o=self.prefs.audio.unwrap_or_default();
        let s=&self.soundtrack;
        let lit=s.state==State::Playing && o.gain()>0.;
        let right=self.viewport.w-18.;
        let bottom=self.viewport.h-if self.prefs.tray {168.}else if self.scrolling() {56.}else{47.};
        let lamp=at(right-38.,bottom-36.,38.,36.).occlude().flex().items_center().justify_center()
            .rounded(px(18.)).bg(rgba(0x222a30e8)).border_1().border_color(rgb(if lit {0x4391b8}else{0x616971}))
            .shadow(shadow(0x00000055,2.,8.))
            .child(icon("Music",16.,if lit {LIT}else{0xc3ccd3}))
            .opacity(if s.menu || lit {1.}else{0.58});
        root=root.child(tap(cx,"epub-audio",Action::Sound(Cmd::Menu),lamp).hover(|n|n.opacity(1.)));
        if !s.menu {return root;}
        let width=(self.viewport.w-36.).clamp(265.,320.);
        let top=(bottom-44.-122.).max(8.);
        let allowed=!s.items.is_empty() && !s.suspended;
        let play=matches!(s.state,State::Playing|State::Loading);
        let status=if s.suspended {"낭독 또는 다른 창 사용 중"}
            else if s.items.is_empty() {"이 쪽에 오디오 없음"}
            else {match s.state {State::Loading=>"불러오는 중",State::Playing=>"재생 중",
                State::Failed=>"재생 실패",State::Ended=>"재생 완료",_=>"일시 정지"}};
        let title=s.entry().map_or_else(||"오디오 없음".to_string(),|it|it.track.title.clone());
        let pick=row().w_full().h(px(28.)).rounded(px(4.)).bg(rgb(0x30383f)).border_1().border_color(rgb(0x555f68))
            .px(px(6.)).child(label(title,12.,500.,TEXT).truncate().flex_1().min_w_0()).child(icon("ChevronDown",13.,HINT));
        let check=center().size(px(14.)).rounded(px(3.)).border_1().border_color(rgb(0x6397ad))
            .when(o.autoplay,|d|d.bg(rgb(LIT)).child(icon("Check",12.,0x152532)));
        let volume_width=width-190.;
        let vol_left=right-11.-38.-volume_width;
        let slider=at(vol_left,top+85.,volume_width,26.).occlude().cursor_pointer()
            .child(at(0.,11.,volume_width,4.).rounded(px(2.)).bg(rgb(0x63727a)))
            .child(at(0.,11.,volume_width*o.volume,4.).rounded(px(2.)).bg(rgb(0x5ab8ea)))
            .child(at(volume_width*o.volume-6.,7.,12.,12.).rounded(px(6.)).bg(rgb(LIT)))
            .on_mouse_down(MouseButton::Left,cx.listener(move|r,e:&gpui::MouseDownEvent,w,cx|{
                cx.stop_propagation();
                r.drag=Some(Drag::Volume(vol_left,volume_width));
                r.sound_volume(e.position.x.into(),vol_left,volume_width,w,cx);
            }));
        let menu=at(right-width,top,width,122.).occlude().flex().flex_col().gap(px(8.)).p(px(10.))
            .bg(rgba(0x23282df8)).border_1().border_color(rgb(0x535c64)).rounded(px(8.)).shadow(shadow(0x00000077,6.,22.))
            .child(row().gap(px(8.)).child(label("본문 오디오",13.,650.,TEXT))
                .child(label(status,11.,500.,HINT).flex_1().min_w_0().truncate())
                .child(key(cx,"audio-close","X",Cmd::Menu,false,true)))
            .child(row().gap(px(8.)).child(key(cx,"cue-play",if play {"Pause"}else{"Play"},Cmd::Play,play,allowed))
                .child(if allowed {div().flex_1().min_w_0().child(tap(cx,"cue-pick",Action::Sound(Cmd::Choices),pick))}
                    else {pick.flex_1().opacity(0.5)}))
            .child(row().gap(px(8.)).child(tap(cx,"cue-auto",Action::Sound(Cmd::Auto),row().gap(px(4.)).child(check)
                .child(label("자동 재생",12.,500.,TEXT))))
                .child(tap(cx,"cue-mute",Action::Sound(Cmd::Mute),center().h(px(28.)).px(px(6.)).rounded(px(4.))
                    .bg(rgb(if o.muted {0x136080}else{0x30383f})).child(label("음소거",11.,500.,if o.muted {LIT}else{TEXT}))))
                .child(grow()).child(label(format!("{:.0}%",o.volume*100.),11.,500.,HINT)));
        root=root.child(menu).child(slider);
        if s.choices {
            let height=(s.items.len() as f32*30.+8.).min(top-4.).clamp(4.,248.);
            let choices=at(right-width+32.,top-height+4.,width-32.,height).occlude()
                .rounded(px(6.)).bg(rgb(0x30383f)).border_1().border_color(rgb(0x555f68))
                .shadow(shadow(0x00000077,6.,22.)).p(px(3.)).id("cue-list").overflow_y_scroll()
                .children(s.items.iter().enumerate().map(|(i,it)|{
                    let selected=Some(it.track.id)==s.current;
                    tap(cx,("cue-track",i),Action::Sound(Cmd::Select(it.track.id)),
                        row().h(px(30.)).gap(px(6.)).px(px(6.)).rounded(px(4.))
                            .child(icon(if s.active(it.track.id) {"Pause"}else{"Play"},11.,HINT))
                            .child(label(it.track.title.clone(),12.,500.,if selected {LIT}else{TEXT}).truncate()))
                        .hover(|n|n.bg(rgb(0x435563)))
                }));
            root=root.child(crate::style::scroll::Area(choices));
        }
        root
    }
}

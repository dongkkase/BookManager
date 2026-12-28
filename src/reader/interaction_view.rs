use super::*;
use super::super::interactions::Cmd;

impl Reader {
    pub(super) fn return_link(&self,cx:&Context<Self>)->Div {
        at(18.,self.top()+self.stage().h-59.,139.,35.).occlude().flex().items_center()
            .rounded(px(18.)).border_1().border_color(rgb(chrome().line)).bg(rgba((chrome().card << 8) | 0xf8)).shadow(shadow(0x0c234039,3.,10.))
            .child(tap(cx,"epub-return",Action::Interact(Cmd::Back),center().h_full().flex_1().gap(px(5.))
                .rounded(px(17.)).child(icon("ChevronLeft",15.,chrome().accent)).child(label("돌아가기",13.,650.,chrome().accent)))
                .hover(|n|n.bg(rgb(chrome().tint))))
            .child(tap(cx,"epub-forget",Action::Interact(Cmd::Forget),center().size(px(30.)).mr(px(2.))
                .rounded(px(16.)).child(icon("X",13.,chrome().muted))).hover(|n|n.bg(rgb(chrome().soft))))
    }

    pub(super) fn interaction_view(&self,cx:&Context<Self>)->Div {
        let backdrop=at(0.,0.,self.viewport.w,self.viewport.h).occlude().child(crate::style::backdrop(rgba(0x00000094), 5.))
            .flex().items_center().justify_center()
            .on_mouse_down(MouseButton::Left,cx.listener(|r,_,w,cx|{
                cx.stop_propagation();
                r.interaction_cmd(Cmd::Close,w,cx);
            }));
        let panel=div().relative().on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation());
        if let Some(url)=self.interaction.site.as_deref() {
            let host=url::Url::parse(url).ok().and_then(|u|u.host_str().map(String::from)).unwrap_or_default();
            let cancel=tap(cx,"site-cancel",Action::Interact(Cmd::Close),center().h(px(34.)).px(px(16.))
                .bg(rgb(chrome().soft)).rounded(px(7.)).child(label("취소",13.,600.,chrome().muted))).hover(|b|b.bg(rgb(chrome().tint)));
            let open=tap(cx,"site-open",Action::Interact(Cmd::Open),center().h(px(34.)).px(px(16.))
                .bg(rgb(chrome().accent)).rounded(px(7.)).child(label("브라우저에서 열기",13.,600.,chrome().button))).hover(|b|b.bg(rgb(mix(chrome().accent,chrome().ink,0.14))));
            return backdrop.child(panel.w(px((self.viewport.w-32.).clamp(260.,460.))).p(px(22.)).bg(rgb(chrome().card))
                .rounded(px(14.)).shadow(shadow(0x00000066,14.,40.)).flex().flex_col().gap(px(10.))
                .child(label("외부 링크를 열까요?",17.,700.,chrome().ink))
                .child(label(host,14.,650.,chrome().accent).truncate())
                .child(label(url.to_owned(),12.,500.,chrome().muted).truncate())
                .child(row().mt(px(9.)).justify_end().gap(px(8.)).child(cancel).child(open)));
        }
        let Some(photo)=&self.interaction.photo else {return backdrop;};
        let (size,area)=photo.frame(self.viewport);
        let bounds=photo.rect(self.viewport);
        let mut photo_box=at(17.,17.,area.w,area.h).overflow_hidden()
            .on_scroll(cx.listener(|r,e:&gpui::ScrollEvent,w,cx|{
                cx.stop_propagation();
                let d=f32::from(e.delta.pixel_delta(px(12.)).y);
                if d.abs()>=1. {r.interaction_cmd(Cmd::Zoom(if d>0.{1}else{-1}),w,cx);}
            }));
        if let Some(pic)=&photo.picture {
            photo_box=photo_box.child(at(bounds.x,bounds.y,bounds.w,bounds.h).cursor_move()
                .on_mouse_down(MouseButton::Left,cx.listener(|r,e:&gpui::MouseDownEvent,w,cx|{
                    cx.stop_propagation();
                    if e.click_count>=2 {
                        let step=if r.interaction.photo.as_ref().is_some_and(|p|p.zoom>1.) {0}else{3};
                        r.interaction_cmd(Cmd::Zoom(step),w,cx);
                    } else {
                        r.drag=Some(Drag::Enlarge(e.position.x.into(),f32::from(e.position.y)-r.page_top_in_window()));
                    }
                })).child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain)));
        } else {
            photo_box=photo_box.child(center().size_full().child(label("그림을 불러오는 중",14.,500.,WHITE)));
        }
        let button=|id:&'static str,name:&'static str,op|tap(cx,id,Action::Interact(op),center().size(px(32.))
            .rounded(px(16.)).border_1().border_color(rgba(0xffffff29)).bg(rgba(0x202020db)).child(icon(name,15.,WHITE)))
            .hover(|n|n.bg(rgb(0x3498db)));
        backdrop.child(panel.w(px(size.w)).h(px(size.h)).bg(rgba(0x121212db)).border_1().border_color(rgba(0xffffff29))
            .rounded(px(8.)).shadow(shadow(0x0000009e,22.,60.))
            .child(photo_box)
            .child(at(17.,size.h-34.,area.w,24.).flex().justify_center()
                .child(label(photo.alt.clone(),12.,500.,0xd2d2d2).truncate()))
            .child(at(size.w-45.,11.,32.,32.).child(button("epub-photo-close","X",Cmd::Close)))
            .when(photo.zoom>1.,|n|n.child(at(12.,12.,128.,32.).flex().items_center().gap(px(4.))
                .child(button("epub-photo-minus","Minus",Cmd::Zoom(-1)))
                .child(tap(cx,"epub-photo-fit",Action::Interact(Cmd::Zoom(0)),center().h_full().w(px(54.)).bg(rgba(0x202020db))
                    .rounded(px(15.)).child(label(format!("{:.0}%",photo.zoom*100.),12.,600.,WHITE))))
                .child(button("epub-photo-plus","Plus",Cmd::Zoom(1))))))
    }
}

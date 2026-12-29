use super::*;
use super::super::interactions::Cmd;

impl Reader {
    pub(super) fn picture_targets(&self, mut book: Div, cx: &Context<Self>) -> Div {
        if self.session.kind != "epub" || !self.layout.optimized || self.animation.is_some() || self.reflowing {
            return book;
        }
        let area = self.stage();
        let stage = Rect { x: 0., y: 0., w: area.w, h: area.h };
        for place in self.places(self.page) {
            let page = place.index;
            let Some(text) = self.text_at(page) else { continue; };
            let size = self.meta.sizes[page];
            let dx = place.rect.w / size.w;
            let dy = place.rect.h / size.h;
            for (slot, &(r, asset)) in text.illustrations.iter().take(512).enumerate() {
                let x = place.rect.x + r.x * dx;
                let y = place.rect.y + r.y * dy;
                let (width, height) = (r.w * dx, r.h * dy);
                if page_intersection(stage, Rect { x, y, w: width, h: height }).is_none() { continue; }
                if text.links.iter().map(|a| a.0).chain(text.sites.iter().map(|a| a.0))
                    .chain(text.toggles.iter().map(|a| a.0))
                    .chain(text.cues.iter().filter(|c| c.button).map(|c| c.rect))
                    .any(|link| page_intersection(link, r).is_some()) { continue; }
                let index = page * 512 + slot;
                let outline = at(-5., -5., width + 10., height + 10.)
                    .border_2().border_color(rgba(0x3498dbdb)).rounded(px(8.));
                let halo = at(-6., -6., width + 12., height + 12.)
                    .border(px(6.)).border_color(rgba(0x3498db2e)).rounded(px(9.));
                let gutter = (x - place.rect.x - self.layout.pad_x * dx).clamp(0., 6.);
                let target = Controls::focus_target(at(gutter, 0., width, height), ("epub-illustration", index), false, cx)
                    .cursor_pointer().opacity(0.).hover(|n| n.opacity(1.)).focus_visible(|n| n.opacity(1.))
                    .child(halo).child(outline)
                    .on_click(cx.listener(move |s, e: &gpui::ClickEvent, w, cx| {
                        if !matches!(e, gpui::ClickEvent::Keyboard(_)) || s.interaction.modal() || s.panel != Panel::None { return; }
                        cx.stop_propagation();
                        s.enlarge(page, asset, cx);
                        if s.interaction.photo.is_some() {
                            s.interaction.return_picture = Some(index);
                            w.focus(&s.focus, cx);
                        }
                    }));
                book = book.child(at(x - gutter, y, width + gutter * 2., height + 6.).overflow_hidden()
                    .child(crate::style::title_hint(target, "이미지 크게 보기", chrome())));
            }
        }
        book
    }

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
        let mut photo_box=at(18.,18.,area.w,area.h).overflow_hidden()
            .on_scroll(cx.listener(|r,e:&gpui::ScrollEvent,w,cx|{
                cx.stop_propagation();
                let d=f32::from(e.delta.pixel_delta(px(12.)).y);
                if d.abs()>=1. {r.interaction_cmd(Cmd::Zoom(if d>0.{1}else{-1}),w,cx);}
            }));
        if let Some(pic)=&photo.picture {
            photo_box=photo_box.child(at(bounds.x,bounds.y,bounds.w,bounds.h).when(photo.zoom > 1., |n| n.cursor_move())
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
        let button = |id: &'static str, name: &'static str, op| {
            let key = Button::Panel(id, 0);
            let amount = key.amount(self);
            let fill = mix(0x202020, 0x3498db, amount);
            let line = mix(0xffffff, 0x3498db, amount);
            let close = id == "epub-photo-close";
            let target = tap(cx, id, Action::Interact(op), center().size(px(32.)).rounded_full().border_1()
                .border_color(rgba((line << 8) | (41. + 143. * amount) as u32))
                .bg(rgba((fill << 8) | (219. + 36. * amount) as u32))
                .child(icon(name, if close { 13.3 } else { 15. }, WHITE)));
            let target = key.watch(target, cx);
            if close { explain(target, "닫기", chrome()) } else { target }
        };
        let caption = (crate::interface::size(12.) * 1.44).round();
        backdrop.child(panel.w(px(size.w)).h(px(size.h)).bg(rgba(0x121212db)).border_1().border_color(rgba(0xffffff29))
            .rounded(px(8.)).shadow(shadow(0x0000009e,22.,60.))
            .child(photo_box)
            .when(!photo.alt.is_empty(), |n| n.child(at(18., size.h - 14. - caption, area.w, caption)
                .flex().justify_center().child(label(photo.alt.clone(), 12., 400., WHITE)
                    .line_height(px(caption)).opacity(0.74).truncate())))
            .child(at(size.w - 46., 12., 32., 32.).child(button("epub-photo-close", "ReaderXmark", Cmd::Close)))
            .when(photo.zoom>1.,|n|n.child(at(12.,12.,128.,32.).flex().items_center().gap(px(4.))
                .child(button("epub-photo-minus","Minus",Cmd::Zoom(-1)))
                .child(tap(cx,"epub-photo-fit",Action::Interact(Cmd::Zoom(0)),center().h_full().w(px(54.)).bg(rgba(0x202020db))
                    .rounded(px(15.)).child(label(format!("{:.0}%",photo.zoom*100.),12.,600.,WHITE))))
                .child(button("epub-photo-plus","Plus",Cmd::Zoom(1))))))
    }
}

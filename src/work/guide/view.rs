use super::*;

pub(super) fn pill(name:String,selected:bool,c:Colors)->Div {
    row().flex_none().h(px(interface::row_height(32.))).px(px(10.)).rounded(px(7.))
        .bg(rgb(if selected {c.tint}else{c.card}))
        .child(label(name,12.,if selected {670.}else{560.},if selected {c.accent}else{c.muted}))
}

pub(super) fn paragraph(text:String,points:f32,color:u32)->Div{
    div().text_size(px(interface::size(points))).line_height(px(interface::size(points*1.6))).text_color(rgb(color)).child(text)
}

impl Desk {
    pub(super) fn guide_button(&self,action:Action,id:usize,node:Div,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let g=&self.work.guide;
        let active=g.highlight==Some(action);
        let item=node.border_1().border_color(if active{rgb(c.accent)}else{rgba(0)});
        let item=if active && g.reveal.get()==Some(action) && self.guide_page()==Page::Support {
            let show=g.reveal.clone();
            let scroll=g.support.clone();
            let entity=cx.entity_id();
            item.on_children_prepainted(move|bounds,w,_|{
                if show.get()!=Some(action){return;}
                show.set(None);
                let Some(b)=bounds.first() else{return;};
                let viewport=scroll.bounds();
                let shift=(viewport.top()+px(10.)-b.top()).max(px(0.))+
                    (viewport.bottom()-px(10.)-b.bottom()).min(px(0.));
                if shift!=px(0.){
                    let y=(scroll.offset().y+shift).clamp(-scroll.max_offset().y.max(px(0.)),px(0.));
                    scroll.set_offset(point(px(0.),y));
                    w.on_next_frame(move|_,cx|cx.notify(entity));
                }
            })
        }else{item};
        button(item,("guide",id),c,cx,move|s,w,cx|s.activate_guide(action,w,cx))
    }

    pub(super) fn guide_scroller(&self,scroll:&ScrollHandle,body:Stateful<Div>,cx:&Context<Self>)->Div{
        let geometry=|s:&ScrollHandle|(s.bounds().size.height,s.max_offset().y,s.offset().y);
        let measured=geometry(scroll);
        let check=scroll.clone();
        let entity=cx.entity_id();
        div().relative().w_full().flex_1().min_h_0().min_w_0()
            .on_children_prepainted(move|_,w,_|{
                if geometry(&check)!=measured{w.on_next_frame(move|_,cx|cx.notify(entity));}
            })
            .child(body.track_scroll(scroll).on_scroll(cx.listener(|_,_,_,cx|cx.notify())))
            .child(self.scroll_thumb(scroll,f32::from(measured.0),4,cx))
    }

    fn guide_content(&self,page:Page,width:f32,cx:&Context<Self>)->Div{
        if page==Page::Keys{return div().w_full().flex_1().min_w_0().min_h_0().child(self.shortcuts_view(width,cx));}
        self.guide_scroller(&self.work.guide.support,self.help_view(width,cx),cx)
    }

    pub(in crate::work) fn guide_header(&self,cx:&Context<Self>)->Div{
        let c=self.c;
        let mut header=row().w_full().flex_none().gap(px(8.)).py(px(17.))
            .child(line("업데이트",23.,740.,c.ink)).child(grow());
        for (i,(title,name,page)) in [("릴리스 노트","History",Page::News),("단축키","Keyboard",Page::Keys),
            ("도움말","CircleHelp",Page::Support)].into_iter().enumerate(){
            let active=self.work.guide.page==page;
            let item=if active{chip(name,title,c)}else{outline(c).child(icon(name,14.,c.muted)).child(label(title,12.,620.,c.ink))};
            header=header.child(self.guide_button(Action::Page(page),i,item,cx));
        }
        header
    }

    pub(in crate::work) fn guide_workspace(&self,width:f32,cx:&Context<Self>)->Div{
        center().size_full().items_start().bg(rgb(self.c.bg)).child(col().w(px(width)).h_full().pb(px(19.))
            .child(self.guide_header(cx)).child(self.guide_content(self.work.guide.page,width,cx)))
    }

    pub(crate) fn guide_window(&self,cx:&Context<Self>)->Div{
        let c=self.c;
        let width=1090f32.min(self.width-32.);
        let height=840f32.min(self.height*0.86);
        let page=self.guide_page();
        let (name,title)=if page==Page::Keys {("Keyboard","단축키 안내")}else{("CircleHelp","도움말 및 지원")};
        let bar=row().w_full().flex_none().gap(px(9.)).px(px(16.)).h(px(interface::row_height(54.))).bg(rgb(c.card))
            .child(icon(name,18.,c.accent)).child(label(title,16.,710.,c.ink)).child(grow())
            .child(explain(self.guide_button(Action::Close,9,square("X",c),cx),"도움말 닫기",c));
        let pane=card(c).w(px(width)).h(px(height)).rounded(px(14.)).overflow_hidden().occlude()
            .bg(rgb(c.bg)).shadow(shadow(0x10203636,8.,28.)).child(bar).child(hairline(c.line))
            .child(col().w_full().flex_1().min_h_0().p(px(16.)).child(self.guide_content(page,width-32.,cx)))
            .when_some(self.status.as_deref(),|n,text|n.child(line(interface::tr(text).to_owned(),12.5,620.,c.accent)
                .w_full().px(px(18.)).pb(px(12.))));
        center().absolute().left_0().top_0().size_full()
            .child(div().absolute().size_full().occlude().bg(rgba(0x0a162844))
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx|{
                    s.close_guide(w,cx);
                    cx.stop_propagation();
                })))
            .child(pane)
    }
}

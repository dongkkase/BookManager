use super::*;

impl Desk {
    fn device_toolbar(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.studio().device;
        let chooser=|kind:Popup,name:String,id:&'static str|{
            let open=d.popup==Some(kind);
            button(toggle(open,name,c),id,c,cx,move|s,w,cx|{
                s.studio_mut().device.popup=(!open).then_some(kind);
                s.focus.focus(w,cx);
                cx.notify();
            })
        };
        let zoom=if let Some(z)=d.zoom {format!("{z:.0}% ▾")} else {crate::interface::translated!("창에 맞춤 {}% ▾",format!("{:.0}",d.camera().scale*100.))};
        let field=|i:usize|outline(c).w(px(62.)).child(d.fields[i].clone());
        let bar=row().w_full().px(px(9.)).gap(px(6.)).flex_wrap().py(px(5.)).flex_none().bg(rgb(c.card))
            .child(button(toggle(false,"편집",c),"proof-edit",c,cx,Self::writer_device))
            .child(chooser(Popup::Chapters,crate::interface::tr("장 목록 ▾").into(),"proof-contents"))
            .child(rule(c.line,18.))
            .child(chooser(Popup::Device,format!("{} ▾",SIZES[d.preset].0),"proof-sizes"))
            .child(field(0)).child(muted("×",c)).child(field(1))
            .child(button(toggle(false,"회전",c),"proof-rotate",c,cx,|s,w,cx|s.device_size(0,true,w,cx)))
            .child(chooser(Popup::Zoom,zoom,"proof-zoom"))
            .child(button(toggle(!d.dark,"라이트",c),"proof-light",c,cx,|s,_,cx|{
                s.studio_mut().device.dark=false;
                cx.notify();
            }))
            .child(button(toggle(d.dark,"다크",c),"proof-dark",c,cx,|s,_,cx|{
                s.studio_mut().device.dark=true;
                cx.notify();
            }))
            .child(grow())
            .child(button(toggle(false,"XHTML",c),"proof-markup",c,cx,Self::writer_source))
            .child(button(toggle(false,"공통 CSS",c),"proof-css",c,cx,|s,w,cx|s.writer_prompt(Dialog::Css(false),w,cx)))
            .child(button(toggle(false,"장 CSS",c),"proof-ch-css",c,cx,|s,w,cx|s.writer_prompt(Dialog::Css(true),w,cx)));
        let mut area=col().w_full().flex_none().child(bar);
        let mut choices=row().w_full().gap(px(5.)).px(px(10.)).py(px(6.)).flex_wrap().bg(rgb(c.card));
        match d.popup {
            Some(Popup::Device)=>{
                for (i,(name,[width,height])) in SIZES.iter().enumerate() {
                    let option=if i==0 {name.to_string()} else {format!("{name}  {width}×{height}")};
                    choices=choices.child(button(toggle(d.preset==i,option,c),("proof-preset",i),c,cx,move|s,w,cx|s.device_size(i,false,w,cx)));
                }
                area=area.child(choices);
            }
            Some(Popup::Zoom)=>{
                for z in [0usize,25,50,75,100,125,150,200] {
                    let zoom=(z!=0).then_some(z as f32);
                    let title=if z==0 {crate::interface::tr("창에 맞춤").into()} else {format!("{z}%")};
                    choices=choices.child(button(toggle(d.zoom==zoom,title,c),("proof-percent",z),c,cx,move|s,_,cx|{
                        s.studio_mut().device.scale(zoom,None);
                        cx.notify();
                    }));
                }
                area=area.child(choices);
            }
            _=>{}
        }
        area
    }

    fn proof_stage(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.studio().device;
        let cell=d.bounds.clone();
        let id=cx.entity_id();
        let mut stage=div().relative().flex_1().min_h_0().min_w_0().overflow_hidden()
            .child(canvas(move|bounds,_,cx|{
                if cell.replace(bounds)!=bounds {cx.notify(id);}
            },|_,_,_,_|{}).absolute().size_full());
        if let Some(error)=&d.error {
            return stage.child(center().size_full().child(label(error.clone(),13.,580.,0xc55b38)));
        }
        let Some(p)=&d.pages else {
            return stage.child(center().size_full().child(muted("본문 준비 중…",c)));
        };
        let camera=d.camera();
        let [left,top]=camera.origin(d.position);
        let [width,height]=camera.size;
        let paper=if d.dark {0x1e2127} else {0xffffff};
        let mut surface=div().absolute().left(px(left)).top(px(top)).w(px(width)).h(px(height))
            .overflow_hidden().bg(rgb(paper)).shadow_md();
        for i in d.visible(p) {
            if let Some(image)=p.pictures.get(&i) {
                let dy=(p.offsets[i]-d.position.top)*camera.scale;
                let h=(p.offsets[i+1]-p.offsets[i])*camera.scale;
                surface=surface.child(div().absolute().top(px(dy)).left_0().w_full().h(px(h.ceil())).overflow_hidden()
                    .child(img(image.clone()).object_fit(ObjectFit::Fill).w(px(width)).h(px(height)).flex_none()));
            }
        }
        if camera.limit>0. {
            let thumb=(height*height/(height+camera.limit*camera.scale)).clamp(10_f32.min(height),height);
            let y=(height-thumb)*d.position.top/camera.limit;
            surface=surface.child(div().absolute().right(px(1.)).top(px(y)).h(px(thumb)).w(px(4.)).rounded_full().bg(rgba(0x86969aa0)));
        }
        stage=stage.child(surface);
        for i in 0..2 {
            if camera.overflow[i]<=0. {continue;}
            let length=camera.space[i]*camera.space[i]/camera.size[i];
            let offset=(camera.space[i]-length)*d.position.pan[i]/camera.overflow[i];
            let thumb=div().absolute().bg(rgba(0x627179b0)).rounded_full();
            stage=stage.child(if i==0 {thumb.bottom_0().left(px(offset)).w(px(length)).h(px(5.))}
                else {thumb.right_0().top(px(offset)).h(px(length)).w(px(5.))});
        }
        stage
    }

    pub(in crate::work::tools::writer) fn device_area(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.studio().device;
        let i=s.i;
        let count=s.project().chapters.len();
        let mut content=row().flex_1().w_full().min_h_0();
        if d.popup==Some(Popup::Chapters) {
            let list=uniform_list("proof-jump",count,cx.processor(move|desk,range:Range<usize>,_,cx|{
                let t=desk.studio();
                range.filter_map(|j|{
                    let entry=t.session.as_ref()?.project().chapters.get(j)?;
                    let name=format!("{}.  {}",j+1,entry.name());
                    Some(button(toggle(i==j,name,c).w_full().overflow_hidden(),("proof-go",j),c,cx,move|s,w,cx|s.device_choose(j,None,w,cx)))
                }).collect::<Vec<_>>()
            })).size_full();
            content=content.child(div().w(px(210.)).h_full().p(px(7.)).bg(rgb(c.card)).child(list));
        }
        let nav=|forward:bool|{
            let on=if forward {i+1<count} else {i>0};
            let label=if forward {"다음 장  →"} else {"←  이전 장"};
            button(toggle(false,label,c).when(!on,|v|v.opacity(0.37)),("proof-neighbor",usize::from(forward)),c,cx,
                move|s,w,cx|if on {s.device_move(forward,w,cx)})
        };
        let hint=if d.waiting() {"준비 중"} else if d.camera().edge(d.position,true) && i+1<count {"다시 내려 다음 장"}
            else if d.camera().edge(d.position,false) && i>0 {"다시 올려 이전 장"} else if cfg!(target_os="macos") {"⌘ + 스크롤로 확대"} else {"Ctrl + 휠로 확대"};
        let footer=row().h(px(42.)).w_full().px(px(10.)).flex_none().bg(rgb(c.card)).gap(px(11.))
            .child(nav(false)).child(grow())
            .child(label(format!("{} / {}",i+1,count),12.,570.,c.muted))
            .child(line(s.current().name().to_string(),13.,620.,c.ink).max_w(px(245.)).min_w_0())
            .when(self.width>=960.,|v|v.child(muted(hint,c)))
            .child(grow()).child(nav(true));
        let center=col().h_full().flex_1().min_w_0().overflow_hidden()
            .on_scroll(cx.listener(Self::device_scroll))
            .child(div().flex().flex_col().w_full().min_h_0().flex_1().p(px(14.)).child(self.proof_stage(cx)))
            .child(footer);
        col().flex_1().min_h_0().w_full().child(self.device_toolbar(cx)).child(hairline(c.line)).child(content.child(center))
    }
}

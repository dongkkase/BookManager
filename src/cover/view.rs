use super::*;

fn image_at(image:Picture,cx:f32,cy:f32,width:f32,height:f32)->Div {
    div().absolute().left(px(cx-width/2.)).top(px(cy-height/2.)).w(px(width)).h(px(height))
        .child(img(image).size_full().object_fit(ObjectFit::Fill))
}

impl Desk {
    pub fn cover_view(&mut self,w:&mut Window,cx:&mut Context<Self>)->Div {
        let reduced=cx.global::<settings::Motion>().reduced(cx);
        let Some(g)=self.preview.gallery.as_mut() else { self.menu=Menu::None; return div() };
        let fraction=g.amount(reduced);
        if fraction<1. || g.closing.is_some() {w.request_animation_frame();}
        let (width,height)=(self.width,self.height);
        let ratio=g.image.as_ref().map(|image|{
            let (a,b)=raster::dimensions(image);
            a as f32/b.max(1) as f32
        }).unwrap_or(2./3.);
        let h=display_height(width,height,ratio);
        let orig=self.preview.anchor.get().map(|r| (f32::from(r.origin.x+r.size.width/2.),
            f32::from(r.origin.y+r.size.height/2.),f32::from(r.size.height)))
            .unwrap_or((width/2.,height/2.,h));
        let interpolate=|a:f32,b:f32|a+(b-a)*fraction;
        let x=interpolate(orig.0,width/2.);
        let y=interpolate(orig.1,height/2.-12.);
        let mouse=w.mouse_position();
        let tilt=!reduced && fraction>=1. && w.is_window_active() && w.is_window_hovered() && g.closing.is_none();
        let input=[(f32::from(mouse.x)-x)*2./(h*ratio),(f32::from(mouse.y)-y)*2./h];
        let over=tilt && input.iter().all(|p|p.abs()<=1.);
        g.pointer(if over {input}else{[0.,0.]},h,self.preview.version,w,cx);
        let zoom=if tilt {g.tilt.position.iter().map(|c|c.abs()).fold(0.,f32::max).min(1.)*0.02}else{0.};
        let bh=interpolate(orig.2,h)*(1.+zoom);
        let bw=bh*ratio;
        let mut area=div().id("cover-preview").absolute().size_full().occlude().overflow_hidden()
            .on_mouse_move(cx.listener(|_,_,_,cx|cx.notify())).on_hover(cx.listener(|_,_,_,cx|cx.notify()))
            .child(div().absolute().size_full().bg(rgba(0x070d18ea)).opacity(fraction)
                .on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx|s.close_cover(w,cx))));
        if let Some(halo)=&g.halo {
            area=area.child(image_at(halo.image.clone(),x,y,bw*1.22*halo.width,bh*1.22*halo.height).opacity(0.78*fraction));
        }
        let poster=div().absolute().left(px(x-bw/2.)).top(px(y-bh/2.)).w(px(bw)).h(px(bh)).rounded(px(8.)).occlude();
        if let Some(image)=&g.image {
            if tilt && let Some(tilted)=&g.tilted {
                area=area.child(image_at(tilted.clone(),x,y,bw*raster::PAD,bh*raster::PAD).occlude());
            } else {
                area=area.child(poster.shadow(shadow(0x03071375,24.,46.)).border_1().border_color(rgba(0xffffff30))
                    .child(img(image.clone()).size_full().object_fit(ObjectFit::Contain).rounded(px(7.))));
            }
        } else {
            area=area.child(poster.flex().items_center().justify_center().bg(rgb(0x182330))
                .child(label(if g.loading {"표지를 불러오는 중…"}else{"표지를 불러올 수 없습니다."},14.,600.,0xd4dfed)));
        }
        let (title, author, filename) = match &g.source {
            Origin::Library(_) => {
                let book = &self.lib.books[g.id()];
                (book.title.clone(), book.author.clone(), Some(book.name()).filter(|name| *name != book.title))
            }
            Origin::Search {title, author} => (title.clone(),author.clone(),None),
        };
        let mut controls=div().absolute().size_full().opacity(fraction)
            .child(row().absolute().left(px(28.)).top(px(22.)).gap(px(13.))
                .child(label("표지 크게 보기",14.,650.,0xf4f7fb))
                .child(label(format!("{}   /   {}",number(g.at+1),number(g.count())),13.,510.,0xc5d0dc)))
            .child(click(center().absolute().right(px(24.)).top(px(15.)).size(px(39.)).rounded_full().bg(rgba(0xffffff18))
                .child(icon("X",20.,0xffffff)),"close-preview",cx,Self::close_cover).hover(|n|n.bg(rgba(0xffffff32))))
            .child(col().absolute().left(px(26.)).bottom(px(17.)).max_w(px((width-230.).max(110.))).gap(px(2.))
                .child(line(title,16.,680.,0xffffff))
                .when(!author.is_empty(),|d|d.child(line(author,12.,510.,0xe2ebf4)))
                .when_some(filename,|d,filename|d.child(line(filename,11.,500.,0xb8c6d7))))
            .child(row().absolute().right(px(26.)).bottom(px(24.)).gap(px(14.))
                .when(g.items.len()>1,|d|d.child(label("←  →   이동",12.,600.,0xcfd9e6)))
                .child(label("Esc   닫기",12.,600.,0xcfd9e6)));
        if g.items.len()>1 {
            for (i,delta) in [-1isize,1].into_iter().enumerate() {
                let enabled = g.destination(delta).is_some();
                let pos=((h*ratio)/2.+(width*0.01).clamp(8.,16.)+27.).min(width/2.-38.);
                let node=center().absolute().left(px(width/2.+delta as f32*pos-27.)).top(px(height/2.-39.))
                    .rounded_full().size(px(54.)).bg(rgba(0x0a122667)).border_1().border_color(rgba(0xffffff38))
                    .child(icon(if i==0 {"ChevronLeft"}else{"ChevronRight"},25.,0xffffff));
                controls=if enabled {controls.child(click(node,("step-preview",i),cx,move|s,w,cx|s.step_cover(delta,w,cx))
                    .hover(|d|d.bg(rgba(0xffffff33))))} else {controls.child(node.opacity(0.35))};
            }
        }
        div().absolute().size_full().child(area.child(controls))
    }
}

use super::*;

#[derive(Clone,Copy)]
pub(super) struct Grip {
    at:usize,
    start:Pixels,
    width:Pixels,
    limit:Pixels,
    factor:f32,
}

pub(super) struct Image {
    area:Bounds<Pixels>,
    handle:Bounds<Pixels>,
}

impl Grip {
    fn width(&self,mouse:Pixels)->Pixels {
        (self.width+(mouse-self.start)*self.factor).clamp(px(1.),self.limit)
    }
    pub(super) fn release(self,mouse:Pixels,cx:&mut Context<Manuscript>) {
        if (mouse-self.start).abs()>px(1.) {
            cx.emit(Signal::Scale(self.at,self.width(mouse).into(),self.limit.into()));
        }
        cx.notify();
    }
}

pub(super) fn locate(layout:&Layout,at:usize)->Option<Image> {
    let part=layout.parts.iter().find(|p|p.start==at)?;
    let img=part.object.as_ref()?;
    img.image.as_ref()?;
    let area=Bounds::new(point(layout.left+part.dx,part.top),size(img.width,img.height));
    let handle=Bounds::new(area.bottom_right()-point(px(10.),px(10.)),size(px(15.),px(15.)));
    Some(Image{area,handle})
}

impl Manuscript {
    pub fn paper_width(&self)->f64 {
        let width=self.layout.bounds.right()-self.layout.left-px(13.);
        if width<px(16.) {680.} else {f32::from(width) as f64}
    }

    pub fn caption(&self,at:usize)->Option<Bounds<Pixels>> {
        let img=locate(&self.layout,at)?;
        let page=self.layout.bounds;
        if img.area.bottom()<page.top() || img.area.bottom()+px(27.)>page.bottom() {return None;}
        let width=img.area.size.width.max(px(154.)).min(page.size.width);
        let x=(img.area.center().x-width*0.5).clamp(page.left(),page.right()-width);
        Some(Bounds::new(point(x-page.left(),img.area.bottom()-page.top()+px(2.)),size(width,px(25.))))
    }

    pub(super) fn handle_at(&self,p:Point<Pixels>)->bool {
        !self.locked && locate(&self.layout,self.range().start).is_some_and(|img|img.handle.contains(&p))
    }

    pub(super) fn select_picture(&mut self,p:Point<Pixels>,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.locked {return false;}
        let Some(page)=&self.page else {return false;};
        let r=self.range();
        if let Some(img)=locate(&self.layout,r.start) && img.handle.contains(&p) {
            let node=&page.flow.row(r.start).node;
            let factor=match node.attr("align") {"center"=>2.,_=>1.};
            self.drag=Some(Drag::Image(Grip{at:r.start,start:p.x,width:img.area.size.width,limit:px(self.paper_width() as f32),factor}));
            cx.notify();
            return true;
        }
        for part in &self.layout.parts {
            if part.object.as_ref().is_none_or(|o|o.image.is_none()) {continue;}
            let area=locate(&self.layout,part.start);
            if area.is_some_and(|img|img.area.contains(&p)) {
                self.doc.select(part.start,part.end);
                self.moved(false,w,cx);
                return true;
            }
        }
        false
    }
}

pub(super) fn paint(editor:&Manuscript,layout:&Layout,c:Colors,w:&mut Window) {
    if editor.locked {return;}
    let Some(pic)=locate(layout,editor.range().start) else {return;};
    w.paint_quad(gpui::quad(pic.area,px(2.),rgba(0),px(1.),rgb(c.good),Default::default()));
    w.paint_quad(gpui::quad(pic.handle,px(3.),rgb(c.good),px(2.),rgb(c.card),Default::default()));
    if let Some(Drag::Image(g))=editor.drag {
        let width=g.width(w.mouse_position().x);
        let old=pic.area;
        let x=if g.factor==2. {old.center().x-width*0.5} else {old.left()};
        let rect=Bounds::new(point(x,old.top()),size(width,old.size.height*(width/old.size.width.max(px(1.)))));
        w.paint_quad(gpui::quad(rect,px(2.),rgba((c.good<<8)|0x1a),px(2.),rgb(c.good),Default::default()));
    }
}

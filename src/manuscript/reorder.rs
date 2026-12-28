use super::*;
use crate::writer::elements::Change;

#[derive(Clone,Copy)]
pub(super) struct Move {
    at:usize,
    start:Point<Pixels>,
    revision:u64,
    pub pos:Point<Pixels>,
}

#[derive(Clone,Copy)]
pub(super) struct Target {
    over:usize,
    after:bool,
    y:Pixels,
}

impl Move {
    fn active(&self)->bool {
        f32::from(self.start.x-self.pos.x).abs().max(f32::from(self.start.y-self.pos.y).abs())>=5.
    }
}

impl Manuscript {
    fn block_target(&self,drag:Move,layout:&Layout)->Option<Target> {
        let page=self.page.as_ref()?;
        if drag.revision!=self.doc.revision || !drag.active() || !layout.bounds.contains(&drag.pos) {return None;}
        let source=page.flow.element(&page.root,drag.at)?;
        let point=layout.hit(drag.pos);
        let row=page.flow.row(point);
        if row.path.starts_with(&source) {return None;}
        let path=page.flow.element(&page.root,point).unwrap_or_else(||row.path.clone());
        let mut top=layout.bounds.bottom();
        let mut bottom=layout.bounds.top();
        for p in &layout.parts {
            let current=page.flow.row(p.start);
            if current.path.starts_with(&path) {
                top=top.min(p.top);
                bottom=bottom.max(p.top+p.height);
            }
        }
        if top>=bottom {return None;}
        let after=drag.pos.y>(top+bottom)*0.5;
        let y=if after {bottom}else{top};
        Some(Target{over:point,after,y:y.clamp(layout.bounds.top(),layout.bounds.bottom())})
    }

    pub(super) fn start_move(&mut self,pos:Point<Pixels>,at:usize,w:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(p)=&self.page else {return false;};
        let row=p.flow.row(at);
        let direct=matches!(row.node.kind.as_str(),"image"|"horizontalRule");
        if self.locked || self.is_template() || (!direct && pos.x>=self.layout.left) || p.flow.element(&p.root,at).is_none() {return false;}
        let at=row.start;
        let end=if row.node.textblock() {at} else {row.end};
        self.doc.select(at,end);
        self.drag=Some(Drag::Block(Move{at,pos,start:pos,revision:self.doc.revision}));
        self.handle=Some(at);
        self.moved(false,w,cx);
        true
    }

    pub(super) fn end_move(&mut self,mut drag:Move,p:Point<Pixels>,cx:&mut Context<Self>) {
        drag.pos=p;
        if let Some(target)=self.block_target(drag,&self.layout) {
            cx.emit(Signal::Element(drag.at,Change::Drop{over:target.over,after:target.after}));
        }
        cx.notify();
    }

    pub(super) fn handle_key(&mut self,k:&str,alt:bool,cx:&mut Context<Self>)->bool {
        if k=="escape" && matches!(self.drag,Some(Drag::Block(_)|Drag::Column{..})) {
            self.drag=None;
            self.handle=None;
            cx.notify();
            return true;
        }
        if let Some(at)=self.handle && alt && matches!(k,"up"|"down") {
            cx.emit(Signal::Element(at,Change::Move(k=="down")));
            return true;
        }
        self.handle=None;
        if matches!(self.drag,Some(Drag::Block(_))) {self.drag=None;}
        false
    }

    pub(super) fn scroll_while_moving(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(Drag::Block(drag))=self.drag else {return;};
        let bounds=self.layout.bounds;
        if !drag.active() || !bounds.contains(&drag.pos) {return;}
        let y=drag.pos.y;
        let forward=y>bounds.bottom()-px(27.);
        if !forward && y>=bounds.top()+px(27.) {return;}
        if (forward && self.layout.fraction>=1.) || (!forward && self.layout.fraction<=0.) {return;}
        cx.on_next_frame(w,move|s,_,cx|{
            if matches!(s.drag,Some(Drag::Block(_))) {
                s.delta+=px(if forward {12.} else {-12.});
                cx.notify();
            }
        });
    }

    pub(super) fn handles(&self,layout:&Layout)->(Vec<Pixels>,Option<Target>) {
        if self.locked || self.is_template() { return (vec![], None); }
        let Some(p)=&self.page else {return (vec![],None);};
        let mut locations=vec![];
        let mut seen=std::collections::HashSet::new();
        for part in &layout.parts {
            if let Some(block)=p.flow.element(&p.root,part.start) && seen.insert(block) {
                let y=(part.top+px(8.)).max(layout.bounds.top());
                if y+px(16.)<=layout.bounds.bottom() {locations.push(y);}
            }
        }
        let target=if let Some(Drag::Block(drag))=self.drag {self.block_target(drag,layout)} else {None};
        (locations,target)
    }
}

pub(super) fn markers(data:(Vec<Pixels>,Option<Target>),layout:&Layout,c:Colors,w:&mut Window,cx:&mut App) {
    for y in data.0 {
        for j in 0..3 {
            for k in 0..2 {
                let p=point(layout.left-px(11.-4.*k as f32),y+px(4.*j as f32));
                w.paint_quad(fill(Bounds::new(p,size(px(2.),px(2.))),rgb(c.muted)));
            }
        }
    }
    if let Some(t)=data.1 {
        w.paint_quad(fill(Bounds::new(point(layout.left,t.y-px(1.)),size(layout.width,px(2.))),rgb(c.good)));
        let caption="여기로 이동";
        let run=TextRun{len:caption.len(),font:w.text_style().font(),color:rgb(0xffffff).into(),background_color:None,
            underline:None,strikethrough:None};
        let shape=w.text_system().shape_line(caption.into(),px(11.5),&[run],None);
        let x=layout.left;
        let y=if t.y-layout.bounds.top()<px(20.) {t.y} else {t.y-px(20.)};
        w.paint_quad(fill(Bounds::new(point(x,y),size(shape.width+px(14.),px(20.))),rgb(c.good)));
        let _=shape.paint(point(x+px(7.),y),px(20.),TextAlign::Left,None,w,cx);
    }
}

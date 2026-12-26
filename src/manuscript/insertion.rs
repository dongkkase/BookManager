//! Use the visible lines and actual object bounds for both feedback and commit.
use super::*;
use crate::writer::Insertion;

pub(crate) struct Guide {
    pub target:Insertion,
    pointer:Pixels,
    line:Bounds<Pixels>,
    clip:Bounds<Pixels>,
}

impl Manuscript {
    pub(crate) fn drop_at(&self,pos:Point<Pixels>)->Option<Insertion> {
        self.asset_guide(pos).map(|g|g.target)
    }

    pub(crate) fn asset_guide(&self,pos:Point<Pixels>)->Option<Guide> {
        let layout=&self.layout;
        let page=self.page.as_ref()?;
        let bounds=layout.bounds;
        if self.navigation.is_none() || self.locked || self.composing() || layout.revision!=self.doc.revision
            || !bounds.contains(&pos) || bounds.size.height<px(10.) || bounds.size.width<px(15.)
            || layout.bar.contains(&pos) {return None;}
        let at=self.doc.clip(layout.hit(pos));
        let row=page.flow.row(at);
        let part=layout.parts.iter().find(|p|p.start<=at && p.end>=at)?;
        let frame=layout.frames.iter().find(|f|f.range.start<=at && at<=f.range.end && f.bounds.contains(&pos));
        let left=frame.map_or(layout.left,|f|f.bounds.left()+px(3.)).max(bounds.left());
        let right=frame.map_or(bounds.right()-px(9.),|f|f.bounds.right()-px(3.)).min(bounds.right());
        if right<=left+px(2.) {return None;}
        let top=part.top;
        let bottom=top+part.content_height;
        let first=part.start==row.start && pos.y<top;
        let last=part.end==row.end && pos.y>bottom;
        if part.object.is_some() || first || last {
            let after=pos.y>=(top+bottom)*0.5;
            let target=if after {Insertion::After(row.start)} else {Insertion::Before(row.start)};
            let y=if after {bottom} else {top};
            let bar=y.clamp(bounds.top()+px(1.),bounds.bottom()-px(1.));
            let line=Bounds::new(point(left,bar-px(1.)),size(right-left,px(2.)));
            return Some(Guide{target,line,clip:bounds,pointer:pos.x});
        }
        let caret=layout.position(at)?;
        let x=caret.x.clamp(left,right-px(2.));
        let line=Bounds::new(point(x,caret.y),size(px(2.),layout.step_at(at)));
        Some(Guide{target:Insertion::Caret(at),line,clip:bounds,pointer:pos.x})
    }
}

impl Guide {
    pub fn paint(&self,c:Colors,w:&mut Window,cx:&mut App) {
        w.with_content_mask(Some(gpui::ContentMask{bounds:self.clip}),|w|{
            w.paint_quad(fill(self.line,rgb(c.good)));
            if matches!(self.target,Insertion::Caret(_)) {return;}
            let title=crate::interface::tr("여기에 삽입");
            let run=TextRun{len:title.len(),font:w.text_style().font(),color:rgb(0xffffff).into(),background_color:None,
                underline:None,strikethrough:None};
            let shape=w.text_system().shape_line(title.into(),px(11.5),&[run],None);
            let y=if self.line.top()-self.clip.top()<px(24.) {self.line.bottom()} else {self.line.top()-px(21.)};
            // A dragged filename follows the pointer. Keep the insertion
            // label on the far side so the two remain readable together.
            let origin=if self.pointer<self.line.center().x {self.line.right()-shape.width-px(14.)} else {self.line.left()};
            let x=origin.min(self.clip.right()-shape.width-px(14.)).max(self.clip.left());
            w.paint_quad(gpui::quad(Bounds::new(point(x,y),size(shape.width+px(14.),px(21.))),
                px(4.),rgb(c.good),px(0.),rgb(c.good),Default::default()));
            let _=shape.paint(point(x+px(7.),y),px(21.),TextAlign::Left,None,w,cx);
        });
    }
}

#[cfg(feature="visual-checks")]
impl Manuscript {
    pub(crate) fn check_insertion(&self,op:&str)->Point<Pixels> {
        let layout=&self.layout;
        if op.ends_with("text") {
            let at="하늘을".len();
            let p=layout.position(at).unwrap()+point(px(0.1),px(4.));
            assert_eq!(self.drop_at(p),Some(Insertion::Caret(at)));
            return p;
        }
        if op.ends_with("outside") {return point(layout.bounds.left()-px(25.),layout.bounds.center().y);}
        let row=&self.page.as_ref().unwrap().flow.rows.iter().find(|r|r.node.kind=="audio").unwrap();
        let part=layout.parts.iter().find(|p|p.start==row.start).unwrap();
        let up=op.ends_with("before");
        let pos=point(layout.left+part.dx+px(34.),part.top+part.content_height*(if up {0.25}else{0.75}));
        let target=if up {Insertion::Before(row.start)}else{Insertion::After(row.start)};
        assert_eq!(self.drop_at(pos),Some(target));
        pos
    }
}

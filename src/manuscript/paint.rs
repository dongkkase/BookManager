use super::*;

pub(super) struct Area {
    pub editor:Entity<Manuscript>,
}

impl Layout {
    fn tint(&self,range:&Range<usize>,color:u32,underline:bool,w:&mut Window) {
        for part in &self.parts {
            if range.start>part.end || range.end<part.start {continue;}
            let a=part.position(range.start);
            let b=part.position(range.end);
            let y0=part.top+a.y;
            let y1=part.top+b.y;
            let mut y=y0;
            if y<self.bounds.top() {y+=px((f32::from(self.bounds.top()-y)/STEP).floor()*STEP);}
            while y<=y1 && y<self.bounds.bottom() {
                let left=if y==y0 {self.left+a.x} else {self.left};
                let right=if y==y1 && range.end<=part.end {self.left+b.x} else {self.bounds.right()-px(10.)};
                let h=if underline {2.} else {STEP};
                w.paint_quad(fill(Bounds::new(point(left,y+px(STEP-h)),size((right-left).max(px(2.)),px(h))),rgba(color)));
                y+=px(STEP);
            }
        }
    }
    fn ranges(&self,ranges:&[Range<usize>],color:u32,line:bool,w:&mut Window) {
        let Some(first)=self.parts.front() else {return;};
        let Some(last)=self.parts.back() else {return;};
        let skip=if line {0} else {ranges.partition_point(|r|r.end<first.start)};
        for range in ranges[skip..].iter().take_while(|r|r.start<=last.end) {
            if range.end>=first.start {self.tint(range,color,line,w);}
        }
    }
}

impl Element for Area {
    type RequestLayoutState=();
    type PrepaintState=Rc<Layout>;
    fn id(&self)->Option<ElementId> {None}
    fn source_location(&self)->Option<&'static core::panic::Location<'static>> {None}
    fn request_layout(&mut self,_:Option<&GlobalElementId>,_:Option<&InspectorElementId>,w:&mut Window,cx:&mut App)->(LayoutId,()) {
        let mut style=Style::default();
        style.size.width=relative(1.).into();
        style.size.height=relative(1.).into();
        (w.request_layout(style,[],cx),())
    }
    fn prepaint(&mut self,_:Option<&GlobalElementId>,_:Option<&InspectorElementId>,bounds:Bounds<Pixels>,
        _:&mut (),w:&mut Window,cx:&mut App)->Rc<Layout> {
        Rc::new(Layout::new(self.editor.read(cx),bounds,w))
    }
    fn paint(&mut self,_:Option<&GlobalElementId>,_:Option<&InspectorElementId>,bounds:Bounds<Pixels>,
        _:&mut (),layout:&mut Rc<Layout>,w:&mut Window,cx:&mut App) {
        let editor=self.editor.read(cx);
        let focused=editor.focus.is_focused(w) && !editor.locked;
        let selection=editor.range();
        let style=w.text_style();
        let dark=style.color.l>0.55;
        let c=Colors::new(dark,5);
        if !editor.locked {w.handle_input(&editor.focus,ElementInputHandler::new(bounds,self.editor.clone()),cx);}
        let gutter=Bounds::new(bounds.origin,size((layout.left-bounds.left()-px(7.)).max(px(1.)),bounds.size.height));
        w.paint_quad(fill(gutter,rgb(c.soft)));
        layout.ranges(&editor.matches,0xf5b63766,false,w);
        layout.ranges(&editor.issues,0xe9982ecc,true,w);
        if !selection.is_empty() {layout.tint(&selection,if focused {0x4a90e460} else {0x69a5dd42},false,w);}
        if let Some(mark)=editor.doc.marked.as_ref() {layout.tint(mark,0x498cfbff,true,w);}
        for part in &layout.parts {
            if part.top>=bounds.bottom() {break;}
            if part.top+part.height<=bounds.top() {continue;}
            if let Some(n)=part.number && part.top+px(STEP)>bounds.top() {
                let number=n.to_string();
                let run=TextRun{len:number.len(),font:style.font(),color:rgb(c.muted).into(),background_color:None,
                    underline:None,strikethrough:None};
                let shaped=w.text_system().shape_line(number.into(),px(10.5),&[run],None);
                let _=shaped.paint(point(gutter.right()-px(5.)-shaped.width,part.top),px(STEP),TextAlign::Left,None,w,cx);
            }
            let _=part.shape.paint(point(layout.left,part.top),px(STEP),TextAlign::Left,None,w,cx);
        }
        if focused && selection.is_empty() && let Some(cursor)=layout.position(selection.start) {
            w.paint_quad(fill(Bounds::new(cursor,size(px(1.5),px(STEP))),style.color));
        }
        if layout.bar.size.height>px(0.) {w.paint_quad(fill(layout.bar,rgba((c.muted<<8)|0x84)));}
        self.editor.update(cx,|s,cx|{
            if s.sync && (layout.fraction-s.layout.fraction).abs()>f64::EPSILON {cx.emit(Signal::Scroll(layout.fraction));}
            if s.floating && (s.layout.bounds!=bounds || s.layout.anchor.at!=layout.anchor.at ||
                s.layout.anchor.dy!=layout.anchor.dy) {cx.notify();}
            s.sync=false;
            s.dark=dark;
            s.delta=px(0.);
            s.jump=Jump::None;
            s.layout=layout.clone();
        });
    }
}

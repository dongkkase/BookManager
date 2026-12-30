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

    pub(super) fn start_move(&mut self,pos:Point<Pixels>,at:usize,grip:bool,w:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(p)=&self.page else {return false;};
        let row=p.flow.row(at);
        let direct=matches!(row.node.kind.as_str(),"image"|"horizontalRule"|"media");
        if self.locked || self.is_template() || (!direct && !grip) || p.flow.element(&p.root,at).is_none() {return false;}
        let at=row.start;
        let end=if row.node.textblock() {at} else {row.end};
        self.doc.select(at,end);
        self.drag=Some(Drag::Block(Move{at,pos,start:pos,revision:self.doc.revision}));
        self.handle=Some(at);
        self.moved(false,w,cx);
        self.jump = Jump::None;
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

    fn block_rect(&self, layout: &Layout, at: usize) -> Option<Bounds<Pixels>> {
        let page = self.page.as_ref()?;
        let path = page.flow.element(&page.root, at)?;
        let mut parts = layout.parts.iter().filter(|p| page.flow.row(p.start).path.starts_with(&path));
        let part = parts.next()?;
        if let Some(obj) = &part.object && page.flow.row(part.start).path == path {
            let padding = if obj.image.is_some() { part.font_size * 0.75 } else { px(0.) };
            return Some(Bounds::new(point(layout.left + part.dx, part.top - padding),
                size(obj.width, part.content_height + padding * 2.)));
        }
        let bottom = parts.fold(part.top + part.height, |bottom, p| bottom.max(p.top + p.height));
        Some(Bounds::new(point(layout.left, part.top), size(layout.width, bottom - part.top)))
    }

    pub(super) fn hover_block(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.page.is_none() || self.locked || self.is_template() { return; }
        let layout = &self.layout;
        let hit = layout.hit(pos);
        let mut next = self.block_rect(layout, hit).filter(|b| b.contains(&pos))
            .and_then(|_| self.page.as_ref().map(|p| p.flow.row(hit).start));
        if next.is_none() && let Some(at) = self.hovered_block && let Some(rect) = self.block_rect(layout, at)
            && pos.x >= rect.left() - px(40.) && pos.x <= rect.left() + px(28.)
            && pos.y >= rect.top() - px(14.) && pos.y <= rect.bottom().max(rect.top() + px(28.)) {
            next = Some(at);
        }
        if next != self.hovered_block { self.hovered_block = next; cx.notify(); }
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn grip_point(&self) -> Point<Pixels> {
        let (_, origin) = self.grip_position(&self.layout).expect("selected block");
        origin + point(px(14.), px(14.))
    }

    fn grip_position(&self, layout: &Layout) -> Option<(usize, Point<Pixels>)> {
        if self.locked || self.is_template() { return None; }
        let page = self.page.as_ref()?;
        let selection = self.range();
        let selected = page.flow.row(selection.start);
        let at = self.hovered_block.or_else(|| self.handle.filter(|&i| i == selected.start))
            .or_else(|| (selected.start == selection.start && selected.end == selection.end
                && !selection.is_empty()).then_some(selected.start))?;
        let rect = self.block_rect(layout, at)?;
        let bounds = layout.bounds;
        let top = bounds.top() + px(3.);
        let bottom = bounds.bottom() - px(3.);
        if rect.bottom() < top || rect.top() > bottom || bottom - top < px(28.) || bounds.size.width < px(36.) { return None; }
        let x = (rect.left() - px(34.)).clamp(bounds.left() + px(4.), bounds.right() - px(32.));
        let y = (rect.top() + rect.size.height.min(px(28.)) * 0.5 - px(14.)).clamp(top, bottom - px(28.));
        Some((at, point(x, y)))
    }

    pub(super) fn grip(&self, at: usize, cx: &Context<Self>) -> gpui::AnyElement {
        let c = crate::style::chrome();
        let dragging = matches!(self.drag, Some(Drag::Block(m)) if m.active());
        center().id("move-chapter-element").size(px(28.)).rounded(px(5.)).border_1()
            .border_color(rgba(if dragging { 0x9bc7abff } else { 0x789d8780 })).bg(rgb(c.card))
            .shadow(crate::style::shadow(0x00000022, 2., 6.)).cursor_grab()
            .track_focus(&self.grip_focus)
            .hover(move |n| n.border_color(rgb(0x9bc7ab)).bg(rgb(c.tint)))
            .focus_visible(|n| n.shadow(crate::style::shadow(0x9bc7abff, 0., 3.)))
            .when(dragging, |n| n.cursor(CursorStyle::ClosedHand))
            .on_mouse_down(MouseButton::Left, cx.listener(move |m, e: &MouseDownEvent, w, cx| {
                if m.start_move(e.position, at, true, w, cx) {
                    m.grip_focus.focus(w, cx);
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(move |m, e: &KeyDownEvent, w, cx| {
                let key = &e.keystroke;
                let mods = key.modifiers;
                match key.key.as_str() {
                    "escape" => {
                        m.drag = None;
                        m.handle = None;
                        m.focus.focus(w, cx);
                    }
                    "up" | "down" if mods.alt && !mods.platform && !mods.control => {
                        cx.emit(Signal::Element(at, Change::Move(key.key == "down")));
                    }
                    "space" | "enter" if !mods.modified() => {
                        if let Some(page) = &m.page {
                            let row = page.flow.row(at);
                            m.doc.select(row.start, row.end);
                            m.handle = Some(row.start);
                            m.moved(false, w, cx);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(crate::style::icon("ToolGripVertical", 15., c.ink)).into_any_element()
    }

    pub(super) fn drop_target(&self, layout: &Layout) -> Option<Target> {
        let Some(Drag::Block(drag)) = self.drag else { return None; };
        self.block_target(drag, layout)
    }
}

pub(super) fn prepaint_grip(editor: &Entity<Manuscript>, layout: &Layout, w: &mut Window, cx: &mut App) -> Option<gpui::AnyElement> {
    let (at, position) = editor.read(cx).grip_position(layout)?;
    let mut button = editor.update(cx, |m, cx| m.grip(at, cx));
    button.layout_as_root(size(px(28.), px(28.)).map(gpui::AvailableSpace::Definite), w, cx);
    button.prepaint_at(position, w, cx);
    Some(button)
}

pub(super) fn markers(target: Option<Target>,layout:&Layout,c:Colors,w:&mut Window,cx:&mut App) {
    if let Some(t) = target {
        w.paint_quad(fill(Bounds::new(point(layout.left,t.y-px(1.)),size(layout.width,px(2.))),rgb(c.good)));
        let caption=crate::interface::tr("여기로 이동");
        let run=TextRun{len:caption.len(),font:w.text_style().font(),color:rgb(0xffffff).into(),background_color:None,
            underline:None,strikethrough:None};
        let shape=w.text_system().shape_line(caption.into(),px(11.5),&[run],None);
        let x=layout.left;
        let y=if t.y-layout.bounds.top()<px(20.) {t.y} else {t.y-px(20.)};
        w.paint_quad(fill(Bounds::new(point(x,y),size(shape.width+px(14.),px(20.))),rgb(c.good)));
        let _=shape.paint(point(x+px(7.),y),px(20.),TextAlign::Left,None,w,cx);
    }
}

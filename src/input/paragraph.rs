use super::*;
use gpui::{WrappedLine,TextAlign};
use std::rc::Rc;

const STEP:f32=20.;

#[derive(Clone,Default)]
pub(super) struct Layout {
    pub height:Pixels,
    step:f32,
    centered: bool,
    cursor:usize,
    max_scroll:Pixels,
    outer:Option<gpui::ScrollHandle>,
    follow_caret: bool,
    lines:Rc<Vec<WrappedLine>>,
    text:SharedString,
    bounds:Bounds<Pixels>,
    scroll:Pixels,
}

impl Layout {
    // Match the renderer's per-line alignment when mapping pointer and caret positions.
    fn inset(&self, line: &WrappedLine, y: Pixels) -> Pixels {
        if !self.centered { return px(0.); }
        let index = (f32::from(y) / self.step).round() as usize;
        let raw = &line.unwrapped_layout;
        let edge = |i: usize| line.wrap_boundaries.get(i)
            .map_or(raw.width, |b| raw.runs[b.run_ix].glyphs[b.glyph_ix].position.x);
        let left = if index > 0 { edge(index - 1) } else { px(0.) };
        (self.bounds.size.width - (edge(index) - left)) * 0.5
    }

    fn position(&self,index:usize)->Point<Pixels> {
        let mut start=0;
        let mut origin=self.bounds.origin;
        origin.y-=self.scroll;
        for line in self.lines.iter() {
            if index<=start+line.len() {
                let pos=line.position_for_index(index.saturating_sub(start),px(self.step)).unwrap_or_default();
                return origin + pos + point(self.inset(line, pos.y), px(0.));
            }
            origin.y+=line.size(px(self.step)).height;
            start+=line.len()+1;
        }
        if self.centered { origin.x += self.bounds.size.width * 0.5; }
        origin
    }

    pub fn hit(&self,point:Point<Pixels>,text:&str)->usize {
        self.pointer_index(point, text, false)
    }

    pub(super) fn pointer_index(&self, point: Point<Pixels>, text: &str, glyph: bool) -> usize {
        if self.text.as_ref()!=text {return text.len();}
        let mut local=point-self.bounds.origin;
        local.y+=self.scroll;
        if local.y<px(0.) {return 0;}
        let mut start=0;
        for line in self.lines.iter() {
            let height=line.size(px(self.step)).height;
            if local.y<height {
                let y = px((f32::from(local.y) / self.step).floor() * self.step);
                local.x -= self.inset(line, y);
                let index = if glyph { line.index_for_position(local, px(self.step)) }
                    else { line.closest_index_for_position(local, px(self.step)) }.unwrap_or_else(|i| i);
                let mut pos=(start+index).min(text.len());
                while !text.is_char_boundary(pos) {pos-=1;}
                return pos;
            }
            local.y-=height;
            start+=line.len()+1;
        }
        text.len()
    }

    pub fn bounds(&self,range:&Range<usize>,text:&str)->Option<Bounds<Pixels>> {
        if self.text.as_ref()!=text {return None;}
        let a=self.position(range.start);
        let b=self.position(range.end);
        let end=if a.y==b.y {b.x.max(a.x+px(1.))} else {self.bounds.right()};
        Some(Bounds::from_corners(a,point(end,a.y+px(self.step))))
    }

    fn color_range(&self,range:&Range<usize>,marked:bool,composing:bool,window:&mut Window) {
        if range.is_empty() {return;}
        let a=self.position(range.start);
        let b=self.position(range.end);
        let mut y=a.y.max(self.bounds.top()-px(self.step));
        y=a.y+px(((f32::from(y-a.y)/self.step).floor()*self.step).max(0.));
        while y<=b.y && y<self.bounds.bottom() {
            let left=if y==a.y {a.x} else {self.bounds.left()};
            let right=if y==b.y {b.x} else {self.bounds.right()};
            let rect=Bounds::new(point(left,y+px(if marked {self.step-1.} else {0.})),
                size((right-left).max(px(1.)),px(if marked {1.} else {self.step})));
            window.paint_quad(fill(rect,rgba((crate::style::chrome().accent << 8) | if marked || !composing {0xff} else {0x3c})));
            y+=px(self.step);
        }
    }
}

pub(super) struct Area {
    pub input:Entity<TextInput>,
}

impl Element for Area {
    type RequestLayoutState=();
    type PrepaintState=Layout;
    fn id(&self)->Option<ElementId> {None}
    fn source_location(&self)->Option<&'static core::panic::Location<'static>> {None}

    fn request_layout(&mut self,_:Option<&GlobalElementId>,_:Option<&gpui::InspectorElementId>,
        window:&mut Window,cx:&mut App)->(LayoutId,()) {
        let mut style=Style::default();
        style.size.width=relative(1.).into();
        style.size.height=relative(1.).into();
        (window.request_layout(style,[],cx),())
    }

    fn prepaint(&mut self,_:Option<&GlobalElementId>,_:Option<&gpui::InspectorElementId>,
        bounds:Bounds<Pixels>,_:&mut (),window:&mut Window,cx:&mut App)->Layout {
        let input=self.input.read(cx);
        let placeholder=input.content.is_empty();
        let text=if placeholder {crate::interface::tr(&input.placeholder).to_owned().into()}else{input.content.clone()};
        let style=window.text_style();
        let font_size=style.font_size.to_pixels(window.rem_size());
        let color=if placeholder {style.color.opacity(0.64)}else{style.color};
        let run=TextRun{len:text.len(),font:style.font(),color,background_color:None,underline:None,strikethrough:None};
        let width = (bounds.size.width - px(if input.centered { 0. } else { 3. })).max(px(1.));
        let runs = selection_runs(run, &input.selected_range, input.focus_handle.is_focused(window) && input.marked_range.is_none());
        let lines=window.text_system().shape_text(text.clone(),font_size,&runs,Some(width),None).unwrap_or_default().into_vec();
        let previous=input.paragraph.as_ref().expect("paragraph input");
        let step=previous.step;
        let mut layout=Layout{text,height:previous.height,step,centered:input.centered,cursor:input.cursor_offset(),bounds,
            lines:Rc::new(lines),scroll:px(0.),max_scroll:px(0.),outer:previous.outer.clone(),follow_caret:previous.follow_caret};
        let total=layout.lines.iter().fold(px(0.),|v,line|v+line.size(px(step)).height);
        layout.max_scroll=(total-bounds.size.height).max(px(0.));
        // Wheel scrolling must not snap back to an unchanged caret on redraw.
        let reveal=previous.cursor!=layout.cursor || previous.text!=layout.text || previous.bounds.size!=bounds.size;
        layout.scroll=if reveal {
            let cursor=layout.position(layout.cursor).y-bounds.top();
            previous.scroll.min(cursor).max(cursor+px(step)-bounds.size.height)
        } else {previous.scroll}.clamp(px(0.),layout.max_scroll);
        if reveal && input.focus_handle.is_focused(window) && let Some(outer) = &layout.outer {
            let cursor = Bounds::new(layout.position(layout.cursor), size(px(1.), px(step)));
            let change = if layout.follow_caret {
                crate::keyboard::reveal_navigation(outer, cursor)
            } else {
                let target = if bounds.size.height + px(18.) <= outer.bounds().size.height { bounds } else { cursor };
                crate::keyboard::reveal(outer, target.dilate(px(6.)))
            };
            if change != px(0.) { window.request_animation_frame(); }
        }
        layout
    }

    fn paint(&mut self,_:Option<&GlobalElementId>,_:Option<&gpui::InspectorElementId>,bounds:Bounds<Pixels>,
        _:&mut (),layout:&mut Layout,window:&mut Window,cx:&mut App) {
        let input=self.input.read(cx);
        let focused=input.focus_handle.is_focused(window);
        let selection=input.selected_range.clone();
        let show_caret = focused && selection.is_empty() && !input.read_only;
        let marked=input.marked_range.clone();
        let cursor=layout.position(input.cursor_offset());
        TextInput::track_selection(&self.input, window);
        window.handle_input(&input.focus_handle,ElementInputHandler::new(bounds,self.input.clone()),cx);
        if focused {
            layout.color_range(&selection,false,marked.is_some(),window);
            if let Some(r)=marked {layout.color_range(&r,true,true,window);}
        }
        let mut top=bounds.top()-layout.scroll;
        for line in layout.lines.iter() {
            let h=line.size(px(layout.step)).height;
            if top>=bounds.bottom() {break;}
            if top+h>bounds.top() {
                let align = if layout.centered { TextAlign::Center } else { TextAlign::Left };
                let _=line.paint(point(bounds.left(),top),px(layout.step),align,None,window,cx);
            }
            top+=h;
        }
        if show_caret {
            let color=window.text_style().color;
            window.paint_quad(fill(Bounds::new(cursor,size(px(1.),px(layout.step))),color));
        }
        self.input.update(cx, |input, cx| {
            input.last_bounds = Some(bounds);
            input.paragraph = Some(layout.clone());
            input.resolve_press(window, cx);
        });
    }
}

impl TextInput {
    pub(super) fn line_edge(&self, end: bool) -> usize {
        let text = self.content.as_ref();
        let Some(layout) = &self.paragraph else { return if end { text.len() } else { 0 }; };
        let at = self.cursor_offset();
        if layout.text == self.content && !layout.lines.is_empty() {
            let cursor = layout.position(at);
            let x = if end { layout.bounds.right() } else { layout.bounds.left() };
            return layout.hit(point(x, cursor.y + px(layout.step * 0.5)), text);
        }
        // A replacement can arrive before the new paragraph has been shaped.
        if end { text[at..].find('\n').map_or(text.len(), |n| at + n) }
        else { text[..at].rfind('\n').map_or(0, |n| n + 1) }
    }

    pub fn lines(&mut self,rows:usize,cx:&mut Context<Self>) {
        self.paragraph=if rows<2 {None} else {Some(Layout{height:px(STEP*rows as f32),step:STEP,..Default::default()})};
        cx.notify();
    }

    pub(crate) fn follow_paragraph(&mut self, scroll: &gpui::ScrollHandle) {
        if let Some(layout) = &mut self.paragraph { layout.outer = Some(scroll.clone()); }
    }

    pub(crate) fn follow_paragraph_caret(&mut self, scroll: &gpui::ScrollHandle) {
        self.follow_paragraph(scroll);
        if let Some(layout) = &mut self.paragraph { layout.follow_caret = true; }
    }

    pub(crate) fn textarea(&mut self,height:f32,step:f32,cx:&mut Context<Self>) {
        let layout=self.paragraph.get_or_insert_with(Layout::default);
        if layout.height==px(height) && layout.step==step {return;}
        layout.height=px(height);
        layout.step=step;
        cx.notify();
    }

    pub(super) fn scroll_paragraph(&mut self,event:&gpui::ScrollEvent,_:&mut Window,cx:&mut Context<Self>) {
        let Some(layout)=&mut self.paragraph else {return;};
        let delta=event.delta.pixel_delta(px(layout.step*3.)).y;
        let next=(layout.scroll-delta).clamp(px(0.),layout.max_scroll);
        if next!=layout.scroll {
            layout.scroll=next;
            cx.stop_propagation();
            cx.notify();
        }
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn paragraph_scroll(&self)->Option<f32> {
        self.paragraph.as_ref().map(|v|v.scroll.into())
    }

    pub(crate) fn paragraph_page(&mut self,down:bool,extend:bool,window:&mut Window,cx:&mut Context<Self>) {
        let Some(layout)=&self.paragraph else {return;};
        let at=layout.position(self.cursor_offset());
        let rows=(f32::from(layout.bounds.size.height)/layout.step).floor().max(2.)-1.;
        let y=at.y+px(layout.step*(0.5+if down {rows}else{-rows}));
        let index=layout.hit(point(at.x,y),&self.content);
        if extend {self.select_to(index,window,cx);} else {self.move_to(index,window,cx);}
    }

    pub fn vertical(&mut self,down:bool,extend:bool,window:&mut Window,cx:&mut Context<Self>) {
        let index=if let Some(layout)=&self.paragraph {
            let at=layout.position(self.cursor_offset());
            layout.hit(point(at.x,at.y+px(if down {layout.step*1.5} else {-layout.step*0.5})),&self.content)
        } else if down {self.content.len()} else {0};
        if extend {self.select_to(index,window,cx);} else {self.move_to(index,window,cx);}
    }

    pub fn newline(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.paragraph.is_some() {self.replace_text_in_range(None,"\n",w,cx);}
    }
}

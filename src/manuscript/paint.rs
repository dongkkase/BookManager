use super::*;

pub(crate) fn divider(area:Bounds<Pixels>,name:&str,color:u32,w:&mut Window) {
    if !crate::writer::elements::decoration(name).is_empty() {return;}
    let width=area.size.width*if matches!(name,"short"|"shortDouble") {0.28} else {1.};
    let x=area.left()+(area.size.width-width)*0.5;
    let y=area.top()+area.size.height*0.5;
    let mut line=|x:Pixels,y:Pixels,length:Pixels,height:f32|{
        w.paint_quad(fill(Bounds::new(point(x,y),size(length,px(height))),rgb(color)));
    };
    match name {
        "double"|"shortDouble"=>{line(x,y-px(1.),width,1.);line(x,y+px(1.),width,1.);}
        "dashed"|"dotted"=>{
            let (length,step,weight) = if name=="dashed" {(3.,5.,1.)} else {(2.,4.,2.)};
            let mut at=px(0.);
            while at<width {line(x+at,y,px(length).min(width-at),weight);at+=px(step);}
        }
        _=>line(x,y,width,match name {"heavy"=>3.,"short"=>2.,_=>1.}),
    }
}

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
            let step=f32::from(part.step);
            let mut y=y0;
            if y<self.bounds.top() {y+=px((f32::from(self.bounds.top()-y)/step).floor()*step);}
            while y<=y1 && y<self.bounds.bottom() {
                let left=if y==y0 {self.left+a.x} else {self.left+part.dx};
                let end = if self.paper.is_some() { self.left + self.width } else { self.bounds.right() - px(10.) };
                let edge=part.clip.map_or(end,|(_,max)|self.left+max-px(2.));
                let right=if y==y1 && range.end<=part.end {self.left+b.x} else {edge};
                let h=if underline {2.} else {part.object.as_ref().map_or(step,|o|f32::from(o.height))};
                w.paint_quad(fill(Bounds::new(point(left,if underline {y+px(step-h)} else {y}),size((right-left).max(px(2.)),px(h))),rgba(color)));
                y+=part.step;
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
    type PrepaintState = (Rc<Layout>, Option<gpui::AnyElement>, Option<gpui::AnyElement>);
    fn id(&self)->Option<ElementId> {None}
    fn source_location(&self)->Option<&'static core::panic::Location<'static>> {None}
    fn request_layout(&mut self,_:Option<&GlobalElementId>,_:Option<&InspectorElementId>,w:&mut Window,cx:&mut App)->(LayoutId,()) {
        let mut style=Style::default();
        style.size.width=relative(1.).into();
        style.size.height=relative(1.).into();
        (w.request_layout(style,[],cx),())
    }
    fn prepaint(&mut self,_:Option<&GlobalElementId>,_:Option<&InspectorElementId>,bounds:Bounds<Pixels>,
        _:&mut (),w:&mut Window,cx:&mut App)->Self::PrepaintState {
        let layout = Rc::new(Layout::new(self.editor.read(cx),bounds,w));
        let sheet = layout.prepaint_sheet(&self.editor, w, cx);
        if self.editor.read(cx).sheet.is_some() {
            // Let the chapter controls prepaint against this frame without committing the scroll position early.
            self.editor.read(cx).staged_sheet.replace(Rc::downgrade(&layout));
        }
        let overlay = if self.editor.read(cx).text_style == TextStyle::Cleaner {
            quotes::prepaint_toolbar(&self.editor, &layout, w, cx)
        } else {
            reorder::prepaint_grip(&self.editor, &layout, w, cx)
        };
        (layout, sheet, overlay)
    }
    fn paint(&mut self,_:Option<&GlobalElementId>,_:Option<&InspectorElementId>,bounds:Bounds<Pixels>,
        _:&mut (),state:&mut Self::PrepaintState,w:&mut Window,cx:&mut App) {
        let (layout, sheet, overlay) = state;
        if let Some(node) = sheet { node.paint(w, cx); }
        let editor=self.editor.read(cx);
        // CodeMirror also draws the caret when its read-only source has focus.
        let focused = editor.focus.is_focused(w) && (!editor.locked || editor.code.is_some());
        let selection=editor.visible_selection();
        let caption_input = editor.sheet.is_some() && !editor.locked;
        let resizing=matches!(editor.drag,Some(Drag::Column{..}));
        let target = editor.drop_target(layout);
        let cleaner = editor.text_style == TextStyle::Cleaner;
        let rich_text = editor.page.is_some();
        let ends_at_blank_line = cleaner && editor.text().get_byte(selection.end).is_none_or(|b| b == b'\n');
        let plain=editor.page.is_none() && editor.text_style == TextStyle::Numbered;
        let template = editor.is_template();
        let code = editor.code.is_some();
        let rounded_bar = editor.text_style != TextStyle::Numbered || code || template || editor.sheet.is_some();
        let scrollbar_active = editor.over_scrollbar || matches!(editor.drag, Some(Drag::Bar(_)));
        editor.position_video(layout, w);
        let matches=editor.matches.clone();
        let issues=editor.issues.clone();
        let marked=editor.doc.marked.clone();
        let style=w.text_style();
        let dark=style.color.l>0.55;
        let c = if code { crate::style::chrome() } else if editor.sheet.is_some() { crate::style::frame_colors() } else { Colors::new(dark, 5) };
        if !editor.locked {w.handle_input(&editor.focus,ElementInputHandler::new(bounds,self.editor.clone()),cx);}
        let gutter=Bounds::new(bounds.origin,size((layout.left-bounds.left()-px(if code { 6. } else { 7. })).max(px(1.)),bounds.size.height));
        if plain { w.paint_quad(fill(gutter, rgb(if code { c.panel } else { c.soft }))); }
        if code && let Some(part) = layout.parts.iter().find(|p| p.contains(editor.head())) {
            let top = part.top.max(bounds.top());
            let bottom = (part.top + part.content_height).min(bounds.bottom());
            if bottom > top {
                w.paint_quad(fill(Bounds::new(point(bounds.left(), top), size(bounds.size.width - if layout.bar.size.height > px(0.) { px(10.) } else { px(0.) }, bottom - top)), rgb(c.soft)));
            }
        }
        let cells = editor.page.as_ref().filter(|page| !layout.frames.is_empty() && page.flow.crosses_cells(&page.root, &selection))
            .and_then(|page| page.flow.table(&page.root, &selection).ok().map(|s| s.cell_starts(&page.flow)));
        for frame in &layout.frames {
            let Some(_)=frame.column else {continue;};
            let selected = cells.as_ref().is_some_and(|positions| positions.contains(&frame.range.start));
            if let Some(bg) = if selected { Some(c.tint) } else { frame.bg } {
                w.paint_quad(fill(frame.bounds, rgb(bg)));
            }
            w.paint_quad(gpui::outline(frame.bounds.dilate(px(0.5)), rgb(0xaeb5b0), Default::default()).border_widths(px(1.)));
        }
        for part in &layout.parts {
            let origin=point(layout.left+part.dx,part.top);
            if let Some(rich)=&part.rich {rich.paint(origin,part.step,true,w,cx);}
            else {let _=part.shape.paint_background(origin,part.step,TextAlign::Left,None,w,cx);}
            if let Some(o)=&part.object {
                let area=Bounds::new(origin,size(o.width,o.height));
                if let Some(movie)=&o.movie {
                    let feedback = self.editor.read(cx).video_feedback(part.start, w, cx);
                    movie.draw(area, feedback, caption_input && selection == (part.start..part.end), w, cx);
                } else if let Some(name)=&o.separator {
                    divider(area, name, if template { 0xb8bdb7 } else { c.muted }, w);
                }
                else if let Some(img)=&o.image {
                    let _=w.paint_image(area,area,Default::default(),img.clone(),0,false);
                } else {w.paint_quad(fill(area,rgb(c.soft)));}
                if let Some(caption) = &part.caption {
                    caption.paint(area, caption_input && part.start == selection.start, w, cx);
                } else if !o.caption.is_empty() {
                    let line=o.caption.split_whitespace().collect::<Vec<_>>().join(" ");
                    let max=(f32::from(o.width)/13.).max(1.) as usize;
                    let text=line.chars().take(max).collect::<String>();
                    let run=TextRun{len:text.len(),font:style.font(),color:rgb(c.muted).into(),background_color:None,
                        underline:None,strikethrough:None};
                    let shaped=w.text_system().shape_line(text.into(),px(12.5),&[run],None);
                    let top = area.top() + (area.size.height - px(STEP)) * 0.5;
                    let _=shaped.paint(point(area.left()+(area.size.width-shaped.width)*0.5,top),px(STEP),TextAlign::Left,None,w,cx);
                }
            }
        }
        let search = layout.paper.is_some() && !matches.is_empty();
        if cleaner {
            let accent = crate::style::frame_colors().accent;
            for part in &layout.parts {
                let origin = point(layout.left + part.dx, part.top);
                let _ = part.shape.paint_background(origin, part.step, TextAlign::Left, None, w, cx);
                if selection.contains(&part.end) && part.next == Some(part.end + 1)
                    && !(ends_at_blank_line && part.next == Some(selection.end)) {
                    let p = point(layout.left, part.top) + part.position(part.end);
                    w.paint_quad(fill(Bounds::new(p, size(part.font_size * (0.6 - 0.018), part.step)), rgb(accent)));
                }
            }
        } else if search {
            for part in &layout.parts {
                if let Some(rich) = &part.rich {
                    rich.paint_matches(point(layout.left + part.dx, part.top), part.step, part.start..part.end,
                        &matches, &selection, w);
                }
            }
        } else { layout.ranges(&matches, 0xf5b63766, false, w); }
        layout.ranges(&issues,0xe9982ecc,true,w);
        let selected_hit = search && matches.binary_search_by_key(&selection.start, |hit| hit.start)
            .is_ok_and(|i| matches[i] == selection);
        if !cleaner && cells.is_none() && !selection.is_empty() && !selected_hit && layout.selected_picture(&selection).is_none() && layout.selected_movie(&selection).is_none() {
            if rich_text {
                // The rich text runs cover the glyphs. Only the selected paragraph break
                // extends beyond the last glyph, never to the edge of the sheet.
                for part in &layout.parts {
                    if part.object.is_some() || part.next != Some(part.end + 1) || !selection.contains(&part.end) { continue; }
                    let p = point(layout.left, part.top) + part.position(part.end);
                    w.paint_quad(fill(Bounds::new(p, size(part.font_size * 0.5, part.step)), rgb(crate::style::frame_colors().accent)));
                }
            } else {
                layout.tint(&selection, if code { (c.accent << 8) | 0x3d } else if focused { 0x4a90e460 } else { 0x69a5dd42 }, false, w);
            }
        }
        if let Some(mark)=marked.as_ref() {layout.tint(mark,0x498cfbff,true,w);}
        for part in &layout.parts {
            if part.top>=bounds.bottom() {continue;}
            if part.top+part.height<=bounds.top() {continue;}
            if plain && let Some(n)=part.number && part.top+px(STEP)>bounds.top() {
                let number=n.to_string();
                let run=TextRun{len:number.len(),font:style.font(),color:rgb(c.muted).into(),background_color:None,
                    underline:None,strikethrough:None};
                let size = if code { crate::interface::size(13.) } else { 10.5 };
                let shaped=w.text_system().shape_line(number.into(),px(size),&[run],None);
                let _=shaped.paint(point(gutter.right()-px(if code { 3. } else { 5. })-shaped.width,part.top),part.step,TextAlign::Left,None,w,cx);
            }
            if !part.marker.is_empty() {
                let run=TextRun{len:part.marker.len(),font:style.font(),color:rgb(c.muted).into(),background_color:None,
                    underline:None,strikethrough:None};
                let shaped=w.text_system().shape_line(part.marker.clone().into(),px(13.),&[run],None);
                let _=shaped.paint(point(layout.left+part.dx-px(7.)-shaped.width,part.top),part.step,TextAlign::Left,None,w,cx);
            }
            if part.object.is_none() {
                let origin=point(layout.left+part.dx,part.top);
                if let Some(rich)=&part.rich {rich.paint(origin,part.step,false,w,cx);}
                else {let _=part.shape.paint(origin,part.step,TextAlign::Left,None,w,cx);}
            }
        }
        if focused && selection.is_empty() {
            let caret = if code { layout.code_caret(selection.start) } else {
                layout.position(selection.start).map(|cursor| Bounds::new(cursor, size(px(1.5), layout.step_at(selection.start))))
            };
            if let Some(bounds) = caret { w.paint_quad(fill(bounds, style.color)); }
        }
        picture::paint(self.editor.read(cx), layout, crate::style::chrome(), w);
        reorder::markers(target,layout,c,w,cx);
        if let Some(node) = overlay { node.paint(w, cx); }
        if resizing {
            let x=w.mouse_position().x;
            w.paint_quad(fill(Bounds::new(point(x,bounds.top()),size(px(2.),bounds.size.height)),rgb(c.good)));
        }
        if layout.bar.size.height>px(0.) {
            if rounded_bar {
                let theme = crate::style::chrome();
                let ink = if scrollbar_active { theme.disabled } else { theme.edge };
                let track = Bounds::new(layout.bar.origin + point(px(0.), px(2.)), size(layout.bar.size.width, layout.bar.size.height - px(4.)));
                w.paint_quad(gpui::quad(track, px(3.), rgb(ink), px(0.), rgba(0), Default::default()));
            } else { w.paint_quad(fill(layout.bar,rgba((c.muted<<8)|0x84))); }
        }
        self.editor.update(cx,|s,cx|{
            if s.navigation.is_some() {
                let edges=|l:&Layout|(l.fraction==0.,l.fraction==1. || l.bar.size.height==px(0.));
                if edges(layout)!=edges(&s.layout) {cx.notify();}
            }
            if s.sync && (layout.fraction-s.layout.fraction).abs()>f64::EPSILON {cx.emit(Signal::Scroll(layout.fraction));}
            if s.page.is_some() && let Some(p)=layout.parts.iter().find(|p|p.start==s.range().start && p.object.as_ref().is_some_and(|o|o.image.is_some())) {
                let changed=s.layout.parts.iter().find(|old|old.start==p.start).is_none_or(|old|old.top!=p.top || old.dx!=p.dx ||
                    old.height!=p.height || old.object.as_ref().is_none_or(|o|o.image.is_none()));
                if changed || s.layout.bounds!=bounds {cx.notify();}
            }
            if s.floating && !cleaner && s.sheet.is_none() && (s.layout.bounds!=bounds || s.layout.anchor.at!=layout.anchor.at ||
                s.layout.anchor.dy!=layout.anchor.dy) {cx.notify();}
            s.request_images(layout,w,cx);
            s.sync=false;
            s.dark=dark;
            s.delta=px(0.);
            if !matches!(s.jump,Jump::ChapterEnd) {s.jump=Jump::None;}
            s.layout=layout.clone();
            s.scroll_while_moving(w,cx);
        });
    }
}

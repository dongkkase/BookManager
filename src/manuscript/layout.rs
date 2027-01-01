use super::*;
use std::collections::VecDeque;
mod band;
use band::Band;
pub(super) use band::Frame;

pub(super) const STEP:f32=23.;
const CHUNK:usize=1024;

#[derive(Default,Clone,Copy)]
pub(super) struct Anchor {
    pub at:usize,
    pub dy:Pixels,
}

impl Anchor {
    fn at_top(parts: &VecDeque<Band>, top: Pixels) -> Self {
        // Adding fractional frame deltas can leave a sliver of the previous
        // band after a round trip. Keep the same document anchor at that edge.
        let epsilon = px(1. / 1024.);
        let band = parts.iter().rfind(|p| p.top <= top + epsilon).unwrap_or(&parts[0]);
        let dy = top - band.top;
        Self { at: band.start, dy: if dy.abs() <= epsilon { px(0.) } else { dy } }
    }
}

#[derive(Default,Clone,Copy)]
pub(super) enum Jump {
    #[default] None,
    Reveal,
    Center,
    Fraction(f64),
    ChapterEnd,
    Position(usize,Pixels),
    Bookmark(Anchor),
}

pub(super) struct Part {
    pub start:usize,
    pub end:usize,
    pub next:Option<usize>,
    pub number:Option<usize>,
    pub top:Pixels,
    pub height:Pixels,
    pub content_height:Pixels,
    pub clip:Option<(Pixels,Pixels)>,
    pub shape:WrappedLine,
    pub rich:Option<typeset::Typeset>,
    pub dx:Pixels,
    pub step:Pixels,
    pub font_size:Pixels,
    pub marker:String,
    pub object:Option<paper::Object>,
    pub caption: Option<picture::Caption>,
}

fn segment(text:&Rope,at:usize)->(usize,usize,Option<usize>,Option<usize>) {
    let index=text.byte_to_char(at.min(text.len_bytes()));
    let row=text.char_to_line(index);
    let a=text.line_to_char(row);
    let next=row+1<text.len_lines();
    let b=text.line_to_char(row+1)-usize::from(next);
    let start=a+((index-a).min((b-a).saturating_sub(1))/CHUNK)*CHUNK;
    let end=(start+CHUNK).min(b);
    let after=if end<b {Some(text.char_to_byte(end))}
        else if next {Some(text.char_to_byte(b+1))} else {None};
    (text.char_to_byte(start),text.char_to_byte(end),after,(start==a).then_some(row+1))
}

// Search hits are sorted byte ranges. Only visit hits intersecting this
// segment, and merge the selection with them before shaping the line.
fn cleaner_runs(span: Range<usize>, selection: Range<usize>, hits: &[Range<usize>], run: TextRun, c: Colors) -> Vec<TextRun> {
    if span.is_empty() { return vec![run]; }
    let start = hits.partition_point(|hit| hit.end <= span.start);
    let hits = &hits[start..];
    let end = hits.partition_point(|hit| hit.start < span.end);
    let (before, after) = hits[..end].split_at(hits[..end].partition_point(|hit| hit.start <= selection.start));
    let mut runs = Vec::new();
    let mut at = span.start;
    for hit in before.iter().chain(std::iter::once(&selection)).chain(after) {
        let left = at.max(hit.start);
        let right = span.end.min(hit.end);
        if left >= right { continue; }
        if left > at { runs.push(TextRun { len: left - at, ..run.clone() }); }
        runs.push(TextRun {
            len: right - left,
            color: rgb(c.button).into(),
            background_color: Some(rgb(c.accent).into()),
            ..run.clone()
        });
        at = right;
    }
    if at < span.end { runs.push(TextRun { len: span.end - at, ..run }); }
    runs
}

// Keep CodeMirror's inherited tracking in the layout used for selection,
// hit testing and wrapping. Only the visible rope segments reach this path.
fn codemirror_line(mut line: WrappedLine, width: Pixels, code: bool) -> WrappedLine {
    use gpui::{WrapBoundary, WrappedLineLayout};
    use unicode_segmentation::UnicodeSegmentation;
    if line.text.is_empty() { return line; }
    let source = &line.unwrapped_layout;
    let layout = crate::style::Lettering::spaced_layout(source, &line.text, source, source.font_size * -0.018);
    let mut result = WrappedLineLayout {
        unwrapped_layout: layout, wrap_width: Some(width), ..Default::default()
    };
    if result.unwrapped_layout.width > width {
        let mut breaks: Vec<_> = unicode_linebreak::linebreaks(&line.text).map(|(index, _)| index).collect();
        if code {
            // Chromium keeps slash-separated paths intact and permits wrapping
            // between adjacent XHTML tags. Oversized tokens still break below.
            breaks.retain(|&index| !line.text[..index].ends_with(['/', '\\']));
            breaks.extend(line.text.match_indices("><").map(|(index, _)| index + 1));
            breaks.sort_unstable();
        }
        let clusters: Vec<_> = line.text.grapheme_indices(true).map(|(index, _)| index).collect();
        let mut glyphs = result.unwrapped_layout.runs.iter().enumerate().flat_map(|(run_ix, run)| {
            run.glyphs.iter().enumerate().map(move |(glyph_ix, glyph)| (WrapBoundary { run_ix, glyph_ix }, glyph))
        }).peekable();
        let mut left = px(0.);
        let mut available = None;
        while let Some((boundary, glyph)) = glyphs.next() {
            let x = glyph.position.x;
            if x > left && breaks.binary_search(&glyph.index).is_ok() { available = Some((boundary, x)); }
            let cluster = clusters.partition_point(|&i| i <= glyph.index);
            while glyphs.next_if(|(_, g)| clusters.partition_point(|&i| i <= g.index) == cluster).is_some() {}
            let right = glyphs.peek().map_or(result.unwrapped_layout.width, |(_, next)| next.position.x);
            if x > left && right - left > width {
                let (cut, start) = available.take().unwrap_or((boundary, x));
                result.wrap_boundaries.push(cut);
                left = start;
            }
        }
    }
    *line = std::sync::Arc::new(result);
    line
}

impl Part {
    fn new(editor:&Manuscript,at:usize,width:Pixels,w:&mut Window)->Self {
        let text=editor.text();
        let (start,end,next,number)=segment(text,at);
        let content:SharedString=text.byte_slice(start..end).to_string().into();
        let style=w.text_style();
        let ink = if editor.sheet.is_some() { rgb(0x282923).into() } else { style.color };
        let run=TextRun{len:content.len(),font:style.font(),color:ink,background_color:None,
            underline:None,strikethrough:None};
        let mut fmt=if let Some(page)=&editor.page {
            let scale=editor.chapter_zoom()/100.;
            page.format(start..end,width*(1./scale),run,editor.is_template()).magnified(scale)
        } else {
            paper::Format{indent:px(0.),width,align:0.,step:editor.line_step(),gap:px(0.),before:px(0.),size:style.font_size.to_pixels(w.rem_size()),
                runs:if editor.text_style == TextStyle::Cleaner {
                    cleaner_runs(start..end, editor.visible_selection(), &editor.matches, run, crate::style::frame_colors())
                } else { editor.code_runs(start..end,run) },
                marker:String::new(),object:None,metrics:vec![],first:px(0.),justify:false}
        };
        if let Some(obj) = &mut fmt.object && let Some(movie) = &mut obj.movie {
            obj.height = movie.measure(obj.width, fmt.size, fmt.step, editor, start, w);
        }
        let rich = (!fmt.metrics.is_empty() && fmt.object.is_none()).then(|| {
            let mut selection = editor.visible_selection();
            if selection.start >= end || selection.end <= start
                || editor.matches.binary_search_by_key(&selection.start, |hit| hit.start).is_ok_and(|i| editor.matches[i] == selection)
                || editor.page.as_ref().is_some_and(|page| page.flow.crosses_cells(&page.root, &selection)) {
                selection = 0..0;
            }
            typeset::Typeset::new(&content, &fmt, start, &editor.matches, selection, w)
        });
        let shape=if rich.is_some() {WrappedLine::default()} else {
            let codemirror = editor.text_style == TextStyle::Cleaner || editor.code.is_some();
            let line = w.text_system().shape_text(content,fmt.size,&fmt.runs,(!codemirror).then_some(fmt.width),None)
                .unwrap_or_default().into_iter().next().unwrap_or_default();
            if codemirror { codemirror_line(line, fmt.width, editor.code.is_some()) } else { line }
        };
        let caption = fmt.object.as_ref().and_then(|obj| picture::Caption::new(obj, fmt.size, w));
        let (used,height)=if let Some(obj)=&fmt.object {
            (obj.width, obj.height + caption.as_ref().map_or(px(0.), |field| px(6.) + field.height))
        } else if let Some(p)=&rich {(fmt.width,p.height(fmt.step))}
        else {(shape.width(),shape.size(fmt.step).height.max(fmt.step))};
        let dx=fmt.indent+(fmt.width-used).max(px(0.))*fmt.align;
        Self{start,end,next,number,top:fmt.before,height:height+fmt.gap,content_height:height,clip:None,shape,rich,dx,step:fmt.step,font_size:fmt.size,marker:fmt.marker,object:fmt.object,caption}
    }
    pub(super) fn contains(&self,byte:usize)->bool {
        self.start<=byte && byte<=self.end && self.next!=Some(byte)
    }
    fn before(&self,text:&Rope)->Option<usize> {
        if self.start==0 {return None;}
        Some(text.char_to_byte(text.byte_to_char(self.start)-1))
    }
    pub fn position(&self,at:usize)->Point<Pixels> {
        if let Some(obj)=&self.object {
            return point(self.dx+if at<=self.start {px(0.)} else {obj.width},px(0.));
        }
        let index=at.clamp(self.start,self.end)-self.start;
        let p=if let Some(rich)=&self.rich {rich.position(index,self.step)} else {
            self.shape.position_for_index(index.min(self.shape.len()),self.step).unwrap_or_default()
        };
        point(p.x+self.dx,p.y)
    }
}

#[derive(Default)]
pub(super) struct Layout {
    pub parts:VecDeque<Part>,
    pub frames:Vec<Frame>,
    pub bounds:Bounds<Pixels>,
    pub paper: Option<Bounds<Pixels>>,
    pub left:Pixels,
    pub width: Pixels,
    pub anchor:Anchor,
    pub bar:Bounds<Pixels>,
    pub fraction:f64,
    pub revision:u64,
}

impl Layout {
    pub(super) fn selected_picture(&self, range: &Range<usize>) -> Option<&Part> {
        self.parts.iter().find(|part| part.start == range.start && part.end == range.end
            && part.object.as_ref().is_some_and(|o| o.image.is_some()))
    }

    pub fn new(editor: &Manuscript, bounds: Bounds<Pixels>, w: &mut Window) -> Self {
        let cleaner_edit = editor.text_style == TextStyle::Cleaner && editor.layout.revision != editor.doc.revision;
        if (editor.sheet.is_some() || cleaner_edit) && matches!(editor.jump, Jump::Reveal) {
            // Inserting delimiters can move the new head into a different line
            // of the old layout. Check the edited text at the current scroll first.
            let view = Self::measure(editor, bounds, Jump::None, w);
            let head = editor.doc.selection().head;
            if let Some(part) = view.selected_picture(&editor.range()).or_else(|| view.selected_movie(&editor.range())) {
                let padding = part.font_size * 0.75;
                let top = part.top - bounds.top();
                let height = part.content_height + padding * 2.;
                let target = if height > bounds.size.height {
                    padding - px(4.)
                } else {
                    top.clamp(padding, bounds.size.height - height + padding)
                };
                if (target - top).abs() <= px(0.5) { return view; }
                return Self::measure(editor, bounds, Jump::Position(head, target), w);
            }
            let bottom = (bounds.size.height - view.step_at(head)).max(px(0.));
            let target = if let Some(pos) = view.position(head) {
                let y = pos.y - bounds.top();
                if y >= px(0.) && y <= bottom { return view; }
                y.clamp(px(0.), bottom)
            } else if head < view.anchor.at { px(0.) } else { bottom };
            return Self::measure(editor, bounds, Jump::Position(head, target), w);
        }
        Self::measure(editor, bounds, editor.jump, w)
    }

    fn measure(editor: &Manuscript, bounds: Bounds<Pixels>, jump: Jump, w: &mut Window) -> Self {
        // CodeMirror reserves a ten-pixel track only while the code actually scrolls.
        let reserve = editor.code.is_some() && editor.layout.bar.size.height > px(0.) && editor.layout.bounds.size == bounds.size;
        let view = Self::arrange(editor, bounds, jump, reserve, w);
        if editor.code.is_some() && reserve != (view.bar.size.height > px(0.)) {
            return Self::arrange(editor, bounds, jump, !reserve, w);
        }
        view
    }

    fn arrange(editor: &Manuscript, bounds: Bounds<Pixels>, jump: Jump, reserve: bool, w: &mut Window) -> Self {
        let doc=&editor.doc;
        let text=doc.text();
        let head=doc.selection().head;
        let mut anchor=editor.layout.anchor;
        anchor.at=doc.clip(anchor.at);
        anchor.dy+=editor.delta;
        let inset = match editor.text_style {
            TextStyle::Cleaner => 18.,
            TextStyle::Preview => 11.,
            TextStyle::Numbered if editor.is_template() => 28.,
            TextStyle::Numbered if editor.page.is_some() => 13.,
            TextStyle::Numbered if editor.code.is_some() =>
                6. + (8. + text.len_lines().to_string().len() as f32 * crate::interface::size(13.) * 0.585).max(20.),
            TextStyle::Numbered => 17. + text.len_lines().to_string().len().max(2) as f32 * 6.5,
        };
        let left = bounds.left() + px(inset);
        let right = if editor.code.is_some() {
            if reserve { 12. } else { 2. }
        } else if editor.text_style == TextStyle::Cleaner || editor.is_template() { 28. } else { 13. };
        let width = (bounds.right() - left - px(right)).max(px(16.));
        let sheet = editor.sheet_metrics(w);
        let mut page_area = bounds;
        page_area.size.width = (bounds.size.width - px(10.)).max(px(16.));
        let (left, width) = sheet.map_or((left, width), |m| m.columns(page_area, w.viewport_size().width));
        let step = editor.line_step();
        let height=bounds.size.height.max(step);
        let mut snap=None;
        match jump {
            Jump::Reveal | Jump::Center if sheet.is_some() && head == 0 && editor.layout.parts.is_empty() => anchor = Anchor::default(),
            Jump::Fraction(0.) if sheet.is_some() || editor.text_style != TextStyle::Numbered => anchor = Anchor::default(),
            Jump::Reveal|Jump::Center=>{
                let y=editor.layout.position(head).map(|p|p.y-editor.layout.bounds.top());
                let current=editor.layout.revision==doc.revision;
                if matches!(jump,Jump::Center) || y.is_none() || (!current && y.is_some_and(|y|y>height-step*2.)) {
                    snap=Some((head,(height-step)*0.5));
                } else if let Some(y)=y {
                    if y<px(0.) {snap=Some((head,px(0.)));}
                    if y+step>height {snap=Some((head,height-step));}
                }
            }
            Jump::Fraction(f)=>{
                let i=(text.len_chars() as f64*f.clamp(0.,1.)).round() as usize;
                snap=Some((text.char_to_byte(i.min(text.len_chars())),px(0.)));
            }
            Jump::ChapterEnd=>anchor.at=text.len_bytes(),
            Jump::Position(index,y)=>snap=Some((doc.clip(index),y)),
            Jump::Bookmark(saved)=>anchor=Anchor{at:doc.clip(saved.at),dy:saved.dy},
            Jump::None=>{}
        }
        if let Some((at,_))=snap {anchor.at=at;}
        let mut first=Band::new(editor,anchor.at,width,w);
        if let Some((at,y))=snap {anchor.dy=first.position(at).y-y;}
        if editor.code.is_some() && first.start == 0 && first.next.is_none() {
            first.height = first.height.max(px(260.));
            if let Jump::Fraction(f) = jump {
                anchor.dy = (first.height - height).max(px(0.)) * f.clamp(0., 1.) as f32;
            }
        }
        if matches!(jump, Jump::ChapterEnd | Jump::Fraction(1.0)) && sheet.is_some() {
            // A chapter ends below the final editable character, after notes and navigation.
            anchor.dy = first.height - height;
        } else if let Jump::Fraction(f) = jump && sheet.is_some() && first.start == 0 && first.next.is_none() {
            anchor.dy = (first.height - height).max(px(0.)) * f.clamp(0., 1.) as f32;
        }
        anchor.dy=anchor.dy.max(-height*8.);
        if editor.delta>px(0.) {anchor.dy=anchor.dy.min(first.height+height*8.);}
        while anchor.dy>=first.height {
            let Some(next)=first.next else {break;};
            anchor.dy-=first.height;
            first=Band::new(editor,next,width,w);
        }
        while anchor.dy<px(0.) {
            let Some(at)=first.before(text) else {anchor.dy=px(0.);break;};
            first=Band::new(editor,at,width,w);
            anchor.dy+=first.height;
        }
        first.top=bounds.top()-anchor.dy;
        let mut parts=VecDeque::from([first]);
        let bottom=bounds.top()+height;
        loop {
            let last=parts.back().unwrap();
            let y=last.top+last.height;
            if y>=bottom+step {break;}
            let Some(at)=last.next else {
                if y<bottom {
                    let dy=bottom-y;
                    for part in &mut parts {part.top+=dy;}
                }
                break;
            };
            let mut next=Band::new(editor,at,width,w);
            next.top=y;
            parts.push_back(next);
        }
        while parts[0].top>bounds.top()-step {
            let Some(at)=parts[0].before(text) else {
                let dy=(parts[0].top-bounds.top()).max(px(0.));
                if dy>px(0.) {for part in &mut parts {part.top-=dy;}}
                break;
            };
            let mut before=Band::new(editor,at,width,w);
            before.top=parts[0].top-before.height;
            parts.push_front(before);
        }
        anchor = Anchor::at_top(&parts, bounds.top());
        let fraction_at=|y:Pixels|{
            let Some(p)=parts.iter().find(|p|p.top+p.height>y) else {return 1.;};
            let start=text.byte_to_char(p.start);
            let end=p.next.map_or(text.len_chars()+1,|b|text.byte_to_char(b));
            (start as f64+(end-start) as f64*f64::from(((y-p.top)/p.height).clamp(0.,1.)))/(text.len_chars()+1) as f64
        };
        let first=fraction_at(bounds.top());
        let last=if parts.back().is_some_and(|part|part.next.is_none() && part.top+part.height<=bottom+px(0.5)) {
            1.
        } else {fraction_at(bottom)};
        let h=(height*(last-first) as f32).max(px(25.)).min(height);
        let f=if last>=1. && first>0. {1.} else {first};
        let bar_width = if editor.text_style != TextStyle::Numbered || editor.code.is_some() { px(6.) } else { px(5.) };
        let bar=Bounds::new(point(bounds.right()-bar_width-px(2.),bounds.top()+(height-h)*f as f32),
            size(bar_width,if first==0. && last>=1. {px(0.)} else {h}));
        let paper = sheet.map(|m| {
            let first = &parts[0];
            let last = parts.back().unwrap();
            let top = if first.start == 0 { first.top + px(sheet::MARGIN) + m.before } else { bounds.top() - m.intro };
            let end = if last.next.is_none() { last.top + last.height - px(sheet::MARGIN) - m.after } else { bottom + px(32.) };
            let width = (page_area.size.width - px(2. * sheet::MARGIN)).min(px(760. * editor.chapter_zoom() / 100.)).max(px(16.));
            Bounds::new(point(page_area.center().x - width * 0.5, top), size(width, (end - top).max(px(1.))))
        });
        let mut frames=vec![];
        let mut visible=VecDeque::new();
        for band in parts {
            for mut part in band.parts {part.top+=band.top;visible.push_back(part);}
            for mut frame in band.frames {
                frame.bounds.origin+=point(left,band.top);
                frames.push(frame);
            }
        }
        Self{parts:visible,frames,bounds,paper,left,width,anchor,bar,fraction:f,revision:doc.revision}
    }

    pub fn code_caret(&self, at: usize) -> Option<Bounds<Pixels>> {
        let origin = self.position(at)?;
        let step = self.step_at(at);
        let height = px(crate::interface::size(13.) * 1.2).min(step);
        Some(Bounds::new(origin + point(px(0.), (step - height) * 0.5), size(px(1.), height)))
    }
    pub fn step_at(&self,at:usize)->Pixels {
        self.parts.iter().find(|p|p.contains(at)).map_or(px(STEP),|p|p.step)
    }
    pub fn position(&self,at:usize)->Option<Point<Pixels>> {
        let part=self.parts.iter().find(|p|p.contains(at))?;
        Some(point(self.left,part.top)+part.position(at))
    }
    pub fn hit(&self,pos:Point<Pixels>)->usize {
        self.pointer_index(pos, false)
    }
    pub(super) fn pointer_index(&self, pos: Point<Pixels>, glyph: bool) -> usize {
        let frame=self.frames.iter().find(|f|f.bounds.contains(&pos));
        let Some(part)=self.parts.iter().find(|p|p.top+p.height>pos.y &&
            frame.is_none_or(|f|f.range.contains(&p.start) || p.start==f.range.end)) else {
            if let Some(f)=frame {return f.range.end;}
            return self.parts.back().map_or(0,|p|p.end);
        };
        let rel=point(pos.x-self.left-part.dx,(pos.y-part.top).max(px(0.)));
        if let Some(obj)=&part.object {return if rel.x<obj.width*0.5 {part.start} else {part.end};}
        if let Some(rich)=&part.rich {return part.start+rich.hit(rel,part.step,part.end-part.start,glyph);}
        if rel.y>=part.shape.size(part.step).height {return part.end;}
        let offset = if glyph { part.shape.index_for_position(rel, part.step) }
            else { part.shape.closest_index_for_position(rel, part.step) };
        (part.start + offset.unwrap_or_else(|i| i)).min(part.end)
    }
    pub fn bounds_for(&self,range:Range<usize>)->Option<Bounds<Pixels>> {
        let a=self.position(range.start)?;
        let end=self.position(range.end).filter(|p|p.y==a.y).map_or(self.bounds.right(),|p|p.x);
        Some(Bounds::from_corners(a,point(end.max(a.x+px(1.)),a.y+self.step_at(range.start))))
    }
}

#[test]
fn subpixel_roundoff_after_scrolling_back_does_not_change_the_first_paragraph() {
    let band = |start, top| Band {
        start, top: px(top), height: px(48.4), next: None, parts: vec![], frames: vec![],
    };
    let parts = VecDeque::from([band(4230, 193.6), band(4275, 242.)]);
    for top in [241.99994, 242., 242.00006] {
        let anchor = Anchor::at_top(&parts, px(top));
        assert_eq!((anchor.at, anchor.dy), (4275, px(0.)));
    }
    assert_eq!(Anchor::at_top(&parts, px(241.99)).at, 4230);
    assert_eq!(Anchor::at_top(&parts, px(242.5)).dy, px(0.5));
}

#[cfg(test)]
#[test]
fn long_lines_and_empty_tail_have_bidirectional_segments() {
    let text=Rope::from_str(&format!("{}\n\n😀\n","한".repeat(CHUNK*2)));
    let mut pos=0;
    let mut visited=Vec::new();
    loop {
        let (start,end,next,number)=segment(&text,pos);
        assert_eq!(start,pos);
        if start>0 {
            let prev=text.char_to_byte(text.byte_to_char(start)-1);
            assert_eq!(segment(&text,prev).2,Some(start));
        }
        visited.push((end-start,number));
        let Some(n)=next else {break;};
        pos=n;
    }
    assert_eq!(visited,vec![(3072,Some(1)),(3072,None),(0,Some(2)),(4,Some(3)),(0,Some(4))]);
}

#[test]
fn cleaner_wraps_and_hit_tests_the_spaced_graphemes_in_the_same_layout() {
    use gpui::{FontId, GlyphId, LineLayout, ShapedGlyph, ShapedRun, WrappedLineLayout};
    use std::sync::Arc;
    let mut line = WrappedLine::default();
    line.text = "e\u{301}가나다".into();
    let glyphs = [(0, 0.), (1, 0.), (3, 10.), (6, 20.), (9, 30.)].into_iter().map(|(index, x)| {
        ShapedGlyph { id: GlyphId(1), index, position: point(px(x), px(0.)), is_emoji: false }
    }).collect();
    let source = Arc::new(LineLayout {
        font_size: px(20.), width: px(40.), len: line.text.len(),
        runs: vec![ShapedRun { font_id: FontId(0), glyphs }], ..Default::default()
    });
    *line = Arc::new(WrappedLineLayout { unwrapped_layout: source.clone(), ..Default::default() });
    let line = codemirror_line(line, px(29.), false);
    assert_eq!(source.width, px(40.));
    assert_eq!(line.wrap_boundaries.len(), 1);
    assert_eq!(line.wrap_boundaries[0].glyph_ix, 4);
    assert_eq!(line.runs()[0].glyphs[1].position.x, px(0.));
    assert_eq!(line.unwrapped_layout.index_for_x(px(19.5)), Some(6));
    assert!((f32::from(line.unwrapped_layout.width) - 38.56).abs() < 0.001);
}

#[test]
fn source_wraps_at_spaces_and_tag_boundaries_before_splitting_long_urls() {
    use gpui::{FontId, GlyphId, LineLayout, ShapedGlyph, ShapedRun, WrappedLineLayout};
    use std::sync::Arc;

    let text = r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="en" xml:lang="en"><head><meta charset="utf-8" /><title>First chapter</title>"#;
    let mut line = WrappedLine::default();
    line.text = text.into();
    let glyphs = (0..text.len()).map(|index| ShapedGlyph {
        id: GlyphId(1), index, position: point(px(index as f32 * 12.04), px(0.)), is_emoji: false
    }).collect();
    let unwrapped_layout = Arc::new(LineLayout {
        font_size: px(20.), width: px(text.len() as f32 * 12.04), len: text.len(),
        runs: vec![ShapedRun { font_id: FontId(0), glyphs }], ..Default::default()
    });
    *line = Arc::new(WrappedLineLayout { unwrapped_layout, ..Default::default() });
    let line = codemirror_line(line, px(329.), true);
    let mut start = 0;
    let rows: Vec<_> = line.wrap_boundaries.iter().map(|cut| cut.glyph_ix).chain([text.len()]).map(|end| {
        let row = &text[start..end];
        start = end;
        row
    }).collect();
    assert_eq!(rows, [
        "<html ", r#"xmlns="http://www.w3.org/199"#, r#"9/xhtml" "#,
        r#"xmlns:epub="http://www.idpf."#, r#"org/2007/ops" lang="en" "#,
        r#"xml:lang="en"><head><meta "#, r#"charset="utf-8" />"#, "<title>First chapter</title>"
    ]);
}

#[test]
fn cleaner_highlights_only_the_intersecting_utf8_bytes() {
    let c = Colors::new(false, 5);
    let text = "가나다라🍀마";
    let run = TextRun { len: text.len(), font: gpui::font("Arial"), color: rgb(c.ink).into(),
        background_color: None, underline: None, strikethrough: None };
    let hits = [0..3, 6..12, 15..18, 21..25, 40..43];
    let runs = cleaner_runs(9..9 + text.len(), 15..21, &hits, run, c);
    let mut bytes = 0;
    let mut selected = String::new();
    for run in runs {
        if run.background_color.is_some() {
            selected.push_str(&text[bytes..bytes + run.len]);
            assert_eq!(run.color, gpui::Hsla::from(rgb(c.button)));
        }
        bytes += run.len;
    }
    assert_eq!(bytes, text.len());
    assert_eq!(selected, "가다라🍀");
}

//! Inline sizes, baselines, paragraph indents and alignment have to use the
//! same coordinates for painting, cursor movement, selection and IME.
use super::*;
use unicode_segmentation::UnicodeSegmentation;

struct Chunk {
    start:usize,
    x:Pixels,
    shift:Pixels,
    note:bool,
    shape:ShapedLine,
}

struct Line {
    start:usize,
    x:Pixels,
    chunks:Vec<Chunk>,
}

#[derive(Default)]
pub(super) struct Typeset {lines:Vec<Line>}

#[derive(Clone,Copy)]
pub(super) struct Metrics {
    pub size:Pixels,
    pub shift:Pixels,
    pub note:Option<usize>,
}

impl Typeset {
    pub fn new(text: &str, format: &paper::Format, base: usize, hits: &[Range<usize>], selection: Range<usize>, w: &Window) -> Self {
        // Shaping a single line with separate foreground runs keeps the glyph
        // positions and line breaks stable while a search is active.
        let c = crate::style::frame_colors();
        let shape_text = |text: SharedString, size: Pixels, run: TextRun, offset: usize, note: bool| {
            let start = base + offset;
            let end = start + run.len;
            let first = hits.partition_point(|hit| hit.end <= start);
            let mut hits = &hits[first..];
            let selected = !selection.is_empty() && start < selection.end && selection.start < end;
            let highlight = |len| TextRun {
                len, color: rgb(c.button).into(), background_color: Some(rgb(c.accent).into()), ..run.clone()
            };
            if note {
                let run = if selected { highlight(run.len) } else { run };
                return w.text_system().shape_line(text, size, &[run], None);
            }
            if !selected && hits.first().is_none_or(|hit| hit.start >= end) {
                return w.text_system().shape_line(text, size, &[run], None);
            }
            let mut runs = Vec::new();
            let mut at = start;
            while at < end {
                while hits.first().is_some_and(|hit| hit.end <= at) { hits = &hits[1..]; }
                let next = hits.first();
                let mut stop = next.map_or(end, |hit| if at < hit.start { hit.start } else { hit.end }).min(end);
                if selection.contains(&at) {
                    stop = stop.min(selection.end);
                    runs.push(highlight(stop - at));
                } else {
                    if at < selection.start { stop = stop.min(selection.start); }
                    let color = if next.is_some_and(|hit| hit.contains(&at)) { rgb(0x292515).into() } else { run.color };
                    runs.push(TextRun { len: stop - at, color, ..run.clone() });
                }
                at = stop;
            }
            w.text_system().shape_line(text, size, &runs, None)
        };
        let mut out=Self::default();
        let mut shaped=vec![];
        let mut index=0;
        for (run,metrics) in format.runs.iter().zip(&format.metrics) {
            let span=index..index+run.len;
            let fragment=SharedString::from(metrics.note.map_or_else(||text[span.clone()].to_owned(),|n|format!("[{n}]")));
            let mut style=run.clone();
            style.len=fragment.len();
            let shape = shape_text(fragment, metrics.size, style, span.start, metrics.note.is_some());
            shaped.push((span,shape,run,metrics));
            index+=run.len;
        }
        let breaks=unicode_linebreak::linebreaks(text).map(|(i,_)|i).collect::<Vec<_>>();
        let clusters=text.grapheme_indices(true).map(|(i,_)|i).chain([text.len()]).collect::<Vec<_>>();
        let mut start=0;
        loop {
            let offset=if start==0 {format.first} else {px(0.)};
            let width=(format.width-offset).max(px(1.));
            let first_run=shaped.partition_point(|(r,_,_,_)|r.end<=start);
            let mut remain=width;
            let mut end=text.len();
            for (span,shape,_,_) in &shaped[first_run..] {
                let x=shape.x_for_index(start.saturating_sub(span.start));
                if shape.width-x>remain {
                    let fit=if shape.len()!=span.len() {span.start} else {shape.index_for_x(x+remain).unwrap_or(span.len())+span.start};
                    let stop=breaks.partition_point(|i|*i<=fit).checked_sub(1).map(|j|breaks[j]).filter(|i|*i>start);
                    end=stop.unwrap_or_else(||{
                        let j=clusters.partition_point(|v|*v<=fit).saturating_sub(1);
                        if clusters[j]>start {clusters[j]} else {clusters[clusters.partition_point(|v|*v<=start)]}
                    });
                    break;
                }
                remain-=shape.width-x;
            }
            let spaces=if format.justify && end<text.len() {
                text[start..end].trim_end().match_indices(' ').map(|(i,_)|i+start+1).collect::<Vec<_>>()
            } else {vec![]};
            let mut chunks=vec![];
            let mut x=px(0.);
            for (span,shape,run,m) in &shaped[first_run..] {
                if span.start>=end {break;}
                let mut lo=start.max(span.start);
                let hi=end.min(span.end);
                let gaps=&spaces[spaces.partition_point(|i|*i<=lo)..spaces.partition_point(|i|*i<hi)];
                for &next in gaps.iter().chain([&hi]) {
                    let piece=if lo==span.start && next==span.end {shape.clone()} else {
                        let mut fragment=(*run).clone();
                        fragment.len=next-lo;
                        shape_text(text[lo..next].to_owned().into(), m.size, fragment, lo, m.note.is_some())
                    };
                    let len=piece.width;
                    chunks.push(Chunk{start:lo,x,shape:piece,shift:m.shift,note:m.note.is_some()});
                    x+=len;
                    lo=next;
                }
            }
            if !spaces.is_empty() {
                let extra=((width-x)/spaces.len() as f32).clamp(px(0.),format.size*0.8);
                for piece in &mut chunks {
                    piece.x+=extra*spaces.partition_point(|i|*i<=piece.start) as f32;
                }
            }
            let x=offset+(width-x).max(px(0.))*format.align;
            out.lines.push(Line{start,x,chunks});
            if end==text.len() {break;}
            start=end;
        }
        out
    }

    pub fn note_boxes(&self, step: Pixels) -> impl Iterator<Item = (usize, Bounds<Pixels>)> + '_ {
        self.lines.iter().enumerate().flat_map(move |(i, line)| {
            line.chunks.iter().filter(|chunk| chunk.note).map(move |chunk| {
                let origin = point(line.x + chunk.x, step * i as f32 + chunk.shift);
                (chunk.start, Bounds::new(origin, size(chunk.shape.width, step)))
            })
        })
    }

    pub fn height(&self,step:Pixels)->Pixels {step*self.lines.len() as f32}

    pub fn position(&self,index:usize,step:Pixels)->Point<Pixels> {
        let row=self.lines.partition_point(|p|p.start<=index).saturating_sub(1);
        let line=&self.lines[row];
        let mut x=line.x;
        if let Some(piece)=line.chunks.iter().rev().find(|c|c.start<=index) {
            x+=piece.x+if piece.note && index>piece.start {piece.shape.width} else {piece.shape.x_for_index((index-piece.start).min(piece.shape.len()))};
        }
        point(x,step*row as f32)
    }

    pub fn hit(&self,at:Point<Pixels>,step:Pixels,len:usize,glyph:bool)->usize {
        let row=(f32::from(at.y)/f32::from(step)).floor().max(0.) as usize;
        let Some(line)=self.lines.get(row) else {return len;};
        let Some(piece)=line.chunks.iter().rev().find(|p|p.x+line.x<=at.x) else {return line.start;};
        let local=at.x-line.x-piece.x;
        // The final glyph also has a left half. In a multibyte run GPUI's
        // closest_index_for_x jumps directly from its origin to the line end.
        let shape=&piece.shape;
        if piece.note {return piece.start+if local>shape.width*0.5 {'\u{fffc}'.len_utf8()} else {0};}
        let i=piece.start+if let Some(g)=shape.index_for_x(local) {
            let (start,cluster)=shape.text.grapheme_indices(true).take_while(|(k,_)|*k<=g).last().unwrap_or((0,""));
            let end=start+cluster.len();
            if !glyph && local-shape.x_for_index(start)>shape.x_for_index(end)-local {end} else {start}
        } else {shape.len()};
        if self.lines.get(row+1).is_some_and(|next|next.start<=i) {
            return piece.start+piece.shape.text.grapheme_indices(true).next_back().map_or(0,|(i,_)|i);
        }
        i
    }

    pub fn paint_matches(&self, origin: Point<Pixels>, step: Pixels, span: Range<usize>,
        hits: &[Range<usize>], selection: &Range<usize>, w: &mut Window) {
        let clip = w.content_mask().bounds;
        for (i, line) in self.lines.iter().enumerate() {
            let y = origin.y + step * i as f32;
            if y + step < clip.top() || y > clip.bottom() { continue; }
            let start = span.start + line.start;
            let end = self.lines.get(i + 1).map_or(span.end, |next| span.start + next.start);
            let first = hits.partition_point(|hit| hit.end < start);
            let last = line.chunks.last();
            let x_at = |at: usize| {
                if at >= end {
                    origin.x + line.x + last.map_or(px(0.), |piece| piece.x + piece.shape.width)
                } else { origin.x + self.position(at.max(start) - span.start, step).x }
            };
            let height = line.chunks.iter().map(|piece| piece.shape.font_size).fold(px(0.), Pixels::max);
            let height = if height > px(0.) { (height * 1.2).min(step) } else { step * 0.7 };
            for hit in hits[first..].iter().take_while(|hit| hit.start <= end) {
                let x = x_at(hit.start);
                let top = y + (step - height) * 0.5;
                if hit.is_empty() {
                    if hit.start == end && i + 1 < self.lines.len() { continue; }
                    w.paint_quad(fill(Bounds::new(point(x - px(1.), top), size(px(2.), height)), rgb(0xbd7700)));
                    continue;
                }
                let width = x_at(hit.end) - x;
                if width <= px(0.) { continue; }
                let rect = Bounds::new(point(x, top), size(width, height));
                let active = hit == selection;
                let color = if active { 0xf4b544 } else { 0xffe08a };
                w.paint_quad(fill(rect, rgb(color)).corner_radii(px(2.)));
                if active {
                    w.paint_quad(gpui::outline(rect.dilate(px(3.)), rgb(0x916419), Default::default())
                        .corner_radii(px(5.)).border_widths(px(2.)));
                }
            }
        }
    }

    pub fn paint(&self,origin:Point<Pixels>,step:Pixels,bg:bool,w:&mut Window,cx:&mut App) {
        let clip=w.content_mask().bounds;
        for (i,line) in self.lines.iter().enumerate() {
            let y=origin.y+step*i as f32;
            if y+step<clip.top() || y>clip.bottom() {continue;}
            for piece in &line.chunks {
                let p=point(origin.x+line.x+piece.x,y+piece.shift);
                if bg {let _=piece.shape.paint_background(p,step,TextAlign::Left,None,w,cx);}
                else {let _=piece.shape.paint(p,step,TextAlign::Left,None,w,cx);}
            }
        }
    }
}

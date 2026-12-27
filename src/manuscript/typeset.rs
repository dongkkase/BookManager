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
    pub fn new(text:&str,format:&paper::Format,w:&Window)->Self {
        let mut out=Self::default();
        let mut shaped=vec![];
        let mut index=0;
        for (run,metrics) in format.runs.iter().zip(&format.metrics) {
            let span=index..index+run.len;
            let fragment=SharedString::from(metrics.note.map_or_else(||text[span.clone()].to_owned(),|n|format!("[{n}]")));
            let mut style=run.clone();
            style.len=fragment.len();
            let shape=w.text_system().shape_line(fragment,metrics.size,&[style],None);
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
                        w.text_system().shape_line(text[lo..next].to_owned().into(),m.size,&[fragment],None)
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

    pub fn hit(&self,at:Point<Pixels>,step:Pixels,len:usize)->usize {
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
            if local-shape.x_for_index(start)>shape.x_for_index(end)-local {end} else {start}
        } else {shape.len()};
        if self.lines.get(row+1).is_some_and(|next|next.start<=i) {
            return piece.start+piece.shape.text.grapheme_indices(true).next_back().map_or(0,|(i,_)|i);
        }
        i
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

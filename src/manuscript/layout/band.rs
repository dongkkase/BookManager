//! A band is one line of blocks with shared vertical extent. Spanning cells
//! join adjacent rows so a scroll anchor never splits a merged cell.
use super::*;
use crate::writer::{Node,table::Grid};
use std::sync::Arc;

pub(in crate::manuscript) struct Frame {
    pub bounds:Bounds<Pixels>,
    pub range:Range<usize>,
    pub bg:Option<u32>,
    pub column:Option<usize>,
    pub width:Pixels,
}

pub(super) struct Band {
    pub start:usize,
    pub next:Option<usize>,
    pub top:Pixels,
    pub height:Pixels,
    pub parts:Vec<Part>,
    pub frames:Vec<Frame>,
}

struct Group {
    rows:usize,
    widths:Vec<usize>,
    pieces:Vec<Region>,
    table_edges: Option<(bool, bool)>,
}

struct Region {
    node:Arc<Node>,
    path:Vec<usize>,
    row:usize,
    col:usize,
    h:usize,
    w:usize,
}

struct Boxed {
    parts:Vec<Part>,
    region:Region,
    rect:Frame,
    pad:Pixels,
    height:Pixels,
}

impl Group {
    fn new(page:&paper::Page,at:usize,width:Pixels)->Option<Self> {
        let path=&page.flow.row(at).path;
        for d in 1..path.len() {
            let node=page.root.at(&path[..d])?;
            match node.kind.as_str() {
                "table"=>{
                    let grid=Grid::read(node).ok()?;
                    let mut top=path[d];
                    let mut bottom=top+1;
                    loop {
                        let prev=(top,bottom);
                        for cell in &grid.cells {
                            if cell.row<bottom && cell.row+cell.h>top {
                                top=top.min(cell.row);
                                bottom=bottom.max(cell.row+cell.h);
                            }
                        }
                        if prev==(top,bottom) {break;}
                    }
                    let pieces=grid.cells.into_iter().filter(|v|(top..bottom).contains(&v.row)).map(|v|{
                        let mut loc=path[..d].to_vec();
                        loc.extend([v.row,v.slot]);
                        Region{node:v.node,path:loc,row:v.row-top,col:v.col,h:v.h,w:v.w}
                    }).collect();
                    return Some(Self{rows:bottom-top,pieces,widths:grid.widths,table_edges:Some((top == 0, bottom == grid.rows))});
                }
                "columns"=>{
                    let n=node.content.len();
                    if width<px(155.*n as f32) {return None;}
                    let pieces=node.content.iter().enumerate().map(|(i,v)|{
                        let mut loc=path[..d].to_vec();
                        loc.push(i);
                        Region{node:v.clone(),path:loc,row:0,col:i,w:1,h:1}
                    }).collect();
                    return Some(Self{rows:1,widths:vec![0;n],pieces,table_edges:None});
                }
                _=>{}
            }
        }
        None
    }

    fn columns(&self,width:Pixels)->Vec<Pixels> {
        let n=self.widths.len();
        let total=f32::from(width);
        let fixed=self.widths.iter().sum::<usize>() as f32;
        let auto=self.widths.iter().filter(|&&v|v==0).count().max(1) as f32;
        let base=((total-fixed)/auto).max(30.);
        let values=self.widths.iter().map(|&v|if v==0 {base} else {v as f32}).collect::<Vec<_>>();
        let minimum=24f32.min(total/n as f32);
        let scale=(total-minimum*n as f32)/values.iter().map(|v|(v-minimum).max(0.)).sum::<f32>().max(1.);
        let mut starts=vec![px(0.)];
        let mut x=0.;
        for value in values {
            x+=minimum+(value-minimum).max(0.)*scale;
            starts.push(px(x.round()));
        }
        starts[n]=width;
        starts
    }

    fn layout(self,page:&paper::Page,editor:&Manuscript,width:Pixels,w:&mut Window)->Option<Band> {
        let xs=self.columns(width);
        let scale = editor.chapter_zoom() / 100.;
        let font = paper::numeric(&page.style["fontSize"], 17.);
        let margin = px(font * scale + 0.5);
        let mut ys=vec![px(0.);self.rows];
        let mut boxes=vec![];
        let mut total=0;
        let mut lengths=0;
        for region in self.pieces {
            let r=&region;
            let rows=&page.flow.rows;
            let begin=rows.partition_point(|n|n.path<r.path);
            let end=begin+rows[begin..].partition_point(|n|n.path.starts_with(&r.path));
            if end<=begin {return None;}
            total+=end-begin;
            let range=rows[begin].start..rows[end-1].end;
            lengths+=range.len();
            if total>1024 || lengths>200000 {return None;}
            let cell_width=xs[r.col+r.w]-xs[r.col];
            let pad = if self.table_edges.is_some() {
                px(paper::numeric(&r.node.attrs["cellPadding"], font * 0.55) * scale + 0.5)
            } else { px(9.) };
            let pad=pad.min(cell_width*0.25);
            let inner=(cell_width-pad*2.).max(px(1.));
            let mut at=range.start;
            let mut parts=vec![];
            let mut y=px(0.);
            loop {
                let mut part=Part::new(editor,at,inner,w);
                y+=part.top;
                part.top=y;
                part.dx+=xs[r.col]+pad;
                part.clip=Some((xs[r.col],xs[r.col+r.w]));
                y+=part.height;
                let next=part.next;
                parts.push(part);
                let Some(n)=next.filter(|&n|n<=range.end && n>at) else {break;};
                at=n;
            }
            if r.h==1 {ys[r.row]=ys[r.row].max(y+pad*2.);}
            let rect=Frame{bounds:Bounds::new(point(xs[r.col],px(0.)),size(cell_width,px(0.))),range,
                bg:r.node.attr("backgroundColor").strip_prefix('#').and_then(|s|u32::from_str_radix(s,16).ok()),
                column:self.table_edges.is_some().then_some(r.col+r.w-1),width:xs[r.col+r.w]-xs[r.col+r.w-1]};
            boxes.push(Boxed{parts,region,rect,pad,height:y});
        }
        for b in &boxes {
            let r=&b.region;
            if r.h==1 {continue;}
            let have=ys[r.row..r.row+r.h].iter().copied().fold(px(0.),|a,b|a+b);
            let short=(b.height+b.pad*2.-have).max(px(0.));
            ys[r.row+r.h-1]+=short;
        }
        // A merged group can span several rows. Apply the outer margin only at the table edges.
        let (first, last) = self.table_edges.unwrap_or_default();
        let mut starts = vec![if first { margin } else { px(0.) }];
        for v in ys {starts.push(*starts.last()?+v);}
        let mut parts=vec![];
        let mut frames=vec![];
        for mut b in boxes {
            let r=&b.region;
            let y=starts[r.row];
            let height=starts[r.row+r.h]-y;
            let align=match r.node.attr("verticalAlign") {"middle"=>0.5,"bottom"=>1.,_=>0.};
            let baseline=y+b.pad+(height-b.height-b.pad*2.).max(px(0.))*align;
            b.rect.bounds.origin.y=y;
            b.rect.bounds.size.height=height;
            frames.push(b.rect);
            for mut part in b.parts {part.top+=baseline;parts.push(part);}
        }
        Some(Band{start:parts.first()?.start,next:parts.last()?.next,top:px(0.),height:*starts.last()? + if last { margin } else { px(0.) },parts,frames})
    }
}

impl Band {
    // Keep a floated figure and its neighbouring paragraphs in a single
    // scroll unit. Narrow views and nested containers keep document order.
    fn beside(editor:&Manuscript,at:usize,width:Pixels,w:&mut Window)->Option<Self> {
        let page=editor.page.as_ref()?;
        if width<px(345.) {return None;}
        let index=page.flow.index(at);
        let rows=&page.flow.rows;
        let mut first=index;
        while first>0 && rows[first].path.len()==1 && rows[first].node.kind=="paragraph" {
            if index-first>=12 {return None;}
            first-=1;
        }
        let src=&rows[first];
        if src.node.kind!="image" || src.path.len()!=1 {return None;}
        let left=match src.node.attr("textWrap") {"left"=>true,"right"=>false,_=>return None};
        let mut photo=Part::new(editor,src.start,width,w);
        let object=photo.object.as_ref()?;
        let extent=object.width;
        let gap=px(16.);
        let rest=width-extent-gap;
        if rest<px(145.) {return None;}
        let edge=if left {rest+gap*0.5} else {extent+gap*0.5};
        let x=if left {px(0.)} else {extent+gap};
        photo.dx=if left {rest+gap} else {px(0.)};
        photo.clip=Some(if left {(edge,width)} else {(px(0.),edge)});
        let goal=photo.height;
        let mut y=px(0.);
        let mut parts=vec![photo];
        for item in rows.iter().skip(first+1).take(12) {
            if y>=goal || item.node.kind!="paragraph" || item.path.len()!=1 || item.end-item.start>8192 {break;}
            let mut offset=item.start;
            loop {
                let mut part=Part::new(editor,offset,rest,w);
                part.top+=y;
                part.dx+=x;
                part.clip=Some(if left {(px(0.),edge)} else {(edge,width)});
                y=part.top+part.height;
                let next=part.next;
                parts.push(part);
                let Some(start)=next.filter(|&n|n<=item.end && n>offset) else {break;};
                offset=start;
            }
        }
        if parts.len()==1 || at>parts.last()?.end {return None;}
        let height=goal.max(y);
        let frame=|range,left,right|Frame{range,bounds:Bounds::new(point(left,px(0.)),size(right-left,height)),
            bg:None,column:None,width:right-left};
        let frames=vec![frame(src.start..src.end,if left {edge} else {px(0.)},if left {width} else {edge}),
            frame(parts[1].start..parts.last()?.end,if left {px(0.)} else {edge},if left {edge} else {width})];
        Some(Self{top:px(0.),start:src.start,next:parts.last()?.next,height,parts,frames})
    }

    pub fn new(editor: &Manuscript, at: usize, width: Pixels, w: &mut Window) -> Self {
        let mut band = Self::content(editor, at, width, w);
        if editor.text_style == TextStyle::Cleaner || editor.code.is_some() || editor.is_template() {
            let padding = if editor.is_template() { px(22.) } else if editor.code.is_some() { px(12.) } else { px(16.) };
            // Keep the padding in the document so it scrolls with its first and last lines.
            if band.start == 0 {
                band.height += padding;
                for part in &mut band.parts { part.top += padding; }
                for frame in &mut band.frames { frame.bounds.origin.y += padding; }
            }
            if band.next.is_none() { band.height += padding; }
            return band;
        }
        let Some(m) = editor.sheet_metrics(w) else { return band; };
        if band.next.is_none() {
            // Measure only as far back as the first page's minimum writing area.
            let mut used = band.height;
            let mut before = band.before(editor.text());
            while used < m.minimum && let Some(at) = before {
                let prior = Self::content(editor, at, width, w);
                used += prior.height;
                before = prior.before(editor.text()).filter(|&next| next < at);
            }
            band.height += m.bottom + (m.minimum - used).max(px(0.)) + editor.notes_height(width, w);
        }
        if band.start == 0 {
            band.height += m.intro;
            for part in &mut band.parts { part.top += m.intro; }
            for frame in &mut band.frames { frame.bounds.origin.y += m.intro; }
        }
        band
    }

    fn content(editor:&Manuscript,at:usize,width:Pixels,w:&mut Window)->Self {
        if let Some(page)=&editor.page && let Some(group)=Group::new(page,at,width)
            && let Some(band)=group.layout(page,editor,width,w) {return band;}
        if let Some(band)=Self::beside(editor,at,width,w) {return band;}
        let p=Part::new(editor,at,width,w);
        Self{start:p.start,next:p.next,top:px(0.),height:p.top+p.height,parts:vec![p],frames:vec![]}
    }
    pub fn before(&self,text:&Rope)->Option<usize> {self.parts.first()?.before(text)}
    pub fn position(&self,at:usize)->Point<Pixels> {
        self.parts.iter().find(|p|p.contains(at)).map_or_else(Point::default,|p|point(px(0.),p.top)+p.position(at))
    }
}

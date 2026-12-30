use super::*;

#[derive(Clone,Copy)]
pub(super) struct Grip {
    at:usize,
    start:Pixels,
    width:Pixels,
    limit:Pixels,
    scale: f32,
    align: f32,
}

pub(super) struct Image {
    area:Bounds<Pixels>,
    figure:Bounds<Pixels>,
    handle:Bounds<Pixels>,
}

pub(super) struct Caption {
    lines: Vec<WrappedLine>,
    pub height: Pixels,
    step: Pixels,
    placeholder: bool,
}

impl Caption {
    pub(super) fn new(obj: &paper::Object, font_size: Pixels, w: &Window) -> Option<Self> {
        obj.image.as_ref()?;
        let placeholder = obj.caption.trim().is_empty();
        let text: SharedString = if placeholder { crate::interface::tr("이미지를 설명해 보세요").to_owned().into() }
            else { obj.caption.clone().into() };
        let color = rgba(if placeholder { 0x28292366 } else { 0x282923cc });
        let run = TextRun { len: text.len(), font: w.text_style().font(), color: color.into(),
            background_color: None, underline: None, strikethrough: None };
        let size = font_size * 0.85;
        let actual = if placeholder { size * 0.85 } else { size };
        let width = (obj.width - px(14.)).max(px(1.));
        let lines = w.text_system().shape_text(text, actual, &[run], Some(width), None).unwrap_or_default().into_vec();
        let step = actual * 1.5;
        let measured = lines.iter().map(|line| line.size(step).height).sum::<Pixels>();
        // An empty trailing line takes up space even when the placeholder is showing.
        let rows = obj.caption.split('\n').count() as f32;
        let height = (measured.max(size * (1.5 * rows)).round() + px(8.)).max(px(28.));
        Some(Self { lines, height, step, placeholder })
    }

    pub(super) fn paint(&self, image: Bounds<Pixels>, editing: bool, w: &mut Window, cx: &mut App) {
        if editing && !self.placeholder { return; }
        let mut origin = point(image.left() + px(7.), image.bottom() + px(10.));
        for line in &self.lines {
            let _ = line.paint(origin, self.step, TextAlign::Center, None, w, cx);
            origin.y += line.size(self.step).height;
        }
    }
}

impl Grip {
    fn width(&self,mouse:Pixels)->Pixels {
        (self.width + mouse - self.start).clamp(px(self.scale), self.limit)
    }
    pub(super) fn release(self,mouse:Pixels,cx:&mut Context<Manuscript>) {
        if (mouse-self.start).abs()>px(1.) {
            cx.emit(Signal::Scale(self.at, f32::from(self.width(mouse)) / self.scale, f32::from(self.limit) / self.scale));
        }
        cx.notify();
    }
}

pub(super) fn locate(layout:&Layout,at:usize)->Option<Image> {
    let part=layout.parts.iter().find(|p|p.start==at)?;
    let img=part.object.as_ref()?;
    img.image.as_ref()?;
    let area=Bounds::new(point(layout.left+part.dx,part.top),size(img.width,img.height));
    let padding = part.font_size * 0.75;
    let figure = Bounds::new(area.origin - point(px(0.), padding), size(img.width, part.content_height + padding * 2.));
    let handle = Bounds::new(figure.bottom_right() - point(px(6.), padding + px(12.)), size(px(12.), px(12.)));
    Some(Image{area,figure,handle})
}

impl Manuscript {
    pub fn paper_width(&self)->f64 {
        let width = self.layout.width;
        if width<px(16.) {680.} else {f64::from((f32::from(width) * 100. / self.chapter_zoom()).round())}
    }

    pub fn caption(&self, at: usize) -> Option<(Bounds<Pixels>, Pixels)> {
        let part = self.layout.parts.iter().find(|p| p.start == at)?;
        let image = part.object.as_ref()?;
        image.image.as_ref()?;
        let origin = point(self.layout.left + part.dx, part.top + image.height + px(6.)) - self.layout.bounds.origin;
        let height = (part.content_height - image.height - px(6.)).max(px(28.));
        Some((Bounds::new(origin, size(image.width, height)), part.font_size * 0.85))
    }

    pub fn reveal_picture_edge(&mut self, cx: &mut Context<Self>) {
        let range = self.range();
        let Some(pic) = locate(&self.layout, range.start) else { return; };
        let edge = self.layout.bounds.top() + px(6.);
        if pic.figure.top() < edge && pic.figure.top() >= self.layout.bounds.top() - px(6.) {
            self.jump = Jump::Position(range.start, px(6.) + pic.area.top() - pic.figure.top());
            cx.notify();
        }
    }

    pub fn reveal_caption(&mut self, cx: &mut Context<Self>) -> bool {
        let range = self.range();
        let Some((bounds, _)) = self.caption(range.start) else { return false; };
        let height = self.layout.bounds.size.height;
        if bounds.top() < px(0.) || bounds.bottom() > height {
            let Some(part) = self.layout.parts.iter().find(|p| p.start == range.start) else { return false; };
            let midpoint = (bounds.size.height * 0.5).min(part.font_size * 0.85 * 0.75 + px(4.));
            let y = height * 0.5 - midpoint - (bounds.top() - (part.top - self.layout.bounds.top()));
            self.jump = Jump::Position(range.start, y);
            self.delta = px(0.);
            self.sync = true;
            cx.notify();
        }
        true
    }

    pub(super) fn handle_at(&self,p:Point<Pixels>)->bool {
        !self.locked && self.layout.selected_picture(&self.range()).is_some() && locate(&self.layout,self.range().start).is_some_and(|img|img.handle.contains(&p))
    }

    pub(super) fn select_picture(&mut self,p:Point<Pixels>,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.locked {return false;}
        let Some(page)=&self.page else {return false;};
        let r=self.range();
        if self.layout.selected_picture(&r).is_some() && let Some(img)=locate(&self.layout,r.start) && img.handle.contains(&p) {
            let node=&page.flow.row(r.start).node;
            let align = match node.attr("textWrap") {
                "left" => 1., "right" => 0.,
                _ => match node.attr("align") { "center" => 0.5, "right" => 1., _ => 0. },
            };
            self.drag = Some(Drag::Image(Grip {
                at: r.start, start: p.x, width: img.area.size.width, limit: self.layout.width.max(px(16.)),
                scale: self.chapter_zoom() / 100., align,
            }));
            cx.notify();
            return true;
        }
        for part in &self.layout.parts {
            if part.object.as_ref().is_none_or(|o|o.image.is_none()) {continue;}
            if self.sheet.is_some() && let Some((caption, _)) = self.caption(part.start)
                && caption.contains(&(p - self.layout.bounds.origin)) {
                let at = part.start;
                self.doc.select(at, part.end);
                self.moved(false, w, cx);
                self.jump = Jump::None;
                cx.emit(Signal::Quick(Quick::Caption(at, p)));
                return true;
            }
            let area=locate(&self.layout,part.start);
            if area.is_some_and(|img|img.area.contains(&p)) {
                let (start, end) = (part.start, part.end);
                if self.start_move(p, start, false, w, cx) { return true; }
                self.doc.select(start, end);
                self.moved(false,w,cx);
                self.jump = Jump::None;
                return true;
            }
        }
        false
    }
}

pub(super) fn paint(editor:&Manuscript,layout:&Layout,c:Colors,w:&mut Window) {
    if editor.locked || layout.selected_picture(&editor.range()).is_none() {return;}
    let Some(pic)=locate(layout,editor.range().start) else {return;};
    w.paint_quad(gpui::quad(pic.figure.dilate(px(5.)),px(0.),rgba(0),px(2.),rgb(c.accent),Default::default()));
    w.paint_quad(gpui::quad(pic.handle,px(3.),rgb(c.accent),px(2.),rgb(0xffffff),Default::default()));
    if let Some(Drag::Image(g))=editor.drag {
        let width=g.width(w.mouse_position().x);
        let old=pic.area;
        let x = old.left() + (old.size.width - width) * g.align;
        let rect=Bounds::new(point(x,old.top()),size(width,old.size.height*(width/old.size.width.max(px(1.)))));
        w.paint_quad(gpui::quad(rect,px(2.),rgba((c.accent<<8)|0x1a),px(2.),rgb(c.accent),Default::default()));
    }
}

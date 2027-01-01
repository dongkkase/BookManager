use super::*;
use leaf::curl::{Book,Leaf,Turn};

pub(super) enum Drag {
    Edge{start:f32,y:f32,left:bool,started:bool},
    Select{page:usize,anchor:usize,x:f32,y:f32},
    Pan(f32,f32),
    Tap(f32,f32,Instant),
    Illustration{page:usize,asset:usize,x:f32,y:f32},
    Enlarge(f32,f32),
    Volume(f32,f32),
    Setting(typesetting::Adjustment),
    Slider(usize, Option<f32>),
    Zoom(Option<f32>),
    SpeechRate(Option<f32>),
    SpeechStyle(voice::StyleRange, Bounds<gpui::Pixels>, i32),
    ListThumb(ScrollHandle, f32, f32),
    OptionThumb(f32, f32),
    ScrollAmount(usize),
    Thumb(f32),
}

impl Drag {
    pub(super) fn control(&self) -> bool {
        matches!(self, Self::Setting(..) | Self::Slider(..) | Self::Zoom(_) | Self::SpeechRate(_)
            | Self::SpeechStyle(..) | Self::ListThumb(..) | Self::OptionThumb(..)
            | Self::ScrollAmount(_) | Self::Volume(..))
    }
}

// A landscape page crosses the spine. Sample it once, then place the
// matching half on each leaf without mirroring right-to-left books.
fn split_spread(page: &image::RgbaImage, w: u32, h: u32, top: i64, paper: image::Rgba<u8>) -> [image::RgbaImage; 2] {
    let middle = i64::from(page.width() / 2);
    [i64::from(w) - middle, -middle].map(|x| {
        let mut leaf = image::RgbaImage::from_pixel(w, h, paper);
        image::imageops::replace(&mut leaf, page, x, top);
        leaf
    })
}

struct Sheets {
    rect:Rect,
    width:u32,
    height:u32,
    images:[Picture;4],
    margin:(u32,u32),
    last:Option<(Turn,Picture,Rect)>,
}

pub(super) struct Animation {
    sheets:Option<Sheets>,
    pub target:usize,
    selected: usize,
    pub left:bool,
    pub effect:Effect,
    pub turn:Turn,
    from:f32,
    pub(super) to:f32,
    duration:f32,
    started:Option<Instant>,
    pub(super) holding:bool,
    pub progress:f32,
    pub elapsed_fraction: f32,
}

impl Reader {
    pub(super) fn reduce(&self,cx:&App)->bool {
        let mode = if self.automated { crate::settings::Motion::preference(&self.session.motion) }
            else { *cx.global::<crate::settings::Motion>() };
        mode.reduced(cx)
    }

    fn effect(&self,cx:&App)->Effect {
        if self.reduce(cx) || self.scrolling() {return Effect::None;}
        self.prefs.page_effect(self.spread())
    }

    pub(super) fn cancel_motion(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.animation=None;
        self.drag=None;
        self.pending.clear();
        for image in self.old_frames.drain(..) {cx.drop_image(image,Some(w));}
    }

    // The original PDF flipbook receives pointer input in the entire stage,
    // including the transparent space above and below a centered canvas.
    pub(super) fn turn_area(&self, places: &[Place]) -> Rect {
        let stage = self.stage();
        if self.pdf_flipbook() {
            return self.flipbook_bounds();
        }
        let width = places.iter().map(|p|p.rect.w).fold(1.,f32::max)
            * if self.spread() {2.} else {1.};
        let r = places.first().map(|p|p.rect).unwrap_or_default();
        Rect{x:(stage.w-width)*0.5+self.pan.0, y:r.y, w:width, h:r.h.max(1.)}
    }

    pub(super) fn navigate(&mut self,delta:i32,w:&mut Window,cx:&mut Context<Self>) {
        if self.adjacent.loading || self.reflowing || self.fatal {return;}
        if delta>0 && self.animation.is_none() && self.at_end() {
            if self.has_next_file() && self.ready(self.page) && self.facing.deferred.is_none() {
                self.adjacent(1,w,cx);
            }
            return;
        }
        if self.scrolling() {self.scroll_key(delta,w,cx);return;}
        self.start_turn(delta,false,w,cx);
    }

    fn start_turn(&mut self,delta:i32,dragging:bool,w:&mut Window,cx:&mut Context<Self>) {
        if self.reflowing || self.fatal {return;}
        if let Some(turn)=&self.animation {
            // Like the archived viewer, consume repeated inputs while a
            // transition or drag owns the page. Instant moves can still
            // be waiting for their target image on the rendering worker.
            if turn.holding || turn.effect!=Effect::None {return;}
            if self.pending.back().is_some_and(|&last|last==-delta){
                self.pending.pop_back();
            } else if self.pending.len()<4 {
                self.pending.push_back(delta);
            }
            return;
        }
        let Some(target)=self.neighbor(self.page,delta) else {return;};
        // Stepping back selects the preceding page even if it is the second
        // leaf of a spread. Dragging the sheet targets the spread itself.
        let trailing = self.session.kind == "comic" || self.session.kind == "pdf" && self.prefs.mode == Flow::Auto;
        let selected = if delta < 0 && !dragging && trailing && self.spread() { self.page - 1 } else { target };
        self.stop_reading();
        let effect=self.effect(cx);
        self.frames.clear();
        self.last_turn_ms=0.;
        if effect==Effect::None && !dragging && self.ready(target) {self.jump(selected,w,cx);return;}
        let left=(delta<0)^self.prefs.rtl;
        self.selection=None;
        if matches!(self.panel,Panel::Selection(_)) {self.panel=Panel::None;}
        self.anim_start=Some(Instant::now());
        let mut turn=Turn::key(0.,left);
        if self.pdf_flipbook() {
            let sheets=self.places(self.page);
            let bounds=self.turn_area(&sheets);
            if let Some(edge)=if left {sheets.first()}else{sheets.last()} {
                turn.touch=((bounds.y+bounds.h*turn.touch-edge.rect.y)/edge.rect.h).clamp(0.,1.);
            }
        }
        self.animation=Some(Animation{sheets:None,target,selected,left,effect,turn,from:0.,to:1.,started:None,
            progress:0.,elapsed_fraction:0.,holding:false,duration:match effect {
                Effect::Page=>self.prefs.speed.clamp(180,1400) as f32,
                Effect::Fade=>curl::FADE_MS,Effect::Slide=>curl::SLIDE_MS,Effect::None=>0.,
            }});
        cx.notify();
    }

    pub(super) fn drag_turn(&mut self,start:(f32,f32),now:(f32,f32),left:bool,w:&mut Window,cx:&mut Context<Self>) {
        let places=self.places(self.page);
        let Some(active)=(if left {places.first()}else{places.last()}) else {return;};
        let rect=active.rect;
        let width=self.turn_area(&places).w;
        let progress=(((now.0-start.0)*if left {1.}else{-1.})/width).clamp(0.,1.);
        let local_y=((now.1-rect.y)/rect.h).clamp(0.,1.);
        if self.animation.is_none() {
            self.start_turn(if left^self.prefs.rtl {-1}else{1},true,w,cx);
        }
        if let Some(a)=&mut self.animation {
            a.holding=true;
            a.started=None;
            a.progress=progress;
            a.turn.touch=local_y;
            a.turn.top=start.1<rect.y+rect.h*0.5;
            a.turn.progress=progress;
            cx.notify();
        }
    }

    pub(super) fn release_turn(&mut self,cancel:bool,cx:&mut Context<Self>) {
        if let Some(a)=&mut self.animation && a.holding {
            a.from=a.progress;
            a.to=if !cancel && a.progress>=curl::COMMIT_DISTANCE {1.}else{0.};
            a.duration=(a.duration*(a.to-a.from).abs()).max(120.);
            a.holding=false;
            a.started=None;
            self.anim_start=Some(Instant::now());
            self.frames.clear();
            cx.notify();
        }
    }

    pub(super) fn curl_allowed(&self)->bool {
        self.prefs.page_effect(self.spread())==Effect::Page && !self.scrolling() && self.animation.is_none() && !self.adjacent.loading
            && !self.places(self.page).is_empty()
    }

    // Called once, inside Render. The display link supplies callbacks and wall
    // time determines progress. No frame queue can build up behind a slow page.
    pub(super) fn advance(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.animation.is_none() && let Some(delta)=self.pending.pop_front() {
            // A queued move belongs to the current file only.
            self.start_turn(delta,false,w,cx);
            if self.animation.is_none() {self.pending.clear();}
        }
        let Some(a)=&self.animation else {
            for img in self.old_frames.drain(..){cx.drop_image(img,Some(w));}
            return;
        };
        let target=a.target;
        let selected = a.selected;
        if self.session.kind == "comic" && self.places(self.page).into_iter().chain(self.places(target))
            .any(|p| self.invalid.contains(&p.key)) {
            self.jump(selected, w, cx);
            return;
        }
        if self.places(target).iter().any(|p|self.invalid.contains(&p.key)) || self.fatal {
            self.cancel_motion(w,cx);
            self.notify_message(Tone::Error, "다음 쪽을 그릴 수 없습니다.",cx);
            return;
        }
        if !self.ready(self.page) || !self.ready(target) {return;}
        let reduced=self.reduce(cx);
        let a=self.animation.as_mut().unwrap();
        if a.holding {return;}
        let now=Instant::now();
        let start=*a.started.get_or_insert(now);
        // Treat a sub-millisecond display-link rounding difference as the end
        // of the turn, avoiding one extra stationary frame on a 60 Hz display.
        let elapsed=now.duration_since(start).as_secs_f32()*1000.;
        let k=if elapsed+0.5>=a.duration || reduced {1.}else{elapsed/a.duration};
        a.elapsed_fraction = k;
        let eased=match a.effect {
            Effect::Page=>curl::ease(k),
            Effect::Fade=>curl::fade(k),
            Effect::Slide=>curl::slide(k),
            Effect::None=>1.,
        };
        a.progress=a.from+(a.to-a.from)*eased;
        a.turn.progress=a.progress;
        if self.automated && a.effect!=Effect::None && !reduced {self.frames.push(now);}
        if k<1. {
            w.request_animation_frame();
            return;
        }
        let complete=a.to==1.;
        self.last_turn_ms=self.anim_start.take().map_or(0.,|s|s.elapsed().as_secs_f32()*1000.);
        self.animation=None;
        if complete {
            self.interaction.frame = None;
            self.select_page(selected);
            self.pan=(0.,0.);
            self.scroll=0.;
            self.follow_tray();
            self.reset_position_bar(w, cx);
            self.save();
        }
        w.request_animation_frame();
    }

    // Prepare the pair of spreads once. Align unequal PDF page sizes to the
    // spine and letterbox them instead of stretching a page during the turn.
    fn sheets(&self,target:usize)->Option<Sheets> {
        use image::{Rgba,RgbaImage,imageops};
        let from=self.places(self.page);
        let next=self.places(target);
        let spread=self.spread();
        let slots=if spread {2.}else{1.};
        let all=from.iter().chain(next.iter());
        let split = |p: &Place| spread && self.full_sheet(p.index);
        let has_split = all.clone().any(split);
        let width = all.clone().map(|p| if split(p) { p.rect.w * 0.5 } else { p.rect.w }).fold(0., f32::max);
        let top=all.clone().map(|p|p.rect.y).fold(f32::INFINITY,f32::min);
        let bottom=all.map(|p|p.rect.y+p.rect.h).fold(0.,f32::max);
        let center = if self.pdf_flipbook() {
            let frame = self.flipbook_bounds();
            frame.x + frame.w * 0.5
        } else { self.stage().w * 0.5 + self.pan.0 };
        let rect=Rect{x:(center-width*slots*0.5).round(),y:top,w:width*slots,h:bottom-top};
        let factor=self.scale.min((1_450_000./(rect.w*rect.h)).sqrt());
        // Leaf::resample limits both axes of the complete image to 4096.
        let factor = if has_split { factor.min(2048. / width) } else { factor };
        let w=(width*factor).round().clamp(2.,4096.) as u32;
        let h=(rect.h*factor).round().clamp(2.,4096.) as u32;
        let margin = if self.pdf_flipbook() {
            let bounds=self.turn_area(&from);
            let mx=((bounds.w-rect.w)*0.5*factor).round().clamp(0.,w as f32*0.5) as u32;
            let my=((bounds.h-rect.h)*0.5*factor).round().clamp(0.,h as f32*0.45) as u32;
            (mx,my)
        } else {(0,0)};
        let color=self.prefs.backdrop();
        let paper = if self.prefs.immersive { Rgba([0; 4]) }
            else { Rgba([color as u8, (color >> 8) as u8, (color >> 16) as u8, 255]) };
        let mut images:Vec<Picture>=Vec::with_capacity(4);
        for pair in [from,next] {
            if let [page] = pair.as_slice() && split(page) {
                let image = self.turn_texture(*page)?;
                let source = Leaf { width: page.key.w, height: page.key.h, pixels: image.as_bytes(0)? };
                let tw = (page.rect.w * 0.5 * factor).round().clamp(1., w as f32) as u32 * 2;
                let th = (page.rect.h * factor).round().clamp(1., h as f32) as u32;
                let scaled = source.resample(tw, th)?;
                let wide = RgbaImage::from_raw(tw, th, scaled.pixels)?;
                let dy = ((page.rect.y - top) * factor).round() as i64;
                images.extend(split_spread(&wide, w, h, dy, paper)
                    .map(|half| Arc::new(RenderImage::new([image::Frame::new(half)]))));
                continue;
            }
            for side in 0..2 {
                if !spread && side==1 {
                    images.push(images.last()?.clone());
                    continue;
                }
                let place=pair.iter().find(|p|!spread || (p.rect.x+p.rect.w*0.5>center)==(side==1));
                if let Some(p)=place {
                    let img=self.turn_texture(*p)?;
                    if p.key.w==w && p.key.h==h {
                        images.push(img);
                        continue;
                    }
                    let tw=(p.rect.w*factor).round().clamp(1.,w as f32) as u32;
                    let th=(p.rect.h*factor).round().clamp(1.,h as f32) as u32;
                    let source=Leaf{width:p.key.w,height:p.key.h,pixels:img.as_bytes(0)?};
                    let page=source.resample(tw,th)?;
                    let dy=((p.rect.y-top)*factor).round() as i64;
                    if (tw,th)==(w,h) && dy==0 {
                        images.push(worker::texture(page));
                        continue;
                    }
                    let leaf=RgbaImage::from_raw(tw,th,page.pixels)?;
                    let mut out=RgbaImage::from_pixel(w,h,paper);
                    let dx=if !spread {(w-tw)/2}else if side==0 {w-tw}else{0};
                    imageops::replace(&mut out,&leaf,dx as i64,dy);
                    images.push(Arc::new(RenderImage::new([image::Frame::new(out)])));
                } else {
                    let blank=RgbaImage::from_pixel(w,h,paper);
                    images.push(Arc::new(RenderImage::new([image::Frame::new(blank)])));
                }
            }
        }
        Some(Sheets{rect,width:w,height:h,margin,images:images.try_into().ok()?,last:None})
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn turn_coverage(&self) -> Option<[bool; 4]> {
        let turn = self.animation.as_ref()?;
        let sheets = turn.sheets.as_ref()?;
        let center = (sheets.width * (sheets.height / 2) + sheets.width / 2) as usize;
        Some(sheets.images.each_ref().map(|image| {
            image.as_bytes(0).is_some_and(|data| data[center * 4 + 3] != 0)
        }))
    }

    pub(super) fn curl_picture(&mut self,w:&mut Window,cx:&mut Context<Self>)->Option<(Picture,Rect)> {
        let a=self.animation.as_ref()?;
        if a.effect!=Effect::Page || !self.ready(self.page) || !self.ready(a.target) {return None;}
        if a.sheets.is_none() {
            let sheets=self.sheets(a.target)?;
            self.animation.as_mut()?.sheets=Some(sheets);
        }
        let spread=self.spread();
        let a=self.animation.as_mut()?;
        let sheets=a.sheets.as_mut()?;
        // These sheets and bounds belong to this turn only. Reuse the
        // stationary image even as time or the finger keeps moving.
        let pose=a.turn.raster_pose(spread);
        if let Some((turn,image,rect))=&sheets.last && *turn==pose {
            return Some((image.clone(),*rect));
        }
        let (width,height)=(sheets.width,sheets.height);
        let textures=std::array::from_fn(|i|Leaf{width,height,pixels:sheets.images[i].as_bytes(0).unwrap()});
        let scene=if spread {Book::new(width,height,textures)}
            else {Book::single(width,height,textures[0],textures[2])}?;
        let mut rect=sheets.rect;
        let raster = if sheets.margin!=(0,0) && let Some(raster)=scene.render_padded(a.turn,sheets.margin) {
            let mx=rect.w*sheets.margin.0 as f32/(2.*width as f32);
            let my=rect.h*sheets.margin.1 as f32/height as f32;
            rect=Rect{x:rect.x-mx,y:rect.y-my,w:rect.w+2.*mx,h:rect.h+2.*my};
            raster
        } else {
            scene.render(a.turn)
        };
        let image=worker::texture(raster);
        sheets.last=Some((pose,image.clone(),rect));
        self.old_frames.push_back(image.clone());
        while self.old_frames.len()>2 {
            if let Some(img)=self.old_frames.pop_front() {cx.drop_image(img,Some(w));}
        }
        Some((image,rect))
    }
}

#[cfg(test)]
mod tests {
    use super::split_spread;
    use image::{Rgba, RgbaImage};

    #[test]
    fn landscape_keeps_the_two_inner_columns_in_order_and_pads_only_the_outside() {
        let source = RgbaImage::from_fn(6, 2, |x, y| Rgba([x as u8, y as u8, 77, 255]));
        let paper = Rgba([0; 4]);
        let [left, right] = split_spread(&source, 4, 4, 1, paper);
        for y in 0..4 {
            for x in 0..8 {
                let half = if x < 4 { &left } else { &right };
                let expected = if x == 0 || x == 7 || y == 0 || y == 3 { &paper }
                    else { source.get_pixel(x - 1, y - 1) };
                assert_eq!(half.get_pixel(x % 4, y), expected);
            }
        }
    }
}

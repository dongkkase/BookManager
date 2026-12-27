//! The modal owns its timer, prepared frames and textures. Rendering it
//! never opens a book, takes a database lock or decodes a thumbnail.
use super::*;
use super::rail::{Card,Mode};
use image::AnimationDecoder;

struct Animation {
    frames:Vec<(Duration,art::Picture)>,
    period:Duration,
}

impl Animation {
    fn load(reduced:bool)->Option<Self>{
        let mut frames=Vec::new();
        let mut period=Duration::ZERO;
        if reduced {
            frames.push((period, art::render_mark(300)?));
        }else{
            let bytes=include_bytes!("../../../assets/working.gif");
            let gif=image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
            for frame in gif.into_frames(){
                let f=frame.ok()?;
                period+=Duration::from(f.delay()).max(Duration::from_millis(16));
                frames.push((period,art::texture(f.into_buffer())));
            }
        }
        (!frames.is_empty()).then_some(Self{frames,period})
    }

    fn at(&self,time:Duration)->usize{
        if self.period.is_zero(){return 0;}
        let t=time.as_nanos()%self.period.as_nanos();
        self.frames.partition_point(|(end,_)|end.as_nanos()<=t)
    }
}

struct Tile{
    item:Card,
    texture:Option<art::Picture>,
    shift:Option<f32>,
}

// Continue a width transition from its displayed value when the worker
// reports another batch before the previous 150 ms transition has ended.
#[derive(Default)]
struct FooterProgress {
    from: f32,
    to: f32,
    start: Option<Instant>,
}

impl FooterProgress {
    fn update(&mut self, fraction: Option<f32>, now: Instant, reduced: bool) {
        let to = fraction.unwrap_or(0.);
        if reduced || fraction.is_none() {
            *self = Self { from: to, to, start: None };
        } else if self.to != to {
            self.from = self.at(now);
            self.to = to;
            self.start = Some(now);
        }
    }

    fn at(&self, now: Instant) -> f32 {
        let Some(start) = self.start else { return self.to; };
        let t = now.saturating_duration_since(start).as_secs_f32() / 0.15;
        self.from + (self.to - self.from) * style::ease(t)
    }
}

pub(super) struct Panel{
    title:&'static str,
    signal:Progress,
    status:Notice,
    footer: FooterProgress,
    start:Instant,
    changed:Instant,
    reduced:bool,
    mode:Mode,
    cards:Vec<Tile>,
    animation:Option<Animation>,
    index:usize,
    decoding:bool,
    closed:bool,
    pub focused:bool,
}

impl Panel{
    #[cfg(feature="visual-checks")]
    pub(super) fn report(&self)->serde_json::Value{
        let n=self.signal.snapshot();
        serde_json::json!({"mode":format!("{:?}",self.mode),"reduced":self.reduced,
            "frames":self.animation.as_ref().map_or(0,|a|a.frames.len()),"count":self.cards.len(),
            "images":self.cards.iter().filter(|tile|tile.texture.is_some()).count(),
            "focused":self.focused,"cancelled":n.stopped,"finishing":n.finishing,
            "fraction":n.fraction(),"footer":self.footer(),"uptime":self.start.elapsed().as_millis()})
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn sync_probe(&mut self,w:&mut Window,cx:&mut Context<Self>){self.synchronize(w,cx);}

    pub fn new(title:&'static str,signal:Progress,w:&mut Window,cx:&mut Context<Self>)->Self{
        let reduced=cx.global::<settings::Motion>().reduced(cx);
        let start=Instant::now();
        cx.spawn_in(w,async move|weak,cx|{
            // Very short tasks finish without allocating a set of GIF frames.
            cx.background_executor().timer(Duration::from_millis(80)).await;
            if weak.upgrade().is_none(){return;}
            let loaded=cx.background_spawn(async move{Animation::load(reduced)}).await;
            let _=weak.update(cx,|p,cx|if !p.closed{p.animation=loaded;cx.notify();});
        }).detach();
        cx.spawn_in(w,async move|weak,cx|loop{
            cx.background_executor().timer(Duration::from_millis(if reduced{90}else{32})).await;
            let active=weak.update_in(cx,|p,w,cx|{
                if p.closed{return false;}
                p.synchronize(w,cx);
                true
            }).unwrap_or(false);
            if !active{break;}
        }).detach();
        let status=signal.snapshot();
        let mut footer = FooterProgress::default();
        footer.update(status.fraction(), start, reduced);
        Self{title,signal,start,changed:start,reduced,mode:Mode::Files,status,footer,cards:vec![],
            animation:None,index:0,decoding:false,closed:false,focused:false}
    }

    pub fn close(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.closed=true;
        if let Some(feed)=&self.signal.feed{feed.lock().unwrap_or_else(|e|e.into_inner()).clear();}
        for tile in self.cards.drain(..){
            if let Some(pic)=tile.texture{cx.drop_image(pic,Some(w));}
        }
        if let Some(animation)=self.animation.take(){
            for (_,pic) in animation.frames{cx.drop_image(pic,Some(w));}
        }
    }

    pub fn cancel(&mut self,cx:&mut Context<Self>){
        self.signal.cancel();
        self.refresh_status();
        self.focused=false;
        cx.notify();
    }

    fn refresh_status(&mut self) -> bool {
        let latest = self.signal.snapshot();
        if self.status == latest { return false; }
        self.footer.update(latest.fraction(), Instant::now(), self.reduced);
        self.status = latest;
        true
    }

    fn message(&self) -> String {
        let mut text = interface::tr(self.title).to_owned();
        if !self.status.phase.is_empty() && self.status.phase != self.title {
            text.push_str(" · ");
            text.push_str(interface::tr(&self.status.phase));
        }
        text
    }

    pub(super) fn footer(&self) -> (String, f32) {
        (self.message(), self.footer.at(Instant::now()))
    }

    fn synchronize(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let elapsed=self.start.elapsed();
        if self.refresh_status() { cx.notify(); }
        if !self.status.stopped && let Some(feed)=&self.signal.feed{
            let (mode,cards)=feed.lock().unwrap_or_else(|e|e.into_inner()).visible(self.signal.elapsed());
            if self.mode!=mode || !cards.iter().map(|v|v.version).eq(self.cards.iter().map(|c|c.item.version)){
                self.mode=mode;
                self.update_cards(cards,w,cx);
                cx.notify();
            }
        }
        if !self.decoding && self.cards.iter().any(|c|c.texture.is_none() && c.item.image.is_some()){
            self.decode(w,cx);
        }
        if self.cards.is_empty() && let Some(a)=&self.animation{
            let index=a.at(elapsed);
            if self.index!=index{self.index=index;cx.notify();}
        }
    }

    fn update_cards(&mut self,cards:Vec<Card>,w:&mut Window,cx:&mut Context<Self>){
        let mut old=std::mem::take(&mut self.cards);
        let delta=(cards.len() as f32-old.len() as f32)*0.5;
        let mut repositioned=false;
        for (i,item) in cards.into_iter().enumerate(){
            let j=old.iter().position(|v|v.item.key==item.key);
            let texture=j.filter(|&n|old[n].item.version==item.version).and_then(|n|old[n].texture.take());
            let shift=j.map(|n|n as f32-i as f32+delta);
            repositioned|=shift!=Some(0.);
            self.cards.push(Tile{item,texture,shift});
        }
        for tile in old{
            if let Some(pic)=tile.texture{cx.drop_image(pic,Some(w));}
        }
        if repositioned{self.changed=Instant::now();}
    }

    fn decode(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let pending=self.cards.iter().filter(|c|c.texture.is_none()).filter_map(|tile|
            Some((tile.item.version,tile.item.image.clone()?))).collect::<Vec<_>>();
        self.decoding=true;
        let work=cx.background_spawn(async move{
            pending.into_iter().map(|(id,bytes)|{
                let picture=std::panic::catch_unwind(||art::decode_cover((*bytes).clone(),false)).ok().flatten();
                (id,picture)
            }).collect::<Vec<_>>()
        });
        cx.spawn_in(w,async move|weak,cx|{
            let decoded=work.await;
            let _=weak.update(cx,|s,cx|{
                if s.closed{return;}
                s.decoding=false;
                for (version,picture) in decoded{
                    if let Some(tile)=s.cards.iter_mut().find(|t|t.item.version==version){
                        if picture.is_none(){
                            tile.item.image=None;
                            if let Some(feed)=&s.signal.feed{
                                feed.lock().unwrap_or_else(|e|e.into_inner()).failed(version);
                            }
                        }
                        tile.texture=picture;
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn visual(&self,width:f32,height:f32,w:&mut Window)->Div{
        if self.cards.is_empty(){
            let size=150f32.min(width*0.38).min(height*0.21);
            let mut box_=center().size(px(size));
            if let Some((_,frame))=self.animation.as_ref().and_then(|a|a.frames.get(self.index)){
                box_=box_.when(self.reduced, |el| el.bg(rgb(0xfcf9f2)).rounded(px(size * 0.2)))
                    .child(img(frame.clone()).size_full().object_fit(ObjectFit::Contain));
            }else{
                box_=box_.child(icon("FolderSync",42.,0xd2ecff));
            }
            return box_;
        }
        let scan=self.mode==Mode::Metadata;
        let stage=if scan{810f32.min(width*0.9)}else{720f32.min(width-64.)};
        let h=if scan{297f32.min(height*0.42)}else{220f32.min(height*0.36)};
        let card=if scan{h*213./297.}else{h*156./220.};
        let stride=card+12.;
        let t=self.changed.elapsed().as_secs_f32();
        let ease=|duration:f32|if self.reduced{0.}else{(1.-t/duration).clamp(0.,1.).powi(3)};
        if ease(0.48)>0.{w.request_animation_frame();}
        let mut area=div().relative().overflow_hidden().w(px(stage)).h(px(h+10.)).flex_none();
        let start=(stage+12.-self.cards.len() as f32*stride)*0.5;
        for (i,tile) in self.cards.iter().enumerate(){
            let (offset,opacity)=match tile.shift{
                Some(slots) if slots.abs()<2.0=>(slots*stride*ease(0.48),1.),
                _=>(96.*ease(0.32),1.-ease(0.32)),
            };
            let x=start+i as f32*stride+offset;
            if x+card<=0. || x>=stage{continue;}
            let name=intake::filename(&tile.item.key);
            let mut frame=center().absolute().left(px(x)).top(px(4.)).w(px(card)).h(px(h))
                .opacity(opacity).overflow_hidden().rounded(px(8.)).border_1().border_color(rgba(0x7db1d257))
                .bg(rgb(0x172736)).shadow(shadow(0x00000063,8.,20.));
            if let Some(pic)=&tile.texture{
                frame=frame.child(img(pic.clone()).size_full().object_fit(ObjectFit::Cover));
            }else{
                frame=frame.child(center().size(px(55.)).rounded_full().border_1().border_color(rgba(0xffffff35))
                    .child(icon("BookOpen",25.,0xc9e1f6)));
            }
            area=area.child(frame.child(line(name,11.,560.,0xffffff).absolute().bottom_0().w_full()
                .bg(rgba(0x050c16c4)).px(px(9.)).py(px(6.)).text_center()));
        }
        area
    }

    fn meter(&self,width:f32,w:&mut Window)->Div{
        let n=&self.status;
        let mut rail=div().relative().w(px(width)).h(px(7.)).bg(rgba(0xffffff42)).rounded_full().overflow_hidden();
        let bar=div().h_full().rounded_full().bg(rgb(0x72caff));
        if let Some(fraction)=n.fraction(){
            rail=rail.child(bar.w(px(fraction*width)));
        }else{
            let span=width*0.25;
            let left=if self.reduced{(width-span)*0.5}else{
                w.request_animation_frame();
                self.start.elapsed().as_secs_f32()*270.%(width+span)-span
            };
            rail=rail.child(bar.absolute().left(px(left)).w(px(span)));
        }
        let percent=n.fraction().map(|x|format!("{:.0}%",x*100.)).unwrap_or_default();
        let side=interface::size(49.);
        center().gap(px(10.)).child(div().w(px(side))).child(rail)
            .child(label(percent,12.,650.,0xffffff).w(px(side)))
    }
}

impl Render for Panel {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement{
        let size=w.viewport_size();
        let width=f32::from(size.width);
        let height=f32::from(size.height);
        let n=&self.status;
        let message = self.message();
        let count=if n.bytes{n.current.clone()}else if n.total>0{format!("{} / {}",number(n.done.min(n.total)),number(n.total))}
            else if n.done>0{interface::format("{}개 확인",&[&number(n.done)])}else{String::new()};
        let details=center().w(px(760f32.min(width*0.8))).gap(px(8.)).min_h(px(interface::size(21.)))
            .when(!n.bytes && !n.current.is_empty(),|row|row.child(line(n.current.clone(),12.5,530.,0xd0dce9))
                .when(!count.is_empty(),|r|r.child(dot(2.,0xc7d6e6))))
            .child(label(count,12.5,620.,0xe3effb).flex_none());
        let mut body=col().items_center().gap(px(12.)).w_full()
            .child(self.visual(width,height,w))
            .child(line(message,15.,650.,0xffffff).w(px(780f32.min(width*0.86))).text_center())
            .child(details)
            .child(self.meter(320f32.min(width*0.6).max(12.),w));
        if n.stopped{
            body=body.child(label("중단을 기다리고 있습니다…",13.,620.,0xffdcbe).py(px(7.)));
        }else if !n.finishing{
            body=body.child(center().gap(px(7.)).px(px(16.)).h(px(interface::row_height(34.))).rounded(px(7.))
                .border_1().border_color(if self.focused{rgb(0x7ad4ff)}else{rgba(0xffffff54)}).bg(rgba(0x12182060))
                .child(icon("Square",13.,0xffffff)).child(label("중단",13.,640.,0xffffff))
                .id("stop-work").cursor_pointer().hover(|n|n.bg(rgba(0xffffff2a)))
                .on_click(cx.listener(|s,_,_,cx|s.cancel(cx))));
        }else{
            body=body.child(div().h(px(interface::row_height(34.))));
        }
        if !self.reduced {
            let t = self.start.elapsed().as_secs_f32() / 0.1;
            if t < 1. {
                body = body.opacity(style::bezier(t, [0., 0., 0.58, 1.]));
                w.request_animation_frame();
            }
        }
        center().absolute().top_0().left_0().size_full().occlude()
            .child(style::backdrop(rgba(0x060b10ca), 12.)).child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn footer_uses_css_easing_across_batches_and_never_queues_reduced_motion() {
        let mut meter = FooterProgress::default();
        let now = Instant::now();
        meter.update(Some(0.6), now, false);
        let next = now + Duration::from_millis(75);
        let displayed = meter.at(next);
        assert!((displayed - 0.48144).abs() < 0.001);
        meter.update(Some(1.), next, false);
        assert_eq!(meter.at(next), displayed);
        assert_eq!(meter.at(next + Duration::from_millis(150)), 1.);
        meter.update(None, next, false);
        assert_eq!(meter.at(next), 0.);
        meter.update(Some(0.75), next, true);
        assert_eq!(meter.at(next), 0.75);
        assert!(meter.start.is_none());
    }

    #[::core::prelude::v1::test]
    fn artwork_respects_the_original_loop_and_reduced_mode(){
        let animated=Animation::load(false).unwrap();
        assert!(animated.frames.len()>1);
        assert_eq!(animated.at(Duration::ZERO),0);
        assert_eq!(animated.at(animated.frames[0].0),1);
        assert_eq!(animated.at(animated.period),0);
        let still=Animation::load(true).unwrap();
        assert_eq!(still.frames.len(),1);
        assert_eq!(still.at(Duration::from_secs(60)),0);
    }
}

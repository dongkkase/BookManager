//! The modal owns its timer, prepared frames and textures. Rendering it
//! never opens a book, takes a database lock or decodes a thumbnail.
use super::*;
use super::rail::{Card,Mode};
use image::AnimationDecoder;

#[derive(Clone)]
struct WorkingFrame {
    picture: art::Picture,
    shadow: Option<art::Picture>,
}

impl WorkingFrame {
    // CSS drop-shadow follows the opaque pixels of the GIF. Build its soft
    // mask at one third of the display size, with three sigma of padding.
    const PAD: u32 = 22;
    const SIDE: u32 = 50;

    fn moving(pixels: image::RgbaImage) -> Self {
        let size = Self::SIDE + Self::PAD * 2;
        let thumb = image::imageops::thumbnail(&pixels, Self::SIDE, Self::SIDE);
        let mut mask = image::GrayImage::new(size, size);
        for (x, y, p) in thumb.enumerate_pixels() {
            mask.put_pixel(x + Self::PAD, y + Self::PAD, image::Luma([p[3]]));
        }
        let blurred = image::imageops::fast_blur(&mask, Self::PAD as f32 / 3.);
        let shade = image::RgbaImage::from_fn(size, size, |x, y| {
            let alpha = blurred.get_pixel(x, y)[0];
            image::Rgba([0, 0, 0, (f32::from(alpha) * 0.52).round() as u8])
        });
        Self { picture: art::texture(pixels), shadow: Some(art::texture(shade)) }
    }
}

struct Animation {
    frames:Vec<(Duration,WorkingFrame)>,
    period:Duration,
}

impl Animation {
    const GIF: &'static [u8] = include_bytes!("../../../assets/working.gif");

    fn initial(reduced: bool) -> Option<Self> {
        // Keep a single image ready for each mode. Short tasks never need
        // the rest of the animation, even when the first frame is visible.
        use std::sync::LazyLock;
        static LOGO: LazyLock<Option<WorkingFrame>> = LazyLock::new(|| {
            Some(WorkingFrame { picture: art::render_mark(300)?, shadow: None })
        });
        static FIRST: LazyLock<Option<WorkingFrame>> = LazyLock::new(|| {
            let gif = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(Animation::GIF)).ok()?;
            Some(WorkingFrame::moving(gif.into_frames().next()?.ok()?.into_buffer()))
        });
        let picture = if reduced { &LOGO } else { &FIRST };
        Some(Self { frames: vec![(Duration::ZERO, picture.as_ref()?.clone())], period: Duration::ZERO })
    }

    fn animated(first: WorkingFrame) -> Option<Self> {
        let gif = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(Self::GIF)).ok()?;
        let mut period = Duration::ZERO;
        let mut frames = Vec::new();
        for frame in gif.into_frames() {
            let frame = frame.ok()?;
            period += Duration::from(frame.delay()).max(Duration::from_millis(16));
            let picture = if frames.is_empty() { first.clone() } else { WorkingFrame::moving(frame.into_buffer()) };
            frames.push((period, picture));
        }
        (!frames.is_empty()).then_some(Self { frames, period })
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

// GPUI clips rectangular layers. Subdivide only the short fading ends of
// the rail, leaving each interior cover and its caption in one layer.
fn rail_mask(stage: f32, fade: f32, x: f32, width: f32) -> impl Iterator<Item = (f32, f32, f32)> {
    const STEPS: usize = 28;
    let start = if x >= fade { STEPS } else { 0 };
    let end = if x + width <= stage - fade { STEPS } else { 2 * STEPS };
    (start..=end).filter_map(move |i| {
        let (left, right, alpha) = if i == STEPS {
            (fade, stage - fade, 1.)
        } else {
            let step = i.min(2 * STEPS - i);
            let a = (fade * step as f32 / STEPS as f32).round();
            let b = (fade * (step + 1) as f32 / STEPS as f32).round();
            let opacity = (a + b) * 0.5 / fade;
            if i < STEPS { (a, b, opacity) } else { (stage - b, stage - a, opacity) }
        };
        (right > x && left < x + width && right > left).then_some((left, right, alpha))
    })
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

pub(super) enum Kind {
    Files(&'static str),
    Tags(TagJob),
    Writer(WriterTask, f32),
    Update(releases::UpdateDialog),
}

impl Kind {
    fn has_stop_button(&self) -> bool {
        match self {
            Self::Update(_) => false,
            Self::Tags(task) => task.cancellable(),
            _ => true,
        }
    }
}

pub(super) struct Panel{
    kind: Kind,
    signal:Progress,
    status:Notice,
    footer: FooterProgress,
    start:Instant,
    changed:Instant,
    reduced:bool,
    theme: Colors,
    #[cfg(feature = "visual-checks")]
    pub(super) stop_center: std::rc::Rc<std::cell::Cell<Option<Point<Pixels>>>>,
    stop_hovered: bool,
    stop_effect: style::Visibility,
    mode:Mode,
    cards:Vec<Tile>,
    placeholder: Option<art::Picture>,
    animation:Option<Animation>,
    index:usize,
    decoding:bool,
    closed:bool,
    pub focused:bool,
    focus_visible: bool,
}

impl Panel{
    #[cfg(feature="visual-checks")]
    pub(super) fn report(&self)->serde_json::Value{
        let n=self.signal.snapshot();
        serde_json::json!({"mode":format!("{:?}",self.mode),"update":matches!(self.kind,Kind::Update(_)),"reduced":self.reduced,
            "frames":self.animation.as_ref().map_or(0,|a|a.frames.len()),"count":self.cards.len(),
            "images":self.cards.iter().filter(|tile|tile.texture.is_some()).count(),
            "focused":self.focused, "visibleFocus":self.focus_visible, "over":self.stop_hovered, "current":self.current_name(),"cancelled":n.stopped,"finishing":n.finishing,
            "fraction":n.fraction(),"footer":self.footer(),"uptime":self.start.elapsed().as_millis()})
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn sync_probe(&mut self,w:&mut Window,cx:&mut Context<Self>){self.synchronize(w,cx);}

    pub(super) fn tag_progress(&self) -> Option<TagProgress> {
        if let Kind::Tags(task) = self.kind { Some(task.progress(&self.status)) } else { None }
    }

    pub(super) fn preparing_install(&self) -> bool { matches!(self.kind, Kind::Update(_)) }

    pub fn new(kind:Kind,signal:Progress,theme:Colors,placeholder:Option<art::Picture>,w:&mut Window,cx:&mut Context<Self>)->Self{
        let reduced=cx.global::<settings::Motion>().reduced(cx);
        let start=Instant::now();
        let files = matches!(kind, Kind::Files(_) | Kind::Tags(_));
        let animation = if files { Animation::initial(reduced) } else { None };
        if !reduced && let Some(still) = &animation {
            let first = still.frames[0].1.clone();
            cx.spawn_in(w, async move |weak, cx| {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                if weak.upgrade().is_none() { return; }
                let Some(loaded) = cx.background_spawn(async move { Animation::animated(first) }).await else { return; };
                let _ = weak.update(cx, |p, cx| {
                    if !p.closed {
                        p.animation = Some(loaded);
                        cx.notify();
                    }
                });
            }).detach();
        }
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
        let focused = files && kind.has_stop_button() && !status.finishing && !status.stopped;
        let focus_visible = (focused || matches!(kind, Kind::Update(_))) && w.last_input_was_keyboard();
        Self{kind,signal,start,changed:start,reduced,mode:Mode::Files,status,footer,cards:vec![],
            #[cfg(feature = "visual-checks")]
            stop_center: Default::default(),
            theme, placeholder, stop_hovered: false, stop_effect: style::Visibility::new(focus_visible),
            animation,index:0,decoding:false,closed:false,focused,focus_visible}
    }

    pub fn close(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.closed=true;
        if let Some(feed)=&self.signal.feed{feed.lock().unwrap_or_else(|e|e.into_inner()).clear();}
        for tile in self.cards.drain(..){
            if let Some(pic)=tile.texture{cx.drop_image(pic,Some(w));}
        }
        if let Some(animation)=self.animation.take(){
            for (_, frame) in animation.frames {
                cx.drop_image(frame.picture, Some(w));
                if let Some(shade) = frame.shadow { cx.drop_image(shade, Some(w)); }
            }
        }
    }

    pub(super) fn show_dialog_focus(&mut self, cx: &mut Context<Self>) {
        if !self.focus_visible {
            self.focus_visible = true;
            cx.notify();
        }
    }

    pub(super) fn tab(&mut self, cx: &mut Context<Self>) {
        if !self.kind.has_stop_button() || matches!(self.kind, Kind::Writer(WriterTask::Check, _)) { return; }
        // A file lock cycles between the dialog and its single button.
        self.focused = !self.focused;
        self.focus_visible = self.focused;
        cx.notify();
    }

    pub fn cancel(&mut self,cx:&mut Context<Self>){
        self.signal.cancel();
        self.refresh_status();
        self.focused=false;
        self.focus_visible=false;
        self.stop_hovered=false;
        cx.notify();
    }

    fn refresh_status(&mut self) -> bool {
        let latest = self.signal.snapshot();
        if self.status == latest { return false; }
        self.footer.update(latest.fraction(), Instant::now(), self.reduced);
        if self.signal.feed.is_none() { self.mode = latest.mode; }
        if (latest.finishing || latest.stopped) && !self.preparing_install() {
            self.focused = false;
            self.focus_visible = false;
        }
        self.status = latest;
        true
    }

    fn current_name(&self) -> &str {
        let n = &self.status;
        if n.scan.is_some() {
            Path::new(&n.current).file_name().and_then(|s| s.to_str()).unwrap_or(&n.current)
        } else {
            &n.current
        }
    }

    fn message(&self) -> String {
        let n = &self.status;
        if let Some(target) = &n.movement {
            if n.stopped { return interface::tr("중단 처리 중...").to_owned(); }
            return match n.phase.as_str() {
                "" => interface::tr("라이브러리 이동 준비 중...").to_owned(),
                "변경 전 확인" => interface::translated!("이동 경로 확인 중... ({}개)", target.count),
                "새 경로 적용" => {
                    let done = n.done.min(target.count);
                    let percent = (done as f64 * 100. / target.count.max(1) as f64).round() as usize;
                    interface::translated!("{} 라이브러리로 이동 중... ({}/{}개, {}%)", &target.name, done, target.count, percent)
                }
                "이력 및 서재 저장" => interface::tr("라이브러리 인덱싱 중...").to_owned(),
                "목록 갱신 중..." => interface::tr("목록 갱신 중...").to_owned(),
                _ => interface::translated!("{} 라이브러리로 이동 중... ({}개)", &target.name, target.count),
            };
        }
        match n.scan {
            Some(Scan::Searching { searched, seconds }) => return interface::translated!(
                "라이브러리 인덱싱 중... (검색: {} / 대상 발견: {}개 / 경과: {}초)", searched, n.done, seconds),
            Some(Scan::Indexing) => return interface::translated!(
                "라이브러리 인덱싱 중... (처리: {} / 대상: {}개)", n.done.min(n.total), n.total),
            Some(Scan::Metadata) => return interface::translated!(
                "메타데이터 최적화 중... ({}/{})", n.done.min(n.total), n.total),
            None => {}
        }
        let title = match self.kind {
            Kind::Files(title) => title,
            Kind::Tags(task) => return task.message(n),
            Kind::Update(_) => "업데이트 준비",
            Kind::Writer(task, _) => task.caption(),
        };
        if matches!(title, "압축 평탄화" | "내부 파일명 변경") {
            if n.stopped {
                return interface::tr("중단 처리 중...").to_owned();
            }
            if let Some(index) = n.archive_index {
                if !n.phase.is_empty() { return interface::tr(&n.phase).to_owned(); }
                return if title == "압축 평탄화" {
                    interface::translated!("[{}/{}] 처리 중: {}", index, n.total, &n.current)
                } else {
                    interface::translated!("[{}/{}] 이름 변경 중: {}", index, n.total, &n.current)
                };
            }
            if n.phase.is_empty() {
                return interface::tr("작업을 진행 중입니다...").to_owned();
            }
        }
        let mut text = interface::tr(title).to_owned();
        if !self.status.phase.is_empty() && self.status.phase != title {
            text.push_str(" · ");
            text.push_str(interface::tr(&self.status.phase));
        }
        if !n.bytes && !n.current.is_empty() {
            if n.total > 0 {
                text.push_str(&format!(" ({}/{})", number(n.done.min(n.total)), number(n.total)));
            } else if n.done > 0 {
                text.push_str(" · ");
                text.push_str(&interface::translated!("{}개 확인", number(n.done)));
            }
        }
        text
    }

    pub(super) fn footer(&self) -> Option<(String, f32)> {
        if matches!(self.kind, Kind::Writer(..) | Kind::Update(_)) { return None; }
        Some((self.message(), self.footer.at(Instant::now())))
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
                let scan = self.mode != Mode::Files;
                box_ = box_.relative().when(self.reduced, |el| el.bg(rgb(0xfcf9f2)).rounded(px(size * 0.2))
                    .when(scan, |el| el.shadow(shadow(0x00000085, 12., 22.))));
                if scan && let Some(mask) = &frame.shadow {
                    let pad = size * WorkingFrame::PAD as f32 / WorkingFrame::SIDE as f32;
                    box_ = box_.child(img(mask.clone()).absolute().size(px(size + 2. * pad))
                        .left(px(-pad)).top(px(12. - pad)));
                }
                box_ = box_.child(img(frame.picture.clone()).size_full().object_fit(ObjectFit::Contain));
            }else{
                box_=box_.child(icon("FolderSync",42.,0xd2ecff));
            }
            if self.mode == Mode::Files {
                return box_.flex_none().when(!self.reduced, |n| n.mb(px((-height * 0.04).max(-28.))));
            }
            return col().items_center().justify_end().flex_none().h(px(306f32.min(height * 0.43))).child(box_);
        }
        let scan=self.mode==Mode::Metadata;
        let stage=if scan{810f32.min(width*0.9)}else{720f32.min(width-64.)};
        let h = if scan { 297f32.min(height * 0.42) } else { 220. };
        let stage_height = if scan { 306f32.min(height * 0.43) } else { 236. };
        let card = if scan { 213f32.min(height * 0.3) } else { 156. };
        let gap = 12.;
        let stride = card + gap;
        let t = self.changed.elapsed().as_secs_f32();
        let ease = |duration: f32| if self.reduced { 0. }
            else { 1. - style::bezier(t / duration, [0., 0., 0.58, 1.]) };
        if !self.reduced && (!scan || t < 0.48) { w.request_animation_frame(); }
        let mut area = div().relative().overflow_hidden().w(px(stage)).h(px(stage_height)).flex_none();
        let start = if scan { (stage + gap - self.cards.len() as f32 * stride) * 0.5 }
            else if self.reduced { 0. } else { 42. - 210. * (self.start.elapsed().as_secs_f32() / 5.5).fract() };
        for (i,tile) in self.cards.iter().enumerate(){
            let (offset,opacity)=match tile.shift{
                _ if !scan => (0., 1.),
                Some(slots) if slots.abs()<2.0=>(slots*stride*ease(0.48),1.),
                _=>(96.*ease(0.32),1.-ease(0.32)),
            };
            let x=start+i as f32*stride+offset;
            if x+card<=0. || x>=stage{continue;}
            let name: SharedString = intake::filename(&tile.item.key).into();
            let weight = if scan && cfg!(target_os = "macos") && interface::uses_bundled_face() { 600. } else { 800. };
            let face = Lettering::workspace(11., weight, 0xffffff);
            let label = face.truncate(&name, px(card - 20.), w);
            let top = (stage_height - h) * 0.5;
            let fade = (stage * if scan { 0.07 } else { 0.12 }).round();
            let line_height = leading(face.size, 1.25);
            let caption_height = line_height + if scan { 48. } else { 16. };
            let shade = (caption_height * if scan { 0.7 } else { 0.35 }).round();
            for (left, right, alpha) in rail_mask(stage, fade, x, card) {
                let mut frame = center().absolute().left(px(x - left)).top(px(top)).w(px(card)).h(px(h))
                    .overflow_hidden().rounded(px(8.)).border_1()
                    .border_color(rgba(if scan { 0x7db1d257 } else { 0xffffff38 }))
                    .shadow(shadow(if scan { 0x0000006b } else { 0x0000005c }, 18., if scan { 20. } else { 24. }));
                if let Some(pic) = &tile.texture {
                    frame = frame.child(img(pic.clone()).size_full().rounded(px(7.)).object_fit(ObjectFit::Cover));
                } else if let Some(pic) = &self.placeholder {
                    let c = self.theme;
                    frame = frame.child(center().size_full().rounded(px(7.)).bg(linear_gradient(145.,
                        linear_color_stop(rgb(style::mix(c.card, c.accent, 0.04)), 0.),
                        linear_color_stop(rgb(style::mix(c.card, c.accent, 0.14)), 1.)))
                        .child(img(pic.clone()).size(px(card - 2.)).flex_none()));
                } else {
                    frame = frame.bg(rgba(0x0c1012e0)).child(icon("BookOpen", 25., 0xc9e1f6));
                }
                let caption = div().absolute().bottom_0().left_0().w_full().h(px(caption_height))
                    .child(div().w_full().h(px(shade)).bg(linear_gradient(180.,
                        linear_color_stop(rgba(0), 0.), linear_color_stop(rgba(0x000000d1), 1.))))
                    .child(div().w_full().h(px(caption_height - shade)).rounded_b(px(7.)).bg(linear_gradient(180.,
                        linear_color_stop(rgba(0x000000d1), 0.),
                        linear_color_stop(rgba(if scan { 0x000000f0 } else { 0x000000eb }), 1.))))
                    .child(shaped_caption(label.clone(), line_height).absolute().left(px(9.)).bottom(px(8.)));
                area = area.child(div().absolute().left(px(left)).top_0().w(px(right - left)).h_full()
                    .overflow_hidden().opacity(opacity * alpha).child(frame.child(caption)));
            }
            let hint = div().absolute().left(px(x)).top(px(top + h - caption_height))
                .w(px(card)).h(px(caption_height)).id(("lock-caption", i));
            area = area.child(style::title_hint(hint, tile.item.key.to_string_lossy().into_owned(), self.theme));
        }
        area
    }

    fn preparing_update(&self, dialog: &releases::UpdateDialog, w: &mut Window) -> Div {
        let c = dialog.c;
        let mut body = dialog.body(releases::UpdatePhase::Preparing, None, w);
        if !self.reduced {
            // The dialog shows an indeterminate progress element even when the file size is known.
            let t = self.start.elapsed().as_secs_f32() / 1.25 % 2.;
            let left = (1. - (t - 1.).abs()) * 0.8;
            let em = interface::size(13.);
            let rail = div().relative().w_full().h(px((em * 0.5).round())).rounded_full().overflow_hidden()
                .bg(rgb(if c.dark { 0x3b3b3b } else { 0xefefef }))
                .child(div().absolute().inset_0().rounded_full().border_1()
                    .border_color(rgb(if c.dark { 0x858585 } else { 0xd0d0d0 })))
                .child(div().absolute().left(relative(left)).w(relative(0.2)).h_full().rounded_full().bg(rgb(c.accent)));
            body = body.child(col().mt(px(14.)).h(px(em)).mb(px(em * 0.1)).justify_center().child(rail));
            w.request_animation_frame();
        }
        dialog.render(dialog.backdrop(), dialog.header(w), body, None, self.focus_visible)
    }

    fn meter(&self, width: f32, w: &mut Window) -> Div {
        let mut rail = div().relative().w(px(width)).h(px(5.)).bg(rgba(0xffffff33)).rounded_full().overflow_hidden();
        let bar = div().h_full().rounded_full().bg(rgb(style::mix(0xffffff, self.theme.accent, 0.55)));
        let fraction = self.status.fraction().map(|f| (f * 100.).round() / 100.);
        if let Some(fraction) = fraction {
            rail = rail.child(bar.w(px(fraction * width)));
        } else if self.reduced {
            rail = rail.child(canvas(|_, _, _| (), |r, _, w, _| {
                let mut stripes = PathBuilder::fill();
                let mut x = r.left();
                while x < r.right() + px(2.) {
                    stripes.move_to(point(x, r.top()));
                    stripes.line_to(point(x + px(8.5), r.top()));
                    stripes.line_to(point(x + px(6.7), r.bottom()));
                    stripes.line_to(point(x - px(1.8), r.bottom()));
                    stripes.close();
                    x += px(13.8);
                }
                if let Ok(path) = stripes.build() { w.paint_path(path, rgba(0xffffffaf)); }
            }).size_full().bg(rgba(0xffffff26)));
        } else {
            let t = (self.start.elapsed().as_secs_f32() / 1.8).fract();
            let left = width * (1.4 * t - 0.4);
            rail = rail.child(bar.absolute().left(px(left)).w(px(width * 0.4)));
            w.request_animation_frame();
        }
        let percent = fraction.map(|x| format!("{}%", (x * 100.).round() as u32)).unwrap_or_default();
        let face = Lettering::listing(12., 600., 0xffffff);
        let side = px(face.size * 2.5);
        let height = leading(face.size, 1.5);
        center().gap(px(10.)).h(px(height)).flex_none()
            .child(div().w(side)).child(rail)
            .child(div().w(side).child(shaped_caption(face.shape(&percent, w), height)))
    }

    fn writer_progress(&mut self, task: WriterTask, footer: f32, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.theme;
        let spinner = icon("ToolSpinner", interface::size(16.), c.ink);
        let row = row().gap(px(12.)).flex_none();
        let mut row = if self.reduced { row.child(spinner) } else {
            row.child(spinner.with_animation("writer-progress",
                gpui::Animation::new(Duration::from_secs(1)).repeat().with_max_fps(30.),
                |icon, t| icon.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))))
        }.child(label(task.caption(), 13., 400., c.ink));
        if task != WriterTask::Check {
            let progress = self.status.fraction().unwrap_or_default();
            let meter = div().w(px(150.)).h(px(8.)).rounded_full().overflow_hidden()
                .bg(rgb(style::mix(c.card, c.ink, 0.09))).border_1().border_color(rgb(style::mix(c.card, c.ink, 0.22)))
                .child(div().h_full().w(relative(progress)).bg(rgb(c.accent)));
            let pending = self.status.finishing || self.status.stopped;
            let over = self.stop_effect.ease_out(!pending && self.stop_hovered, 300., self.reduced, w);
            let cancel = center().min_h(px(32.)).py(px(6.)).px(px(11.)).rounded(px(7.)).border_1()
                .border_color(rgb(c.line)).bg(rgba((c.tint << 8) | (over * 255.).round() as u32))
                .when(self.focus_visible && !pending, |n| n.shadow(style::choice_ring(c, false, true)))
                .child(label("취소", 12., 400., c.ink));
            row = row.child(meter).child(self.cancel_action(cancel, pending, cx));
        }
        div().absolute().inset_0().occlude()
            .child(center().absolute().left_0().right_0().top(px(style::workspace_header_height())).bottom(px(footer))
                .child(style::backdrop(rgba((c.bg << 8) | 199), 2.)).child(row))
    }

    fn stop_button(&mut self, w: &mut Window, cx: &Context<Self>) -> Div {
        let pending = self.status.stopped;
        let focus = !pending && self.focus_visible;
        let over = !pending && (self.stop_hovered || focus);
        let t = self.stop_effect.frame(over, 130., self.reduced, w);
        let fill = rgba((style::mix(0x121820, 0xa32235, t) << 8) | (92. + 163. * t) as u32);
        let border = rgba((style::mix(0xffffff, 0xffb6bf, t) << 8) | (84. + 171. * t) as u32);
        let text = if pending { "중단 처리 중..." } else { "작업 중단" };
        let button = center().relative().gap(px(7.)).px(px(15.)).py(px(6.)).min_h(px(34.))
            .rounded(self.theme.round(8.)).border_1().border_color(border).bg(fill)
            .child(center().size(px(12.)).child(div().size(px(10.)).rounded(px(1.5)).bg(rgb(0xffffff))))
            .child(shaped_caption(Lettering::workspace(12., 580., 0xffffff).shape(interface::tr(text), w),
                leading(interface::size(12.), 1.25)))
            .when(focus, |n| n.child(div().absolute().inset(px(-5.)).border_2()
                .rounded(self.theme.round(8.) + px(4.)).border_color(rgb(self.theme.accent))));
        self.cancel_action(button, pending, cx)
    }

    fn cancel_action(&self, button: Div, pending: bool, cx: &Context<Self>) -> Div {
        if pending { return button.opacity(0.5); }
        let wrapper = div();
        #[cfg(feature = "visual-checks")]
        let wrapper = {
            let center = self.stop_center.clone();
            wrapper.on_children_prepainted(move |items, _, _| center.set(items.first().map(|b| b.center())))
        };
        wrapper.child(button.id("stop-work").cursor_pointer()
            .on_hover(cx.listener(|s, &over, _, cx| { s.stop_hovered = over; cx.notify(); }))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                s.focused = true;
                cx.stop_propagation();
            }))
            .on_click(cx.listener(|s, _, _, cx| s.cancel(cx))))
    }

    fn file_details(&self, width: f32, w: &Window) -> Option<Div> {
        let n = &self.status;
        if n.archive_index.is_some() {
            return None;
        }
        let scanning = self.mode != Mode::Files;
        let available = (width * 0.8).min(760.);
        let line_height = leading(interface::size(12.), if scanning { 1.35 } else { 1.4 });
        let mut details = center().flex_none().max_w(px(available));
        if scanning {
            details = details.h(px((line_height + 14.).max(31.)));
        }
        if n.current.is_empty() {
            return scanning.then_some(details);
        }
        let name = self.current_name();
        let caption = if scanning {
            let face = Lettering::listing(12., 700., 0xe8e9eb);
            shaped_caption(face.truncate(name, px(available - 26.), w), line_height)
        } else {
            let lines = Lettering::workspace(12., 500., 0xdedfe1).break_all(name, px(available - 22.), w);
            col().items_center().children(lines.into_iter().map(|s| shaped_caption(s, line_height)))
        };
        let badge = center().max_w(px(available)).px(px(if scanning { 12. } else { 10. }))
            .py(px(if scanning { 6. } else { 4. })).rounded(px(6.))
            .border_1().border_color(rgba(0xffffff2e)).bg(rgba(if scanning { 0x0000005c } else { 0x00000047 }))
            .when(scanning, |d| d.min_h(px(31.)).shadow(shadow(0x0000003d, 8., 9.)))
            .child(caption);
        details = details.child(style::title_hint(badge.id("lock-current"), n.current.clone(), self.theme));
        Some(details)
    }
}

impl Render for Panel {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement{
        if let Kind::Writer(task, footer) = self.kind {
            return self.writer_progress(task, footer, w, cx);
        }
        if let Kind::Update(dialog) = &self.kind {
            return self.preparing_update(dialog, w);
        }
        let size=crate::titlebar::viewport(w);
        let width=f32::from(size.width);
        let height=f32::from(size.height);
        let scan = self.mode != Mode::Files;
        let face = Lettering::listing(14., 650., 0xffffff);
        let line_height = if scan { leading(face.size, 1.35) } else { (face.size * 1.44).round() };
        let lines = face.normal_lines(&self.message(), px(780f32.min(width * 0.86)), None, w);
        let mut main = col().items_center().flex_none()
            .child(self.visual(width, height, w))
            .child(col().items_center().mt(px(12.)).children(lines.into_iter().map(|line| shaped_caption(line, line_height))));
        if let Some(details) = self.file_details(width, w) {
            main = main.child(details.mt(px(if scan { 8. } else { 12. })));
        }
        if !self.reduced {
            let t = self.start.elapsed().as_secs_f32() / 0.1;
            if t < 1. {
                main = main.opacity(style::bezier(t, [0., 0., 0.58, 1.]));
                w.request_animation_frame();
            }
        }
        let mut body = col().items_center().w_full().child(main)
            .child(self.meter(320f32.min(width * 0.6).max(12.), w).mt(px(12.)));
        if self.kind.has_stop_button() && (!self.status.finishing || self.status.stopped) {
            body = body.child(self.stop_button(w, cx).mt(px(14.)));
        }
        center().absolute().top_0().left_0().size_full().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                // Clicking the dialog surface moves focus off the stop button.
                if s.focused {
                    s.focused = false;
                    s.focus_visible = false;
                    cx.notify();
                }
            }))
            .child(style::backdrop(rgba(0x060b10ca), 12.)).child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn both_rails_fade_at_the_edges_without_splitting_interior_cards() {
        for (stage, fade, width) in [(810., 57., 213.), (720., 86., 156.)] {
            let center = rail_mask(stage, fade, 210., width).collect::<Vec<_>>();
            assert_eq!(center, [(fade, stage - fade, 1.)]);
            let spans = rail_mask(stage, fade, -20., stage + 40.).collect::<Vec<_>>();
            assert_eq!(spans.first().unwrap().0, 0.);
            assert_eq!(spans.last().unwrap().1, stage);
            for pair in spans.windows(2) {
                assert_eq!(pair[0].1, pair[1].0);
                assert_eq!(pair[0].2 < pair[1].2, pair[0].0 < fade);
            }
            for (a, b) in spans.iter().zip(spans.iter().rev()) {
                assert_eq!(a.2, b.2);
                assert!(a.2 > 0. && a.2 <= 1.);
            }
        }
    }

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
        let initial = Animation::initial(false).unwrap();
        assert_eq!(initial.frames.len(), 1);
        let first = &initial.frames[0].1;
        let animated = Animation::animated(first.clone()).unwrap();
        assert!(std::sync::Arc::ptr_eq(&animated.frames[0].1.picture, &first.picture));
        assert!(animated.frames.iter().all(|(_, frame)| frame.shadow.is_some()));
        assert!(animated.frames.len()>1);
        assert_eq!(animated.at(Duration::ZERO),0);
        assert_eq!(animated.at(animated.frames[0].0),1);
        assert_eq!(animated.at(animated.period),0);
        let still=Animation::initial(true).unwrap();
        assert_eq!(still.frames.len(),1);
        assert!(still.frames[0].1.shadow.is_none());
        assert_eq!(still.at(Duration::from_secs(60)),0);
    }
}

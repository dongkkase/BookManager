//! Draw the sampled book wall and the landing cover on GPUI frames.
use super::*;
const SEARCH:f32=2.2;
const LIFT:f32=1.05;
const HOLD:f32=0.7;
const LAND:f32=1.;
const EXIT:f32=0.16;
const COLUMNS:usize=9;
const ROWS:usize=6;

pub(super) struct Motion {
    start:Instant,
    lift:f32,
    samples:Vec<usize>,
    result:Option<(Saved,picker::Selection)>,
}

fn step(t:f32)->f32 {
    let t=t.clamp(0.,1.);
    t*t*(3.-2.*t)
}

fn range(a:f32,b:f32,t:f32)->f32 { a+(b-a)*t }

impl Motion {
    pub(super) fn new(s:&Desk)->Self {
        let n=s.lib.registered().len();
        let mut samples=Vec::with_capacity(COLUMNS*ROWS);
        if n>0 {
            let offset=seed() as usize%n;
            let mut seen=HashSet::new();
            let candidates=s.lib.suggestions.iter().copied().chain((0..n.min(1024)).map(|i|(offset+i*37)%n));
            for id in candidates {
                if !seen.insert(id) {continue;}
                if s.lib.snapshot.as_ref().is_some_and(|snapshot|snapshot.cover(id).is_none())
                    && !s.pictures.get(&id).is_some_and(Option::is_some) {continue;}
                samples.push(id);
                if samples.len()==COLUMNS*ROWS { break; }
            }
            if samples.is_empty() { samples.extend(0..n.min(COLUMNS*ROWS)); }
        }
        Self {start:Instant::now(),lift:SEARCH,samples,result:None}
    }

    pub(super) fn reveal(&mut self,saved:Saved,result:picker::Selection) {
        self.lift=self.start.elapsed().as_secs_f32().max(SEARCH);
        self.result=Some((saved,result));
    }
}

impl Desk {
    pub fn shuffle_view(&mut self,w:&mut Window,cx:&mut Context<Self>)->Div {
        let reduced=cx.global::<settings::Motion>().reduced(cx);
        let close=click(center().absolute().top(px(23.)).right(px(25.)).rounded_full()
            .size(px(37.)).bg(rgba(0x132134d9)).child(icon("X",17.,0xffffff)),
            "shuffle-close",cx,Self::close_daily).hover(|s|s.bg(rgba(0x526077dc)));
        let root=center().absolute().size_full().occlude().overflow_hidden();
        let message=col().items_center().gap(px(11.)).child(row().gap(px(8.)).child(icon("Shuffle",16.,0xc1dafa))
            .child(label("오늘의 추천",14.,630.,0xc1dafa))).child(label("새로운 추천을 찾고 있어요",25.,720.,0xffffff));
        let Some(motion)=self.daily.motion.as_mut() else {
            return root.bg(rgba(0x0c1627cc)).child(message).child(close);
        };
        let time=motion.start.elapsed().as_secs_f32();
        let t=if motion.result.is_some() {time-motion.lift} else {-1.};
        if (reduced || t>=LIFT+HOLD+LAND+EXIT) && let Some((saved,result))=motion.result.take() {
            let generation=self.generation;
            let ticket=self.daily.ticket;
            cx.on_next_frame(w,move|s,w,cx|{
                if s.accepts_daily(generation,ticket,Request::Shuffle) {s.apply_daily(Request::Shuffle,saved,result,w,cx);}
            });
            return root;
        }
        let ids=motion.samples.clone();
        let selected=motion.result.as_ref().and_then(|(_,r)|r.ids.get(r.at).copied());
        if let Some(id)=selected {self.request_cover(id,w,cx);}
        if reduced {return root.bg(rgba(0x0c1627cc)).child(message).child(close);}
        for &id in &ids {
            self.request_cover(id,w,cx);
            if self.loads.len()>=10 {break;}
        }
        w.request_animation_frame();
        let (width,height)=(self.width,self.height);
        let space=(width/COLUMNS as f32).max(height/7.);
        let tile=space*0.90;
        let pitch=(space*1.46).max(height/5.);
        let left=(width-space*COLUMNS as f32)/2.+(space-tile)/2.;
        let x=|i:usize|left+i as f32*space;
        let y=|i:usize,j:usize| {
            let speed=pitch*6./(50.+(i%3) as f32*6.);
            let move_by=if i.is_multiple_of(2) {-speed*time} else {speed*time};
            ((j as f32+(i%3) as f32*0.29)*pitch+move_by).rem_euclid(pitch*ROWS as f32)-pitch
        };
        let landing=t-LIFT-HOLD;
        let shade=1.-step(landing/0.65);
        let fade=1.-step((landing-LAND)/EXIT);
        let mut scene=div().absolute().size_full().bg(rgb(0x0a1220)).opacity(shade);
        let mut wall=div().absolute().size_full().opacity(step(time/0.45)*(1.-0.78*step(t/0.8)));
        if !ids.is_empty() && shade>0. {
            for i in 0..COLUMNS {
                for j in 0..ROWS {
                    let top=y(i,j);
                    if top+tile*1.5<=0. || top>height {continue;}
                    let id=ids[(i*ROWS+j)%ids.len()];
                    wall=wall.child(self.book_cover(id,tile,tile*1.5,8.).absolute().left(px(x(i))).top(px(top)));
                }
            }
        }
        scene=scene.child(wall).child(div().absolute().size_full().bg(linear_gradient(180.,
            linear_color_stop(rgba(0x0913249a),0.),linear_color_stop(rgba(0x081225ce),1.))));
        let mut overlay=root.child(scene);
        if let Some(id)=selected && t>=0. {
            let mid_w=(width*0.34).min(height*0.405).min(388.);
            let mid_x=(width-mid_w)/2.;
            let mid_y=(height-mid_w*1.5)/2.-32.;
            let lift=1.-(1.-(t/LIFT).clamp(0.,1.)).powi(3);
            let land=step(landing/LAND);
            let target=self.daily.anchor.get().map(|r|(f32::from(r.origin.x),f32::from(r.origin.y),f32::from(r.size.width)))
                .unwrap_or((mid_x,mid_y,mid_w));
            let w=range(range(tile,mid_w,lift),target.2,land);
            let l=range(range(x(4),mid_x,lift),target.0,land);
            let top=range(range(y(4,2),mid_y,lift),target.1,land);
            overlay=overlay.child(self.book_cover(id,w,w*1.5,8.).absolute().left(px(l)).top(px(top))
                .shadow(shadow(0x0307186b,16.,42.)).opacity(fade))
                .child(col().absolute().w(px((width-96.).min(620.))).top(px(mid_y+mid_w*1.5+22.)).items_center().gap(px(5.))
                    .opacity(step((t-LIFT+0.18)/0.25)*(1.-step(landing/0.2)))
                    .child(line(self.lib.books[id].title.clone(),21.,700.,0xffffff).max_w_full())
                    .child(line(self.lib.books[id].credit(),14.,550.,0xc7d3e4).max_w_full()));
        }
        overlay.child(message.opacity(1.-step(t/0.25))).child(close)
    }
}

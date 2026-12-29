use super::*;
use feed::Note;

struct Travel {
    index:usize,
    from:f32,
    start:Instant,
}

#[derive(Default)]
pub(super) struct Position {
    pub body:ScrollHandle,
    pub index:ScrollHandle,
    pub selected:usize,
    travel:Option<Travel>,
    anchor:Option<(usize,f32,u8)>,
    reveal:bool,
}

fn section(top:f32,max:f32,starts:&[f32])->usize {
    if top>0. && top>=max-2.{return starts.len().saturating_sub(1);}
    starts.partition_point(|y|*y<=top+2.).saturating_sub(1)
}

fn animate(from:f32,to:f32,elapsed:Duration,reduced:bool)->(f32,bool){
    let progress=if reduced {1.}else{(elapsed.as_secs_f32()/0.24).min(1.)};
    (from+(to-from)*(1.-(1.-progress).powi(3)),progress>=1.)
}

impl Position {
    pub fn moving(&self)->bool {self.travel.is_some() || self.anchor.is_some()}

    pub fn cancel(&mut self){self.travel=None;self.anchor=None;}

    pub(super) fn nav_height(&self)->f32 {
        let bar=if self.index.max_offset().x>px(0.) {10.}else{0.};
        18.+interface::size(17.)+6.+version_height(true)+4.+bar
    }

    pub(super) fn nav_top(&self,compact:bool)->f32 {
        let lead=self.body.bounds_for_item(0).map(|b|f32::from(b.bottom()-self.body.bounds().top()))
            .unwrap_or_else(|| {
                let control = interface::size(34.);
                if compact { 38. + control.max(36.) } else { 56. + control.max(44.) }
            });
        (lead+f32::from(self.body.offset().y)).max(15.)
    }

    // The overview scrolls with the articles. Only the version chooser sticks
    // to the viewport, above the text on small windows and alongside it on wide ones.
    fn top(&self,i:usize)->Option<f32>{
        let view=self.body.bounds();
        let inset=if view.size.width<=px(680.) {self.nav_height()+30.}else{15.};
        // The summary and status precede the first article.
        Some(f32::from(self.body.bounds_for_item(i+2)?.top()-view.top())-inset)
    }

    fn put(&self,y:f32){
        let max=f32::from(self.body.max_offset().y).max(0.);
        self.body.set_offset(point(px(0.),px(-y.clamp(0.,max))));
    }

    pub fn pin(&mut self){
        if self.travel.is_some() || self.body.offset().y>=px(-2.) {return;}
        if let Some(y)=self.top(self.selected){
            let gap=-f32::from(self.body.offset().y)-y;
            self.anchor=Some((self.selected,gap,2));
        }
    }

    pub fn reconcile(&mut self,previous:Option<String>,notes:&[Note]){
        self.cancel();
        let old=self.selected;
        let next=previous.and_then(|id|notes.iter().position(|n|n.id==id)).unwrap_or(0);
        let offset=-f32::from(self.body.offset().y);
        self.selected=if offset>2.{next}else{0};
        if offset>2. {
            let gap=if next>0 || old==0 {offset-self.top(old).unwrap_or_default()}else{0.};
            self.anchor=Some((self.selected,gap,2));
        }else{self.put(0.);}
        self.reveal=true;
    }

    pub fn jump(&mut self,index:usize,w:&mut Window,cx:&mut Context<Desk>){
        self.cancel();
        self.selected=index;
        self.reveal=true;
        let top=-f32::from(self.body.offset().y);
        self.travel=Some(Travel{index,from:top,start:Instant::now()});
        cx.on_next_frame(w,|_,_,cx|cx.notify());
        cx.notify();
    }

    pub fn update(&mut self,count:usize,w:&mut Window,cx:&mut Context<Desk>){
        if count==0 {self.cancel();self.selected=0;self.put(0.);return;}
        let starts=(0..count).map(|i|self.top(i)).collect::<Option<Vec<_>>>();
        let Some(starts)=starts else{
            // The new cards have no bounds until their first layout.
            if self.moving(){cx.on_next_frame(w,|_,_,cx|cx.notify());}
            return;
        };
        let max=f32::from(self.body.max_offset().y).max(0.);
        let mut position=-f32::from(self.body.offset().y);
        // Use two render passes. ScrollHandle still describes the previous
        // layout during the frame that replaces an image placeholder.
        if let Some((i,gap,frames))=self.anchor.take() {
            if let Some(top)=starts.get(i){position=(top+gap).clamp(0.,max);self.put(position);}
            if frames>1{
                self.anchor=Some((i,gap,frames-1));
                cx.on_next_frame(w,|_,_,cx|cx.notify());
                return;
            }
        }
        let old=self.selected;
        if let Some(trip)=self.travel.as_ref(){
            let dest=starts.get(trip.index).copied().unwrap_or_default().clamp(0.,max);
            let (y,arrived)=animate(trip.from,dest,trip.start.elapsed(),cx.global::<settings::Motion>().reduced(cx));
            self.put(y);
            self.selected=trip.index;
            if arrived{self.travel=None;}else{cx.on_next_frame(w,|_,_,cx|cx.notify());}
        } else {
            self.selected=section(position,max,&starts);
        }
        if self.reveal || self.selected!=old {
            self.index.scroll_to_item(self.selected);
            self.reveal=false;
        }
    }
}

impl Desk {
    pub(crate) fn version_scroll(&self)->ScrollHandle {self.work.releases.scroll.index.clone()}
    pub(crate) fn release_scroll(&self)->ScrollHandle {self.work.releases.scroll.body.clone()}

    pub(crate) fn interrupt_release_scroll(&mut self){
        self.work.releases.scroll.cancel();
    }

    pub(crate) fn release_key(&mut self,event:&KeyDownEvent,cx:&mut Context<Self>){
        let m=event.keystroke.modifiers;
        let key=event.keystroke.key.as_str();
        if !self.release_news_visible() || m.alt || m.shift {return;}
        if key=="f5" || key=="r" && (m.platform || m.control) {
            if !event.is_held {self.refresh_releases(cx);}
        }else{
            if m.platform || m.control {return;}
            let releases=&mut self.work.releases;
            let scroll=&mut releases.scroll;
            let pos=-f32::from(scroll.body.offset().y);
            let height = f32::from(scroll.body.bounds().size.height);
            let page = (height - 40.).max(height * 0.875);
            let next = match key {
                "home" => 0.,
                "end" => f32::from(scroll.body.max_offset().y),
                "up" => pos - 40.,
                "down" => pos + 40.,
                "pageup" => pos - page,
                "pagedown" | "space" => pos + page,
                _ => return,
            };
            scroll.cancel();
            scroll.put(next);
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{section,animate,Duration};

    #[test]
    fn scroll_uses_card_starts_and_the_last_short_card_at_the_bottom(){
        let cards=[0.,400.,820.,1110.];
        assert_eq!(section(0.,1020.,&cards),0);
        assert_eq!(section(396.,1020.,&cards),0);
        assert_eq!(section(398.,1020.,&cards),1);
        assert_eq!(section(1000.,1020.,&cards),2);
        assert_eq!(section(1017.,1020.,&cards),2);
        assert_eq!(section(1018.,1020.,&cards),3);
        assert_eq!(section(1019.,1020.,&cards),3);
        assert_eq!(section(0.,0.,&cards),0);
        assert_eq!(animate(10.,800.,Duration::ZERO,true),(800.,true));
        assert_eq!(animate(10.,800.,Duration::ZERO,false),(10.,false));
        assert_eq!(animate(10.,800.,Duration::from_millis(260),false),(800.,true));
        let midway=animate(900.,100.,Duration::from_millis(120),false);
        assert!(!midway.1 && (100.0..900.).contains(&midway.0));
    }
}

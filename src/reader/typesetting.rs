//! Shared slider limits match the stored readerSettings fields.
use super::*;

#[derive(Clone,Copy,PartialEq)]
pub(super) enum Range {
    Scale,Leading,Spacing,Horizontal,Vertical,Paragraph,
}

pub(super) struct Adjustment {
    pub option: Range,
    pub value: i32,
    left: f32,
    width: f32,
    grab: Option<f32>,
    preview: Option<gpui::Task<()>>,
}

impl Adjustment {
    pub fn start(option: Range, left: f32, width: f32, x: f32, ratio: f32, value: i32) -> Self {
        // Pressing anywhere on the thumb keeps its value until it moves.
        let grab = ((x - (left + width * ratio)).abs() <= 7.5).then_some(x);
        let value = if grab.is_some() { value } else { option.at(x, left, width) };
        Self { option, value, left, width, grab, preview: None }
    }

    pub fn move_to(&mut self, x: f32) -> bool {
        if self.grab == Some(x) { return false; }
        self.grab = None;
        let next = self.option.at(x, self.left, self.width);
        if next == self.value { return false; }
        self.value = next;
        true
    }
}

impl Reader {
    pub(super) fn preview_setting(&mut self, mut change: Adjustment, w: &mut Window, cx: &mut Context<Self>) {
        // Dropping the previous task cancels a pending pagination. A release
        // commits immediately, including a final move outside the panel.
        let option = change.option;
        let value = change.value;
        change.preview = (option.read(&self.prefs) != value).then(|| cx.spawn_in(w, async move |view, cx| {
            cx.background_executor().timer(Duration::from_millis(120)).await;
            let _ = view.update_in(cx, |s, w, cx| {
                if matches!(&s.drag, Some(Drag::Setting(d)) if d.option == option && d.value == value)
                    && option.read(&s.prefs) != value {
                    s.action(input::Action::Adjust(option, value), w, cx);
                }
            });
        }));
        self.drag = Some(Drag::Setting(change));
        cx.notify();
    }
}

#[derive(Clone,Copy)]
pub(super) enum Choice {
    Align(usize),Vertical(bool),Header(bool),Footer(bool),Characters(bool),
}

impl Choice {
    pub fn apply(self,p:&mut Preferences) {
        match self {
            Self::Align(i)=>p.text.align=i.min(2),
            Self::Vertical(b)=>p.text.vertical=b,
            Self::Header(b)=>p.text.header=b,
            Self::Footer(b)=>p.text.footer=b,
            Self::Characters(b)=>p.text.character_wrap=b,
        }
    }
}

impl Range {
    pub fn spec(self)->(&'static str,i32,i32,i32,&'static str) {
        match self {
            Self::Scale=>("글자 배율",50,200,5,"%"),
            Self::Leading=>("줄간격",0,200,1,"%"),
            Self::Spacing=>("글씨 간격",0,20,1,"px"),
            Self::Horizontal=>("좌/우 여백",0,80,1,"px"),
            Self::Vertical=>("상/하 여백",0,80,1,"px"),
            Self::Paragraph=>("문단 간격",0,120,1,"px"),
        }
    }

    pub fn read(self,p:&Preferences)->i32 {
        let value=match self {
            Self::Scale=>p.text.scale.unwrap_or_else(||(p.font.clamp(8,32)*100+8)/16),
            Self::Leading=>p.leading.saturating_sub(100),
            Self::Spacing=>p.text.spacing,
            Self::Horizontal=>p.pad_x,
            Self::Vertical=>p.pad_y,
            Self::Paragraph=>p.text.paragraph,
        };
        let (_,min,max,_,_)=self.spec();
        value.clamp(min,max)
    }

    pub(super) fn key(self, p: &Preferences, key: &str) -> Option<i32> {
        let (_, min, max, step, _) = self.spec();
        let now = self.read(p);
        let page = ((max - min) / (10 * step)).max(1) * step;
        Some(match key {
            "home" => min,
            "end" => max,
            "left" | "down" => now - step,
            "right" | "up" => now + step,
            "pageup" => now + page,
            "pagedown" => now - page,
            _ => return None,
        }.clamp(min, max))
    }

    pub fn at(self,x:f32,left:f32,width:f32)->i32 {
        let (_,min,max,step,_)=self.spec();
        let ratio=((x-left)/width.max(1.)).clamp(0.,1.);
        min+(ratio*((max-min)/step) as f32).round() as i32*step
    }

    pub fn apply(self,n:i32,p:&mut Preferences) {
        let (_,min,max,_,_)=self.spec();
        let value=n.clamp(min,max);
        match self {
            Self::Scale=>{p.text.scale=Some(value);p.font=(value*16+50)/100;}
            Self::Leading=>p.leading=value+100,
            Self::Spacing=>p.text.spacing=value,
            Self::Horizontal=>p.pad_x=value,
            Self::Vertical=>p.pad_y=value,
            Self::Paragraph=>p.text.paragraph=value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_track_includes_both_bounds_and_steps() {
        let mut p=Preferences::for_kind("text");
        for option in [Range::Scale,Range::Leading,Range::Spacing,Range::Paragraph,Range::Horizontal,Range::Vertical] {
            let (_,min,max,step,_)=option.spec();
            for (x,n) in [(-1.,min),(0.,min),(1.,max),(4.,max)] {
                option.apply(option.at(x*240.+10.,10.,240.),&mut p);
                assert_eq!(option.read(&p),n);
            }
            assert_eq!((option.at(93.,10.,240.)-min)%step,0);
        }
    }
}

//! Native video blocks display only the author's text and normalized link.
use super::*;

pub(super) struct Card {
    title:String,
    url:String,
    time:String,
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct Hit {
    pub at:usize,
    pub open:bool,
}

fn buttons(area:Bounds<Pixels>)->Option<[(bool,Bounds<Pixels>);2]> {
    if area.size.width<px(130.) {return None;}
    let y=area.bottom()-px(33.);
    let edit=px(56.).min(area.size.width*0.32);
    let open=(area.size.width-edit-px(26.)).min(px(138.));
    let x=area.left()+px(10.);
    Some([(true,Bounds::new(point(x,y),size(open,px(24.)))),
        (false,Bounds::new(point(x+open+px(6.),y),size(edit,px(24.))))])
}

fn line(text:&str,area:Bounds<Pixels>,color:u32,size:f32,centered:bool,w:&mut Window,cx:&mut App) {
    if area.size.width<px(1.) {return;}
    let mut font=w.text_style().font();
    if size>12. {font.weight=gpui::FontWeight::SEMIBOLD;}
    let text:SharedString=text.chars().take(256).collect::<String>().into();
    let run=TextRun{len:text.len(),font,color:rgb(color).into(),background_color:None,underline:None,strikethrough:None};
    let line=w.text_system().shape_line(text,px(size),&[run],None);
    let shift=if centered {(area.size.width-line.width).max(px(0.))*0.5}else{px(0.)};
    w.with_content_mask(Some(gpui::ContentMask{bounds:area}),|w|{
        let _=line.paint(point(area.left()+shift,area.top()),area.size.height,TextAlign::Left,None,w,cx);
    });
}

impl Card {
    pub(super) fn new(node:&crate::writer::Node)->Option<Self> {
        if node.kind!="media" {return None;}
        let url=crate::writer::video(node.attr("url"))?;
        let provider=if url.starts_with("https://vimeo.com/") {"Vimeo"}else{"YouTube"};
        let time=url.split_once("&t=").and_then(|(_,s)|s.parse::<u32>().ok()).map_or_else(String::new,|n|{
            if n>=3600 {format!("{}:{:02}:{:02}",n/3600,n/60%60,n%60)}
            else {format!("{}:{:02}",n/60,n%60)}
        });
        let caption=node.attr("title").split_whitespace().collect::<Vec<_>>().join(" ");
        let title=if caption.is_empty() || caption==provider {provider.to_string()}else{format!("{provider}   ·   {caption}")};
        Some(Self{title,url,time})
    }

    pub(super) fn draw(&self,area:Bounds<Pixels>,c:Colors,hover:Option<bool>,active:bool,w:&mut Window,cx:&mut App) {
        w.paint_quad(gpui::quad(area,px(7.),rgb(c.soft),px(1.),rgb(c.line),Default::default()));
        let x=area.left()+px(11.);
        let width=area.size.width-px(22.);
        let clock=if !self.time.is_empty() && width>px(134.) {px(68.)}else{px(0.)};
        let title=Bounds::new(point(x,area.top()+px(7.)),size(width-clock,px(21.)));
        line(&self.title,title,c.ink,13.,false,w,cx);
        if clock>px(0.) {
            let time=Bounds::new(point(title.right(),title.top()),size(clock,px(21.)));
            line(&self.time,time,c.accent,12.,true,w,cx);
        }
        let address=Bounds::new(point(x,title.bottom()),size(width,px(19.)));
        line(&self.url,address,c.muted,11.5,false,w,cx);
        if active && let Some(pair)=buttons(area) {
            for (open,rect) in pair {
                let (bg,ink)=if hover==Some(open) {(c.tint,c.accent)}else{(c.card,c.ink)};
                w.paint_quad(gpui::quad(rect,px(5.),rgb(bg),px(1.),rgb(c.edge),Default::default()));
                let text=if !open {"수정"}else if rect.size.width>=px(118.) {"브라우저에서 열기"}else{"원본 열기"};
                line(crate::interface::tr(text),rect,ink,11.,true,w,cx);
            }
        }
    }
}

impl Manuscript {
    #[cfg(feature="visual-checks")]
    pub(crate) fn check_video_edit(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let position=self.layout.parts.iter().find_map(|part|{
            let object=part.object.as_ref()?;
            object.movie.as_ref()?;
            let area=Bounds::new(point(self.layout.left+part.dx,part.top),size(object.width,object.height));
            let [_,(_,edit)]=buttons(area)?;
            let p=edit.center();
            self.clip_control(p).filter(|hit|!hit.open).map(|_|p)
        }).expect("video edit button visible");
        self.press(&MouseDownEvent{position,button:MouseButton::Left,click_count:1,..Default::default()},w,cx);
        self.release(&MouseUpEvent{position,button:MouseButton::Left,click_count:1,..Default::default()},w,cx);
    }

    pub(super) fn clip_control(&self,p:Point<Pixels>)->Option<Hit> {
        if self.navigation.is_none() || self.locked || !self.layout.bounds.contains(&p) {return None;}
        self.layout.parts.iter().find_map(|part|{
            let object=part.object.as_ref()?;
            object.movie.as_ref()?;
            let area=Bounds::new(point(self.layout.left+part.dx,part.top),size(object.width,object.height));
            buttons(area)?.into_iter().find(|(_,b)|b.contains(&p)).map(|(open,_)|Hit{at:part.start,open})
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_layout_keeps_both_targets_inside_the_column() {
        for width in [130.,200.,240.,360.,500.] {
            let area=Bounds::new(point(px(25.),px(74.)),size(px(width),px(90.)));
            let [(_,first),(_,second)]=buttons(area).unwrap();
            assert!(first.left()>=area.left() && first.right()<second.left() && second.right()<=area.right());
            assert!(first.top()>area.top()+px(47.) && second.bottom()<area.bottom());
        }
        let node=crate::writer::Node::leaf("media",serde_json::json!({"url":"https://youtu.be/abcdefghijk?t=1h5s","title":"가을\n숲"}));
        let card=Card::new(&node).unwrap();
        assert_eq!(card.title,"YouTube   ·   가을 숲");
        assert_eq!(card.time,"1:00:05");
    }
}

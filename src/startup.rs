//! Use the main window for the splash, data errors and the final library.
//! A failed migration cannot expose controls for a new, empty catalog.
use super::*;
mod first_frame;
pub(crate) mod graphics;
#[cfg(feature="visual-checks")]
pub(crate) mod probe;
pub(crate) use first_frame::{Failure,Launch};
use std::sync::{Arc,atomic::{AtomicU8,Ordering}};

#[derive(Clone)]
pub(crate) struct Progress(Arc<AtomicU8>);

impl Progress {
    pub fn new()->Self{Self(Arc::new(AtomicU8::new(1)))}
    pub fn reading(&self){self.0.store(2,Ordering::Release);}
}

pub(crate) struct Splash {
    progress:Progress,
    artwork:art::Picture,
    failure:Option<String>,
}

impl Splash {
    fn new(progress:Progress,failure:Option<String>)->Self{
        let image=image::load_from_memory(include_bytes!("../assets/startup.png")).expect("startup artwork");
        Self{progress,artwork:art::texture(image.to_rgba8()),failure}
    }

    fn stage(&self)->u8{self.progress.0.load(Ordering::Acquire)}

    fn panel(&self,c:Colors,cx:&Context<Desk>)->Div{
        if let Some(problem)=&self.failure {
            return card(c).w(px(565.)).p(px(26.)).gap(px(15.))
                .child(row().gap(px(10.)).child(icon("Brand",24.,c.accent)).child(label("BookManager",17.,670.,c.ink)))
                .child(label("서재를 열지 못했습니다.",19.,690.,c.ink))
                .child(div().id("startup-details").max_h(px(155.)).overflow_y_scroll()
                    .child(label(interface::tr(problem).to_owned(),13.,520.,c.muted).whitespace_normal()))
                .child(label("저장 폴더와 쓰기 권한을 확인한 뒤 다시 시작하세요. 기존 DB 위에 빈 서재를 만들지 않습니다.",13.,550.,c.ink).whitespace_normal())
                .child(row().child(grow()).child(click(outline(c).bg(rgb(c.accent)).h(px(36.)).px(px(20.))
                    .child(label("종료",13.,660.,0xffffff)),"startup-exit",cx,|_,_,cx|cx.quit())));
        }
        let stage=self.stage();
        let title=match stage {
            1=>"북매니저를 준비하고 있습니다",
            2=>"라이브러리를 준비하고 있습니다",
            _=>"준비가 완료되었습니다",
        };
        let fill=div().h_full().w(relative(f32::from(stage)/3.)).rounded_full()
            .bg(linear_gradient(90.,linear_color_stop(rgb(0x63caba),0.),linear_color_stop(rgb(0xa8eed8),1.)));
        let track=div().w_full().h(px(6.)).bg(rgba(0xffffff12)).rounded_full().child(fill);
        col().w(px(700.)).h(px(364.)).bg(rgb(0x0d1b2b)).rounded(px(20.)).overflow_hidden()
            .child(img(self.artwork.clone()).w_full().h(px(300.)).object_fit(ObjectFit::Cover).flex_none())
            .child(col().w_full().pt(px(12.)).px(px(24.)).gap(px(12.))
                .child(row().w_full().h(px(17.)).child(label(title,12.,540.,0xe5ecec).text_size(px(12.)))
                    .child(grow()).child(label(format!("{stage} / 3"),10.,550.,0x9baab9).text_size(px(10.))))
                .child(track))
    }
}

impl Desk {
    pub(crate) fn startup_failed(&self)->bool {self.splash.as_ref().is_some_and(|p|p.failure.is_some())}
    #[cfg(feature="visual-checks")]
    pub(crate) fn startup_stage(&self)->u8{
        self.splash.as_ref().map_or(0,|p|if p.failure.is_some(){4}else{p.stage()})
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn exercise_startup(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated);
        self.clear_startup(w,cx);
        if op=="boot-end"{return;}
        let progress=Progress::new();
        match op {
            "boot-reading"=>progress.reading(),
            "boot-ready"=>progress.0.store(3,Ordering::Release),
            "boot-failed"|"boot-loading"=>{},
            _=>panic!("invalid startup test"),
        }
        let failure=(op=="boot-failed").then(||"서재 DB와 설정 파일을 모두 확인할 수 없습니다. 기존 폴더를 유지합니다.".to_owned());
        self.splash=Some(Splash::new(progress,failure));
        cx.notify();
    }

    pub(crate) fn begin_startup(&mut self,progress:Progress,failure:Option<String>,cx:&mut Context<Self>){
        self.pending=true;
        let observe=failure.is_none() && progress.0.load(Ordering::Acquire)==1;
        self.splash=Some(Splash::new(progress,failure));
        if observe {
            cx.spawn(async move |s,cx|{
                loop {
                    cx.background_executor().timer(Duration::from_millis(150)).await;
                    let more=s.update(cx,|s,cx|{
                        let Some(pane)=&s.splash else{return false;};
                        if pane.failure.is_some(){return false;}
                        if pane.stage()>1 {cx.notify();return false;}
                        true
                    });
                    if !matches!(more,Ok(true)){break;}
                }
            }).detach();
        }
        cx.notify();
    }

    pub(crate) fn startup_result(&mut self,result:anyhow::Result<Library>,w:&mut Window,cx:&mut Context<Self>){
        match result {
            Ok(lib)=>{
                self.install_library(lib,false,true,w,cx);
                if let Some(pane)=&self.splash {pane.progress.0.store(3,Ordering::Release);}
                if cx.global::<settings::Motion>().reduced(cx) {
                    self.clear_startup(w,cx);
                }else{
                    cx.on_next_frame(w,|s,w,cx|s.clear_startup(w,cx));
                }
            }
            Err(error)=>{
                self.pending=true;
                if let Some(pane)=&mut self.splash {pane.failure=Some(format!("{error:#}"));}
                if !self.automated{cx.activate(true);w.activate_window();}
                cx.notify();
            }
        }
    }

    fn clear_startup(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if let Some(pane)=self.splash.take(){cx.drop_image(pane.artwork,Some(w));}
        self.remember_windows(cx);
        cx.notify();
    }

    pub(crate) fn startup_view(&self,splash:&Splash,cx:&Context<Self>)->Stateful<Div> {
        let failed=splash.failure.is_some();
        center().size_full().bg(rgb(self.c.bg)).id("startup").track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::exit_key))
            .on_key_down(cx.listener(move|_,event:&KeyDownEvent,_,cx|{
                if failed && matches!(event.keystroke.key.as_str(),"enter"|"escape"){cx.quit();}
            }))
            .child(splash.panel(self.c,cx))
            .when(self.exit.active(),|el|el.child(self.exit_overlay(cx)))
    }
}

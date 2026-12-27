//! Use the main window for the splash, data errors and the final library.
//! A failed migration cannot expose controls for a new, empty catalog.
use super::*;
mod first_frame;
pub(crate) mod graphics;
#[cfg(target_os="macos")]
mod macos;
#[cfg(target_os="macos")]
pub(crate) use macos::MainFrame;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::MainFrame;
#[cfg(feature="visual-checks")]
pub(crate) mod probe;
pub(crate) use first_frame::{Failure,Launch};
use std::sync::{Arc,atomic::{AtomicU8,Ordering}};

const WIDTH: f32 = 700.;
const HEIGHT: f32 = 364.;
const RADIUS: f32 = 20.;
const PAPER: u32 = 0xfcf9f2;
const INK: u32 = 0x26231f;
const ORANGE: u32 = 0xbe421d;
const RULE: u32 = 0xded8cd;

#[cfg(any(target_os = "macos", windows, test))]
pub(crate) fn prepare(mut options: WindowOptions, pending: bool) -> (WindowOptions, bool) {
    if !pending { return (options, false); }
    // On Windows GPUI only applies a hidden window's placement on first
    // activation. Let it place the window now and cloak it during setup.
    options.show = cfg!(windows);
    options.window_background = WindowBackgroundAppearance::Transparent;
    if let Some(WindowBounds::Maximized(bounds)) = options.window_bounds {
        options.window_bounds = Some(WindowBounds::Windowed(bounds));
        return (options, true);
    }
    (options, false)
}

fn fit(width: f64, height: f64, scale: f64) -> f64 {
    scale.min(width / f64::from(WIDTH)).min(height / f64::from(HEIGHT))
}

#[cfg(any(target_os = "macos", windows, test))]
fn centered(width: f64, height: f64, scale: f64) -> (f64, f64, f64, f64) {
    let scale = fit(width, height, scale);
    let w = (f64::from(WIDTH) * scale).round();
    let h = (f64::from(HEIGHT) * scale).round();
    (((width - w) / 2.).floor(), ((height - h) / 2.).floor(), w, h)
}

#[derive(Clone)]
pub(crate) struct Progress(Arc<AtomicU8>);

impl Progress {
    pub fn new()->Self{Self(Arc::new(AtomicU8::new(1)))}
    pub fn reading(&self){self.0.store(2,Ordering::Release);}
}

pub(crate) struct Splash {
    progress:Progress,
    artwork: Option<Picture>,
    failure:Option<String>,
}

impl Splash {
    fn new(progress:Progress,failure:Option<String>)->Self{
        let mut splash = Self { progress, artwork: None, failure };
        if splash.failure.is_none() {
            splash.artwork = image::load_from_memory(include_bytes!("../docs/home/library-cat-small.webp"))
                .ok().map(|image| art::texture(image.into_rgba8()));
        }
        splash
    }

    fn stage(&self)->u8{self.progress.0.load(Ordering::Acquire)}

    fn intro(art: &Art, scale: f32) -> Div {
        let unit = |value: f32| px(value * scale);
        let language = interface::current();
        let english = language == interface::language("en");
        let japanese = language == interface::language("ja");
        let size = if english || japanese { 34. } else { 45. };
        let headline = |text: &'static str, color| {
            let line = label(text, size, if english { 650. } else { 760. }, color)
                .text_size(unit(size)).line_height(unit(size * 1.2));
            if english {
                line.font_family("Georgia").when(color == ORANGE, |line| line.italic())
            } else if japanese {
                line.font_family(if cfg!(target_os = "macos") { "Hiragino Mincho ProN" } else { "Yu Mincho" })
            } else {
                classic_title(line)
            }
        };
        let brand = row().gap(unit(9.))
            .child(art.logo(42. * scale, false))
            .child(label("BookManager", 23., 850., INK).font_family("BM Reader 700")
                .text_size(unit(23.)).line_height(unit(32.)));
        col().items_start().gap(unit(25.)).child(brand)
            .child(col().h(unit(108.)).justify_center()
                .child(headline("내 모든 책을", INK)).child(headline("한곳에.", ORANGE)))
    }

    fn panel(&self,desk:&Desk,viewport:Size<Pixels>,cx:&Context<Desk>)->Div{
        let c = desk.c;
        if let Some(problem)=&self.failure {
            return card(c).w(px(565.)).p(px(26.)).gap(px(15.))
                .child(row().gap(px(10.)).child(desk.art.logo(24., c.dark)).child(label("BookManager",17.,670.,c.ink)))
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
        let scale = fit(f32::from(viewport.width).into(), f32::from(viewport.height).into(), 1.) as f32;
        let unit = |value: f32| px(value * scale);
        let fill = div().h_full().w(relative(f32::from(stage) / 3.)).rounded_full().bg(rgb(ORANGE));
        let track = div().w_full().h(unit(6.)).bg(rgb(RULE)).rounded_full().child(fill);
        col().w(unit(WIDTH)).h(unit(HEIGHT)).bg(rgb(PAPER)).rounded(unit(RADIUS)).overflow_hidden()
            .child(row().w_full().h(unit(280.)).pl(unit(38.)).pr(unit(24.))
                .child(Self::intro(&desk.art, scale)).child(grow())
                .when_some(self.artwork.clone(), |el, art| el.child(img(art).flex_none()
                    .w(unit(360.)).h(unit(240.)).object_fit(ObjectFit::Contain))))
            .child(col().w_full().px(unit(38.)).gap(unit(10.))
                .child(row().w_full().h(unit(32.)).child(label(title, 14. * scale, 600., 0x4c4944))
                    .child(grow()).child(label(format!("{stage} / 3"), 13. * scale, 650., 0x69635b)))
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
        #[cfg(feature="visual-checks")]
        if self.automated {
            // Restoring the main frame can change visibility before the next probe.
            println!("STARTUP frame-visible {}", w.is_visible());
        }
        match result {
            Ok(lib)=>{
                self.install_library(lib,false,true,w,cx);
                if let Some(pane)=&self.splash {pane.progress.0.store(3,Ordering::Release);}
                if cx.global::<settings::Motion>().reduced(cx) || !w.is_visible() {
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
        if let Some(artwork) = self.splash.take().and_then(|pane| pane.artwork) {
            cx.drop_image(artwork, Some(w));
        }
        self.remember_windows(cx);
        cx.notify();
    }

    pub(crate) fn startup_view(&self,splash:&Splash,viewport:Size<Pixels>,cx:&Context<Self>)->Stateful<Div> {
        let failed=splash.failure.is_some();
        center().size_full().when(failed || !cfg!(any(target_os="macos", windows)),|el|el.bg(rgb(self.c.bg)))
            .id("startup").track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::exit_key))
            .on_key_down(cx.listener(move|_,event:&KeyDownEvent,_,cx|{
                if failed && matches!(event.keystroke.key.as_str(),"enter"|"escape"){cx.quit();}
            }))
            .child(splash.panel(self,viewport,cx))
            .when(self.exit.active(),|el|el.child(self.exit_overlay(cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn splash_centers_in_the_work_area_at_the_monitors_scale() {
        assert_eq!(centered(1920., 1040., 1.), (610., 338., 700., 364.));
        assert_eq!(centered(1920., 1040., 1.25), (522., 292., 875., 455.));
        assert_eq!(centered(2560., 1400., 1.5), (755., 427., 1050., 546.));
        assert_eq!(centered(1200., 700., 2.), (0., 38., 1200., 624.));
        assert_eq!(centered(1400., 650., 2.), (75., 0., 1250., 650.));
    }

    #[::core::prelude::v1::test]
    fn only_loading_defers_maximizing_and_preserves_the_normal_bounds() {
        let normal = Bounds::new(point(px(112.), px(48.)), size(px(1024.), px(700.)));
        let options = || WindowOptions {
            window_bounds: Some(WindowBounds::Maximized(normal)),
            focus: false,
            ..Default::default()
        };
        let (direct, deferred) = prepare(options(), false);
        assert!(direct.show && !deferred);
        assert_eq!(direct.window_bounds, Some(WindowBounds::Maximized(normal)));
        assert_eq!(direct.window_background, WindowBackgroundAppearance::Opaque);
        let (loading, deferred) = prepare(options(), true);
        assert_eq!(loading.show, cfg!(windows));
        assert!(!loading.focus && deferred);
        assert_eq!(loading.window_bounds, Some(WindowBounds::Windowed(normal)));
        assert_eq!(loading.window_background, WindowBackgroundAppearance::Transparent);
    }
}

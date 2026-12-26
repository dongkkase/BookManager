//! Hold the actual library result across several GPUI frames.
use super::*;

fn report(win:WindowHandle<Desk>,cx:&mut AsyncApp,phase:&str) {
    let count=cx.update(|cx|cx.windows().len());
    win.update(cx,|desk,_,cx|{
        println!("STARTUP {phase} {} {} {} {} {} {} {} {}",desk.startup_stage(),count,desk.pending,
            desk.menu==Menu::None,interface::current(),interface::scale(),cx.global::<settings::Motion>().reduced(cx),graphics::using_cpu());
    }).unwrap();
}

pub(crate) async fn wait_for_splash(win:WindowHandle<Desk>,cx:&mut AsyncApp) {
    cx.background_executor().timer(Duration::from_millis(260)).await;
    report(win,cx,"loading");
}

pub(crate) async fn finish(win:WindowHandle<Desk>,cx:&mut AsyncApp) {
    report(win,cx,"loaded");
    for _ in 0..30 {
        cx.background_executor().timer(Duration::from_millis(50)).await;
        if win.update(cx,|s,_,_|s.startup_stage()!=3).unwrap() {break;}
    }
    report(win,cx,"visible");
    cx.update(|cx|cx.quit());
}

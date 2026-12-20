use super::*;

impl Desk {
    pub(crate) fn exercise_tray(&mut self,quit:bool,w:&mut Window,cx:&mut Context<Self>,
        done:impl FnOnce(&mut Window,&mut Context<Self>)+'static){
        assert!(self.automated && self.tray.is_none() && !self.exit.active());
        assert!(cx.try_global::<placement::Positions>().is_some()
            || runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        assert_eq!(quit,self.work_busy());
        let bytes=small_icon(LOGO,cfg!(target_os="macos")).unwrap();
        self.install_tray(&bytes,w,cx);
        assert!(self.tray.is_some());
        reveal(w,cx,true);
        // Poll the OS window directly. A hidden window need not deliver paint
        // callbacks, and foreground activation is unnecessary in this probe.
        cx.spawn_in(w,async move|view,cx|{
            let scenario=[
                (true,Some(Command::Toggle)),(false,Some(Command::Toggle)),
                (true,Some(Command::Toggle)),(false,Some(Command::Open)),
                (true,Some(Command::Open)),(true,Some(Command::Toggle)),
                (false,None),(true,quit.then_some(Command::Quit)),
            ];
            for (visible,cmd) in scenario{
                let start=Instant::now();
                loop{
                    cx.background_executor().timer(Duration::from_millis(55)).await;
                    let reached=view.update_in(cx,|s,w,cx|{
                        if platform::visible(w)!=visible{return false;}
                        if let Some(cmd)=cmd{s.tray.as_ref().unwrap().exercise(cmd);}
                        else{reveal(w,cx,true);}
                        true
                    }).unwrap();
                    if reached{break;}
                    assert!(start.elapsed()<Duration::from_secs(3),"tray visibility {visible:?}");
                }
            }
            cx.background_executor().timer(Duration::from_millis(120)).await;
            view.update_in(cx,|s,w,cx|{
                assert!(platform::visible(w));
                assert_eq!(s.exit.active(),quit);
                s.tray=None;
                done(w,cx);
            }).unwrap();
        }).detach();
    }
}

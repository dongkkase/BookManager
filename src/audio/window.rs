use super::*;

#[derive(Clone,Copy,Default,PartialEq,Eq)]
pub(super) enum Sheet {
    #[default]
    None,
    List,
    Bookmarks,
    Info,
    Settings,
    Rates,
}

#[derive(Clone,Copy)]
pub(super) enum Action {
    Sheet(Sheet),
    Send(Command),
    Timer(u8),
    Adjacent(isize),
    Open(usize),
    Full,
    Close,
}

pub(super) struct Panel {
    pub now:Now,
    pub c:Colors,
    pub sheet:Sheet,
    pub queue:UniformListScrollHandle,
    pub list:UniformListScrollHandle,
    pub bookmarks:UniformListScrollHandle,
    pub settings:ScrollHandle,
    pub drag:Option<controls::Drag>,
    main:WindowHandle<Desk>,
    focus:FocusHandle,
}

impl Desk {
    pub(super) fn show_audio_window(&mut self,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        let Some(audio)=&mut self.audio else {return Ok(());};
        if audio.window.is_some() {
            audio.refresh(self.c,cx);
            if self.automated {audio.now.status.probe("audio");}
            return Ok(());
        }
        let main=w.window_handle().downcast::<Desk>().context("주 창을 찾을 수 없습니다.")?;
        let screen=cx.primary_display().context("사용 가능한 화면이 없습니다.")?.visible_bounds().size;
        let automated=self.automated;
        let width=if automated {1120.}else{(f32::from(screen.width)-64.).clamp(700.,1320.)};
        let height=if automated {810.}else{(f32::from(screen.height)-80.).clamp(480.,870.)};
        let c=self.c;
        let now=audio.now.clone();
        let id=now.id;
        let bounds=Bounds::centered(None,size(px(width),px(height)),cx);
        let options=crate::placement::apply(crate::placement::Role::Audio,WindowOptions {
            window_bounds:Some(WindowBounds::Windowed(bounds)),
            window_min_size:Some(size(px(700.),px(480.))),
            focus:!automated,
            inactive_frame_interval:if automated {None}else{WindowOptions::default().inactive_frame_interval},
            ..WindowOptions::default()
        },cx);
        let task=cx.open_window(options,move |w,cx|{
            w.set_window_title(&crate::interface::translated!("{} · 오디오북",now.details.title));
            cx.new(move |cx|{
                crate::placement::track(crate::placement::Role::Audio,w,cx);
                let focus=cx.focus_handle();
                focus.focus(w,cx);
                let weak=cx.weak_entity();
                w.on_window_should_close(cx,move |_,cx|{
                    let _=weak.update(cx,|p:&mut Panel,cx|p.request(Action::Close,cx));
                    false
                });
                Panel{now,c,sheet:Sheet::None,queue:Default::default(),list:Default::default(),
                    bookmarks:Default::default(),settings:ScrollHandle::new(),drag:None,main,focus}
            })
        });
        cx.spawn_in(w,async move |desk,cx|{
            let opened=task.await;
            let _=desk.update_in(cx,|s,w,cx|{
                let Some(a)=s.audio.as_mut().filter(|a|a.now.id==id) else {
                    if let Ok(handle)=opened {let _=handle.update(cx,|_,w,_|w.remove_window());}
                    return;
                };
                let Ok(handle)=opened else {
                    s.stop_audio(w,cx);
                    s.message("오디오북 창을 열지 못했습니다.",cx);
                    if automated {println!("BM {{\"stage\":\"failed\",\"step\":\"audio-window\"}}");}
                    return;
                };
                a.window=Some(handle);
                let _=handle.update(cx,|panel,w,cx|{
                    #[cfg(target_os="macos")]
                    if automated {crate::runcheck::prepare_probe(w);}
                    panel.sync(a.now.clone(),s.c,w,cx);
                    if !automated {w.activate_window();cx.activate(true);}
                });
                if automated {a.now.status.probe("audio");}
            });
        }).detach();
        Ok(())
    }

    pub(crate) fn close_audio_window(&mut self,cx:&mut App) {
        if let Some(a)=&mut self.audio && let Some(handle)=a.window.take() {
            let _=handle.update(cx,|_,w,_|w.remove_window());
        }
    }
}

impl Panel {
    pub(super) fn sync(&mut self,now:Now,c:Colors,w:&mut Window,cx:&mut Context<Self>) {
        if self.now.id!=now.id {
            self.sheet=Sheet::None;
            self.drag=None;
            self.bookmarks=UniformListScrollHandle::default();
        }
        if !Arc::ptr_eq(&self.now.playlist.queue,&now.playlist.queue) {
            self.queue.scroll_to_item(now.playlist.index,ScrollStrategy::Center);
            self.list.scroll_to_item(now.playlist.index,ScrollStrategy::Center);
        }
        if self.now.id!=now.id || self.now.details.title!=now.details.title {
            w.set_window_title(&crate::interface::translated!("{} · 오디오북",now.details.title));
        }
        self.c=c;
        self.now=now;
        cx.notify();
    }

    fn request(&self,action:Action,cx:&mut Context<Self>) {
        let main=self.main;
        let id=self.now.id;
        let queue=self.now.playlist.queue.clone();
        cx.defer(move |cx|{
            let _=main.update(cx,move |d,w,cx|{
                if !d.audio.as_ref().is_some_and(|a|a.now.id==id) {return;}
                match action {
                    Action::Close=>d.stop_audio(w,cx),
                    Action::Open(i)=>if let Some(file)=queue.get(i) {d.select_track(file.clone(),false,cx);},
                    Action::Adjacent(delta)=>d.next_audio(delta,false,cx),
                    _=>{}
                }
            });
        });
    }

    pub(super) fn act(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        match action {
            Action::Sheet(sheet)=>{
                self.sheet=if self.sheet==sheet {Sheet::None}else{sheet};
                self.drag=None;
                self.settings.set_offset(point(px(0.),px(0.)));
                if self.sheet==Sheet::List {
                    self.list.scroll_to_item(self.now.playlist.index,ScrollStrategy::Center);
                }
            }
            Action::Full=>w.toggle_fullscreen(),
            Action::Timer(n)=>self.act(Action::Send(Command::Sleep(Sleep::timer(n,Instant::now()))),w,cx),
            Action::Send(command)=>{
                if self.now.busy {return;}
                if let Command::Rate(_)=command && self.sheet==Sheet::Rates {self.sheet=Sheet::None;}
                if self.now.commands.try_send(command).is_err() {self.now.error=Some("재생 작업을 확인하세요.".into());}
            }
            Action::Open(i) if i==self.now.playlist.index=>self.sheet=Sheet::None,
            _=>self.request(action,cx),
        }
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn shortcut(&self,key:&str,repeat:bool)->Option<Action> {
        if key=="escape" {
            return Some(if self.sheet==Sheet::None {Action::Close}else{Action::Sheet(Sheet::None)});
        }
        if self.sheet!=Sheet::None || self.drag.is_some() {return None;}
        match key {
            "enter"|"f11" if !repeat=>Some(Action::Full),
            "["|"]" if !repeat=>Some(Action::Adjacent(if key=="[" {-1}else{1})),
            "space" if !repeat=>Some(Action::Send(Command::Toggle)),
            "left"|"right"=>Some(Action::Send(Command::Skip(key=="right"))),
            "up"|"down"=>Some(Action::Send(Command::Volume(if key=="up" {5}else{-5}))),
            "b" if !repeat=>Some(Action::Send(Command::Mark)),
            "m" if !repeat=>Some(Action::Send(Command::Mute)),
            _=>None,
        }
    }

    fn key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        let key=e.keystroke.key.as_str();
        let m=e.keystroke.modifiers;
        let action=if (m.platform || m.control) && key=="w" {Some(Action::Close)}
            else if m.platform || m.control || m.alt {None}
            else {self.shortcut(key,e.is_held)};
        if let Some(action)=action {
            cx.stop_propagation();
            self.act(action,w,cx);
        }
    }
}

impl Render for Panel {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        let size=w.viewport_size();
        self.body(f32::from(size.width),f32::from(size.height),cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|s,e:&MouseMoveEvent,_,cx|s.scrub(e.position.x,false,cx)))
            .on_mouse_up(MouseButton::Left,cx.listener(|s,e:&MouseUpEvent,_,cx|s.scrub(e.position.x,true,cx)))
            .on_mouse_up_out(MouseButton::Left,cx.listener(|s,e:&MouseUpEvent,_,cx|s.scrub(e.position.x,true,cx)))
    }
}

use super::*;
use crate::keyboard::Controls;
use controls::Choice;

#[derive(Clone,Copy,Default,PartialEq,Eq)]
pub(super) enum Sheet {
    #[default]
    None,
    List,
    Bookmarks,
    Info,
    Settings,
}

#[derive(Clone,Copy)]
pub(super) enum Action {
    Sheet(Sheet),
    Send(Command),
    Timer(u8),
    Choose(Choice),
    Apply(Choice, usize),
    Adjacent(isize),
    Open(usize),
    Full,
    Close,
    Transfer,
}

pub(super) struct Panel {
    pub now:Now,
    pub c:Colors,
    pub placeholder:Option<Picture>,
    pub(super) backdrop: artwork::Backdrop,
    pub sheet:Sheet,
    pub queue:UniformListScrollHandle,
    pub list:UniformListScrollHandle,
    pub settings:ScrollHandle,
    pub drag:Option<controls::Drag>,
    pub controls:Controls,
    pub(super) buttons: controls::Buttons,
    pub choice: Option<controls::Popup>,
    pub select_search: crate::style::SelectSearch,
    pub cursor:usize,
    player_cursor: Option<usize>,
    pub queue_focus:FocusHandle,
    pub dialog_focus:FocusHandle,
    pub page:ScrollHandle,
    pub scrollbar:Option<controls::Thumb>,
    pub mark_focus:Option<usize>,
    pub removed_mark: Option<f64>,
    main:WindowHandle<Desk>,
    focus:FocusHandle,
    confirming:bool,
    return_focus:Option<&'static str>,
}

impl Desk {
    pub(crate) fn show_audio_window(&mut self,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        let Some(audio)=&mut self.audio else {return Ok(());};
        if audio.window.is_some() {
            audio.refresh(self.c,cx);
            if self.automated {audio.now.status.probe("audio");}
            return Ok(());
        }
        let restoring = audio.mini;
        let main=w.window_handle().downcast::<Desk>().context("주 창을 찾을 수 없습니다.")?;
        let screen=cx.primary_display().context("사용 가능한 화면이 없습니다.")?.visible_bounds().size;
        let automated=self.automated;
        let [min_w, min_h] = crate::placement::VIEWER_MINIMUM.map(|i| i as f32);
        let width=if automated {1120.}else{(f32::from(screen.width)-64.).clamp(min_w,1320.)};
        let height=if automated {810.}else{(f32::from(screen.height)-80.).clamp(min_h,870.)};
        let c=self.c;
        let placeholder=self.placeholders.picture(false);
        let now=audio.now.clone();
        let id=now.id;
        let bounds=Bounds::centered(None,size(px(width),px(height)),cx);
        let options=crate::placement::apply(crate::placement::Role::Audio,WindowOptions {
            window_bounds:Some(WindowBounds::Windowed(bounds)),
            window_min_size:Some(size(px(min_w),px(min_h))),
            focus:!automated,
            inactive_frame_interval:if automated {None}else{WindowOptions::default().inactive_frame_interval},
            ..WindowOptions::default()
        },cx);
        audio.mini=false;
        let task=cx.open_window(crate::titlebar::options(options),move |w,cx|{
            crate::titlebar::init(w, &crate::interface::translated!("{} · 오디오북",now.details.title));
            cx.new(move |cx|{
                crate::placement::track(crate::placement::Role::Audio,w,cx);
                crate::keyboard::Hints::watch(w, cx, |s: &mut Panel| s.controls.hints());
                cx.observe_window_activation(w, |s: &mut Panel, w, cx| {
                    if !w.is_window_active() && s.choice.is_some() { s.close_choice(cx); }
                }).detach();
                let focus=cx.focus_handle();
                focus.focus(w,cx);
                let weak=cx.weak_entity();
                w.on_window_should_close(cx,move |w,cx|{
                    let _=weak.update(cx,|p:&mut Panel,cx|p.ask_close(w,cx));
                    false
                });
                Panel{confirming:false,return_focus:None,placeholder,cursor:now.playlist.index,player_cursor:None,now,c,sheet:Sheet::None,queue:Default::default(),
                    backdrop: Default::default(),list:Default::default(),
                    buttons: Default::default(),controls:Controls::default(),choice:None,queue_focus:cx.focus_handle().tab_stop(true),
                    select_search: Default::default(),
                    dialog_focus:cx.focus_handle().tab_stop(true),page:ScrollHandle::new(),scrollbar:None,mark_focus:None,removed_mark:None,
                    settings:ScrollHandle::new(),drag:None,main,focus}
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
                    if restoring { a.mini=true; } else { s.stop_audio(w,cx); }
                    s.message("오디오북 창을 열지 못했습니다.",cx);
                    if automated {println!("BM {{\"stage\":\"failed\",\"step\":\"audio-window\"}}");}
                    return;
                };
                a.window=Some(handle);
                cx.notify();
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
    pub(super) fn active_list(&self) -> &UniformListScrollHandle {
        if self.sheet == Sheet::List { &self.list } else { &self.queue }
    }

    pub(super) fn sync(&mut self,now:Now,c:Colors,w:&mut Window,cx:&mut Context<Self>) {
        if self.now.id!=now.id {
            self.backdrop.clear(w, cx);
            self.buttons = Default::default();
            self.sheet=Sheet::None;
            self.removed_mark = None;
            self.return_focus=None;
            self.choice=None;
            self.scrollbar=None;
            self.focus.focus(w,cx);
            self.drag=None;
            self.settings = ScrollHandle::new();
        }
        if self.now.id!=now.id || !Arc::ptr_eq(&self.now.playlist.queue,&now.playlist.queue) {
            self.cursor=now.playlist.index;
            self.player_cursor = None;
            self.reveal_track(&self.queue, w, cx);
            if self.sheet == Sheet::List { self.reveal_track(&self.list, w, cx); }
        }
        if self.now.id!=now.id || self.now.details.title!=now.details.title {
            w.set_window_title(&crate::interface::translated!("{} · 오디오북",now.details.title));
        }
        if self.sheet == Sheet::Bookmarks && let Some(i) = self.mark_focus {
            if now.status.marks.is_empty() {
                self.mark_focus = None;
                self.return_focus = Some("add-mark");
            } else {
                self.mark_focus = Some(i.min(now.status.marks.len()*2 - 1));
            }
        }
        self.c=c;
        self.now=now;
        cx.notify();
    }

    fn ask_close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.confirming { return; }
        let Some(result) = crate::popup::choice(w, crate::interface::tr("오디오북"),
            crate::interface::tr("미니플레이어로 전환 하시겠습니까?"), None, &["취소", "전환", "닫기"], cx) else { return; };
        self.confirming = true;
        let id = self.now.id;
        cx.spawn_in(w, async move |panel, cx| {
            let answer = result.await;
            let _ = panel.update(cx, |s, cx| {
                s.confirming = false;
                if s.now.id != id { return; }
                match answer {
                    1 => s.request(Action::Transfer, cx),
                    2 => s.request(Action::Close, cx),
                    _ => {}
                }
            });
        }).detach();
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
                    Action::Transfer=>d.transfer_audio(w,cx),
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
                let previous = self.sheet;
                self.buttons = Default::default();
                self.sheet=if self.sheet==sheet {Sheet::None}else{sheet};
                self.choice=None;
                self.scrollbar=None;
                self.mark_focus=None;
                self.removed_mark = None;
                if previous == Sheet::List {
                    self.cursor = self.player_cursor.take().unwrap_or(self.now.playlist.index);
                }
                self.focus.focus(w,cx);
                let target = if self.sheet!=Sheet::None {"close-sheet"} else {
                    match previous {
                        Sheet::List => "playlist",
                        Sheet::Info => "info",
                        Sheet::Bookmarks => "bookmarks",
                        _ => "settings",
                    }
                };
                self.return_focus = Some(target);
                self.settings = ScrollHandle::new();
                if self.sheet==Sheet::List {
                    self.player_cursor = Some(self.cursor);
                    self.cursor = self.now.playlist.index;
                    self.list = UniformListScrollHandle::default();
                    self.list.scroll_to_item(self.cursor, ScrollStrategy::Nearest);
                }
            }
            Action::Choose(choice) => self.toggle_choice(choice, w, cx),
            Action::Apply(choice, i) => {
                self.close_choice(cx);
                self.controls.focus(choice.name(), w, cx);
                if choice.index(self.now.status.prefs) != i {
                    self.act(Action::Send(choice.command(i)), w, cx);
                }
            }
            Action::Close=>self.ask_close(w,cx),
            Action::Full=>w.toggle_fullscreen(),
            Action::Timer(n)=>self.act(Action::Send(Command::Sleep(Sleep::timer(n,Instant::now()))),w,cx),
            Action::Send(command)=>{
                if self.now.busy {return;}
                if self.now.commands.try_send(command).is_err() {
                    self.now.error=Some("재생 작업을 확인하세요.".into());
                } else if self.sheet == Sheet::Bookmarks && let Command::Delete(time) = command {
                    // A removed button must not hand Enter to the next delete button.
                    self.mark_focus = None;
                    self.removed_mark = Some(time);
                    self.focus.focus(w, cx);
                }
            }
            Action::Open(i) if i==self.now.playlist.index=>{},
            _=>self.request(action,cx),
        }
        cx.notify();
    }

    pub(super) fn shortcut(&self,key:&str,repeat:bool)->Option<Action> {
        if key=="escape" {
            return Some(if self.sheet==Sheet::None {Action::Close}else{Action::Sheet(Sheet::None)});
        }
        if self.sheet != Sheet::None { return None; }
        self.playback_shortcut(key, repeat)
    }

    pub(super) fn playback_shortcut(&self, key: &str, repeat: bool) -> Option<Action> {
        if self.drag.is_some() { return None; }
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
        if self.now.reading_details && key != "escape" && !((m.platform || m.control) && key == "w") {
            cx.stop_propagation();
            return;
        }
        if !m.platform && !m.control && (self.choice_key(e, w, cx) || !m.alt && self.control_key(e, w, cx)) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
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
        let _fonts = crate::interface::window_fonts();
        let size=crate::titlebar::viewport(w);
        self.buttons.advance(w, cx);
        let options = self.choice_view(w, cx);
        let mut controls = std::mem::take(&mut self.controls);
        controls.remember_focus(w, cx);
        let mut body = controls.render(self.c.accent, || self.body(f32::from(size.width),f32::from(size.height),w,cx));
        if let Some(options) = options {
            body = body.child(options);
        } else if w.last_input_was_keyboard() && let Some((rect, text))=controls.hint(w) {
            body=body.child(gpui::deferred(crate::style::placed_tooltip(rect, text, self.c, w)));
        }
        self.controls=controls;
        if let Some(target) = self.return_focus.take() {
            let sheet = self.sheet;
            cx.on_next_frame(w, move |s, w, cx| {
                if s.sheet == sheet { s.controls.focus(target, w, cx); }
            });
        }
        let content = body.track_focus(&self.focus)
            .capture_any_mouse_down(cx.listener(|s, e: &MouseDownEvent, w, cx| {
                s.removed_mark = None;
                // A click inside an already focused listbox keeps its keyboard outline.
                let in_list = s.queue_focus.is_focused(w) && matches!(s.sheet, Sheet::None | Sheet::List) && {
                    let scroll = &s.active_list().0.borrow().base_handle;
                    let mut area = scroll.bounds();
                    if scroll.max_offset().y > px(0.) { area.size.width += px(10.); }
                    area.contains(&e.position)
                };
                if !in_list && s.controls.clear_keyboard_focus() { cx.notify(); }
            }))
            .capture_key_down(cx.listener(|s, _, w, cx| s.controls.hints().dismiss(w, cx)))
            .on_scroll(cx.listener(|s, _, w, cx| {
                s.controls.hints().dismiss(w, cx);
                if s.active_choice().is_some() { cx.notify(); }
            }))
            .on_key_down(cx.listener(Self::key))
            // The modal and its scrollbar occlude the player. Follow an active
            // drag in capture phase until release, including outside the sheet.
            .when(self.drag.is_some() || self.scrollbar.is_some(), |node| {
                let listener = cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left) { s.scrub(e.position, false, cx); }
                });
                node.child(canvas(|_, _, _| (), move |_, _, w, _| {
                    w.on_mouse_event(move |e, phase, w, cx| {
                        if phase == DispatchPhase::Capture { listener(e, w, cx); }
                    });
                }).absolute().size_0())
            })
            .on_mouse_up(MouseButton::Left,cx.listener(|s,e:&MouseUpEvent,_,cx|s.scrub(e.position,true,cx)))
            .on_mouse_up_out(MouseButton::Left,cx.listener(|s,e:&MouseUpEvent,_,cx|s.scrub(e.position,true,cx)));
        crate::titlebar::frame(w, content)
    }
}

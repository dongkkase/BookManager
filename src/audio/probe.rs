//! Commands accepted only by the isolated desktop test build.
use super::*;
use super::window::{Action,Panel,Sheet};

impl Desk {
    pub(crate) fn audio_check(&mut self,op:&str,cx:&mut Context<Self>) {
        let Some(a)=self.audio.as_ref().filter(|_|self.automated) else {return;};
        let Some(handle)=a.window else {return;};
        let _=handle.update(cx,|panel,w,cx|{
            let cmd=op.trim_start_matches("audio-");
            let number=cmd.split('-').next_back().and_then(|n|n.parse::<usize>().ok()).unwrap_or(0);
            let action=match cmd {
                "motion-full" | "motion-reduced" => {
                    cx.set_global(if cmd == "motion-full" { settings::Motion::Full } else { settings::Motion::Reduced });
                    None
                }
                "click-position" | "click-volume" | "click-settings-volume" | "click-continuous" => {
                    let at = panel.controls.bounds(&cmd[6..]).expect("visible audio control").center();
                    w.on_next_frame(move |w, cx| {
                        crate::runcheck::click_at(at.x.into(), at.y.into(), 1, Default::default(), w, cx);
                    });
                    return;
                }
                "hold-volume" | "move-volume" | "release-volume" |
                "hold-position" | "move-position" | "release-position" => {
                    use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
                    let (phase, name) = cmd.split_once('-').unwrap();
                    let bounds = panel.controls.bounds(name).expect("visible slider");
                    let x = bounds.left() + px(7.) + (bounds.size.width - px(14.)) * match phase {
                        "hold" => 0.25, "move" => 0.75, _ => 0.4,
                    };
                    let position = point(x, bounds.center().y);
                    let button = MouseButton::Left;
                    let input = match phase {
                        "hold" => PlatformInput::MouseDown(MouseDownEvent {
                            position, button, modifiers: Default::default(), click_count: 1, first_mouse: false,
                        }),
                        "move" => PlatformInput::MouseMove(MouseMoveEvent {
                            position, pressed_button: Some(button), ..Default::default()
                        }),
                        _ => PlatformInput::MouseUp(MouseUpEvent {
                            position, button, modifiers: Default::default(), click_count: 1,
                        }),
                    };
                    w.on_next_frame(move |w, cx| { w.dispatch_event(input, cx); });
                    if phase == "release" { return; }
                    None
                }
                _ if cmd.starts_with("over-") => {
                    let position = match &cmd[5..] {
                        "none" => point(px(4.), crate::titlebar::height(w) + px(64.)),
                        "minutes" => panel.controls.indexed_bounds("timer", 2).expect("timer option").center(),
                        name => panel.controls.bounds(name).expect("visible audio control").center(),
                    };
                    w.on_next_frame(move |w, cx| {
                        w.dispatch_event(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position, ..Default::default()
                        }), cx);
                    });
                    None
                }
                "compact" | "wide" => {
                    let (x, y) = if cmd == "compact" { (820., 580.) } else { (1320., 870.) };
                    crate::runcheck::resize_workspace(w, x, y);
                    None
                }
                _ if cmd.starts_with("ui-") => {
                    let key = &cmd[3..];
                    let active = panel.controls.current(w).map(|(name, _)| name).unwrap_or_default();
                    let select = matches!(active, "skip-back" | "skip-front" | "rate");
                    let activation = matches!(key, "enter" | "space");
                    let movement = matches!(key, "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown");
                    let queue = panel.queue_focus.is_focused(w) && panel.sheet != Sheet::Bookmarks;
                    let safe = matches!(key, "tab" | "shift-tab")
                        || key == "escape" && (panel.choice.is_some() || panel.sheet != Sheet::None)
                        || activation && (select || queue || matches!(active, "close-sheet" | "continuous" | "settings"
                            | "playlist" | "bookmarks" | "info" | "add-mark" | "timer"))
                        || movement && (queue || select || matches!(active, "position" | "settings-volume" | "volume")
                            || panel.sheet != Sheet::None);
                    if !safe { println!("BM {}",json!({"stage":op,"error":true})); return; }
                    let ack = (activation && (panel.choice.is_some() || matches!(active, "continuous" | "add-mark" | "timer")
                        || queue && panel.cursor != panel.now.playlist.index))
                        || movement && panel.choice.is_none() && (select || matches!(active, "position" | "settings-volume" | "volume"))
                        || key.ends_with("tab") && panel.choice.is_some();
                    let key = ["enter", "space", "escape", "tab", "shift-tab", "up", "down", "left", "right", "home", "end", "pageup", "pagedown"]
                        .into_iter().find(|&k| k == key).unwrap();
                    let key = gpui::Keystroke::parse(key).unwrap();
                    w.defer(cx, move |w, cx| {
                        w.dispatch_event(gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
                            keystroke: key.clone(), is_held: false, prefer_character_input: false,
                        }), cx);
                        w.dispatch_event(gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: key }), cx);
                    });
                    if ack { return; }
                    None
                }
                "list"=>Some(Action::Sheet(Sheet::List)),
                "marks"=>Some(Action::Sheet(Sheet::Bookmarks)),
                "settings"=>Some(Action::Sheet(Sheet::Settings)),
                "info"=>Some(Action::Sheet(Sheet::Info)),
                "end"=>Some(Action::Send(Command::Sleep(Sleep::End))),
                "off"=>Some(Action::Send(Command::Sleep(Sleep::Off))),
                "continuous"=>Some(Action::Send(Command::Continuous)),
                _ if cmd.starts_with("timer-")=>Some(Action::Timer(number as u8)),
                _ if cmd.starts_with("skip-back-")=>Some(Action::Send(Command::Interval(false,number as u8))),
                _ if cmd.starts_with("skip-ahead-")=>Some(Action::Send(Command::Interval(true,number as u8))),
                _ if cmd.starts_with("rate-")=>Some(Action::Send(Command::Rate(number))),
                _ if cmd.starts_with("track-") && number<panel.now.playlist.queue.len()=>Some(Action::Open(number)),
                _ if cmd.starts_with("advance-")=>Some(Action::Send(Command::Advance(number as u32))),
                _ if cmd.starts_with("ms-")=>Some(Action::Send(Command::Seek(number as f64/1000.))),
                _ if cmd.starts_with("jump-")=>panel.now.status.marks.get(number).map(|t|Action::Send(Command::Seek(*t))),
                _ if cmd.starts_with("remove-")=>panel.now.status.marks.get(number).map(|t|Action::Send(Command::Delete(*t))),
                _ if cmd.starts_with("key-")=>panel.shortcut(&cmd[4..],false),
                _=>None,
            };
            if let Some(mode)=action {
                let expected=match mode {
                    Action::Adjacent(delta)=>panel.now.playlist.adjacent(delta).is_some(),
                    Action::Open(i)=>panel.now.playlist.index!=i,
                    Action::Timer(_)|Action::Send(_)=>true,
                    _=>false,
                };
                panel.act(mode,w,cx);
                if expected {return;}
            }
            let op=op.to_owned();
            cx.notify();
            cx.on_next_frame(w,move|s,w,cx|s.after_frame(op,Instant::now(),w,cx));
        });
    }
}

impl Panel {
    fn after_frame(&self,op:String,start:Instant,w:&mut Window,cx:&mut Context<Self>) {
        cx.notify();
        cx.on_next_frame(w,move|s,w,cx|{
            let list=&s.now.playlist;
            let details=&s.now.details;
            if ((!list.ready || details.version.is_none() || op.starts_with("audio-still") && s.buttons.running())
                && start.elapsed()<Duration::from_secs(4)) || start.elapsed()<Duration::from_millis(70) {
                s.after_frame(op,start,w,cx);
                return;
            }
            if let Some(folder)=std::env::var_os("BM_GPUI_PICTURES")
                && op.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-')
                && op.len()<=64 {
                let target=PathBuf::from(folder).join(format!("{op}.png"));
                if !target.exists() && !target.is_symlink() && let Ok(picture)=w.render_to_image() {
                    let _=picture.save(target);
                }
            }
            let status=&s.now.status;
            let rect = |name| s.controls.bounds(name).map(|r| [
                f32::from(r.left()), f32::from(r.top()), f32::from(r.size.width), f32::from(r.size.height),
            ]);
            println!("BM {}",json!({"stage":op,"tracks":list.queue.len(),"index":list.index,"list":list.ready,
                "motion":s.buttons.running(), "toggleRect":rect("toggle"), "seekRect":rect("position"), "dragging":s.drag.is_some(),
                "field":s.controls.current(w).map(|(n,_)|n).or_else(||s.queue_focus.is_focused(w).then_some("queue"))
                    .or_else(||s.dialog_focus.is_focused(w).then_some("dialog")),
                "scroll":f32::from(-s.settings.offset().y), "maxScroll":f32::from(s.settings.max_offset().y), "markFocus":s.mark_focus,
                "slot":s.choice.map(|(_,i)|i),"cursor":s.cursor,"timer":s.controls.index(w),
                "offset":f32::from(s.settings.offset().y),"queueOffset":f32::from(s.list.0.borrow().base_handle.offset().y),
                "bookmarks":status.marks.as_ref(),"position":status.position,"volume":status.prefs.volume,
                "duration":status.duration,"paused":!status.playing,"sheet":s.sheet!=Sheet::None,"codec":details.fields.contains_key("codec"),
                "info":details.version.is_some(),"cover":details.artwork.is_some(),"seconds":status.sleep.remaining(Instant::now())}));
        });
    }
}

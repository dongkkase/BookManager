//! Commands accepted only by the isolated desktop test build.
use super::*;
use super::window::{Action,Panel,Sheet};

#[derive(Default)]
struct Opening(Option<[f32; 4]>);
impl Global for Opening {}

pub(super) fn measure_loading(children: Vec<Bounds<Pixels>>, w: &mut Window, cx: &mut App) {
    if let [image, message] = children.as_slice() {
        cx.default_global::<Opening>().0 = Some([image.size.width, image.size.height,
            image.top() - crate::titlebar::height(w), message.top() - image.bottom()].map(f32::from));
    }
}

impl Desk {
    pub(crate) fn audio_check(&mut self,op:&str,cx:&mut Context<Self>) {
        let Some(a)=self.audio.as_ref().filter(|_|self.automated) else {return;};
        let Some(handle)=a.window else {return;};
        let _=handle.update(cx,|panel,w,cx|{
            let cmd=op.trim_start_matches("audio-");
            if !cmd.starts_with("still") { cx.default_global::<crate::style::scroll::Samples>().0.clear(); }
            let number=cmd.split('-').next_back().and_then(|n|n.parse::<usize>().ok()).unwrap_or(0);
            let action=match cmd {
                "loading" | "loaded" => {
                    cx.default_global::<Opening>().0 = None;
                    panel.now.reading_details = cmd == "loading";
                    None
                }
                "press-outside" | "release-outside" | "release-inside" => {
                    let position = if cmd == "release-inside" {
                        panel.controls.bounds("close-sheet").unwrap().center() - point(px(75.), px(0.))
                    } else {
                        point(px(10.), crate::titlebar::height(w) + px(10.))
                    };
                    let button = MouseButton::Left;
                    let event = if cmd == "press-outside" {
                        PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() })
                    } else {
                        PlatformInput::MouseUp(MouseUpEvent { position, button, modifiers: Default::default(), click_count: 1 })
                    };
                    w.on_next_frame(move |w, cx| { w.dispatch_event(event, cx); });
                    None
                }
                "motion-full" | "motion-reduced" => {
                    cx.set_global(if cmd == "motion-full" { settings::Motion::Full } else { settings::Motion::Reduced });
                    None
                }
                "over-option-last" | "click-option-first" => {
                    let Some(choice) = panel.choice.as_ref() else {
                        println!("BM {}", json!({"stage":op,"error":true}));
                        return;
                    };
                    let click = cmd == "click-option-first";
                    let at = choice.option_point(w, !click);
                    let changed = panel.active_choice().is_some_and(|(field, _)| field.index(panel.now.status.prefs) != 0);
                    w.on_next_frame(move |w, cx| {
                        if click {
                            crate::runcheck::click_at(at.x.into(), at.y.into(), 1, Default::default(), w, cx);
                        } else {
                            w.dispatch_event(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position: at, ..Default::default()
                            }), cx);
                        }
                    });
                    if click && changed { return; }
                    None
                }
                "focus-rate" => {
                    panel.controls.focus("rate", w, cx);
                    None
                }
                "click-back-label" | "click-front-label" | "click-rate-label" | "click-volume-label" | "click-continuous-label" |
                "click-skip-back" | "click-skip-front" | "click-rate" => {
                    let field = match cmd {
                        "click-back-label" => "skip-back",
                        "click-front-label" => "skip-front",
                        "click-rate-label" => "rate",
                        "click-volume-label" => "settings-volume",
                        "click-continuous-label" => "continuous",
                        _ => &cmd[6..],
                    };
                    let mut at = panel.controls.bounds(field).expect("visible audio control").center();
                    if cmd.ends_with("-label") { at.x -= px(172.); }
                    w.on_next_frame(move |w, cx| {
                        crate::runcheck::click_at(at.x.into(), at.y.into(), 1, Default::default(), w, cx);
                    });
                    if field == "continuous" { return; }
                    None
                }
                "click-position" | "click-volume" | "click-settings-volume" | "click-continuous" => {
                    let at = panel.controls.bounds(&cmd[6..]).expect("visible audio control").center();
                    w.on_next_frame(move |w, cx| {
                        crate::runcheck::click_at(at.x.into(), at.y.into(), 1, Default::default(), w, cx);
                    });
                    return;
                }
                "hold-settings-volume" | "move-settings-volume" | "release-settings-volume" |
                "hold-volume" | "move-volume" | "release-volume" |
                "hold-position" | "move-position" | "release-position" => {
                    use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
                    let (phase, name) = cmd.split_once('-').unwrap();
                    let bounds = panel.controls.bounds(name).expect("visible slider");
                    let radius = px(if name == "settings-volume" { 7.5 } else { 7. });
                    let x = bounds.left() + radius + (bounds.size.width - radius * 2.) * match phase {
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
                _ if cmd.starts_with("bar-") => {
                    use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
                    let scroll = &panel.active_list().0.borrow().base_handle;
                    let bounds = scroll.bounds();
                    assert!(scroll.max_offset().y > px(0.) && px(number as f32) < bounds.size.height);
                    let position = point(bounds.right() + px(5.), bounds.top() + px(number as f32));
                    let button = MouseButton::Left;
                    let phase = cmd[4..].split('-').next().unwrap();
                    let input = match phase {
                        "hold" => PlatformInput::MouseDown(MouseDownEvent {
                            position, button, modifiers: Default::default(), click_count: 1, first_mouse: false,
                        }),
                        "release" => PlatformInput::MouseUp(MouseUpEvent {
                            position, button, modifiers: Default::default(), click_count: 1,
                        }),
                        "hover" | "drag" => PlatformInput::MouseMove(MouseMoveEvent {
                            position, pressed_button: (phase == "drag").then_some(button), ..Default::default()
                        }),
                        _ => panic!("unexpected audio scrollbar gesture"),
                    };
                    w.on_next_frame(move |w, cx| { w.dispatch_event(input, cx); });
                    None
                }
                "over-current" | "click-current" => {
                    let scroll = &panel.active_list().0.borrow().base_handle;
                    let bounds = scroll.bounds();
                    let y = bounds.top() + scroll.offset().y + px(44. * panel.now.playlist.index as f32 + 22.);
                    let position = point(bounds.center().x, y);
                    assert!(bounds.contains(&position), "current audio row is not visible");
                    let click = cmd == "click-current";
                    w.on_next_frame(move |w, cx| {
                        if click {
                            crate::runcheck::click_at(position.x.into(), position.y.into(), 1, Default::default(), w, cx);
                        } else {
                            w.dispatch_event(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position, ..Default::default()
                            }), cx);
                        }
                    });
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
                _ if cmd.starts_with("size-") => {
                    if let Some((width, height)) = cmd[5..].split_once('x')
                        && let (Ok(x @ 820..=1920), Ok(y @ 560..=1080)) = (width.parse::<u16>(), height.parse::<u16>()) {
                        crate::runcheck::resize_workspace(w, f32::from(x), f32::from(y));
                    }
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
                    let field = controls::Choice::from_control(active);
                    let select = field.is_some();
                    let activation = matches!(key, "enter" | "space");
                    let movement = matches!(key, "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown");
                    let queue = panel.queue_focus.is_focused(w) && panel.sheet != Sheet::Bookmarks;
                    let playback = queue && matches!(key, "left" | "right" | "m" | "b");
                    let mark = panel.queue_focus.is_focused(w) && panel.sheet == Sheet::Bookmarks
                        && panel.mark_focus.is_some_and(|i| i / 2 < panel.now.status.marks.len());
                    let opened = panel.active_choice();
                    let safe = playback || matches!(key, "tab" | "shift-tab")
                        || key == "escape" && (opened.is_some() || panel.sheet != Sheet::None)
                        || key == "f4" && select
                        || opened.is_some() && key == "alt-up"
                        || select && matches!(key, "3" | "6" | "1" | "2" | "5" | "7" | ".")
                        || activation && (select || queue || mark || panel.removed_mark.is_some() || matches!(active, "close-sheet" | "continuous" | "settings"
                            | "playlist" | "bookmarks" | "info" | "add-mark" | "timer"))
                        || movement && (queue || select || matches!(active, "position" | "settings-volume" | "volume")
                            || panel.sheet != Sheet::None);
                    if !safe { println!("BM {}",json!({"stage":op,"error":true})); return; }
                    let key = ["enter", "space", "escape", "tab", "shift-tab", "up", "down", "left", "right", "home", "end", "m", "b",
                        "pageup", "pagedown", "f4", "alt-up", "3", "6", "1", "2", "5", "7", "."]
                        .into_iter().find(|&k| k == key).unwrap();
                    let key = gpui::Keystroke::parse(key).unwrap();
                    let event = gpui::KeyDownEvent { keystroke: key.clone(), is_held: false, prefer_character_input: false };
                    // Only a changed value will receive an asynchronous transport response.
                    let typed = opened.is_none() && field.is_some_and(|field| {
                        let current = field.index(panel.now.status.prefs);
                        panel.select_search.clone().typed(&event, w, cx)
                            .and_then(|p| p.find(field.len(), Some(current), |i| field.label(i)))
                            .is_some_and(|i| current != i)
                    });
                    let changed = opened.is_some_and(|(field, i)| field.index(panel.now.status.prefs) != i);
                    let ack = playback || typed || (activation && (mark || changed || matches!(active, "continuous" | "add-mark" | "timer")
                        || queue && panel.cursor != panel.now.playlist.index))
                        || movement && opened.is_none() && matches!(active, "position" | "settings-volume" | "volume");
                    w.defer(cx, move |w, cx| {
                        w.dispatch_event(gpui::PlatformInput::KeyDown(event), cx);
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
            let moving = s.buttons.running() || s.choice.as_ref().is_some_and(|p| p.motion.running());
            if ((!list.ready || details.version.is_none() || crate::style::scroll::moving(cx)
                || op.starts_with("audio-still") && moving)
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
                "opening":cx.default_global::<Opening>().0,
                "motion":moving, "toggleRect":rect("toggle"), "seekRect":rect("position"), "dragging":s.drag.is_some(),
                "field":s.controls.current(w).map(|(n,_)|n).or_else(||s.queue_focus.is_focused(w).then_some("queue"))
                    .or_else(||s.dialog_focus.is_focused(w).then_some("dialog")),
                "scroll":f32::from(-s.settings.offset().y), "maxScroll":f32::from(s.settings.max_offset().y), "markFocus":s.mark_focus,
                "slot":s.active_choice().map(|(_,i)|i),"cursor":s.cursor,"timer":s.controls.index(w),
                "scrollFrames":cx.default_global::<crate::style::scroll::Samples>().0,
                "playerQueueOffset": f32::from(s.queue.0.borrow().base_handle.offset().y),
                "playerQueueBounds": {
                    "top": f32::from(s.queue.0.borrow().base_handle.bounds().top()) - f32::from(crate::titlebar::height(w)),
                    "height": f32::from(s.queue.0.borrow().base_handle.bounds().size.height),
                },
                "playerMaxScroll": f32::from(s.page.max_offset().y),
                "back":status.prefs.back,"forward":status.prefs.forward,"rate":SPEEDS[status.prefs.speed],
                "continuous":status.prefs.continuous,
                "offset":f32::from(s.settings.offset().y),"queueOffset":f32::from(s.list.0.borrow().base_handle.offset().y),
                "bookmarks":status.marks.as_ref(),"position":status.position,"volume":status.prefs.volume,"muted":status.muted,
                "duration":status.duration,"paused":!status.playing,"sheet":s.sheet!=Sheet::None,"codec":details.fields.contains_key("codec"),
                "info":details.version.is_some(),"cover":details.artwork.is_some(),"seconds":status.sleep.remaining(Instant::now())}));
        });
    }
}

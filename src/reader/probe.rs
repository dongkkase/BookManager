//! The in-process checks use the same navigation actions as the toolbar. Only
//! anonymous counts, viewport geometry and timestamps are emitted.
use super::*;
use super::input::Action;
use std::io::Write;

pub(super) struct Check {
    stage:String,
    waiting:bool,
    since:Instant,
    #[cfg(feature = "visual-checks")]
    fullscreen_requests: usize,
    #[cfg(feature = "visual-checks")]
    pub(super) turn_clip: std::rc::Rc<Cell<[f32; 2]>>,
    #[cfg(feature = "visual-checks")]
    pub(super) opening: std::rc::Rc<Cell<Option<[f32; 4]>>>,
}

impl Check {
    // Observe the OS request without moving an automated test window to a new desktop.
    #[cfg(feature = "visual-checks")]
    pub(super) fn record_fullscreen(&mut self) -> bool {
        if !self.stage.starts_with("viewer-middle-") { return false; }
        self.fullscreen_requests += 1;
        true
    }

    pub(super) fn pointer_release(&self) -> bool {
        cfg!(feature = "visual-checks") && (self.stage.starts_with("viewer-pointer-click-")
            || self.stage.starts_with("viewer-pointer-release-"))
    }

    pub(super) fn pointer_drag(&self) -> bool {
        cfg!(feature = "visual-checks") && self.stage.starts_with("viewer-pointer-drag-")
    }

    fn pending_content(&self, reader: &Reader) -> bool {
        // A page-turn hint can expire between two otherwise identical
        // renderer checks. The notice timer schedules a redraw on dismissal.
        if self.stage.starts_with("snapshot-") && reader.notice.is_some() {
            return true;
        }
        // Space can start loading an illustration after the first layout.
        if reader.initial_render.is_some() || reader.interaction.photo.as_ref().is_some_and(|p| p.picture.is_none()) {
            return true;
        }
        let allow_hold = self.stage.starts_with("hold-") || self.stage.starts_with("snapshot-");
        !reader.pending.is_empty() || reader.animation.as_ref().is_some_and(|a| {
            !allow_hold || !a.holding || !reader.ready(a.target) || !matches!(a.effect, Effect::Page | Effect::Fade)
        })
    }

    fn transitioning(&self, _reader: &Reader, _cx: &gpui::App) -> bool {
        #[cfg(feature = "visual-checks")]
        {
            let motion = &_reader.chrome_motion;
            (self.stage == "viewer-setting-preview"
                && matches!(&_reader.drag, Some(Drag::Setting(change)) if change.option.read(&_reader.prefs) != change.value))
                || crate::style::scroll::moving(_cx) || motion.lookup.running()
                || _reader.voice.dropdown.as_ref().is_some_and(|p| p.motion.running())
                || _reader.scroller.menu.as_ref().is_some_and(|p| p.motion.running())
                || _reader.soundtrack.transitioning()
                || (self.stage.starts_with("snapshot-") || self.stage.starts_with("viewer-"))
                    && (motion.side.running() || motion.settings_slide.running() || motion.slide.running()
                        || motion.menus.running() || motion.buttons.running()
                        || motion.tray.as_ref().is_some_and(|(s, f)| s.running() || f.running()))
        }
        #[cfg(not(feature = "visual-checks"))]
        false
    }

    pub(super) fn new(stage:&str)->Self {
        Self {
            stage: stage.into(), waiting: false, since: Instant::now(),
            #[cfg(feature = "visual-checks")]
            fullscreen_requests: 0,
            #[cfg(feature = "visual-checks")]
            turn_clip: Default::default(),
            #[cfg(feature = "visual-checks")]
            opening: Default::default(),
        }
    }
}

pub(super) fn notify(value:Value) {
    println!("BM {value}");
    let _=std::io::stdout().flush();
}

#[cfg(feature = "visual-checks")]
fn book_gesture(w: &mut Window, x: f32, y: f32, button: gpui::MouseButton, wheel: f32) {
    use gpui::{MouseDownEvent, MouseUpEvent, PlatformInput, ScrollDelta, ScrollEvent};
    let position = point(px(x), px(y));
    w.on_next_frame(move |w, cx| {
        w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
            position, button, modifiers: Default::default(), click_count: 1, first_mouse: false,
        }), cx);
        if wheel != 0. {
            w.dispatch_event(PlatformInput::Scroll(ScrollEvent {
                position, delta: ScrollDelta::Pixels(point(px(0.), px(wheel))), ..Default::default()
            }), cx);
        }
        w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
            position, button, modifiers: Default::default(), click_count: 1,
        }), cx);
    });
}

impl Reader {
    pub(super) fn probe_command(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        if !self.automated {return;}
        self.check=Some(Check::new(op));
        let action=match op {
            #[cfg(feature="visual-checks")]
            _ if op.starts_with("viewer-key-") => {
                let key = &op["viewer-key-".len()..];
                let button = self.controls.current(w).is_some_and(|(id, _)| matches!(id,
                    "dismiss" | "close-editor" | "lookup-go" | "help" | "help-tab" | "find" | "nav-tab" | "nav-entry" | "remove" | "mark" | "close-panel" | "setting-mode" | "background-kind" | "background" | "theme" | "turn" | "paper-select"
                    | "paper" | "font-select" | "typeface" | "reset-zoom" | "settings" | "bookmark" | "bookmark-menu" | "remove-bookmark" | "comic-single" | "zoom-menu" | "collapse"
                    | "epub-link" | "epub-site" | "epub-toggle" | "epub-sound" | "site-open" | "site-cancel"
                    | "epub-audio" | "cue-play" | "cue-pick" | "cue-auto" | "cue-mute" | "audio-close"
                    | "epub-illustration" | "epub-photo-close" | "epub-photo-fit" | "epub-photo-minus" | "epub-photo-plus"
                    | "role-field" | "role-adv" | "role-on" | "role-clear" | "style-reset" | "effects" | "fx-soften"
                    | "speech" | "tts-rate" | "tts-voices" | "tts-auto" | "tts-close" | "voice-select" | "voice-manage" | "tts-styles"
                    | "scroll-method" | "scroll-field" | "toolbar-auto" | "settings-auto" | "direction" | "arrow-keys"
                    | "read_mode_scroll"
                    | "first" | "prev" | "next" | "last" | "tray" | "tray-first" | "tray-prev" | "tray-next" | "tray-last")
                    || id == "selection-action" && self.controls.index(w).is_some_and(|i| i >= 2)
                    || id == "lookup-choice" && self.panel == Panel::Selection(Lookup::Search) && self.controls.index(w) == Some(0));
                let submit = key == "enter" && self.panel.navigation()
                    && gpui::Focusable::focus_handle(&self.search, cx).is_focused(w);
                let removed = self.focus.is_focused(w)
                    && (self.sides.removed_row.is_some() || self.lookup.dismissed_choices.is_some());
                let allowed = ["tab", "shift-tab", "ctrl-f", "pageup", "pagedown", "right", "left", "up", "down",
                    "shift-up", "shift-down", "shift-pageup", "shift-pagedown",
                    "2", "ctrl-2", "alt-s", "7", "8", "9", "0", "-", "=", "l", "end", "home",
                    "escape", "enter", "space"];
                let select_keys = ["a", "t", "f4", "alt-up", "alt-down"].into_iter()
                    .filter(|_| self.controls.current(w).is_some_and(|(id, _)| matches!(id, "role-field" | "scroll-field" | "cue-pick")));
                if let Some(key) = allowed.into_iter().chain(select_keys).find(|&k| k == key)
                    && (key != "escape" || self.panel != Panel::None || self.voice.open || self.facing.menu.is_some() || self.soundtrack.menu
                        || self.interaction.modal() || self.scrolling() && (self.scroller.active_menu().is_some()
                            || self.scroller.editing.is_some() || self.scroller.auto))
                    && (!matches!(key, "enter" | "space") || button || submit || removed || self.panel == Panel::BookmarkEditor || key == "space" && !self.voice.open) {
                    if key == "escape" && self.interaction.photo.is_some() {
                        // Closing the window leaves no next frame to report the key.
                        cx.on_release(|reader, _| {
                            if let Some(check) = reader.check.take() {
                                notify(json!({"stage":check.stage,"closed":true,"page":reader.page}));
                            }
                        }).detach();
                    }
                    let key = gpui::Keystroke::parse(key).unwrap();
                    w.defer(cx, move |w, cx| {
                        w.dispatch_event(gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
                            keystroke: key.clone(), is_held: false, prefer_character_input: false,
                        }), cx);
                        w.dispatch_event(gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: key }), cx);
                    });
                } else {
                    self.check = None;
                    notify(json!({"stage":op,"error":true}));
                    return;
                }
                None
            }
            #[cfg(feature="visual-checks")]
            "viewer-chapters" => {
                let pages = self.count().max(1);
                self.meta.toc = (0..1720).map(|i| leaf::Chapter {
                    page: i * pages / 1720, title: format!("{}장", i + 1), depth: (i % 3) as u8,
                }).collect::<Vec<_>>().into();
                Some(Action::Panel(Panel::Contents))
            }
            #[cfg(feature="visual-checks")]
            "viewer-toc" => Some(Action::Panel(Panel::Contents)),
            #[cfg(feature="visual-checks")]
            "viewer-highlight-list" => Some(Action::Panel(Panel::Highlights)),
            #[cfg(feature="visual-checks")]
            "viewer-clear-search" => {
                let close = self.controls.bounds("close-panel").expect("navigation panel").center();
                let x = f32::from(close.x) - 38.;
                let y = f32::from(close.y) + 60.;
                w.on_next_frame(move |w, cx| crate::runcheck::click_at(x, y, 1, Default::default(), w, cx));
                None
            }
            #[cfg(feature="visual-checks")]
            _ if op.starts_with("viewer-pointer-") => {
                let mut parts = op["viewer-pointer-".len()..].split('-');
                let action = parts.next();
                if let (Some(x), Some(y)) = (parts.next().and_then(|s| s.parse::<u16>().ok()),
                    parts.next().and_then(|s| s.parse::<u16>().ok())) {
                    let (x, y) = (f32::from(x), self.titlebar + f32::from(y));
                    if action == Some("click") {
                        book_gesture(w, x, y, gpui::MouseButton::Left, 0.);
                    } else if let Some(wheel @ ("wheelup" | "wheeldown")) = action
                        && let Some(distance) = parts.next().and_then(|s| s.parse::<u16>().ok()) {
                        let delta = f32::from(distance) * if wheel == "wheelup" { 1. } else { -1. };
                        w.defer(cx, move |w, cx| {
                            w.dispatch_event(gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                                position: point(px(x), px(y)),
                                delta: gpui::ScrollDelta::Pixels(point(px(0.), px(delta))),
                                ..Default::default()
                            }), cx);
                        });
                    } else if let Some(action @ ("press" | "drag" | "release")) = action {
                        use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
                        let position = point(px(x), px(y));
                        let button = MouseButton::Left;
                        let event = match action {
                            "press" => PlatformInput::MouseDown(MouseDownEvent {
                                position, button, modifiers: Default::default(), click_count: 1, first_mouse: false,
                            }),
                            "drag" => PlatformInput::MouseMove(MouseMoveEvent {
                                position, pressed_button: Some(button), ..Default::default()
                            }),
                            _ => PlatformInput::MouseUp(MouseUpEvent {
                                position, button, modifiers: Default::default(), click_count: 1,
                            }),
                        };
                        w.on_next_frame(move |w, cx| { w.dispatch_event(event, cx); });
                    } else {
                        w.on_next_frame(move |w, cx| w.simulate_mouse_move(point(px(x), px(y)), cx));
                    }
                }
                None
            }
            #[cfg(feature="visual-checks")]
            _ if op.starts_with("viewer-over-") => {
                let center = match &op["viewer-over-".len()..] {
                    "none" => point(px(4.), px(self.titlebar + 64.)),
                    "underline" => self.controls.indexed_bounds("mark", crate::notes::UNDERLINE).expect("underline tool").center(),
                    "help-active" => self.controls.indexed_bounds("help-tab", 0).expect("first help topic").center(),
                    "help-other" => self.controls.indexed_bounds("help-tab", 1).expect("next help topic").center(),
                    "paper-other" => self.controls.indexed_bounds("paper", 3).expect("fourth paper option").center(),
                    "background-immersive" => self.controls.indexed_bounds("background-kind", 1).expect("immersive option").center(),
                    "background-white" => self.controls.indexed_bounds("background", 2).expect("white swatch").center(),
                    "font-other" => self.controls.indexed_bounds("typeface", 2).expect("second font").center(),
                    "fit-width" => self.controls.indexed_bounds("fit-mode", 0).expect("fit width option").center(),
                    "fit-page" => self.controls.indexed_bounds("fit-mode", 2).expect("fit page option").center(),
                    name => self.controls.bounds(name).expect("visible control").center(),
                };
                w.on_next_frame(move |w, cx| {
                    w.dispatch_event(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                        position: center, ..Default::default()
                    }), cx);
                });
                None
            }
            #[cfg(feature="visual-checks")]
            "viewer-setting-preview" => None,
            #[cfg(feature="visual-checks")]
            "viewer-show-font" | "viewer-show-scale" => {
                let handle = &self.sides.right;
                let target = if op == "viewer-show-scale" {
                    self.controls.indexed_bounds("type-range", 0).expect("text scale")
                } else {
                    self.controls.bounds("font-select").expect("font trigger")
                };
                handle.set_offset(point(px(0.), handle.offset().y + px(self.page_top_in_window() + (self.viewport.h - self.top()) * 0.5) - target.center().y));
                None
            }
            #[cfg(feature = "visual-checks")]
            "viewer-theme-sepia" => Some(Action::Theme(4)),
            #[cfg(feature = "visual-checks")]
            "viewer-query-blank" | "viewer-query-padded" | "viewer-query-other" | "viewer-query-title" => {
                let term = match op {
                    "viewer-query-padded" => " 이 ",
                    "viewer-query-other" => "다",
                    "viewer-query-title" => "제1장",
                    _ => "  ",
                };
                self.search.update(cx, |s, cx| s.set(term, w, cx));
                None
            }
            #[cfg(feature = "visual-checks")]
            "viewer-query" => {
                self.search.update(cx, |s, cx| s.set("이", w, cx));
                Some(Action::Find)
            }
            #[cfg(feature="visual-checks")]
            _ if op.starts_with("viewer-focus-") => {
                self.controls.focus(&op["viewer-focus-".len()..], w, cx);
                None
            }
            #[cfg(feature="visual-checks")]
            "reader-compact" | "reader-wide" => {
                let (width, height) = if op == "reader-compact" { (960., 720.) } else { (1750., 1050.) };
                crate::runcheck::resize_workspace(w, width, height);
                None
            }
            #[cfg(feature="visual-checks")]
            "resize-reader" if cx.try_global::<crate::placement::Positions>().is_some()=>{
                crate::runcheck::resize_workspace(w, 831., 575.);
                None
            }
            #[cfg(feature="visual-checks")]
            "position-preview"|"position-finish"|"position-left"|"position-end"=>{
                let (x,width)=self.slider_bounds();
                let left=op=="position-left" || op=="position-end";
                let position=point(px(if left {x-4.}else{x+width+12.}),px(self.titlebar+self.viewport.h-16.));
                if op=="position-preview" || op=="position-left" {
                    self.start_seek(x+width*0.5,w,cx);
                    self.mouse_move(&gpui::MouseMoveEvent{position,pressed_button:Some(gpui::MouseButton::Left),
                        ..Default::default()},w,cx);
                    // A second, unrelated pointer can hover over the background window.
                    w.defer(cx,|w,cx|w.simulate_mouse_move(point(px(120.),px(120.)),cx));
                } else {
                    self.mouse_up(&gpui::MouseUpEvent{position,button:gpui::MouseButton::Left,
                        click_count:1,modifiers:Default::default()},w,cx);
                }
                None
            }
            #[cfg(feature="visual-checks")]
            "position-g"|"position-enter"|"position-cancel"|"position-tab"=>{
                let key=match op {"position-g"=>"g","position-enter"=>"enter","position-tab"=>"tab",_=>"escape"};
                self.key(&gpui::KeyDownEvent{keystroke:gpui::Keystroke::parse(key).unwrap(),is_held:false,
                    prefer_character_input:false},w,cx);
                None
            }
            #[cfg(feature="visual-checks")]
            "position-input"|"position-zero"=>{
                let text=if op=="position-input" {"a3-"}else{"0"};
                self.page_input.update(cx,|f,cx|f.set(text,w,cx));
                None
            }
            #[cfg(feature="visual-checks")]
            "position-blur"=>{w.focus(&self.focus,cx);None}
            #[cfg(feature="visual-checks")]
            "position-vertical"|"position-horizontal"|"position-diagonal"|"position-scroll-end"=>{
                let (dx, dy) = match op {
                    "position-horizontal" => (23.5, 0.),
                    "position-vertical" => (0., -23.5),
                    "position-diagonal" => (80., -23.5),
                    _ => (0., -9999.),
                };
                self.move_strip(dx,dy);
                None
            }
            "next"|"curl-next"=>Some(Action::Move(1)),
            "previous"|"curl-previous"=>Some(Action::Move(-1)),
            "first"=>Some(Action::Page(0)),
            "last"=>Some(Action::Page(self.count().saturating_sub(1))),
            "spread"=>Some(Action::Mode(Flow::Spread)),
            "single"=>Some(Action::Mode(Flow::Single)),
            #[cfg(feature="visual-checks")]
            "speech-system" => {
                self.voice.voices = voice::system_voices(&mut String::new());
                None
            }
            #[cfg(feature="visual-checks")]
            "speech-fixture" => {
                self.voice.voices = (1..=10).map(|i| crate::narration::options::Voice {
                    id: format!("demo-voice-{i}"), lang: "ko-KR".into(), name: format!("음성 예시 {i}"),
                }).collect();
                None
            }
            #[cfg(feature="visual-checks")]
            "speech-import-invalid" | "speech-import-style" | "speech-import-long" | "speech-import-large"
                if self.panel == Panel::Speech && self.voice.sheet == voice::Sheet::Style && self.voice.advanced[0] => {
                // Exercise the real size limit and JSON reader without opening an OS file picker.
                let load = || -> Result<Arc<leaf::neural::Custom>> {
                    let dir = tempfile::tempdir()?;
                    let name = if op == "speech-import-long" { "BookManager - narration style 2026 test.json" }
                        else { "voice-example.json" };
                    let path = dir.path().join(name);
                    let bytes = match op {
                        "speech-import-invalid" => b"{}".to_vec(),
                        "speech-import-large" => vec![b' '; 1_048_577],
                        _ => serde_json::to_vec(&json!({
                            "style_ttl":{"dims":[1,50,256], "data":vec![0;12800]},
                            "style_dp":{"dims":[1,8,16], "data":vec![0;128]},
                        }))?,
                    };
                    std::fs::write(&path, bytes)?;
                    leaf::neural::Custom::read(&path)
                };
                if self.controls.current(w).is_some_and(|(id, _)| id == "role-import") {
                    w.focus(&self.focus, cx);
                }
                self.apply_imported_style(0, load(), cx);
                None
            }
            #[cfg(feature="visual-checks")]
            "speech-style" => {
                self.voice.available[2] = true;
                Some(Action::Voice(voice::Cmd::Pick(crate::narration::options::Engine::Supertonic, 0)))
            }
            "scroll"=>Some(Action::Mode(Flow::Scroll)),
            #[cfg(feature="visual-checks")]
            _ if op.starts_with("viewer-scroll-to-") => {
                if let Ok(top) = op["viewer-scroll-to-".len()..].parse::<u32>() {
                    self.reposition(top as f32 - self.scroll_position() as f32, 0., w, cx);
                }
                None
            }
            "scroll-by"=>{self.reposition(self.stage().h*0.55,0.,w,cx);None}
            "smooth"=>Some(Action::ScrollSet(scroll::Field::Behavior,1)),
            "instant"=>Some(Action::ScrollSet(scroll::Field::Behavior,0)),
            "auto-scroll"=>Some(Action::AutoScroll),
            #[cfg(feature="visual-checks")]
            "scroll-amount" | "scroll-edit" => {
                self.action(Action::EditAmount(self.panel == Panel::Settings), w, cx);
                let amount = if op == "scroll-amount" { "72" } else { "84" };
                self.scroll_input.update(cx, |f, cx| f.set(amount, w, cx));
                None
            }
            #[cfg(feature="visual-checks")]
            "scroll-options" => Some(Action::ScrollMenu(scroll::Field::Wheel, self.panel == Panel::Settings)),
            "scroll-key"=>{self.scroll_key(1,w,cx);None}
            "scroll-wheel"=>{self.scroll_wheel(60.,w,cx);None}
            "scroll-half"=>Some(Action::ScrollSet(scroll::Field::Wheel,1)),
            "scroll-max"=>{self.jump_at(self.count().saturating_sub(1),1.,w,cx);None}
            "scroll-thumb"=>{
                self.drag_thumb(self.scroll_viewport().h*0.5,self.thumb().1*0.5,w,cx);
                self.drag=None;
                None
            }
            "immersive"=>Some(Action::Immersive(true)),
            "solid"=>Some(Action::Immersive(false)),
            "zoom-menu" => Some(Action::Panel(Panel::Zoom)),
            "navigation" => Some(Action::Navigation),
            "toggle-toolbar" => Some(Action::Toolbar),
            "hover-toolbar" => { self.hover_toolbar(16., cx); None }
            "leave-toolbar" => { self.hover_toolbar(200., cx); None }
            "zoom-mid" => {
                let (left, span) = self.zoom_track(w);
                self.set_zoom_at(left + span * 0.5, w, cx);
                None
            }
            "zoom"=>Some(Action::Zoom(10)),
            #[cfg(feature = "visual-checks")]
            "viewer-comic-hover" | "viewer-comic-choose" => {
                if self.facing.menu.is_some() && let Some(bounds) = self.controls.bounds("comic-single") {
                    let click = op == "viewer-comic-choose";
                    let pos = bounds.center();
                    w.on_next_frame(move |w, cx| {
                        if click {
                            crate::runcheck::click_at(pos.x.into(), pos.y.into(), 1, Default::default(), w, cx);
                        } else {
                            w.simulate_mouse_move(pos, cx);
                        }
                    });
                }
                None
            }
            #[cfg(feature = "visual-checks")]
            "left-wheel" | "right-wheel" | "right-click" | "viewer-right-click-first" | "viewer-right-click-last" => {
                let places = self.places(self.page);
                if let Some(place) = if op == "viewer-right-click-first" { places.first() } else { places.last() } {
                    let rect = place.rect;
                    let (button, dy) = match op {
                        "left-wheel" => (gpui::MouseButton::Left, 24.),
                        "right-wheel" => (gpui::MouseButton::Right, -24.),
                        _ => (gpui::MouseButton::Right, 0.),
                    };
                    book_gesture(w, rect.x + rect.w * 0.5, self.page_top_in_window() + rect.y + rect.h * 0.5, button, dy);
                }
                None
            }
            "zoom-pointer"=>{
                self.step_zoom(30, Some((self.stage().w * 0.42, self.stage().h * 0.63)), w, cx);
                None
            }
            "scroll-end"=>{
                self.jump_at(self.count().saturating_sub(1),1.,w,cx);
                None
            }
            "fit"=>Some(Action::Fit(Fit::Full)),
            "toc"=>Some(Action::Panel(Panel::Contents)),
            "settings"=>Some(Action::Panel(Panel::Settings)),
            "help"|"help-next"|"help-back"|"help-page"|"help-close"|"lookup-back"=>{
                let key=match op {"help"=>"f1","help-next"=>"right","help-back"=>"left","help-page"=>"pagedown",_=>"escape"};
                self.key(&gpui::KeyDownEvent{keystroke:gpui::Keystroke::parse(key).unwrap(),is_held:false,
                    prefer_character_input:false},w,cx);
                None
            }
            "search"=>Some(Action::Panel(Panel::Find)),
            "bookmark"=>Some(Action::Bookmark),
            "bookmark-menu" => Some(Action::Panel(Panel::BookmarkMenu)),
            "bookmark-editor" => Some(Action::Panel(Panel::BookmarkEditor)),
            "bookmark-delete" => Some(Action::RemoveMark(false, 0)),
            "bookmark-clear" => Some(Action::ClearBookmarks),
            "first-bookmark"=>Some(Action::SelectMark(false,0)),
            "bookmarks"=>Some(Action::Panel(Panel::Bookmarks)),
            "pin"=>Some(Action::Toolbar),
            "escape"=>Some(Action::Dismiss),
            "optimized"=>Some(Action::Optimized(true)),
            "fonts"=>Some(Action::Fonts),
            "text-scale"=>Some(Action::Adjust(typesetting::Range::Scale,125)),
            "text-leading"=>Some(Action::Adjust(typesetting::Range::Leading,62)),
            "text-gap"=>Some(Action::Adjust(typesetting::Range::Paragraph,12)),
            "text-spacing"=>Some(Action::Adjust(typesetting::Range::Spacing,2)),
            "text-right"=>Some(Action::Choose(typesetting::Choice::Align(2))),
            "text-char"=>Some(Action::Choose(typesetting::Choice::Characters(true))),
            "text-header"=>Some(Action::Choose(typesetting::Choice::Header(false))),
            "text-vertical"=>Some(Action::Choose(typesetting::Choice::Vertical(true))),
            "text-horizontal"=>Some(Action::Choose(typesetting::Choice::Vertical(false))),
            "text-footer"=>Some(Action::Choose(typesetting::Choice::Footer(false))),
            "reader-reset"=>Some(Action::Reset),
            "font-nanum"|"font-jua"|"font-system"=>{
                let index=self.typefaces.items.iter().position(|(name,header)|!*header && match op {
                    "font-jua"=>name=="Jua","font-nanum"=>name=="Nanum Gothic",
                    _=>self.typefaces.system.as_ref().is_some_and(|v|v.contains(name)),
                });
                index.map(Action::Typeface)
            }
            "original"=>Some(Action::Optimized(false)),
            "turn-page"=>Some(Action::Effect(Effect::Page)),
            "comic-right"|"comic-left"=>{
                let places=self.places(self.page);
                if let Some(p)=if op=="comic-right" {places.last()}else{places.first()} {
                    self.comic_menu(p.rect.x+p.rect.w*0.5,p.rect.y+self.top()+p.rect.h*0.5, w, cx);
                }
                None
            }
            "comic-isolate"=>self.facing.menu.map(|(i,_,_)|Action::SingleSheet(i)),
            "auto-mode"=>Some(Action::Mode(Flow::Auto)),
            "zoom-reset"=>Some(Action::ResetZoom),
            "paper-screen"=>Some(Action::Paper(layout::PAPER.len()-1)),
            "paper-default"=>Some(Action::Paper(0)),
            "turn-none"=>Some(Action::Effect(Effect::None)),
            "direction"=>Some(Action::Direction),
            "cover"=>Some(Action::Cover),
            "turn-slide"=>Some(Action::Effect(Effect::Slide)),
            "turn-fade"=>Some(Action::Effect(Effect::Fade)),
            "toggle-tray"=>Some(Action::ToggleTray),
            "tray-next"|"tray-back"=>{
                let distance=self.tray_pages().iter().map(|&i|self.tray_step(i)).sum::<f32>();
                self.move_strip(0.,if op=="tray-next" {-distance}else{distance});
                None
            }
            "adjacent"=>Some(Action::Adjacent(1)),
            #[cfg(feature="visual-checks")]
            "prior-file"=>Some(Action::Adjacent(-1)),
            #[cfg(feature="visual-checks")]
            "file-state"=>None,
            #[cfg(feature="visual-checks")]
            "arrows-fixed" | "arrows-natural" => Some(Action::Arrows(op == "arrows-fixed")),
            #[cfg(feature="visual-checks")]
            "forward-key"|"forward-held"|"forward-burst"|"forward-rtl"|"forward-ltr"=>{
                let key=match op {"forward-rtl"=>"left", "forward-ltr"=>"right", _=>"pagedown"};
                let repeats=if op=="forward-burst" {6}else{1};
                for i in 0..repeats {
                    self.key(&gpui::KeyDownEvent{keystroke:gpui::Keystroke::parse(key).unwrap(),
                        is_held:i>0 || op=="forward-held",prefer_character_input:false},w,cx);
                }
                None
            }
            "find-no"|"find-last"|"find-first"|"find-while-layout"=>{
                let term=match op {"find-no"=>"없는구절","find-first"=>"첫번째구절",_=>"마지막구절"};
                if op=="find-while-layout" {self.action(Action::Adjust(typesetting::Range::Scale,130),w,cx);}
                self.search.update(cx,|s,cx|s.set(term,w,cx));
                Some(Action::Find)
            }
            "hit-first"=>Some(Action::Result(0)),
            #[cfg(feature="visual-checks")]
            "hit-rotated"=>Some(Action::Result(self.results.iter().position(|hit|hit.page==1).unwrap())),
            #[cfg(feature="visual-checks")]
            "pdf-select-hit"=>{
                let hit=&self.results[self.found.unwrap()];
                let place=self.places(self.page).into_iter().find(|p|p.index==hit.page).unwrap();
                let text=self.text_at(hit.page).unwrap();
                let size=self.meta.sizes[hit.page];
                let pick=|offset:usize|{
                    let r=text.letters.iter().find(|l|l.start<=offset && offset<l.end).unwrap().rect;
                    let x=place.rect.x+(r.x+r.w*0.5)*place.rect.w/size.w;
                    let y=place.rect.y+(r.y+r.h*0.5)*place.rect.h/size.h;
                    let (u,v)=self.logical_point(place,x,y);
                    text.hit(u,v).unwrap()
                };
                self.selection=Some(Selection { page: hit.page, anchor: pick(hit.end - 1) + 1, focus: pick(hit.start) });
                assert_eq!(self.selected().unwrap().3,"journal");
                self.found=None;
                self.selection_point=(self.viewport.w*0.5,self.viewport.h*0.5);
                Some(Action::Panel(Panel::Selection(Lookup::Menu)))
            }
            "hit-last"=>Some(Action::Result(self.results.len().saturating_sub(1))),
            "find"=>{
                let term=if self.session.reflowable() {"아침"}else{"journal"};
                self.search.update(cx,|s,cx|s.set(term,w,cx));
                Some(Action::Find)
            }
            #[cfg(feature="visual-checks")]
            _ if op.starts_with("viewer-middle-") => {
                use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
                let (phase, target) = op["viewer-middle-".len()..].split_once('-').unwrap();
                let position = match target {
                    "body" => point(px(24.), px(self.titlebar + self.stage().h * 0.5)),
                    "link" => self.controls.bounds("epub-link").expect("visible link").center(),
                    "picture" => self.controls.bounds("epub-illustration").expect("illustration").center(),
                    _ => panic!("unknown viewer middle click target"),
                };
                let button = MouseButton::Middle;
                let event = match phase {
                    "press" => PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() }),
                    "release" => PlatformInput::MouseUp(MouseUpEvent { position, button, click_count: 1, modifiers: Default::default() }),
                    _ => panic!("unknown button phase"),
                };
                w.on_next_frame(move |w, cx| { w.dispatch_event(event, cx); });
                None
            }
            #[cfg(feature="visual-checks")]
            "epub-tap-link"=>{
                let places=self.places(self.page);
                let p=places.iter().find(|p|p.index==self.page).unwrap();
                let r=self.text_at(p.index).unwrap().links[0].0;
                let size=self.meta.sizes[p.index];
                let x=p.rect.x+(r.x+r.w*0.5)*p.rect.w/size.w;
                let y=p.rect.y+(r.y+r.h*0.5)*p.rect.h/size.h;
                assert!(self.interact(&places,x,y,w,cx));
                None
            }
            #[cfg(feature="visual-checks")]
            "epub-return"=>Some(Action::Interact(interactions::Cmd::Back)),
            "chapter-link"=>self.text_at(self.page).and_then(|t|t.links.first().map(|x|Action::Page(x.1))),
            "mark-underline"=>Some(Action::Highlight(crate::notes::UNDERLINE)),
            "mark-strike"=>Some(Action::Highlight(crate::notes::STRIKE)),
            #[cfg(feature = "visual-checks")]
            "selection-right" | "selection-search" | "selection-dictionary" | "selection-find" | "selection-lookup" => {
                if op == "selection-right" {
                    book_gesture(w, self.viewport.w * 0.65, self.titlebar + self.viewport.h * 0.5, gpui::MouseButton::Right, 0.);
                } else {
                    let (name, index) = match op {
                        "selection-lookup" => ("lookup-go", 1),
                        "selection-find" => ("lookup-choice", 0),
                        "selection-dictionary" => ("selection-action", 3),
                        _ => ("selection-action", 2),
                    };
                    let button = self.controls.indexed_bounds(name, index).expect("selection control").center();
                    w.on_next_frame(move |w, cx| {
                        crate::runcheck::click_at(button.x.into(), button.y.into(), 1, Default::default(), w, cx);
                    });
                }
                None
            }
            "select-dictionary"=>Some(Action::Panel(Panel::Selection(Lookup::Dictionary))),
            "select-translate"=>Some(Action::Panel(Panel::Selection(Lookup::Translation))),
            "lookup-previous" => Some(Action::PreviousLookup),
            "lookup-read"=>Some(Action::ReadLookup),
            "select-google-translate"=>Some(Action::Panel(Panel::Selection(Lookup::Preview(lookup::Provider::Translate)))),
            "select-deepl"=>Some(Action::Panel(Panel::Selection(Lookup::Preview(lookup::Provider::DeepL)))),
            "select-naver"=>Some(Action::Panel(Panel::Selection(Lookup::Preview(lookup::Provider::Naver)))),
            "select-find"=>Some(Action::FindSelected),
            #[cfg(feature = "visual-checks")]
            "viewer-drag-text" | "viewer-drag-again" => {
                use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
                let place = self.places(self.page).into_iter().find(|p| p.index == self.page).unwrap();
                let text = self.text_at(self.page).unwrap();
                let size = self.meta.sizes[self.page];
                let (word, extra) = match (self.session.kind, op) {
                    ("pdf", "viewer-drag-again") => ("THE COAST", 8),
                    ("pdf", _) => ("NORTH SEA", 8),
                    (_, "viewer-drag-again") => ("잔잔한", 8),
                    _ => ("아직 가게들이", 9),
                };
                let offset = text.value.find(word).unwrap_or(0);
                let first = text.letters.iter().position(|ch| ch.start >= offset).unwrap();
                let point_at = |i: usize| {
                    let r = text.letters[i.min(text.letters.len()-1)].rect;
                    point(px(place.rect.x + (r.x + r.w*0.5) * place.rect.w / size.w),
                        px(self.page_top_in_window() + place.rect.y + (r.y + r.h*0.5) * place.rect.h / size.h))
                };
                let start = point_at(first);
                let end = point_at(first + extra);
                let reader = cx.entity();
                w.defer(cx, move |w, cx| {
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        position: start, button: MouseButton::Left, modifiers: Default::default(), click_count: 1, first_mouse: false,
                    }), cx);
                    // Probe windows ignore OS move/up events. Complete this
                    // gesture with the same handlers used by the live book.
                    reader.update(cx, |s, cx| {
                        s.mouse_move(&MouseMoveEvent {
                            position: end, pressed_button: Some(MouseButton::Left), ..Default::default()
                        }, w, cx);
                        s.mouse_up(&MouseUpEvent {
                            position: end, button: MouseButton::Left, modifiers: Default::default(), click_count: 1,
                        }, w, cx);
                    });
                });
                None
            }
            #[cfg(feature = "visual-checks")]
            "viewer-next-selection" => {
                if let Some(t) = self.text_at(self.page) && let Some(offset) = t.value.find("잔잔한")
                    && let Some(first) = t.letters.iter().position(|ch| ch.start >= offset) {
                    self.selection = Some(Selection { page: self.page, anchor: first, focus: (first + 9).min(t.letters.len()) });
                }
                Some(Action::Panel(Panel::Selection(Lookup::Menu)))
            }
            #[cfg(feature = "visual-checks")]
            "viewer-yellow" => Some(Action::Highlight(0)),
            #[cfg(feature = "visual-checks")]
            "viewer-delete-note" => Some(Action::RemoveMark(true, 0)),
            "text-selection"|"highlight"=>{
                if let Some(t)=self.text_at(self.page) && !t.letters.is_empty() {
                    // Select the same body paragraph as the browser fixture.
                    let offset = if self.session.reflowable() {t.value.find("아직 가게들이").unwrap_or(0)} else {0};
                    let first = t.letters.iter().position(|ch| ch.start >= offset).unwrap_or(0);
                    self.selection=Some(Selection { page: self.page, anchor: first, focus: (first + 10).min(t.letters.len()) });
                }
                if op=="text-selection" {
                    self.selection_point=(self.viewport.w*0.5,self.viewport.h*0.5);
                    Some(Action::Panel(Panel::Selection(Lookup::Menu)))
                } else { Some(Action::Highlight(0)) }
            }
            #[cfg(feature = "visual-checks")]
            "hold-fade" => {
                if !self.scrolling() && self.neighbor(self.page, 1).is_some() {
                    self.navigate(1, w, cx);
                    if let Some(turn) = &mut self.animation && turn.effect == Effect::Fade {
                        turn.holding = true;
                        turn.progress = 0.5;
                        turn.elapsed_fraction = 0.5;
                    }
                }
                None
            }
            "hold-lower"|"hold-upper"|"hold-near"|"hold-flat"|"hold-end"=>{
                let places = self.places(self.page);
                if let Some(place) = places.last() {
                    let rect = place.rect;
                    let (progress, height) = match op {
                        "hold-upper" => (0.31,0.29),
                        "hold-near" => (0.97,0.86),
                        "hold-flat" => (0.985,0.86),
                        "hold-end" => (0.997,0.68),
                        _ => (0.50,0.86),
                    };
                    let x = rect.x + rect.w - 5.;
                    let bounds = self.turn_area(&places);
                    let y = bounds.y + bounds.h * height;
                    self.drag_turn((x,y),(x-progress*bounds.w,y),false,w,cx);
                }
                None
            }
            "undo-drag"=>{
                self.cancel_motion(w,cx);
                None
            }
            "drag-cancel"|"drag-commit"=>{
                let places=self.places(self.page);
                if let Some(place)=places.last() {
                    let r=place.rect;
                    let x=r.x+r.w-4.;
                    let y=r.y+r.h*0.15;
                    let dx=self.turn_area(&places).w*if op=="drag-cancel" {0.16}else{0.42};
                    self.drag_turn((x,y),(x-dx,y+r.h*0.14),false,w,cx);
                    self.release_turn(false,cx);
                }
                None
            }
            "burst"=>{
                for n in [1,1,-1,1] {self.navigate(n,w,cx);}
                None
            }
            #[cfg(feature = "visual-checks")]
            "viewer-opening" | "viewer-slow-opening" => {
                let mut initial = opening::InitialRender::default();
                initial.refresh = op == "viewer-slow-opening";
                self.initial_render = Some(initial);
                None
            }
            "reduce"=>{self.session.motion="reduced".into();None}
            "full-motion"=>{self.session.motion="full".into();None}
            "status"=>None,
            _ if op.starts_with("snapshot-")=>None,
            _=>{self.check=None;notify(json!({"stage":op,"error":true}));return;}
        };
        if let Some(action)=action {self.action(action,w,cx);}
        cx.notify();
    }

    pub(super) fn probe_render(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(check)=self.check.as_ref() else {return;};
        if check.waiting || self.facing.pending.is_some() || self.facing.deferred.is_some() {return;}
        let failed=self.fatal || check.since.elapsed().as_secs()>32;
        if !failed && check.transitioning(self, cx) {
            w.request_animation_frame();
            return;
        }
        #[cfg(feature = "visual-checks")]
        if !failed && self.selection.is_some() && self.desired.iter().any(|key| {
            key.selection.is_some() && !self.cache.contains_key(key) && !self.invalid.contains(key)
        }) { return; }
        if !failed && (self.adjacent.loading || self.typefaces.loading || !self.ready(self.page) || check.pending_content(self)
            || ((check.stage.starts_with("find") || check.stage=="select-find" || self.panel==Panel::Find) && self.finding)
            || ((check.stage.starts_with("position-") || check.stage.starts_with("snapshot-"))
                && self.strip.captions.len()!=self.strip.requested.len())
            || (check.stage.starts_with("snapshot-") && self.desired.iter()
                .any(|key| key.small && !self.cache.contains_key(key) && !self.invalid.contains(key)))
            // A tiled page becomes readable before its background sample is ready.
            || (self.prefs.immersive && !self.facing.tiled.is_empty() && self.light_sources(self.page).iter()
                .any(|p| p.key.small && !self.cache.contains_key(&p.key) && !self.invalid.contains(&p.key)))
            || self.follow_hit.is_some() || matches!(self.lookup.state,lookup::State::Pending)
            || (check.stage=="turn-page" && self.neighbor(self.page,1).is_some_and(|i|!self.ready(i)))) {return;}
        self.check.as_mut().unwrap().waiting=true;
        cx.on_next_frame(w,move |_,w,cx|{
            cx.on_next_frame(w,move |s,w,cx|{
                // A keyboard activation may queue a page, start a thumbnail
                // transition or focus a dialog after the first layout.
                let focusing_voice = s.voice.focus_selected && s.panel == Panel::Speech && s.voice.sheet == voice::Sheet::Voices;
                let transitioning = s.check.as_ref().is_some_and(|check| check.transitioning(s, cx) || check.pending_content(s));
                if !failed && (!s.ready(s.page) || s.follow_hit.is_some() || focusing_voice || s.site_needs_focus(w) || transitioning)
                    && let Some(check) = s.check.as_mut() {
                    check.waiting = false;
                    cx.notify();
                    return;
                }
                if let Some(check)=s.check.take() {s.report(&check,w,failed,cx);}
            });
            cx.notify();
        });
        w.request_animation_frame();
    }

    fn report(&self,check:&Check,_w:&mut Window,failed:bool,cx:&App) {
        let op = check.stage.as_str();
        #[cfg(feature="visual-checks")]
        if op=="file-state" {
            notify(json!({"stage":op,"error":failed,"kind":self.session.kind,"index":self.session.index,
                "window":_w.window_handle().window_id().as_u64(),"canForward":self.can_step(1),
                "canBack":self.can_step(-1),"atEnd":self.at_end(),"another":self.has_next_file(),
                "hint":self.notice.as_deref() == Some(adjacent::HINT),
                "failedOpen":self.notice.as_deref() == Some("인접한 파일을 열 수 없습니다.")}));
            return;
        }
        if op.starts_with("snapshot-") {
            #[cfg(feature="visual-checks")]
            let saved=if let Some(root)=std::env::var_os("BM_READER_PICTURES")
                && op.bytes().all(|c|c.is_ascii_alphanumeric() || c==b'-')
                && self.session.snapshot.is_none()
                && (matches!(self.session.name().as_str(),"01 Coast.pdf"|"02 바다를 걷는 시간.epub")
                    || (self.session.name() == "bm-test-40-sheets.cbz" && self.count() == 40
                        || self.session.name() == "bm-qa-reader.txt")
                        && self.session.path().starts_with(std::env::temp_dir()))
            {
                let out=PathBuf::from(root).join(format!("{op}.png"));
                !out.exists() && !out.is_symlink() && _w.render_to_image().is_ok_and(|p|p.save(out).is_ok())
            } else {false};
            #[cfg(not(feature="visual-checks"))]
            let saved=false;
            notify(json!({"stage":"capture","saved":saved}));
            return;
        }
        let pages=self.places(self.page);
        let epub=self.session.reflowable();
        let page=pages.first().map(|place|json!({
            "type":self.session.kind,"index":self.page,"visible":place.index,"width":place.key.w,"height":place.key.h,
            "rect":place.rect,"area":self.stage(),"numberVisible":self.page_number_visible(),
            "original":self.session.kind=="epub" && !self.prefs.optimized,"originalOnly":self.original_only,"broken":self.invalid.len(),
            "images":self.text_at(place.index).map_or(0,|s|s.images)
        }));
        let intervals:Vec<_>=self.frames.windows(2).map(|a|(a[1]-a[0]).as_secs_f64()*1000.).collect();
        let duration=self.last_turn_ms;
        let delay=if self.frames.len()>1 {duration-(self.frames.last().unwrap().duration_since(self.frames[0]).as_secs_f32()*1000.)}else{0.};
        let movement=if matches!(op,"curl-next"|"curl-previous"|"drag-commit"|"drag-cancel"|"burst") {
            json!({"intervals":intervals,"duration":duration,"delay":delay.max(0.),"count":self.frames.len()})
        } else {Value::Null};
        let painted_marks = pages.iter().filter_map(|place| self.cache.get(&place.key))
            .map(|tile| tile.painted_marks).sum::<usize>();
        let visible_highlight = painted_marks != 0 || pages.iter().any(|place| self.text_at(place.index)
            .is_some_and(|text| !self.annotations(place.index, &text).is_empty()));
        let visible_bookmark = pages.iter().any(|place| self.session.marks.iter()
            .any(|mark| mark.page_index == place.index));
        let comic=json!({
            "emptyEpub":self.empty_epub,"tray":self.tray_pages(),"bands":pages.iter().filter_map(|p|p.key.band).collect::<Vec<_>>(),
            "single":self.session.singles.len(),"chosen":self.facing.menu.map(|v|v.0),
            "webtoon":self.facing.decided,"width":self.strip_width(),"zoom":self.current_zoom(),
            "sheets":pages.iter().map(|p|p.index).collect::<Vec<_>>(),
            "position":{"draft":self.indicated_page(cx),"typed":self.typed_page(cx),"rtl":self.tray_rtl(),
                "first":self.strip.first,"width":self.tray_width(),
                "offset":self.strip.offset,"requested":self.strip.requested.len(),
                "captions":self.strip.captions.values().filter(|v|!v.is_empty()).count(),
                "focused":gpui::Focusable::focus_handle(&self.page_input,cx).is_focused(_w)}
        });
        let mut report=json!({
            "stage":op,"viewport":[self.viewport.w,self.viewport.h],"dpr":self.scale,
            "chrome":{"dark":chrome().dark,"accent":chrome().accent,"paper":self.prefs.backdrop(),"language":crate::interface::current(),
                "scrollOptions":[scroll::Field::Behavior.choices(false)[1],scroll::Field::Seconds.choices(false)[2]]},
            "help":(self.panel==Panel::Help).then_some(self.help_topic),
            "lookupLevel":match self.panel {Panel::Selection(Lookup::Menu)=>1,Panel::Selection(Lookup::Preview(_))=>3,
                Panel::Selection(_)=>2,_=>0},
            "hit":self.found,"hitPage":self.found.and_then(|i|self.results.get(i)).map(|item|item.page),
            "selection":self.selected().is_some(),"lookup":matches!(self.panel,Panel::Selection(_)),
            "visibleHighlight":visible_highlight,"visibleBookmark":visible_bookmark,
            "app":true,"toolbar":self.toolbar,"loading":false,"error":failed,
            "held":self.animation.as_ref().is_some_and(|a|a.holding),
            "turnFrame":self.old_frames.back().map(|picture|picture.id.0),
            "panel":matches!(self.panel,Panel::Find|Panel::Contents|Panel::Highlights|Panel::Bookmarks),
            "vertical":self.text_at(self.page).is_some_and(|t|t.vertical),
            "textStyle":[typesetting::Range::Scale.read(&self.prefs),self.prefs.leading,self.prefs.text.paragraph,
                self.prefs.text.spacing,self.prefs.text.align,self.prefs.text.character_wrap,self.prefs.text.header,self.prefs.text.footer],
            "fonts":{"open":self.typefaces.open,"bundled":leaf::epub::BUNDLED.iter().position(|s|*s==self.active_font()),
                "system":self.typefaces.system.as_ref().map_or(0,Vec::len),"book":self.families.len()},
            "settings":self.sides.settings,"pages":self.count(),"results":self.results.len(),
            "spread":self.spread(),"scroll":self.scrolling(),"reader":if epub {pages.len()}else{0},
            "prefs":{"mode":self.prefs.mode,"cover":self.prefs.cover_alone,"fit":self.has_fit_choices(),
                "zoom":if self.prefs.zoom.fract() == 0. { json!(self.prefs.zoom as i32) } else { json!(self.prefs.zoom) },"effect":self.prefs.effect,"active":if self.scrolling(){Effect::None}else{self.prefs.page_effect(self.spread())}},
            "comic":comic,
            "canvas":if epub {0}else{pages.len()},"frames":0,
            "scrollY":self.scroll_position(),"running":self.scroller.auto,"scrollMax":self.scroll_limit(),
            "page":page,"saved":self.page,
            "located":self.session.marks.iter().chain(&self.session.highlights)
                .filter(|m|m.imported.is_some() && m.loc.is_some()).count(),
            "marks":self.session.marks.len(),"highlights":self.session.highlights.len(),"movement":movement
        });
        #[cfg(feature = "visual-checks")]
        {
            use gpui::Focusable;
            report["opening"] = json!(check.opening.get());
            report["picture"] = json!(self.interaction.photo.as_ref().map(|p| p.rect(self.viewport)));
            report["emptySearch"] = json!(self.search.read(cx).content.is_empty());
            report["searchSelection"] = json!(self.search.read(cx).selection_offsets());
            report["activeControl"] = json!(self.controls.current(_w).map(|t| t.0).or_else(|| {
                if self.search.focus_handle(cx).is_focused(_w) { Some("search") }
                else if self.page_input.focus_handle(cx).is_focused(_w) { Some("page-input") }
                else if self.scroll_input.focus_handle(cx).is_focused(_w) { Some("scroll-number") } else { None }
            }));
            report["controlY"] = json!(self.controls.current(_w).map(|(_, r)| f32::from(r.center().y) - self.titlebar));
            report["controlX"] = json!(self.controls.current(_w).map(|(_, r)| f32::from(r.center().x)));
            report["controlLeft"] = json!(self.controls.current(_w).map(|(_, r)| f32::from(r.left())));
            report["scrollMenuBounds"] = json!(self.scroller.menu.as_ref().map(|p| p.position(_w)));
            report["sound"] = self.soundtrack.report(self.prefs.audio.unwrap_or_default());
            report["trackBounds"] = json!(self.soundtrack.choices.as_ref().map(|p| p.position(_w)));
            report["panelY"] = json!(f32::from(self.scroll_for(self.panel).offset().y));
            report["sides"] = json!({
                "left": self.sides.navigation != Panel::None, "right": self.sides.settings,
                "leftY": f32::from(self.sides.left.offset().y), "rightY": f32::from(self.sides.right.offset().y),
                "inset": self.inset(),
            });
            report["paintedMarks"] = json!(painted_marks);
            report["speechMotion"] = json!(self.voice.changed.is_some());
            report["previewCount"] = json!(pages.iter().filter_map(|p| self.text_at(p.index))
                .map(|text| text.illustrations.len()).sum::<usize>());
            report["selectionLength"] = json!(self.selected().map(|s| s.3.chars().count()));
            report["selectionLayer"] = json!(pages.iter().find_map(|&p| self.selection_key(p))
                .and_then(|key| self.cache.get(&key)).map(|tile| tile.image.id.0));
            report["dropdownY"] = json!(f32::from(if self.paper_open { &self.paper_scroll } else { &self.typefaces.scroll }.offset().y));
            report["controlIndex"] = json!(self.controls.index(_w));
            report["thumbnailFrames"] = json!(self.chrome_motion.buttons.thumbnail_frames);
            report["settingFrames"] = json!(self.chrome_motion.buttons.setting_frames);
            report["navigationFrames"] = json!(self.chrome_motion.buttons.navigation_frames);
            report["litThumbnails"] = json!(self.tray_pages().into_iter()
                .filter(|&index| controls::Button::Tray("tray", index).amount(self) >= 1.)
                .collect::<Vec<_>>());
            report["speech"] = json!({"open":self.voice.open,"rate":self.voice.settings.rate,
                "speed":self.panel==Panel::Speech && self.voice.sheet==voice::Sheet::Rate,
                "list":self.panel==Panel::Speech && self.voice.sheet==voice::Sheet::Voices,
                "advance":self.voice.settings.auto_advance,"selected":self.voice.voice_index(),
                "advanced": self.voice.advanced, "preset":self.voice.style_index(0), "menu":self.voice.active_style(),
                "menuBounds":self.voice.dropdown.as_ref().map(|p| p.position(_w)), "voice0":self.voice.style_index(1),
                "speed0":self.voice.role(0).speed, "pause0":self.voice.role(0).pause,
                "effects":self.voice.settings.supertonic_reading.effects_mode,
                "dialogue":self.voice.settings.supertonic_reading.dialogue_enabled,
                "ranges":voice::StyleRange::ALL.map(|range| range.read(&self.voice)),
                "importError": self.voice.style_import == voice::StyleImport::Failed,
                "custom": self.voice.role(0).custom_style.is_some(),
                "thought":self.voice.settings.supertonic_reading.thought_enabled,
                "soften":self.voice.settings.supertonic_reading.effects_soften});
            report["scrollSelected"] = json!(self.scroll_input.read(cx).selected_all());
            report["scrollDraft"] = json!(self.scroll_input.read(cx).content.parse::<usize>().ok());
            report["scrollStepping"] = json!(self.repeat().as_ref().map(|(_, up, _)| *up));
            report["wheelIndex"] = json!(self.prefs.wheel);
            report["fullscreenRequests"] = json!(check.fullscreen_requests);
            if self.panel == Panel::Help {
                report["helpScroll"] = json!({
                    "offset": -f32::from(self.panel_scroll.offset().y),
                    "max": f32::from(self.panel_scroll.max_offset().y),
                    "height": f32::from(self.panel_scroll.bounds().size.height),
                });
            }
            report["paper"] = json!(self.prefs.paper);
            if self.panel == Panel::Zoom { report["zoomTrack"] = json!(self.zoom_track(_w)); }
            if self.panel == Panel::BookmarkMenu || self.editor_scroll.is_some() {
                let panel = if self.panel == Panel::BookmarkMenu { self.panel } else { Panel::BookmarkEditor };
                let list = self.scroll_for(panel);
                let max = f32::from(list.max_offset().y);
                let (y, h) = document_thumb(f32::from(list.bounds().size.height), f64::from(max),
                    -f32::from(list.offset().y) / max.max(1.));
                report["bookmarkScroll"] = json!({
                    "offset": -f32::from(list.offset().y), "max": f32::from(list.max_offset().y),
                    "x": (f32::from(list.bounds().right()) - 5.).round() as i32,
                    "y": (f32::from(list.bounds().top()) - self.titlebar + y + h * 0.5).round() as i32,
                });
            }
            report["paperOpen"] = json!(self.paper_open);
            report["margins"] = json!([self.prefs.pad_x, self.prefs.pad_y]);
            report["searchSelected"] = json!(self.search.read(cx).selected_all());
        }
        report["bookmarkMenu"] = json!(self.panel == Panel::BookmarkMenu);
        report["bookmarkEditor"] = json!(self.editor_scroll.is_some());
        report["navigationArt"] = json!(self.navigation_art.is_some());
        report["amountEditing"] = json!(self.scroller.editing.is_some());
        report["keyboardAmount"] = json!(self.prefs.keyboard);
        report["scrollMenu"] = json!(self.scroller.active_menu().is_some());
        report["scrollWheel"] = json!(self.prefs.wheel);
        report["scrollSeconds"] = json!(self.prefs.auto_seconds);
        report["scrollCursor"] = json!(self.scroller.menu.as_ref().filter(|p| !p.motion.closing).map(|p| p.cursor));
        report["toolbarHeight"] = json!(self.top());
        report["peek"] = json!(self.peek);
        report["zoomMenu"] = json!(self.panel == Panel::Zoom);
        report["contents"] = json!(self.sides.navigation == Panel::Contents);
        report["navigationAuthor"] = json!(!self.author.is_empty());
        let (pending,failed)=self.writer.save_status();
        report["ambient"] = json!({
            "enabled": self.prefs.immersive,
            "color": self.prefs.backdrop(),
            "selectedTheme": self.prefs.active_theme(self.session.reflowable()),
            "glows": self.light_sources(self.page).iter().filter(|p| self.cache.get(&p.key).is_some_and(|tile| tile.ambient.is_some())).count(),
            "cached": self.cache.values().filter(|tile| tile.ambient.is_some()).count(),
        });
        #[cfg(feature="visual-checks")]
        if self.prefs.immersive && !self.session.reflowable() {
            if let Some(coverage) = self.turn_coverage() {
                report["turnCoverage"] = json!(coverage);
                report["turnClip"] = json!(check.turn_clip.get());
            }
            let sources = self.light_sources(self.page);
            report["ambient"]["heights"] = json!(sources.iter().map(|page| {
                Some(self.cache.get(&page.key)?.ambient.as_ref()?.display_height)
            }).collect::<Vec<_>>());
            report["ambient"]["frames"] = json!(sources.into_iter().map(|page| self.light_frame(page)).collect::<Vec<_>>());
        }
        report["savePending"]=Value::Bool(pending);
        report["saveError"]=Value::Bool(failed);
        report["lookupFailed"]=Value::Bool(matches!(self.lookup.state,lookup::State::Failed));
        report["lookupReady"]=Value::Bool(matches!(self.lookup.state,lookup::State::Ready(_)));
        notify(report);
    }
}

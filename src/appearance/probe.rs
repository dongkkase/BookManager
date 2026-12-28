use super::*;

impl Desk {
    pub(crate) fn appearance_probe(&self, w: &Window) -> serde_json::Value {
        let p = &self.appearance;
        serde_json::json!({
            "open": self.menu == Menu::Palette,
            "focus": format!("{:?}", p.focus),
            "toolbar": self.appearance_toolbar(w),
            "settings": p.current,
            "language": interface::LANGUAGES[interface::current()].0,
            "scale": (interface::scale() * 100.).round() as u16,
            "dark": self.c.dark,
            "world": p.world,
            "accent": self.c.accent,
            "previews": p.previews.as_ref().map(|(_, images)| images.len()),
            "painted": p.wallpaper.is_some(),
            "error": p.error,
            "scroll": [f32::from(-p.scroll.offset().y), f32::from(p.scroll.max_offset().y)],
        })
    }

    pub(crate) fn exercise_appearance(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) -> Vec<PlatformInput> {
        assert!(self.automated);
        match op {
            "open" => self.pop(Menu::Palette, w, cx),
            "state" => {}
            "english-default" => self.preview_test_language("en", 100),
            "english" => self.preview_test_language("en", 155),
            "japanese" => self.preview_test_language("ja", 155),
            "korean" => self.preview_test_language("ko", 100),
            "toggle" => self.toggle_appearance(w, cx),
            "midnight" => self.choose_appearance(Control::Mode, 1, w, cx),
            "system" => self.choose_appearance(Control::Mode, 2, w, cx),
            "classic" => self.choose_appearance(Control::Style, 1, w, cx),
            "world" => self.choose_appearance(Control::Group(1), 0, w, cx),
            "basic" => self.choose_appearance(Control::Group(0), 0, w, cx),
            "motif" => self.choose_appearance(Control::Background, 0, w, cx),
            "prism" => self.choose_appearance(Control::Background, 18, w, cx),
            "pill" => self.choose_appearance(Control::Radius, 3, w, cx),
            "density" => self.appearance.focus = Control::Slide(Slider::Density),
            "reset" => self.choose_appearance(Control::Reset, 0, w, cx),
            "reset-pattern" => self.choose_appearance(Control::ResetPattern, 0, w, cx),
            "drag" => {
                for x in [0., 85., 100., 30., 90.] {
                    self.appearance_slide(Slider::Scale, x, 0., 100., w, cx);
                }
                self.appearance.scroll.scroll_to_bottom();
            }
            "glow-drag" => {
                let track = self.appearance.glow_track.get().expect("glow track");
                let at = |t: f32| track.origin + point(px(7.) + (track.size.width - px(14.)) * t, track.size.height * 0.5);
                return vec![
                    PlatformInput::MouseDown(MouseDownEvent {
                        position: at(0.1), button: MouseButton::Left, click_count: 1, ..Default::default()
                    }),
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position: at(0.75), pressed_button: Some(MouseButton::Left), modifiers: Default::default()
                    }),
                    PlatformInput::MouseUp(MouseUpEvent {
                        position: at(0.75), button: MouseButton::Left, click_count: 1, ..Default::default()
                    }),
                ];
            }
            "burst" => {
                for i in [1, 3, 2, 37, 40, 5, 46, 39] {
                    self.choose_appearance(Control::Accent, i, w, cx);
                }
                self.choose_appearance(Control::Radius, 2, w, cx);
            }
            "switch" | "trigger" => {
                let id = if op == "switch" { 2usize } else { 1 };
                let position = self.control_center(keyboard::Area::Header, ("toolbar", id));
                return vec![
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: None, modifiers: Default::default()
                    }),
                    PlatformInput::MouseDown(MouseDownEvent {
                        position, button: MouseButton::Left, click_count: 1, ..Default::default()
                    }),
                    PlatformInput::MouseUp(MouseUpEvent {
                        position, button: MouseButton::Left, click_count: 1, ..Default::default()
                    }),
                ];
            }
            "outside" => return vec![PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left, position: point(px(2.), px(132.)), modifiers: Modifiers::default(),
                click_count: 1, first_mouse: false,
            })],
            "shelf" => self.go(Route::All, w, cx),
            "dashboard" => self.go(Route::Dashboard, w, cx),
            key if key.starts_with("key-") => {
                let name = ["left", "right", "up", "down", "home", "end", "tab", "shift-tab",
                    "pageup", "pagedown", "enter", "space", "escape"].into_iter().find(|k| *k == &key[4..]).unwrap();
                let stroke = Keystroke::parse(name).unwrap();
                return vec![PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: stroke, is_held: false, prefer_character_input: false,
                })];
            }
            _ => panic!("unknown appearance test"),
        }
        vec![]
    }
}

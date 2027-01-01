use super::*;
use std::{cell::Cell, rc::Rc};

type Target = Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Default)]
pub(super) struct Targets {
    pub(super) glow: Target,
    pub(super) opacity: Target,
    pattern: Target,
    snow: Target,
    last_swatch: Target,
    reset: Target,
}

impl Targets {
    pub(super) fn measure(&self, node: Div, control: Control, index: usize) -> Div {
        let cell = match (control, index) {
            (Control::Accent, 0) => self.snow.clone(),
            (Control::Background, 1) => self.pattern.clone(),
            (Control::Accent, i) if i + 1 == PICKS.len() => self.last_swatch.clone(),
            (Control::Reset, _) => self.reset.clone(),
            _ => return node,
        };
        node.child(canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
            .absolute().inset_0())
    }
}

impl Desk {
    pub(crate) fn appearance_probe(&self, w: &Window) -> serde_json::Value {
        let p = &self.appearance;
        serde_json::json!({
            "open": self.menu == Menu::Palette,
            "focus": format!("{:?}", p.focus),
            "keyboard": p.keyboard,
            "hint": self.control_hint(w).is_some(),
            "accentLabel": p.preview_label(Control::Accent),
            "patternLabel": p.preview_label(Control::Background),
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
            "swatches": p.targets.snow.get().zip(p.targets.last_swatch.get()).map(|(first, last)| [
                // Probe bounds are inside each button's 1px border.
                f32::from(last.right() - first.left()) + 2., f32::from(last.bottom() - first.top()) + 2.,
            ]),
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
            "korean-small" => self.preview_test_language("ko", 80),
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
                let track = self.appearance.targets.glow.get().expect("glow track");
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
            "switch" | "trigger" | "hover-snow" | "click-snow" | "leave" | "click-reset" |
            "hover-pattern" | "hover-pattern-gap" | "glow-label" | "opacity-value" => {
                let targets = &self.appearance.targets;
                let position = match op {
                    "glow-label" => {
                        let track = targets.glow.get().expect("glow track");
                        point(track.left() - px(36.), track.center().y)
                    }
                    "opacity-value" => {
                        let track = targets.opacity.get().expect("opacity track");
                        point(track.right() + px(32.), track.center().y)
                    }
                    "hover-pattern" => targets.pattern.get().expect("pattern").center(),
                    "hover-pattern-gap" => {
                        let pattern = targets.pattern.get().expect("pattern");
                        point(pattern.left() - px(4.), pattern.center().y)
                    }
                    "hover-snow" | "click-snow" => targets.snow.get().expect("first color").center(),
                    "click-reset" => targets.reset.get().expect("appearance reset").center(),
                    "leave" => point(px(1.), px(1.)),
                    _ => self.control_center(keyboard::Area::Header, ("toolbar", if op == "switch" { 2usize } else { 1 })),
                };
                if op.starts_with("hover-") || op == "leave" {
                    return vec![PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() })];
                }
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
                    "pageup", "pagedown", "enter", "space", "escape", "ctrl-home", "ctrl-end", "ctrl-escape",
                    "ctrl-right", "alt-right", "alt-up", "alt-down", "ctrl-pageup", "alt-pagedown"]
                    .into_iter().find(|k| *k == &key[4..]).unwrap();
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

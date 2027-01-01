use super::*;

impl State {
    pub(super) fn pattern_controls(&self) -> bool {
        self.current.background != 0 && self.world == (self.current.background >= WORLD)
    }

    fn controls(&self) -> Vec<Control> {
        use Control::*;
        let mut controls = vec![Anchor, Reset, Close, Mode, Accent, Style, Group(0), Group(1), Background];
        if self.pattern_controls() {
            if self.current.tiled() { controls.push(Slide(Slider::Scale)); }
            controls.extend([Slide(Slider::Density), ResetPattern]);
        }
        controls.extend([Radius, Slide(Slider::Glow), Slide(Slider::Opacity), Slide(Slider::Brightness)]);
        controls
    }

    pub(super) fn cursor(&self, group: Control) -> (usize, usize, usize) {
        let theme = self.current;
        match group {
            Control::Mode => (theme.mode, MODES.len(), 1),
            Control::Accent => (PICKS.iter().position(|&p| p == theme.accent).unwrap_or(0), PICKS.len(), 16),
            Control::Style => (theme.style, STYLES.len(), 1),
            Control::Background => {
                let count = if self.world { BACKGROUNDS.len() - WORLD } else { WORLD };
                let offset = if self.world { WORLD } else { 0 };
                let index = theme.background.checked_sub(offset).filter(|&i| i < count).unwrap_or(0);
                (index, count, if self.world { 3 } else { 5 })
            }
            Control::Radius => (theme.radius, RADII.len(), 1),
            _ => (0, 1, 1),
        }
    }

    fn next(&self, key: &str) -> Option<usize> {
        let (index, count, columns) = self.cursor(self.focus);
        Some(match key {
            "home" => 0,
            "end" => count - 1,
            "left" => (index + count - 1) % count,
            "right" => (index + 1) % count,
            "up" => (index + count - columns) % count,
            "down" => (index + columns) % count,
            _ => return None,
        })
    }

    fn focus(&mut self, target: Control) {
        self.captions.set(self.focus, None);
        self.focus = target;
        self.captions.set(target, Some(self.cursor(target).0));
        self.reveal.set(!matches!(target, Control::Anchor | Control::Reset | Control::Close));
    }

    pub(super) fn focus_slider(&mut self, slider: Slider) {
        self.captions.set(self.focus, None);
        self.focus = Control::Slide(slider);
        self.keyboard = false;
    }
}

impl Desk {
    pub(crate) fn open_appearance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.appearance;
        p.focus = Control::Accent;
        p.keyboard = w.last_input_was_keyboard();
        p.error = false;
        p.captions = Captions::default();
        p.scroll = ScrollHandle::new();
        p.reveal.set(false);
        p.world = p.current.background >= WORLD;
        self.focus.focus(w, cx);
    }

    pub(crate) fn close_appearance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Palette { return; }
        self.menu = Menu::None;
        self.drag = None;
        self.flush_appearance(w, cx);
        self.focus_palette_button(w, cx);
        // The trigger has no tooltip while the menu is open, including the
        // focus event sent while returning to the trigger on Escape.
        self.keys.hints.dismiss(w, cx);
        cx.notify();
    }

    pub(super) fn choose_appearance(&mut self, control: Control, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.appearance;
        p.captions.set(p.focus, None);
        p.captions.set(control, None);
        p.focus = control;
        p.keyboard = w.last_input_was_keyboard();
        let mut theme = p.current;
        match control {
            Control::Reset => {
                theme = Theme::default();
                p.world = false;
                // Keep the header fixed and let the shorter list clamp its current scroll offset.
                p.captions = Captions::default();
            }
            Control::Anchor | Control::Close => return self.close_appearance(w, cx),
            Control::Mode => theme.mode = index,
            Control::Accent => theme.accent = PICKS[index],
            Control::Style => theme.style = index,
            Control::Group(group) => {
                p.world = group == 1;
                p.captions.background = None;
            }
            Control::Background => theme.background = index + if p.world { WORLD } else { 0 },
            Control::ResetPattern => theme.reset_pattern(),
            Control::Radius => theme.radius = index,
            Control::Slide(_) => return,
        }
        self.change_appearance(theme, false, w, cx);
        cx.notify();
    }

    pub(crate) fn appearance_slide(&mut self, slider: Slider, x: f32, left: f32, width: f32,
        w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Palette { return; }
        let (min, max, _) = slider.range();
        let raw = f32::from(min) + (x - left) / width.max(1.) * f32::from(max - min);
        let mut theme = self.appearance.current;
        slider.set(&mut theme, raw.into());
        self.appearance.focus_slider(slider);
        self.change_appearance(theme, true, w, cx);
        cx.notify();
    }

    pub(crate) fn appearance_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if event.prefer_character_input { return; }
        let p = &mut self.appearance;
        let modified = mods.platform || mods.control || mods.alt;
        if !modified { p.keyboard = true; }
        let focus = p.focus;
        let in_body = !matches!(focus, Control::Anchor | Control::Reset | Control::Close);
        let slider_key = matches!(focus, Control::Slide(_))
            && matches!(key, "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown");
        // The radio groups only consume unmodified navigation. A range input
        // takes these keys itself, while a plain button scrolls its container.
        if in_body && !slider_key {
            let scroll = match key {
                "home" | "end" if mods.control && !mods.alt && !mods.platform => Some(key),
                "up" | "down" if cfg!(target_os = "macos") && mods.alt && !mods.control && !mods.platform =>
                    Some(if key == "up" { "pageup" } else { "pagedown" }),
                "pageup" | "pagedown" if !modified && !mods.shift => Some(key),
                "up" | "down" | "home" | "end" if !modified && !mods.shift && p.cursor(focus).1 == 1 => Some(key),
                _ => None,
            };
            if let Some(key) = scroll {
                crate::style::scroll::vertical(&p.scroll, key, w, cx);
                cx.notify();
                return;
            }
        }
        if modified && !slider_key && key != "escape" { return; }
        match key {
            "escape" if !event.is_held => self.close_appearance(w, cx),
            "tab" => {
                let controls = p.controls();
                let index = controls.iter().position(|&item| item == focus).unwrap_or(0);
                if mods.shift && index == 0 || !mods.shift && index + 1 == controls.len() {
                    self.close_appearance(w, cx);
                    if mods.shift { w.focus_prev(cx); } else { w.focus_next(cx); }
                } else {
                    let target = controls[if mods.shift { index - 1 } else { index + 1 }];
                    p.focus(target);
                    p.hint_bounds.set(None);
                    self.keys.hints = Default::default();
                    if target == Control::Anchor {
                        self.focus_palette_button(w, cx);
                    } else if focus == Control::Anchor {
                        self.focus.focus(w, cx);
                    }
                }
            }
            "space" | "enter" if !event.is_held => {
                let index = p.cursor(focus).0;
                self.choose_appearance(focus, index, w, cx);
            }
            _ => {
                if let Control::Slide(slider) = focus {
                    let mut theme = p.current;
                    let value = slider.value(theme, self.c.dark);
                    let (min, max, step) = slider.range();
                    let raw = match key {
                        "home" => min,
                        "end" => max,
                        "pageup" | "pagedown" => {
                            let page = f64::from(max - min) / 10.;
                            let direction = if key == "pageup" { 1. } else { -1. };
                            slider.normalize(f64::from(value) + direction * page)
                        }
                        "up" | "right" => value.saturating_add(step),
                        "down" | "left" => value.saturating_sub(step),
                        _ => return,
                    };
                    slider.set(&mut theme, raw.into());
                    p.focus(focus);
                    self.change_appearance(theme, true, w, cx);
                } else if p.cursor(focus).1 > 1 && let Some(index) = p.next(key) {
                    p.focus(focus);
                    self.choose_appearance(focus, index, w, cx);
                }
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{State, Control, Slider, PICKS};

    #[test]
    fn choices_wrap_by_row_and_browsing_does_not_change_the_effective_pattern() {
        let mut p = State::default();
        assert_eq!(p.next("up"), Some(20));
        assert_eq!(p.next("end"), Some(63));
        p.current.accent = PICKS[0];
        assert_eq!(p.next("left"), Some(63));
        p.current.background = 19;
        p.focus = Control::Background;
        assert_eq!(p.next("down"), Some(4));
        assert!(p.pattern_controls());
        assert!(!p.controls().contains(&Control::Slide(Slider::Scale)));
        p.world = true;
        assert!(!p.pattern_controls());
        assert_eq!(p.next("up"), Some(12));
        assert_eq!(p.current.background, 19);
    }
}

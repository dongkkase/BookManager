use super::*;
use pointer::Anchor;
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Control {
    Dismiss,
    Field(usize),
    Slider(usize),
    Button(Action),
    Cancel,
    Apply,
}

#[derive(Default)]
pub(super) struct Navigation {
    pub stops: RefCell<Vec<(Control, Anchor)>>,
    pub focus: Option<Control>,
    // Enter blurs a number input but leaves it as the starting point for Tab.
    pub after_field: Option<usize>,
    pub ring: bool,
}

impl Navigation {
    pub fn track(&self, control: Control, node: Div, c: Colors) -> Div {
        let area = Anchor::default();
        self.stops.borrow_mut().push((control, area.clone()));
        let mut node = node.relative()
            .child(canvas(move |bounds, _, _| area.set(Some(bounds)), |_, _, _, _| {}).absolute().size_full().top_0().left_0());
        if self.ring && self.focus == Some(control) && !matches!(control, Control::Field(_)) {
            let inset = if matches!(control, Control::Slider(_)) { -4. } else { -2. };
            node = node.child(div().absolute().inset(px(inset)).rounded(px(6.)).border_2().border_color(rgb(c.accent)));
        }
        node
    }

    fn adjacent(&self, reverse: bool) -> Option<Control> {
        let stops = self.stops.borrow();
        let n = stops.len();
        if n == 0 { return None; }
        let start = self.focus.or(self.after_field.map(Control::Field));
        let current = stops.iter().position(|(key, _)| Some(*key) == start);
        let i = if reverse { current.unwrap_or(n) + n - 1 } else { current.map_or(0, |i| i + 1) };
        Some(stops[i % n].0)
    }
}

impl Control {
    fn in_panel(self) -> bool {
        match self {
            Self::Field(_) | Self::Slider(_) => true,
            Self::Button(a) => !matches!(a, Action::Compare | Action::Reset | Action::Show(_) | Action::RemoveAt(_)),
            _ => false,
        }
    }
}

impl Editor {
    fn values(&self) -> [String; 7] {
        let r = &self.recipe;
        let area = if self.page == Page::Masks {
            self.selected.and_then(|i| r.masks.get(i)).map_or(Area::FULL, |mask| mask.area.relative_to(r.crop))
        } else { r.crop };
        let [x, y, w, h] = area.percentages().map(|n| n.to_string());
        [r.size.0.to_string(), r.size.1.to_string(), format!("#{:06X}", r.color), x, y, w, h]
    }

    pub(super) fn sync(&mut self, except: Option<usize>, w: &mut Window, cx: &mut Context<Desk>) {
        for (i, text) in self.values().into_iter().enumerate() {
            if Some(i) == except || self.fields[i].read(cx).content.as_ref() == text { continue; }
            self.fields[i].update(cx, |t, cx| t.set(&text, w, cx));
        }
        self.invalid = self.recipe.oversized();
    }

    fn commit_value(&mut self, i: usize, text: &str) {
        let before = self.recipe.clone();
        if i == 2 {
            let digits = text.strip_prefix('#').unwrap_or(text);
            if digits.len() != 6 || !digits.bytes().all(|v| v.is_ascii_hexdigit()) { return; }
            self.recipe.color = u32::from_str_radix(digits, 16).unwrap_or(self.recipe.color);
        } else {
            let Some(n) = text.parse::<f32>().ok().filter(|v| v.is_finite()) else { return; };
            if i < 2 {
                let n = n.round().clamp(1., MAX_SIDE as f32) as u32;
                self.recipe.resize(i, n, self.locked.then_some(self.recipe.size));
            } else {
                let value = n.clamp(if i < 5 { 0. } else { 0.1 }, 100.);
                if self.page == Page::Masks && let Some(index) = self.selected {
                    self.recipe.adjust_mask(index, i - 3, value);
                } else if self.page == Page::Crop {
                    let mut area = self.recipe.crop;
                    area.set_axis(i - 3, value / 100.);
                    self.ratio = 1;
                    self.recipe.recrop(area);
                }
            }
        }
        if self.recipe != before {
            self.dirty = true;
            self.message.clear();
            self.record(before);
        }
    }

    pub(super) fn commit_active(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if let Some(Control::Field(i)) = self.nav.focus {
            let field = self.fields[i].read(cx);
            if field.marked_range.is_some() { return; }
            let text = field.content.trim().to_owned();
            if self.values()[i] != text { self.commit_value(i, &text); }
            self.sync(None, w, cx);
            self.nav.focus = None;
        }
    }

    pub(super) fn update_focus(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        let active = self.fields.iter().position(|f| f.focus_handle(cx).is_focused(w)).map(Control::Field);
        if active != self.nav.focus && (active.is_some() || matches!(self.nav.focus, Some(Control::Field(_)))) {
            self.commit_active(w, cx);
            self.nav.focus = active;
            self.nav.after_field = None;
            self.nav.ring = false;
        }
    }

    pub(super) fn slider(&self, i: usize) -> (i16, i16, i16) {
        match i {
            0..=4 => (self.recipe.adjust[i], if i == 4 { 0 } else { -100 }, 100),
            5 => (self.recipe.width as i16, 1, 100),
            6 => (self.recipe.radius as i16, 0, 100),
            _ => (self.template.strength as i16, 1, 100),
        }
    }

    pub(super) fn release(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.stop.cancel();
        if let Some(pic) = self.image.take() { cx.drop_image(pic, Some(w)); }
        if let Some(samples) = self.samples.take() { samples.release(w, cx); }
    }
}

impl Desk {
    pub(super) fn focus_picture(&mut self, target: Control, keyboard: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(v) = &mut self.work.imaging else { return; };
        if v.editing { return; }
        if Some(target) != v.nav.focus { v.commit_active(w, cx); }
        if let Control::Field(i) = target {
            let input = &v.fields[i];
            input.focus_handle(cx).focus(w, cx);
            if keyboard { input.update(cx, |t, cx| t.highlight_all(w, cx)); }
        } else { self.focus.focus(w, cx); }
        v.nav.focus = Some(target);
        v.nav.after_field = None;
        v.nav.ring = keyboard;
        if (keyboard || matches!(target, Control::Field(_))) && target.in_panel()
            && let Some(bounds) = v.nav.stops.borrow().iter().find(|(k, _)| *k == target).and_then(|(_, anchor)| anchor.get()) {
            keyboard::reveal(&v.scroll, bounds);
        }
        cx.notify();
    }

    pub(super) fn activate_picture(&mut self, control: Control, keyboard: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.imaging.as_ref().is_none_or(|v| v.editing) { return; }
        self.focus_picture(control, keyboard, w, cx);
        match control {
            Control::Dismiss | Control::Cancel => self.close_image(w, cx),
            Control::Apply => self.apply_image(w, cx),
            Control::Button(action) => self.image_action(action, w, cx),
            _ => {}
        }
    }

    pub(crate) fn image_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.menu != Menu::ImageEditor { return false; }
        let Some(v) = &mut self.work.imaging else { return true; };
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let cmd = mods.platform || mods.control;
        v.update_focus(w, cx);
        if v.editing { cx.stop_propagation(); return true; }
        if matches!(v.nav.focus, Some(Control::Field(i)) if v.fields[i].read(cx).marked_range.is_some()) { return true; }
        if key == "tab" && !cmd && !mods.alt {
            let next = v.nav.adjacent(mods.shift);
            if let Some(next) = next { self.focus_picture(next, true, w, cx); }
        } else if let Some(Control::Field(i)) = v.nav.focus {
            match key {
                "enter" => {
                    v.commit_active(w, cx);
                    v.nav.after_field = Some(i);
                    self.focus.focus(w, cx);
                }
                "escape" => {
                    v.sync(None, w, cx);
                    v.fields[i].update(cx, |t, cx| t.highlight_all(w, cx));
                }
                "up" | "down" if i != 2 && !cmd => {
                    let delta = if key == "up" { 1. } else { -1. };
                    let (step, min, max) = if i < 2 { (1., 1., 8192.) } else { (0.1, if i < 5 { 0. } else { 0.1 }, 100.) };
                    let n = v.fields[i].read(cx).content.parse::<f32>().unwrap_or(0.);
                    let next = ((n + delta * step).clamp(min, max) * 10.).round() / 10.;
                    v.fields[i].update(cx, |t, cx| t.set(&next.to_string(), w, cx));
                }
                _ => return true,
            }
        } else if key == "escape" && !e.is_held {
            if v.pointer.is_some() { v.end(true); v.sync(None, w, cx); }
            else if v.palette {
                v.palette = false;
                self.focus_picture(Control::Button(Action::Palette), true, w, cx);
            } else { self.close_image(w, cx); }
        } else if cmd && key == "z" && !e.is_held {
            self.image_action(Action::Undo(mods.shift), w, cx);
        } else if matches!(key, "backspace" | "delete") && v.page == Page::Masks && !e.is_held {
            self.image_action(Action::Remove, w, cx);
        } else if let Some(Control::Slider(i)) = v.nav.focus {
            let (value, min, max) = v.slider(i);
            let page = (max - min + 5) / 10;
            let next = match key {
                "down" | "left" => value - 1,
                "up" | "right" => value + 1,
                "pageup" => value + page,
                "pagedown" => value - page,
                "home" => min,
                "end" => max,
                _ => value,
            }.clamp(min, max);
            if next != value {
                v.nav.ring = true;
                self.image_action(Action::Tune(i, next), w, cx);
            }
        } else if !cmd && matches!(key, "space" | "enter") && !e.is_held && let Some(target) = v.nav.focus {
            self.activate_picture(target, true, w, cx);
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

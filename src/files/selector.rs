//! Both file dialogs use the same select menu. Highlighting an option never
//! changes a preview until the choice is accepted.
use super::*;
use crate::shell::BarButton;
use std::time::Instant;

pub(super) fn sequence_label(before: bool) -> &'static str {
    // The legacy English dictionary falls back to the short Korean labels.
    match (interface::current(), before) {
        (2, true) => "前",
        (2, false) => "後",
        (_, true) => "앞",
        (_, false) => "뒤",
    }
}

pub(super) struct Popup {
    menu: Menu,
    anchor: Bounds<Pixels>,
    rect: Bounds<Pixels>,
    labels: Vec<String>,
    offsets: Vec<f32>,
    selected: usize,
    cursor: usize,
    search: String,
    last_key: Instant,
    motion: MenuMotion,
    highlights: Vec<style::SelectionHighlight>,
}

impl Dialog {
    pub(super) fn sequence_choice(&self) -> Option<bool> {
        self.selector.as_ref().filter(|p| p.menu == Menu::Rename && !p.motion.closing).map(|p| p.cursor == 0)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn selector_moving(&self) -> bool {
        self.selector.as_ref().is_some_and(|p| p.motion.running())
    }
}

// The popover is hosted outside the workspace and inherits normal tracking.
fn option_face(ink: u32) -> Lettering {
    Lettering { size: interface::size(13.), weight: 450., spacing: 0., ink }
}

fn row_offsets(labels: &[String], width: f32, w: &Window) -> Vec<f32> {
    let face = option_face(0);
    let step = interface::size(28.).max(35.);
    let mut offsets = vec![0.];
    for title in labels {
        let lines = face.normal_lines(title, px(width), None, w);
        let height = step.max(12. + leading(face.size, 1.4) * lines.len() as f32);
        offsets.push(offsets.last().unwrap() + height);
    }
    offsets
}

impl Popup {
    fn reveal(&self, scroll: &ScrollHandle) {
        let room = f32::from(self.rect.size.height) - 2.;
        let top = self.offsets[self.cursor] + 5.;
        let bottom = self.offsets[self.cursor + 1] + 5.;
        let y = (-f32::from(scroll.offset().y)).clamp((bottom - room).min(top).max(0.), top);
        scroll.set_offset(point(px(0.), px(-y)));
    }

    fn navigate(&mut self, key: &str) {
        let last = self.labels.len() - 1;
        self.cursor = match key {
            "up" => self.cursor.saturating_sub(1),
            "down" => (self.cursor + 1).min(last),
            "home" => 0,
            "end" => last,
            "pageup" => self.cursor.saturating_sub(8),
            "pagedown" => (self.cursor + 8).min(last),
            _ if key.chars().count() == 1 => {
                if self.last_key.elapsed().as_millis() >= 800 { self.search.clear(); }
                self.last_key = Instant::now();
                self.search.push_str(&key.to_lowercase());
                self.labels.iter().position(|name| name.to_lowercase().starts_with(&self.search)).unwrap_or(self.cursor)
            }
            _ => self.cursor,
        };
    }
}

impl Desk {
    fn file_select_name(&self) -> &'static str {
        if self.menu == Menu::Rename { "name-position" } else { "move-destination" }
    }

    pub(super) fn file_select_label(&self, label: Div, enabled: bool, cx: &Context<Self>) -> Stateful<Div> {
        label.id("file-select-label").when(enabled, |n| n
            .on_click(cx.listener(|s, _, w, cx| s.toggle_file_select(w, cx))))
    }

    pub(super) fn file_select_field(&self, field: Div, name: &'static str, cx: &Context<Self>) -> Stateful<Div> {
        keyboard::focusable(field, name, cx).cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                s.toggle_file_select(w, cx);
                cx.notify();
            }))
    }

    fn file_select_options(&self) -> Option<(usize, Vec<String>)> {
        match self.menu {
            Menu::MoveFiles => self.destinations(),
            Menu::Rename if self.files.mode.sequence => Some((usize::from(!self.files.mode.before),
                [true, false].map(|before| sequence_label(before).to_owned()).to_vec())),
            _ => None,
        }
    }

    fn toggle_file_select(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.keys.select_search = Default::default();
        if self.files.selector.as_ref().is_some_and(|p| !p.motion.closing) {
            self.close_file_select(cx);
            return;
        }
        let Some((focus, anchor)) = self.keys.option_target(self.file_select_name()) else { return };
        let Some((selected, labels)) = self.file_select_options() else { return; };
        focus.focus(w, cx);
        let local = self.content_bounds(anchor);
        let face = option_face(0);
        // Use the same CJK word spacing for the menu width and its rows.
        // Rounding down here can wrap the final syllable of a long path.
        let widest = labels.iter().filter_map(|name| {
            face.normal_lines(name, px(self.width), Some(1), w).first().map(|line| f32::from(line.width))
        }).fold(0., f32::max).ceil();
        // Border and padding, then the check column, gap and horizontal padding.
        let min_width = f32::from(local.size.width).max(146.);
        let fit = |extra: f32| (widest + 56. + extra).max(min_width).min(self.width - 16.);
        let mut width = fit(0.);
        let mut offsets = row_offsets(&labels, width - 56., w);
        let total = offsets.last().unwrap() + 12.;
        let (above, below) = self.room_around(anchor);
        let up = below < px(total.min(420.) + 12.) && above > below;
        let height = total.min(420.).min(f32::from(if up { above } else { below }) - 12.).max(12.);
        if total > height {
            width = fit(10.);
            offsets = row_offsets(&labels, width - 66., w);
        }
        let x = local.left().min(px(self.width - width - 8.)).max(px(8.));
        let y = if up { local.top() - px(height + 4.) } else { local.bottom() + px(4.) };
        let rect = Bounds::new(point(x, y), size(px(width), px(height)));
        let now = Instant::now();
        let popup = Popup {
            menu: self.menu, anchor, rect, labels, offsets, selected, cursor: selected, search: String::new(),
            last_key: now, motion: MenuMotion::new(now, !cx.global::<settings::Motion>().reduced(cx)),
            highlights: Vec::new(),
        };
        self.keys.inner = ScrollHandle::new();
        popup.reveal(&self.keys.inner);
        self.files.selector = Some(popup);
        cx.notify();
    }

    fn close_file_select(&mut self, cx: &mut Context<Self>) {
        if cx.global::<settings::Motion>().reduced(cx) {
            self.files.selector = None;
        } else if let Some(popup) = &mut self.files.selector {
            popup.motion.advance(false, Instant::now());
        }
        cx.notify();
    }

    fn choose_file_option(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(popup) = &self.files.selector else { return };
        if self.menu != popup.menu || popup.motion.closing { return; }
        let changed = index != popup.selected;
        self.close_file_select(cx);
        if changed { self.apply_file_option(index, cx); }
    }

    fn apply_file_option(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.menu {
            Menu::MoveFiles => self.set_destination(index, cx),
            Menu::Rename => self.rename_position(index == 0, cx),
            _ => {}
        }
    }

    pub(crate) fn file_select_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if mods.platform || mods.control { return false; }
        let focused = self.keys.option_target(self.file_select_name()).is_some_and(|(focus, _)| focus.is_focused(w));
        if let Some(popup) = self.files.selector.as_mut().filter(|p| !p.motion.closing) {
            if !focused || key == "tab" {
                self.close_file_select(cx);
                return false;
            }
            match key {
                "escape" | "f4" => self.close_file_select(cx),
                "up" if mods.alt => self.close_file_select(cx),
                "enter" | "space" => {
                    let current = popup.cursor;
                    if !e.is_held { self.choose_file_option(current, cx); }
                }
                _ => {
                    popup.navigate(key);
                    popup.reveal(&self.keys.inner);
                }
            }
            return true;
        }
        if focused && matches!(key, "up" | "down" | "enter" | "space" | "f4") {
            if !e.is_held { self.toggle_file_select(w, cx); }
            return true;
        }
        if focused && let Some(prefix) = self.keys.select_search.typed(e, w, cx)
            && let Some((selected, labels)) = self.file_select_options() {
            if let Some(i) = prefix.find(labels.len(), Some(selected), |i| &labels[i]) && i != selected {
                self.apply_file_option(i, cx);
            }
            return true;
        }
        false
    }

    pub(crate) fn file_select_view(&mut self, w: &mut Window, cx: &Context<Self>) -> Option<Div> {
        let popup = self.files.selector.as_ref()?;
        if self.menu != popup.menu || self.keys.option_target(self.file_select_name())
            .is_none_or(|(handle, anchor)| anchor != popup.anchor || !handle.is_focused(w)) {
            self.files.selector = None;
            return None;
        }
        let popup = self.files.selector.as_mut()?;
        popup.motion.advance(!popup.motion.closing, Instant::now());
        if popup.motion.running() {
            w.request_animation_frame();
        } else if popup.motion.closing {
            self.files.selector = None;
            return None;
        }
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        popup.highlights.resize_with(popup.labels.len(), style::SelectionHighlight::default);
        for (i, row) in popup.highlights.iter_mut().enumerate() {
            row.update(popup.cursor == i, reduced, w);
        }
        let c = self.c;
        let popup = self.files.selector.as_ref()?;
        let scroll = &self.keys.inner;
        let rect = popup.rect;
        let frame = popup.motion.frame;
        let overflow = px(*popup.offsets.last()? + 12.) > rect.size.height;
        let gutter = if overflow { 10. } else { 0. };
        let width = f32::from(rect.size.width) - 56. - gutter;
        let mut list = col().size_full().p(px(5.)).id("file-select-list").overflow_y_scroll();
        for (i, title) in popup.labels.iter().enumerate() {
            let selected = popup.selected == i;
            let key = BarButton::Context(self.menu, "file-option", i);
            let hover = self.bar_hover.amount(key);
            let (ink, background) = popup.highlights[i].option_colors(c, hover);
            let face = option_face(ink);
            let lines = face.normal_lines(title, px(width), None, w);
            let option = row().w_full().flex_none().h(px(popup.offsets[i + 1] - popup.offsets[i]))
                .rounded(px(6.)).px(px(10.)).gap(px(10.))
                .bg(rgb(background))
                .child(center().size(px(14.)).flex_none().when(selected, |n| n.child(icon("Check", 14., c.accent))))
                .child(shaped_paragraph(lines, width, leading(face.size, 1.4)));
            if popup.motion.closing {
                list = list.child(option);
            } else {
                let option = option.id(("file-option", i)).cursor_pointer()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.choose_file_option(i, cx);
                    }));
                list = list.child(self.bar_button(option, key, cx));
            }
        }
        let anchor = popup.anchor;
        let content = self.scroll_region(list, scroll, 90, cx).pr(px(gutter));
        let scale = frame.scale;
        let up = rect.top() < self.content_bounds(anchor).top();
        let offset = if up { rect.size.height * (1. - scale) } else { px(0.) };
        let panel = col().absolute().left(rect.left()).top(rect.top() + offset + px(frame.y))
            .w(rect.size.width * scale).h(rect.size.height * scale).opacity(frame.alpha)
            .rounded(c.card_radius_or(10.).min(px(16.))).border_1().border_color(rgb(c.edge))
            .shadow(dropdown_shadow()).bg(rgb(c.card)).overflow_hidden().child(content);
        if popup.motion.closing { return Some(panel); }
        Some(panel.occlude()
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                if !anchor.contains(&e.position) { s.close_file_select(cx); }
            })))
    }
}

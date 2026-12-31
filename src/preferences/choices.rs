//! The field keeps its value while the menu has a separate keyboard cursor.
use super::*;
use std::time::Instant;

pub(super) struct Popup {
    list: List,
    cursor: Option<usize>,
    motion: MenuMotion,
    origin: Pixels,
    viewport: Size<Pixels>,
    active: bool,
}

impl Panel {
    pub(super) fn toggle_choices(&mut self, list: List, w: &Window) {
        self.typeahead = None;
        if self.selected.take().is_some_and(|(open, _)| open == list) { return; }
        self.choices = ScrollHandle::new();
        self.selected = Some((list, self.index(list)));
        *self.popup.get_mut() = Some(Popup {
            list, cursor: None, origin: self.scroll.offset().y, viewport: w.viewport_size(),
            active: w.is_window_active(), motion: MenuMotion::new(Instant::now(), true),
        });
    }

    pub(super) fn sync_choices(&mut self, w: &Window, automated: bool) {
        let Some(popup) = self.popup.get_mut() else { return; };
        if self.scroll.offset().y != popup.origin || popup.viewport != w.viewport_size()
            || !automated && popup.active && !w.is_window_active() {
            self.selected = None;
            self.popup.get_mut().take();
        }
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn choice_moving(&self) -> bool {
        self.popup.borrow().as_ref().is_some_and(|p| p.motion.running() || p.motion.closing == self.selected.is_some())
    }
}

struct Rows {
    count: usize,
    row: f32,
    title: f32,
}

impl Rows {
    fn top(&self, index: usize) -> f32 {
        let groups = 1 + usize::from(index >= interface::BUNDLED.len() && self.count > interface::BUNDLED.len());
        self.row * index as f32 + self.title * groups as f32
    }

    fn reveal(&self, cursor: usize, scroll: f32, height: f32) -> f32 {
        // scrollIntoView(nearest) includes the popup padding at either end.
        let top = self.top(cursor) + 5.;
        let bottom = top + self.row;
        let limit = (self.top(self.count) + 10. - height).max(0.);
        if top < scroll { top } else { scroll.max(bottom - height) }.clamp(0., limit)
    }
}

impl Desk {
    pub(crate) fn preference_choice_scroll(&self) -> ScrollHandle { self.prefs.choices.clone() }

    pub(super) fn preference_choices(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let p = &self.prefs;
        let mut state = p.popup.borrow_mut();
        let popup = state.as_mut()?;
        let list = popup.list;
        let open = p.selected.is_some();
        if cx.global::<settings::Motion>().reduced(cx) {
            if !open { *state = None; return None; }
            popup.motion = MenuMotion::new(Instant::now(), false);
        }
        popup.motion.advance(open, Instant::now());
        if popup.motion.running() { w.request_animation_frame(); }
        else if !open { *state = None; return None; }
        let frame = popup.motion.frame;
        let slot = p.form.slot(PrefAction::Show(list))?;
        let anchor = p.form.control_bounds(slot)?;
        let field = self.content_bounds(anchor);
        let values = p.titles(list);
        let rows = Rows {
            count: values.len(),
            row: interface::size(28.).max(35.),
            title: if list == List::Font { 16. + leading(interface::size(12.), 1.4) } else { 0. },
        };
        let cursor = p.selected.map(|(_, i)| i).or(popup.cursor)?;
        let selected = p.index(list);
        let available = (self.width - 16.).max(1.);
        let width = f32::from(field.size.width).max(146.).min(available);
        let left = f32::from(field.left()).clamp(8., self.width.max(width + 16.) - width - 8.);
        let full = rows.top(rows.count) + 12.;
        let above = f32::from(field.top()) - 12.;
        let below = self.height - f32::from(field.bottom()) - 12.;
        let up = below < full && above > below;
        let height = full.min(420.).min(if up { above } else { below }).max(1.);
        let top = if up { f32::from(field.top()) - 4. - height * frame.scale }
            else { f32::from(field.bottom()) + 4. };
        let mut offset = -f32::from(p.choices.offset().y);
        if popup.cursor != Some(cursor) {
            offset = rows.reveal(cursor, offset, height - 2.);
            p.choices.set_offset(point(px(0.), px(-offset)));
            popup.cursor = Some(cursor);
        }

        let c = self.c;
        let gutter = if full > height { 10. } else { 0. };
        let mut items = col().size_full().min_h_0().p(px(5.)).pr(px(5. + gutter));
        // Font lists may have hundreds of items. Only build visible rows
        // and keep group headings outside the selectable option indices.
        let mut content = col().w_full().relative().flex_none().h(px(rows.top(rows.count)));
        let first = ((offset - 2. * rows.title - 5.) / rows.row).floor().max(0.) as usize;
        let end = ((offset + height) / rows.row).ceil() as usize + 1;
        for (i, value) in values.iter().enumerate().take(end).skip(first) {
            let y = rows.top(i);
            if list == List::Font && (i == 0 || i == interface::BUNDLED.len()) {
                let title = if i == 0 {
                    ["프로그램 포함 폰트", "Bundled Fonts", "同梱フォント"][interface::current()]
                } else { interface::tr("시스템 폰트") };
                content = content.child(row().absolute().top(px(y - rows.title)).h(px(rows.title))
                    .px(px(8.)).child(label(title.to_owned(), 12., 650., c.muted)));
            }
            let current = i == cursor;
            // Keyboard navigation changes the active option but does not
            // move the pointer off the option it was hovering.
            let pointed = open && !current && w.last_input_was_keyboard() && gpui::Bounds::new(
                point(px(left + 6.), self.titlebar + px(top + 6. + y - offset)),
                size(px(width - 12. - gutter), px(rows.row)),
            ).contains(&w.mouse_position());
            let item = row().absolute().top(px(y)).w_full().h(px(rows.row)).gap(px(10.)).px(px(10.)).rounded(px(6.))
                .text_color(rgb(if current || pointed { c.accent } else { c.ink }))
                .when(pointed, |n| n.bg(rgb(c.hover)))
                .when(current, |n| n.bg(rgb(c.tint)))
                .child(center().size(px(14.)).flex_none().when(selected == i, |n| n.child(icon("Check", 14., c.accent))))
                .child(div().flex_1().min_w_0().truncate().font(interface::ui_font(450.))
                    .text_size(px(interface::size(13.))).line_height(px(leading(interface::size(13.), 1.4)))
                    .child(view::choice_name(list, value)));
            content = content.child(item.id(("pref-choice", i)).when(open, |n| n.cursor_pointer()
                .when(!current, |n| n.hover(move |n| n.bg(rgb(c.hover)).text_color(rgb(c.accent))))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.prefs.keyboard_nav = false;
                    s.accept_preference_choice(list, i);
                    cx.stop_propagation();
                    cx.notify();
                }))));
        }
        items = items.child(content);
        let menu = col().absolute().left(px(left)).top(px(top + frame.y)).opacity(frame.alpha)
            .w(px(width * frame.scale)).h(px(height * frame.scale)).overflow_hidden()
            .rounded(c.card_radius_or(10.).min(px(16.))).shadow(dropdown_shadow())
            .border_1().border_color(rgb(c.edge)).bg(rgb(c.card))
            .child(self.scroll_region(items.id("pref-choice-list").overflow_y_scroll(), &p.choices, 97, cx));
        if !open { return Some(menu); }
        let trigger = p.form.bounds(slot).unwrap_or(anchor);
        Some(menu.occlude().on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
        }).on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if trigger.contains(&e.position) { return; }
            s.prefs.selected = None;
            cx.notify();
        })))
    }
}

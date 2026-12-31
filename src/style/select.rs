//! Single-select popovers in the reader and audio windows. The checked
//! option stays unchanged while the user moves the cursor or types a prefix.
use super::*;
use std::time::Instant;

const ROW: f32 = 35.;

pub(crate) struct SelectPopup<F> {
    pub field: F,
    pub cursor: usize,
    pub anchor: Bounds<Pixels>,
    pub motion: MenuMotion,
    viewport: Size<Pixels>,
    labels: Vec<String>,
    last: usize,
    width: Pixels,
    prefix: String,
    last_key: Instant,
    pub scroll: ScrollHandle,
    revealed: Option<usize>,
}

fn reveal(index: usize, offset: f32, height: f32) -> f32 {
    let top = 5. + ROW * index as f32;
    offset.min(top).max(top + ROW - height).max(0.)
}

fn available_height(anchor: Bounds<Pixels>, viewport: Pixels, count: usize, w: &Window) -> (Pixels, bool) {
    let above = anchor.top() - crate::titlebar::height(w);
    let below = viewport - above - anchor.size.height;
    let full = px(ROW * count as f32 + 12.).min(px(420.));
    let up = below < full + px(12.) && above > below;
    (full.min((if up { above } else { below }) - px(12.)).max(px(12.)), up)
}

impl<F> SelectPopup<F> {
    pub(crate) fn new(field: F, anchor: Bounds<Pixels>, labels: Vec<String>, selected: usize,
        last: usize, w: &Window, cx: &App) -> Self {
        // A manual preset has a checked, disabled last row.
        let cursor = if selected <= last { selected } else { 0 };
        let viewport = crate::titlebar::viewport(w);
        let height = available_height(anchor.inset(px(-1.)), viewport.height, labels.len(), w).0;
        let gutter = if height < px(ROW * labels.len() as f32 + 12.) { 10. } else { 0. };
        let width = labels.iter().map(|text| Lettering::option_width(text, w) + px(56. + gutter))
            .fold(px(146.).max(anchor.size.width + px(2.)), Pixels::max).min(viewport.width - px(16.));
        let now = Instant::now();
        Self {
            field, anchor, cursor, viewport, labels, last, width,
            motion: MenuMotion::new(now, !cx.global::<crate::settings::Motion>().reduced(cx)),
            prefix: String::new(), last_key: now, scroll: ScrollHandle::new(), revealed: None,
        }
    }

    pub(crate) fn anchored(&self, bounds: Option<Bounds<Pixels>>, w: &Window) -> bool {
        bounds == Some(self.anchor) && self.viewport == crate::titlebar::viewport(w)
    }

    fn layout(&self, w: &Window) -> (Bounds<Pixels>, bool) {
        // Controls records the canvas inside the field's one-pixel border.
        let anchor = self.anchor.inset(px(-1.));
        let above = anchor.top() - crate::titlebar::height(w);
        let (height, up) = available_height(anchor, self.viewport.height, self.labels.len(), w);
        let x = anchor.left().min(self.viewport.width - self.width - px(8.)).max(px(8.));
        let y = if up { above - px(4.) - height } else { above + anchor.size.height + px(4.) };
        (Bounds::new(point(x, y), size(self.width, height)), up)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn option_point(&self, w: &Window, last: bool) -> Point<Pixels> {
        let (rect, _) = self.layout(w);
        let y = rect.top() + px(6. + ROW * 0.5 + if last { ROW * self.last as f32 } else { 0. });
        point(rect.center().x, y + crate::titlebar::height(w) + self.scroll.offset().y)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn position(&self, w: &Window) -> [f32; 5] {
        let (rect, _) = self.layout(w);
        [rect.left().into(), rect.top().into(), rect.size.width.into(), rect.size.height.into(), -f32::from(self.scroll.offset().y)]
    }

    pub(crate) fn navigate(&mut self, key: &str) {
        self.cursor = match key {
            "up" => self.cursor.saturating_sub(1),
            "down" => (self.cursor + 1).min(self.last),
            "pageup" => self.cursor.saturating_sub(8),
            "pagedown" => (self.cursor + 8).min(self.last),
            "home" => 0,
            "end" => self.last,
            _ if key.chars().count() == 1 => {
                if self.last_key.elapsed().as_millis() >= 800 { self.prefix.clear(); }
                self.last_key = Instant::now();
                self.prefix.push_str(&key.to_lowercase());
                (0..=self.last).find(|&i| self.labels[i].to_lowercase().starts_with(&self.prefix)).unwrap_or(self.cursor)
            }
            _ => self.cursor,
        };
    }

    pub(crate) fn view<T: 'static>(&mut self, selected: usize, c: Colors, w: &Window, cx: &Context<T>,
        choose: impl Copy + Fn(&mut T, usize, &mut Window, &mut Context<T>) + 'static) -> Option<Div> {
        let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
        if !reduced { self.motion.advance(!self.motion.closing, Instant::now()); }
        if self.motion.closing && (reduced || !self.motion.running()) { return None; }
        if !reduced && self.motion.running() { w.request_animation_frame(); }
        let frame = if reduced { MenuFrame::OPEN } else { self.motion.frame };
        let (rect, up) = self.layout(w);
        let y = rect.top() + px(frame.y) + if up { rect.size.height * (1. - frame.scale) } else { px(0.) };
        let height = f32::from(rect.size.height) - 2.;
        let limit = (ROW * self.labels.len() as f32 + 10. - height).max(0.);
        let gutter = if limit > 0. { 10. } else { 0. };
        let mut offset = -f32::from(self.scroll.offset().y);
        if self.revealed != Some(self.cursor) {
            offset = reveal(self.cursor, offset, height).min(limit);
            self.scroll.set_offset(point(px(0.), px(-offset)));
            self.revealed = Some(self.cursor);
        }
        let mut rows = col().size_full().min_h_0().p(px(5.)).pr(px(5. + gutter));
        for (i, label) in self.labels.iter().enumerate() {
            let current = i == self.cursor;
            let enabled = i <= self.last;
            let top = rect.top() + px(6. + ROW * i as f32 - offset) + crate::titlebar::height(w);
            let bounds = Bounds::new(point(rect.left() + px(6.), top), size(rect.size.width - px(12. + gutter), px(ROW)));
            // Keyboard input hides GPUI's usual hover highlight. Keep the
            // option under the mouse distinct from cursor and check mark.
            let hover = enabled && w.last_input_was_keyboard() && bounds.contains(&w.mouse_position());
            let item = row().w_full().flex_none().h(px(ROW)).px(px(10.)).gap(px(10.)).rounded(px(6.))
                .text_color(rgb(if current || hover { c.accent } else { c.ink }))
                .when(current || hover, |n| n.bg(rgb(if current { c.tint } else { c.hover })))
                .child(center().size(px(14.)).flex_none().when(i == selected, |n| n.child(icon("Check", 14., c.accent))))
                .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden()
                    .font(crate::interface::ui_font(450.)).text_size(px(13.))
                    .line_height(px(18.2)).child(label.clone()));
            if self.motion.closing || !enabled {
                rows = rows.child(item.when(!enabled, |n| n.opacity(0.5)));
            } else {
                rows = rows.child(item.id(("select-option", i)).cursor_pointer()
                    .when(!current, |n| n.hover(move |n| n.bg(rgb(c.hover)).text_color(rgb(c.accent))))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        choose(s, i, w, cx);
                        cx.stop_propagation();
                    })));
            }
        }
        let list = col().absolute().left(rect.left()).top(y)
            .w(rect.size.width * frame.scale).h(rect.size.height * frame.scale).opacity(frame.alpha)
            .rounded(c.card_radius_or(10.).min(px(16.))).border_1().border_color(rgb(c.edge))
            .bg(rgb(c.card)).shadow(dropdown_shadow()).overflow_hidden()
            .child(rows.id("select-options").overflow_y_scroll().track_scroll(&self.scroll));
        if self.motion.closing { return Some(list); }
        Some(list.occlude().on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::reveal;

    #[test]
    fn short_select_reveals_only_the_clipped_part_of_the_target() {
        assert_eq!(reveal(8, 0., 262.), 58.);
        assert_eq!(reveal(10, 58., 262.), 128.);
        assert_eq!(reveal(2, 128., 262.), 75.);
        assert_eq!(reveal(3, 75., 262.), 75.);
    }
}

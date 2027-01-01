//! Single-select popovers in the editors, reader and audio windows. The checked
//! option stays unchanged while the user moves the cursor or types a prefix.
use super::*;
use std::time::Instant;

const ROW: f32 = 35.;

// A closed HTML select changes the value immediately. Repeating a single
// letter cycles through matches, while a longer prefix starts at the current row.
#[derive(Clone, Default)]
pub(crate) struct SelectSearch {
    last: Option<(WeakFocusHandle, Instant)>,
    prefix: String,
}

pub(crate) struct SelectPrefix {
    text: String,
    cycle: bool,
}

impl SelectPrefix {
    pub(crate) fn find<S: AsRef<str>>(&self, len: usize, selected: Option<usize>, label: impl Fn(usize) -> S) -> Option<usize> {
        let start = selected.map_or(0, |i| i + usize::from(self.cycle));
        (0..len).map(|n| (start + n) % len)
            .find(|&i| label(i).as_ref().trim_start().to_lowercase().starts_with(&self.text))
    }
}

impl SelectSearch {
    pub(crate) fn typed(&mut self, e: &KeyDownEvent, w: &Window, cx: &App) -> Option<SelectPrefix> {
        let mods = e.keystroke.modifiers;
        let key = e.keystroke.key_char.as_deref().unwrap_or(&e.keystroke.key);
        if e.prefer_character_input || mods.control || mods.platform || mods.alt
            || key.chars().count() != 1 || key.trim().is_empty() {
            self.last = None;
            return None;
        }
        let focus = w.focused(cx)?;
        let now = Instant::now();
        if self.last.as_ref().is_none_or(|(field, at)| field != &focus || now.duration_since(*at).as_secs() >= 1) {
            self.prefix.clear();
        }
        self.last = Some((focus.downgrade(), now));
        let key = key.to_lowercase();
        if self.prefix != key { self.prefix.push_str(&key); }
        Some(SelectPrefix { text: self.prefix.clone(), cycle: self.prefix == key })
    }
}

enum MenuRows {
    Fixed { last: usize },
    Workspace { headings: Vec<(usize, &'static str)> },
    Document { limit: Pixels },
}

impl SelectionHighlight {
    pub(crate) fn option_colors(&self, c: Colors, hover: f32) -> (u32, u32) {
        let ink = mix(c.ink, c.accent, hover.max(self.amount));
        let background = mix(mix(c.card, c.hover, hover), c.tint, self.amount);
        (ink, background)
    }
}

// Long font lists and chapter ranges only keep transitions for mounted rows.
#[derive(Default)]
pub(crate) struct SelectEffects(std::collections::HashMap<usize, (Visibility, SelectionHighlight)>);

impl SelectEffects {
    pub(crate) fn retain(&mut self, visible: std::ops::Range<usize>) {
        self.0.retain(|i, _| visible.contains(i));
    }

    pub(crate) fn colors(&mut self, i: usize, current: bool, over: bool, c: Colors, reduced: bool, w: &Window) -> (u32, u32) {
        let (hover, cursor) = self.0.entry(i).or_default();
        let hover = hover.ease_out(over, 300., reduced, w);
        cursor.update(current, reduced, w);
        cursor.option_colors(c, hover)
    }
}

pub(crate) struct SelectPopup<F> {
    pub field: F,
    pub cursor: usize,
    pub anchor: Bounds<Pixels>,
    pub motion: MenuMotion,
    viewport: Size<Pixels>,
    labels: Vec<String>,
    last: usize,
    width: Pixels,
    rows: Vec<std::ops::Range<f32>>,
    editor: bool,
    face: Lettering,
    headings: Vec<(usize, &'static str)>,
    prefix: String,
    last_key: Instant,
    pub scroll: ScrollHandle,
    revealed: Option<usize>,
    effects: SelectEffects,
}

fn reveal(top: f32, row: f32, offset: f32, height: f32) -> f32 {
    offset.min(top).max(top + row - height).max(0.)
}

fn available_height(anchor: Bounds<Pixels>, viewport: Pixels, content: Pixels, w: &Window) -> (Pixels, bool) {
    let above = anchor.top() - crate::titlebar::height(w);
    let below = viewport - above - anchor.size.height;
    let full = content.min(px(420.));
    let up = below < full + px(12.) && above > below;
    (full.min((if up { above } else { below }) - px(12.)).max(px(12.)), up)
}

impl<F> SelectPopup<F> {
    pub(crate) fn new(field: F, anchor: Bounds<Pixels>, labels: Vec<String>, selected: usize,
        last: usize, w: &Window, cx: &App) -> Self {
        Self::build(field, anchor, labels, selected, MenuRows::Fixed { last }, w, cx)
    }

    // In the workspace, field and menu typography follow the app's scale.
    // Optgroup headings take layout space without becoming keyboard stops.
    pub(crate) fn workspace(field: F, anchor: Bounds<Pixels>, labels: Vec<String>, selected: usize,
        headings: Vec<(usize, &'static str)>, w: &Window, cx: &App) -> Self {
        Self::build(field, anchor, labels, selected, MenuRows::Workspace { headings }, w, cx)
    }

    // Outside a dialog the browser mounts the menu on the document body.
    // It inherits normal letter spacing even if the field uses tighter text.
    pub(crate) fn document(field: F, anchor: Bounds<Pixels>, labels: Vec<String>, selected: usize,
        limit: Pixels, w: &Window, cx: &App) -> Self {
        Self::build(field, anchor, labels, selected, MenuRows::Document { limit }, w, cx)
    }

    fn build(field: F, anchor: Bounds<Pixels>, labels: Vec<String>, selected: usize,
        rows: MenuRows, w: &Window, cx: &App) -> Self {
        let editor = !matches!(rows, MenuRows::Fixed { .. });
        let mut face = Lettering::workspace(13., 400., 0);
        let (last, headings, limit) = match rows {
            MenuRows::Fixed { last } => {
                face.size = 13.;
                (last, vec![], None)
            }
            MenuRows::Workspace { headings } => (labels.len() - 1, headings, None),
            MenuRows::Document { limit } => {
                face.spacing = 0.;
                (labels.len() - 1, vec![], Some(limit))
            }
        };
        let row_height = if editor { crate::interface::size(28.).max(ROW) } else { ROW };
        // A manual preset has a checked, disabled last row.
        let cursor = if selected <= last { selected } else { 0 };
        let viewport = crate::titlebar::viewport(w);
        let widths: Vec<_> = labels.iter().map(|text| {
            if editor { face.shape(text, w).width } else { Lettering::option_width(text, w) }
        }).collect();
        let intrinsic = widths.iter().copied().max().unwrap_or_default();
        let mut gutter = 0.;
        let (width, rows) = loop {
            let inset = px(56. + gutter);
            let width = (intrinsic + inset).min(limit.unwrap_or(viewport.width))
                .max(px(146.)).max(anchor.size.width + px(2.)).min(viewport.width - px(16.));
            let text_width = (width - inset).max(px(1.));
            let mut edge = 5.;
            let mut rows = Vec::with_capacity(labels.len());
            for (i, label) in labels.iter().enumerate() {
                if headings.iter().any(|(at, _)| *at == i) { edge += Self::heading_height(); }
                let top = edge;
                let lines = if editor && widths[i] > text_width {
                    face.normal_lines(label, text_width, None, w).len()
                } else { 1 };
                edge += row_height.max(12. + leading(face.size, 1.4) * lines as f32);
                rows.push(top..edge);
            }
            let content = px(edge + 7.);
            let height = available_height(anchor.inset(px(-1.)), viewport.height, content, w).0;
            if height >= content || gutter > 0. { break (width, rows); }
            gutter = 10.;
        };
        let now = Instant::now();
        Self {
            field, anchor, cursor, viewport, labels, last, width, rows, editor, face, headings,
            motion: MenuMotion::new(now, !cx.global::<crate::settings::Motion>().reduced(cx)),
            prefix: String::new(), last_key: now, scroll: ScrollHandle::new(), revealed: None,
            effects: Default::default(),
        }
    }

    pub(crate) fn disable_after(&mut self, last: usize) {
        self.last = self.last.min(last);
        self.cursor = self.cursor.min(self.last);
    }

    fn heading_height() -> f32 { crate::interface::size(12.) * 1.4 + 16. }

    fn rows_end(&self) -> f32 { self.rows.last().map_or(5., |row| row.end) }

    pub(crate) fn anchored(&self, bounds: Option<Bounds<Pixels>>, w: &Window) -> bool {
        bounds == Some(self.anchor) && self.viewport == crate::titlebar::viewport(w)
    }

    pub(crate) fn contains(&self, p: Point<Pixels>, w: &Window) -> bool {
        !self.motion.closing && self.layout(w).0.contains(&(p - point(px(0.), crate::titlebar::height(w))))
    }

    fn layout(&self, w: &Window) -> (Bounds<Pixels>, bool) {
        // Controls records the canvas inside the field's one-pixel border.
        let anchor = self.anchor.inset(px(-1.));
        let above = anchor.top() - crate::titlebar::height(w);
        let (height, up) = available_height(anchor, self.viewport.height, px(self.rows_end() + 7.), w);
        let x = anchor.left().min(self.viewport.width - self.width - px(8.)).max(px(8.));
        let y = if up { above - px(4.) - height } else { above + anchor.size.height + px(4.) };
        (Bounds::new(point(x, y), size(self.width, height)), up)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn option_point(&self, w: &Window, last: bool) -> Point<Pixels> {
        let (rect, _) = self.layout(w);
        let row = &self.rows[if last { self.last } else { 0 }];
        let y = rect.top() + px(1. + (row.start + row.end) * 0.5);
        point(rect.center().x, y + crate::titlebar::height(w) + self.scroll.offset().y)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn position(&self, w: &Window) -> [f32; 5] {
        let (rect, _) = self.layout(w);
        [rect.left().into(), rect.top().into(), rect.size.width.into(), rect.size.height.into(), -f32::from(self.scroll.offset().y)]
    }

    fn reveal_cursor(&mut self, height: f32) {
        let row = &self.rows[self.cursor];
        let limit = (self.rows_end() + 5. - height).max(0.);
        let target = reveal(row.start, row.end - row.start, -f32::from(self.scroll.offset().y), height).min(limit);
        self.scroll.set_offset(point(px(0.), px(-target)));
        self.revealed = Some(self.cursor);
    }

    pub(crate) fn navigate(&mut self, key: &str, w: &Window, cx: &mut App) {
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
        if self.revealed.is_some() && self.revealed != Some(self.cursor) {
            let before = self.scroll.offset();
            self.reveal_cursor(f32::from(self.layout(w).0.size.height) - 2.);
            scroll::reveal(&self.scroll, before, w, cx);
        }
    }

    pub(crate) fn view<T: 'static>(&mut self, selected: usize, c: Colors, w: &Window, cx: &Context<T>,
        choose: impl Copy + Fn(&mut T, usize, &mut Window, &mut Context<T>) + 'static) -> Option<Div> {
        self.render(selected, c, w, cx, choose, |rows, scroll| rows.smooth_scroll(scroll).into_any_element())
    }

    pub(crate) fn workspace_view(&mut self, selected: usize, desk: &mut Desk, w: &Window, cx: &Context<Desk>,
        choose: impl Copy + Fn(&mut Desk, usize, &mut Window, &mut Context<Desk>) + 'static) -> Option<Div> {
        desk.keys.select_scroll = self.scroll.clone();
        self.render(selected, desk.c, w, cx, choose, |rows, scroll| desk.scroll_region(rows, scroll, 30, cx).into_any_element())
    }

    fn render<T: 'static>(&mut self, selected: usize, c: Colors, w: &Window, cx: &Context<T>,
        choose: impl Copy + Fn(&mut T, usize, &mut Window, &mut Context<T>) + 'static,
        wrap: impl FnOnce(Stateful<Div>, &ScrollHandle) -> AnyElement) -> Option<Div> {
        let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
        if !reduced { self.motion.advance(!self.motion.closing, Instant::now()); }
        if self.motion.closing && (reduced || !self.motion.running()) { return None; }
        if !reduced && self.motion.running() { w.request_animation_frame(); }
        let frame = if reduced { MenuFrame::OPEN } else { self.motion.frame };
        let (rect, up) = self.layout(w);
        let y = rect.top() + px(frame.y) + if up { rect.size.height * (1. - frame.scale) } else { px(0.) };
        let height = f32::from(rect.size.height) - 2.;
        let limit = (self.rows_end() + 5. - height).max(0.);
        let gutter = if limit > 0. { 10. } else { 0. };
        // Open directly at the checked value. Keys can then move the visible
        // cursor independently of the selection and the current wheel position.
        if self.revealed != Some(self.cursor) { self.reveal_cursor(height); }
        let offset = -f32::from(self.scroll.offset().y);
        let mut rows = col().size_full().min_h_0().p(px(5.)).pr(px(5. + gutter));
        // A merge range can span thousands of chapters. Preserve the full
        // scroll extent while building only the visible, ungrouped rows.
        let (start, end) = if self.headings.is_empty() && self.labels.len() > 48 {
            let start = self.rows.partition_point(|row| row.end <= offset).saturating_sub(2);
            let end = self.rows.partition_point(|row| row.start < offset + height);
            (start, (end + 2).min(self.rows.len()))
        } else { (0, self.labels.len()) };
        self.effects.retain(start..end);
        let pointer = w.mouse_position() - point(px(0.), crate::titlebar::height(w));
        if start > 0 { rows = rows.child(div().flex_none().h(px(self.rows[start].start - 5.))); }
        for (i, label) in self.labels.iter().enumerate().take(end).skip(start) {
            if let Some((_, text)) = self.headings.iter().find(|(index, _)| *index == i) {
                let size = crate::interface::size(12.);
                rows = rows.child(row().w_full().flex_none().h(px(Self::heading_height())).px(px(8.))
                    .font(crate::interface::ui_font(650.)).text_color(rgb(c.muted))
                    .text_size(px(size)).line_height(px(size * 1.4)).child(*text));
            }
            let current = i == self.cursor;
            let enabled = i <= self.last;
            let range = &self.rows[i];
            let row_height = px(range.end - range.start);
            let top = rect.top() + px(1. + range.start - offset);
            let bounds = Bounds::new(point(rect.left() + px(6.), top), size(rect.size.width - px(12. + gutter), row_height));
            // Keyboard input hides GPUI's usual hover highlight. Keep the
            // option under the mouse distinct from cursor and check mark.
            let over = enabled && rect.contains(&pointer) && bounds.contains(&pointer);
            let (ink, background) = self.effects.colors(i, current, over, c, reduced, w);
            let caption = if self.editor {
                let width = (rect.size.width - px(56. + gutter)).max(px(1.));
                let face = Lettering { ink, ..self.face };
                let lines = face.normal_lines(label, width, None, w);
                shaped_paragraph(lines, width.into(), leading(face.size, 1.4))
            } else {
                div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden()
                    .font(crate::interface::ui_font(450.)).text_size(px(self.face.size))
                    .line_height(px(self.face.size * 1.4)).child(label.clone())
            };
            let item = row().w_full().flex_none().h(row_height).px(px(10.)).gap(px(10.)).rounded(px(6.))
                .text_color(rgb(ink)).bg(rgb(background))
                .child(center().size(px(14.)).flex_none().when(i == selected, |n| n.child(icon("Check", 14., c.accent))))
                .child(caption);
            if self.motion.closing || !enabled {
                rows = rows.child(item.when(!enabled, |n| n.opacity(0.5)));
            } else {
                rows = rows.child(item.id(("select-option", i)).cursor_pointer()
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .on_hover(cx.listener(|_, _: &bool, _, cx| cx.notify()))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        choose(s, i, w, cx);
                        cx.stop_propagation();
                    })));
            }
        }
        if end < self.labels.len() {
            rows = rows.child(div().flex_none().h(px(self.rows_end() - self.rows[end].start)));
        }
        let list = col().absolute().left(rect.left()).top(y)
            .w(rect.size.width * frame.scale).h(rect.size.height * frame.scale).opacity(frame.alpha)
            .rounded(c.card_radius_or(10.).min(px(16.))).border_1().border_color(rgb(c.edge))
            .bg(rgb(c.card)).shadow(dropdown_shadow()).overflow_hidden()
            .child(wrap(rows.id("select-options").overflow_y_scroll(), &self.scroll));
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
        assert_eq!(reveal(285., 35., 0., 262.), 58.);
        assert_eq!(reveal(355., 35., 58., 262.), 128.);
        assert_eq!(reveal(75., 35., 128., 262.), 75.);
        assert_eq!(reveal(110., 35., 75., 262.), 75.);
        assert_eq!(reveal(48., 43., 0., 86.), 5.);
    }
}

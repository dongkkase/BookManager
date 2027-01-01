//! File name index. One Tab stop, independent keyboard focus and activation.
use super::*;
use crate::shell::BarButton;

const STEP: f32 = 21.;
const EDGE: f32 = 12.;
const LINE: f32 = 17.;

// All initials are one line except the numeric range when it wraps.
// Keep the list virtual even for directories with thousands of CJK initials.
#[derive(Clone, Copy)]
struct IndexRows {
    numbers: Option<usize>,
}

impl IndexRows {
    fn top(self, slot: usize) -> f32 {
        slot as f32 * STEP + if self.numbers.is_some_and(|i| slot > i) { LINE } else { 0. }
    }

    fn slot(self, y: f32) -> usize {
        let Some(i) = self.numbers else { return (y / STEP) as usize; };
        if y < self.top(i) { (y / STEP) as usize }
        else if y < self.top(i + 1) { i }
        else { ((y - LINE) / STEP) as usize }
    }
}

impl Desk {
    fn index_rows(&self, w: &Window) -> IndexRows {
        let numbers = self.browser.letters.iter().position(|&key| key == '0')
            .filter(|_| Lettering::listing(11., 700., self.c.muted).shape("0–9", w).width > px(22.));
        IndexRows { numbers }
    }

    fn reveal_initial(&self, slot: usize, w: &Window) {
        let rows = self.index_rows(w);
        let height = f32::from(self.letters.bounds().size.height);
        let offset = -f32::from(self.letters.offset().y);
        let y = offset.max(rows.top(slot + 1) - height).min(rows.top(slot));
        self.letters.set_offset(point(px(0.), px(-y)));
    }

    pub(super) fn index_width(&self) -> f32 {
        if self.browser.letters.is_empty() { return 0.; }
        if self.right_detail && !self.detail && self.has_detail_panel() { 62. } else { layout::RAIL }
    }

    fn letter_jump(&mut self, slot: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&key) = self.browser.letters.get(slot) else { return; };
        let Some(ix) = self.browser.reveal_letter(key, &self.lib) else { return; };
        self.letter_at = Some(slot);
        self.align_shelf_item(ix, w, cx);
        self.grid_offset = ix;
        self.reveal_initial(slot, w);
        self.letter_focus.focus(w, cx);
        cx.notify();
    }

    pub(crate) fn letter_key(&mut self, key: &str, shift: bool, w: &mut Window, cx: &mut Context<Self>) {
        let n = self.browser.letters.len();
        if n == 0 { return; }
        let current = self.letter_at.unwrap_or_default().min(n - 1);
        let next = match key {
            "up" | "left" => current.saturating_sub(1),
            "down" | "right" => (current + 1).min(n - 1),
            "home" => 0,
            "end" => n - 1,
            "pageup" | "pagedown" if !shift => {
                Self::scroll_area_key(&self.letters, key, w, cx);
                return;
            }
            "enter" | "space" => return self.letter_jump(current, w, cx),
            _ => return,
        };
        self.letter_at = Some(next);
        let before = self.letters.offset();
        self.reveal_initial(next, w);
        crate::style::scroll::reveal(&self.letters, before, w, cx);
        cx.notify();
    }

    pub(crate) fn letter_pointer(&mut self, y: f32, w: &mut Window, cx: &mut Context<Self>) {
        let n = self.browser.letters.len();
        if n == 0 { return; }
        let handle = &self.letters;
        let area = handle.bounds();
        let local = y - f32::from(area.top());
        let height = f32::from(area.size.height);
        if height < 2. { return; }
        let mut offset = -f32::from(handle.offset().y);
        if local < EDGE || local > height - EDGE {
            offset = (offset + if local < EDGE { -EDGE } else { EDGE }).clamp(0., f32::from(handle.max_offset().y).max(0.));
            handle.set_offset(point(px(0.), px(-offset)));
        }
        let at = self.index_rows(w).slot(local.clamp(1., height - 1.) + offset).min(n - 1);
        if self.letter_at != Some(at) { self.letter_jump(at, w, cx); }
    }

    pub(super) fn initial_index(&self, g: Grid, area: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let n = self.browser.letters.len();
        let rows = self.index_rows(w);
        let height = (rows.top(n) + 10.).min(area - 20.);
        let focus = self.letter_focus.is_focused(w);
        let over = if focus { 1. } else { self.bar_hover.letter_hover() };
        let index = col().id("index-scroll").track_focus(&self.letter_focus)
            .overflow_hidden().h(px(height)).w(px(28.)).px(px(2.)).py(px(4.)).rounded(px(14.))
            .opacity(0.85 + 0.15 * over).border_1().border_color(rgb(mix(c.line, c.edge, over)))
            .bg(rgb(mix(c.panel, c.card, over))).occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation());
        let focused = focus && (w.last_input_was_keyboard()
            || self.keys.keyboard_focus.as_ref().is_some_and(|handle| handle == &self.letter_focus));
        let offset = (-f32::from(self.letters.offset().y)).clamp(0., (rows.top(n) - height + 10.).max(0.));
        let first = rows.slot(offset).saturating_sub(1);
        let last = (rows.slot(offset + height) + 2).min(n);
        let buttons = (first..last).map(|i| {
            let key = self.browser.letters[i];
            let title = library::initial_label(key);
            let count = self.browser.initials[&key].1;
            let hint = interface::translated!("{} · {}개 항목 중 첫 항목으로 이동", title, number(count));
            let button = BarButton::Browse("index", i);
            let current = self.letter_at.unwrap_or(0).min(n - 1) == i;
            let t = if current && (focused || matches!(self.drag, Some(Drag::Letters))) { 1. }
                else { self.bar_hover.amount(button) };
            let face = Lettering::listing(11., 700., mix(c.muted, c.accent, t));
            let labels = if rows.numbers == Some(i) { vec!["0–", "9"] } else { vec![title.as_str()] };
            let node = col().items_center().justify_center().id(("index", i)).absolute().top(px(rows.top(i)))
                .h(px(rows.top(i + 1) - rows.top(i))).w_full().rounded(px(5.))
                .when(t > 0., |n| n.bg(rgba((c.tint << 8) | (255. * t).round() as u32)))
                .when(current && focused, |n| n.border_1().border_color(rgb(c.accent)))
                .cursor_pointer().children(labels.into_iter().map(|text| shaped_caption(face.shape(text, w), LINE)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    s.letter_jump(i, w, cx);
                    s.drag = Some(Drag::Letters);
                    cx.stop_propagation();
                }));
            title_hint(self.bar_button(node, button, cx), hint, c)
        });
        let rail = col().id("letters").size_full().overflow_y_scroll().smooth_scroll(&self.letters)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(div().relative().w_full().flex_none().h(px(rows.top(n))).children(buttons));
        let scrollbar = if !self.table_without_columns() && self.shelf_rows().limit(g.height) > 0. { 10. } else { 0. };
        let right = 6. + scrollbar + self.index_width() - layout::RAIL;
        div().absolute().right(px(right)).top(px((area - height) * 0.5)).child(index.child(rail))
    }
}

#[cfg(test)]
mod tests {
    use super::IndexRows;

    #[test]
    fn wrapped_numeric_label_owns_both_lines_during_a_drag() {
        let rows = IndexRows { numbers: Some(1) };
        assert_eq!(rows.top(2), 59.);
        assert_eq!(rows.slot(20.), 0);
        assert_eq!(rows.slot(21.), 1);
        assert_eq!(rows.slot(58.), 1);
        assert_eq!(rows.slot(59.), 2);
        assert_eq!(rows.slot(79.), 2);
        assert_eq!(rows.slot(80.), 3);
        assert_eq!(IndexRows { numbers: None }.slot(42.), 2);
    }
}

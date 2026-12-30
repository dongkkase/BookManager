//! Display options in the two sidebar section headers.
use super::*;
use super::libraries::LIMITS;
use crate::shell::BarButton;

const FIELDS: [&str; 3] = ["폴더 수 표시", "파일 수 표시", "업데이트 날짜 표시"];
const REORDER: &str = "끌어서 옮기거나 위·아래 방향키로 순서를 변경하세요.";

fn label_height() -> f32 { leading(interface::size(12.), 1.25) }
fn option_height(minimum: f32) -> f32 { minimum.max(label_height() + 12.) }
fn hint_height() -> f32 { 18. + leading(interface::size(11.), 1.5) }

fn count_label(count: usize) -> String {
    if count == 0 { interface::tr("모두 표시").to_owned() }
    else { interface::translated!("{}개 항목 표시", number(count)) }
}

// Match the drop boundary before removing the source row. Returning to the
// source or releasing outside the rows does not change the order.
fn drop_index(from: usize, y: f32, height: f32) -> Option<usize> {
    if !(0.0..height * ENTRIES.len() as f32).contains(&y) { return None; }
    let row = (y / height).floor() as usize;
    if row == from { return None; }
    let after = y >= (row as f32 + 0.5) * height;
    let to = row + usize::from(after) - usize::from(row > from);
    (to != from).then_some(to)
}

impl Desk {
    pub(crate) fn display_options_width(&self, w: &Window) -> f32 {
        // The portal uses max-content and two 20px insets. The radio
        // choices have a 16px check slot, switches occupy 30px.
        let counts = LIMITS.map(|n| plain_width(w, &count_label(n), 12., 400.) + 16. + 8.);
        let fields = FIELDS.map(|name| caption_width(w, name, 12., 400.) + 16. + 30.);
        42. + counts.into_iter().chain(fields).fold(0., f32::max)
    }

    pub(crate) fn display_options_height(&self) -> Pixels {
        px(10. + if self.menu == Menu::LibraryDisplay {
            LIMITS.len() as f32 * option_height(28.) + 9. + FIELDS.len() as f32 * option_height(30.)
        } else {
            hint_height() + ENTRIES.len() as f32 * option_height(32.)
        })
    }

    fn field_toggle(&self, title: &str, id: usize, on: bool) -> Div {
        row().h_full().child(line(title.to_owned(), 12., 400., self.c.ink)
            .line_height(px(label_height())).flex_1())
            .child(self.menu_switch(id, on, false))
    }

    fn display_option(&self, node: Div, index: usize, select: bool, cx: &Context<Self>) -> Stateful<Div> {
        let key = BarButton::Context(Menu::LibraryDisplay, "option", index);
        let over = self.bar_hover.amount(key);
        let item = node.bg(rgba((self.c.tint << 8) | (255. * over).round() as u32));
        self.bar_button(click(item, ("library-option", index), cx, move |s, w, cx| {
            s.update_library_display(index, cx);
            if select {
                s.menu = Menu::None;
                s.focus.focus(w, cx);
            }
        }), key, cx)
    }

    pub(crate) fn display_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let settings = self.library_display();
        let c = self.c;
        let mut body = col().w_full().flex_none();
        let mut edge = 0.;
        let mut height = |minimum| px(snapped_height(&mut edge, option_height(minimum), w.scale_factor()));
        for (i, count) in LIMITS.into_iter().enumerate() {
            let on = settings.count == count;
            let option = row().w_full().h(height(28.)).flex_none().px(px(20.)).gap(px(8.))
                .child(center().w(px(16.)).flex_none().when(on, |n| n.child(icon("DetailCheck", 12. * interface::scale(), c.ink))))
                .child(line(count_label(count), 12., 400., if on { c.accent } else { c.ink }).line_height(px(label_height())));
            body = body.child(self.display_option(option, i, true, cx));
            keyboard::checked(on);
        }
        body = body.child(hairline(c.line).my(px(4.)));
        for (field, title) in FIELDS.into_iter().enumerate() {
            let option = self.field_toggle(interface::tr(title), ENTRIES.len() + field, settings.info[field])
                .w_full().h(height(30.)).flex_none().px(px(20.)).gap(px(16.));
            body = body.child(self.display_option(option, field + LIMITS.len(), false, cx));
        }
        body
    }

    pub(crate) fn link_drop(&self, from: usize, point: Point<Pixels>) -> Option<usize> {
        let bounds = self.keys.scroll.bounds();
        if self.menu != Menu::Section || !bounds.contains(&point)
            || point.x < bounds.left() + px(6.) || point.x >= bounds.right() - px(6.) {
            return None;
        }
        let y = f32::from(point.y - bounds.top() - self.keys.scroll.offset().y);
        drop_index(from, y - hint_height(), option_height(32.))
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn link_row_point(&self, row: f32) -> Point<Pixels> {
        let bounds = self.keys.scroll.bounds();
        point(bounds.left() + px(20.), bounds.top() + self.keys.scroll.offset().y
            + px(hint_height() + row * option_height(32.)))
    }

    pub(crate) fn drag_link(&mut self, from: usize, start: Option<Point<Pixels>>, point: Point<Pixels>) {
        if let Some(start) = start && (start.x - point.x).abs().max((start.y - point.y).abs()) < px(3.) { return; }
        self.drag = Some(Drag::Shortcut { from, start: None, to: self.link_drop(from, point) });
    }

    pub(crate) fn link_drag_image(&self, w: &Window) -> Option<Div> {
        let Drag::Shortcut { from, start: None, .. } = self.drag? else { return None; };
        if self.menu != Menu::Section { return None; }
        let state = self.links();
        let id = *state.rows().get(from)?;
        let (key, route, _) = ENTRIES[id];
        let on = !state.hidden.contains(key);
        let pointer = w.mouse_position();
        // Mirror the original row and its 16px drag-image hotspot.
        Some(row().absolute().left(pointer.x - px(16.)).top(pointer.y - self.titlebar - px(16.))
            .w(self.keys.scroll.bounds().size.width - px(12.)).h(px(option_height(32.)))
            .opacity(0.65).cursor_grabbing()
            .child(center().w(px(28.)).flex_none().child(icon("HandleDots", 12. * interface::scale(), self.c.ink)))
            .child(self.field_toggle(route.title(&self.lib), id, on).flex_1().px(px(8.)).gap(px(10.))))
    }

    pub(crate) fn link_focus_visible(&self, w: &Window) -> bool {
        self.menu == Menu::Section && self.keys.focus_visible(&self.focus, w)
            && !matches!(self.drag, Some(Drag::Shortcut { .. }))
    }

    pub(crate) fn link_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = self.links();
        let muted = 0xa9b1ba;
        let mut edge = 0.;
        let hint = snapped_height(&mut edge, hint_height(), w.scale_factor());
        let mut panel = col().w_full().flex_none().child(
            label("끌어서 순서 변경", 11., 400., muted).h(px(hint)).flex_none()
                .line_height(px(leading(interface::size(11.), 1.5))).px(px(14.)).pt(px(8.)));
        let drag = match self.drag { Some(Drag::Shortcut { from, start: None, to }) => Some((from, to)), _ => None };
        for (i, id) in state.rows().into_iter().enumerate() {
            let (key, route, _) = ENTRIES[id];
            let on = !state.hidden.contains(key);
            let focused = self.link_cursor == i && self.link_focus_visible(w);
            let outline = |n: Div| n.relative().child(div().absolute().inset_0().rounded(px(4.))
                .border_2().border_color(rgb(c.accent)));
            let grip_key = BarButton::Context(Menu::Section, "grip", id);
            let hover = self.bar_hover.amount(grip_key);
            let grip = center().h(px(32.)).w(px(28.)).flex_none().rounded(px(4.))
                .when(focused && self.link_grip, outline)
                .bg(rgba(0xffffff00 | (18. * hover).round() as u32))
                .cursor_grab().when(drag.is_some_and(|(from, _)| from == i), |n| n.cursor_grabbing())
                .child(icon("HandleDots", 12. * interface::scale(), mix(muted, c.ink, hover)))
                .id(("move-shortcut", id))
                .active(|n| n.cursor_grabbing())
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if s.menu != Menu::Section { return; }
                    s.link_cursor = i;
                    s.link_grip = true;
                    s.drag = Some(Drag::Shortcut { from: i, start: Some(e.position), to: None });
                    cx.stop_propagation();
                    cx.notify();
                }));
            let grip = title_hint(self.bar_button(grip, grip_key, cx), REORDER, c);
            let toggle_key = BarButton::Context(Menu::Section, "field", id);
            let hover = self.bar_hover.amount(toggle_key);
            let toggle = self.field_toggle(route.title(&self.lib), id, on).flex_1().px(px(8.)).gap(px(10.)).rounded(px(4.))
                .bg(rgba((c.tint << 8) | (255. * hover).round() as u32))
                .when(focused && !self.link_grip, outline);
            let toggle = click(toggle, ("toggle-shortcut", id), cx, move |s, _, cx| {
                s.link_grip = false;
                s.update_links(i, |state| state.toggle(i), cx);
            });
            let height = snapped_height(&mut edge, option_height(32.), w.scale_factor());
            let mut entry = row().relative().w_full().px(px(6.)).h(px(height)).flex_none()
                .when(drag.is_some_and(|(from, _)| from == i), |n| n.opacity(0.45))
                .child(grip).child(self.bar_button(toggle, toggle_key, cx));
            if let Some((from, Some(to))) = drag && to == i {
                let bar = div().absolute().left(px(8.)).right(px(8.)).h(px(2.)).rounded(px(1.)).bg(rgb(c.accent));
                entry = entry.child(if to > from { bar.bottom(px(-1.)) } else { bar.top(px(-1.)) });
            }
            panel = panel.child(entry);
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::drop_index;

    #[test]
    fn drop_order_follows_the_row_midpoint_in_both_directions() {
        for height in [32., 35.75] {
            assert_eq!(drop_index(1, height * 3.25, height), Some(2));
            assert_eq!(drop_index(1, height * 3.5, height), Some(3));
            assert_eq!(drop_index(4, height * 1.5, height), Some(2));
            assert_eq!(drop_index(4, height * 1.4, height), Some(1));
            for y in [-0.5, height * 1.5, height * 2.4, height * 9.] {
                assert_eq!(drop_index(1, y, height), None);
            }
        }
    }
}

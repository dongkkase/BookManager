//! The destination and review lists scroll independently. Keep the pixel
//! offsets for Tab and scrollbar dragging, and shape only rows near the viewport.
use super::*;
use crate::work::sharing::panel::sharing_face;
use std::cell::RefCell;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Rows {
    pub(super) scroll: ScrollHandle,
    layout: RefCell<Layout>,
}

#[derive(Default)]
struct Layout {
    width: f32,
    estimate: f32,
    ends: Vec<f32>,
}

impl Layout {
    fn resize(&mut self, width: f32, estimate: f32, count: usize) {
        if self.width != width || self.estimate != estimate {
            self.width = width;
            self.estimate = estimate;
            self.ends.clear();
        }
        self.ends.truncate(count);
        let top = self.height();
        let extra = count - self.ends.len();
        self.ends.extend((1..=extra).map(|i| top + i as f32 * estimate));
    }

    fn height(&self) -> f32 {
        self.ends.last().copied().unwrap_or_default()
    }

    fn top(&self, index: usize) -> f32 {
        if index == 0 { 0. } else { self.ends[index - 1] }
    }

    fn gutter(&self, width: f32, estimate: f32, count: usize, viewport: f32) -> f32 {
        // When the minimum heights could fit, first try the full width.
        // A previous scrollbar may itself have forced a name onto another line.
        let measured = self.width == width - 10. && self.estimate == estimate && self.ends.len() == count;
        if count as f32 * 36. > viewport || measured && self.height() > viewport { 10. } else { 0. }
    }

    fn visible(&self, y: f32, height: f32) -> Range<usize> {
        let start = self.ends.partition_point(|&end| end <= y);
        let end = self.ends.partition_point(|&end| end < y + height);
        // Include the next keyboard targets on both sides of the viewport.
        start.saturating_sub(3)..(end + 4).min(self.ends.len())
    }

    fn measure(&mut self, range: Range<usize>, heights: impl Iterator<Item = f32>) {
        let mut edge = self.top(range.start);
        let previous = self.top(range.end);
        let end = range.end;
        for (i, height) in range.zip(heights) {
            edge += height;
            self.ends[i] = edge;
        }
        let shift = edge - previous;
        if shift != 0. {
            for item in &mut self.ends[end..] { *item += shift; }
        }
    }
}

impl Rows {
    pub(super) fn bounds(&self, index: usize) -> Option<gpui::Bounds<Pixels>> {
        let layout = self.layout.borrow();
        let end = *layout.ends.get(index)?;
        let top = layout.top(index);
        let mut target = self.scroll.bounds();
        target.origin.y += self.scroll.offset().y + px(top);
        target.size.height = px(end - top);
        Some(target)
    }

    // A page can replace an earlier item as well as appending new items.
    pub(super) fn invalidate_from(&mut self, index: usize) {
        self.layout.get_mut().ends.truncate(index);
    }
}

impl Desk {
    pub(super) fn transfer_label(&self, entry: (Passage, usize), text: &str, width: f32, color: u32,
        w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let paragraph = Paragraph::natural(text, sharing_face(12., 400., color), width, w);
        let height = paragraph.height();
        let label = self.selectable_paragraph(entry.0, entry.1, paragraph, cx);
        (label.min_w_0().flex_1(), height)
    }

    pub(super) fn transfer_width(&self, t: &Dialog, dest: bool) -> f32 {
        // Dialog borders, horizontal padding, scroll track and grid borders.
        let grid = (self.width - 40.).min(940.) - 40. - if t.body.max_offset().y > px(0.) { 10. } else { 0. };
        let column = if self.width <= 700. { grid }
            else if dest { grid * 0.45 } else { grid * 0.55 - 1. };
        (column - 28.).max(1.)
    }

    pub(super) fn transfer_list(&self, t: &Dialog, dest: bool, count: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let (id, rows, focus, limit, thumb) = if dest {
            ("send-dest", &t.destination.rows, &t.dest_focus, 190., 62)
        } else {
            ("send-list", &t.rows, &t.review_focus, (self.height * 0.22).clamp(126., 230.), 61)
        };
        let handle = &rows.scroll;
        let max = handle.max_offset();
        let y = f32::from(-handle.offset().y);
        let width = self.transfer_width(t, dest) - 2.;
        let viewport = limit - 2.;
        let estimate = ((interface::size(12.) * 1.44).round() + if dest { 17. } else { 15. }).max(36.);
        let mut layout = rows.layout.borrow_mut();
        let at_end = layout.ends.len() == count && max.y > px(0.) && y >= f32::from(max.y) - 0.5;
        let mut gutter = layout.gutter(width, estimate, count, viewport);
        let (start, items, position) = loop {
            let available = width - gutter;
            layout.resize(available, estimate, count);
            let y = if at_end { (layout.height() - viewport).max(0.) } else { y };
            let anchor = layout.ends.partition_point(|&end| end <= y);
            let within = y - layout.top(anchor);
            let range = layout.visible(y, viewport);
            let items = range.clone().map(|i| {
                if dest { self.destination_entry(t, i, available, w, cx) }
                else { self.transfer_row(t, i, available, w, cx) }
            }).collect::<Vec<_>>();
            let start = layout.top(range.start);
            layout.measure(range, items.iter().map(|row| row.1));
            if gutter == 0. && layout.height() > viewport {
                gutter = 10.;
                continue;
            }
            // Measuring rows above the current one can move it. Keep the
            // visible text in place, including an End jump to unmeasured rows.
            let limit = (layout.height() - viewport).max(0.);
            let position = (layout.top(anchor) + within).clamp(0., limit);
            break (start, items, position);
        };
        if at_end {
            // Pin to the measured bottom after GPUI snaps the fractional
            // viewport and the newly wrapped rows to device pixels.
            handle.scroll_to_bottom();
        } else if (y - position).abs() > 0.5 {
            handle.set_offset(point(px(0.), px(-position)));
        }
        let content = layout.height();
        let height = content.min(viewport);
        let list = col().w_full().flex_none().h(px(content)).pt(px(start))
            .children(items.into_iter().map(|(node, h)| node.flex_none().h(px(h))));
        let check = handle.clone();
        let owner = cx.entity_id();
        div().relative().w_full().flex_none().h(px(height + 2.)).border_1().rounded(px(4.)).border_color(rgb(c.line))
            .when(content > viewport, |n| n.pr(px(10.)))
            .when(t.next_row(dest, false, None).is_some(), |n| n.track_focus(focus))
            .on_children_prepainted(move |_, w, _| {
                if check.max_offset() != max { w.on_next_frame(move |_, cx| cx.notify(owner)); }
            })
            .child(div().id(id).size_full().overflow_y_scroll().smooth_scroll(handle)
                .on_scroll(cx.listener(|_, _, _, cx| cx.notify())).child(list))
            .child(self.scroll_thumb(handle, height, thumb, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::Layout;

    #[test]
    fn wrapped_rows_keep_their_measured_offsets_when_a_page_is_appended() {
        let mut layout = Layout::default();
        layout.resize(350., 36., 4);
        layout.measure(0..3, [36., 66., 100.].into_iter());
        assert_eq!(layout.ends, [36., 102., 202., 238.]);
        layout.resize(350., 36., 6);
        layout.measure(1..2, [83.].into_iter());
        assert_eq!(layout.ends, [36., 119., 219., 255., 291., 327.]);
        layout.resize(280., 36., 3);
        assert_eq!(layout.ends, [36., 72., 108.]);
    }

    #[test]
    fn wrapping_gutter_is_rechecked_when_rows_or_width_change() {
        let mut layout = Layout::default();
        layout.resize(340., 36., 4);
        layout.measure(0..4, [36., 70., 52., 36.].into_iter());
        assert_eq!(layout.gutter(350., 36., 4, 188.), 10.);
        assert_eq!(layout.gutter(370., 36., 4, 188.), 0.);
        assert_eq!(layout.gutter(350., 36., 3, 188.), 0.);
        assert_eq!(layout.gutter(350., 36., 100_000, 188.), 10.);
    }

    #[test]
    fn a_large_library_only_needs_rows_near_the_viewport() {
        let mut layout = Layout::default();
        layout.resize(360., 36., 100_000);
        layout.measure(54_321..54_322, [204.].into_iter());
        let top = layout.top(54_321);
        let middle = layout.visible(top + 36., 150.);
        assert!(middle.contains(&54_321) && middle.len() < 12);
        let last = layout.visible(layout.height() - 188., 188.);
        assert_eq!(last.end, 100_000);
        assert!(last.len() < 12);
    }
}

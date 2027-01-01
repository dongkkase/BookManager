use super::*;

impl Impact {
    // The result can arrive before the click has finished. Measure the real
    // dialog in the same frame, including wrapped messages and action rows.
    pub(in crate::work) fn avoid_dialog(&self, layer: Div) -> Div {
        let result = self.result.clone();
        layer.on_children_prepainted(move |children, _, _| result.set(children.last().copied()))
    }
}

pub(super) struct Artwork {
    pub face: AnyElement,
    pub result: DialogBounds,
}

fn placement(mut button: Rect, viewport: Size<Pixels>, dialog: Option<Rect>) -> (Point<Pixels>, Rect) {
    let mut mask = Rect::new(Point::default(), viewport);
    let original = button.origin;
    // The last button in a horizontally scrolled footer may be partly visible.
    button.origin.x = button.left().min(viewport.width - button.size.width - px(27.)).max(px(27.));
    if let Some(dialog) = dialog && dialog.intersects(&button.inset(px(-56.))) {
        let below = viewport.height - dialog.bottom();
        if below >= button.size.height + px(18.) {
            button.origin.y = button.top().max(dialog.bottom() + ((below - button.size.height) * 0.5).min(px(22.)));
            mask.origin.y = dialog.bottom();
            mask.size.height = below;
        } else {
            // A full-height report takes precedence over any part of the burst.
            mask.origin.x = dialog.right();
            mask.size.width = (viewport.width - dialog.right()).max(px(0.));
        }
    }
    (button.origin - original, mask)
}

impl Element for Artwork {
    type RequestLayoutState = ();
    type PrepaintState = Rect;

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, w: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.face.request_layout(w, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Rect, _: &mut (),
        w: &mut Window, cx: &mut App) -> Rect {
        let (offset, mask) = placement(bounds, w.viewport_size(), self.result.get());
        w.with_element_offset(offset, |w| self.face.prepaint(w, cx));
        mask
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Rect, _: &mut (),
        mask: &mut Rect, w: &mut Window, cx: &mut App) {
        w.with_content_mask(Some(ContentMask { bounds: *mask }), |w| self.face.paint(w, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{Rect, placement, point, px, size};

    #[test]
    fn scrolled_save_all_stays_inside_the_window_and_clear_of_result_actions() {
        let viewport = size(px(808.), px(622.));
        let mut button = Rect::new(point(px(675.), px(516.)), size(px(154.), px(34.)));
        let dialog = Rect::new(point(px(109.), px(91.)), size(px(590.), px(471.)));
        let (offset, mask) = placement(button, viewport, Some(dialog));
        button.origin += offset;
        assert!(button.right() < viewport.width && button.bottom() < viewport.height);
        assert!(button.top() > dialog.bottom());
        assert!(!mask.intersects(&dialog));
    }

    #[test]
    fn tall_results_take_precedence_and_normal_windows_keep_the_click_position() {
        let viewport = size(px(1440.), px(920.));
        let button = Rect::new(point(px(1280.), px(826.)), size(px(120.), px(37.)));
        let dialog = Rect::new(point(px(395.), px(16.)), size(px(650.), px(888.)));
        assert_eq!(placement(button, viewport, Some(dialog)).0, point(px(0.), px(0.)));
        let (_, mask) = placement(button, size(px(1130.), px(920.)), Some(dialog));
        assert!(!mask.intersects(&dialog));
    }
}

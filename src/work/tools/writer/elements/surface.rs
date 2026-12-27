use super::*;
use gpui::{Bounds, Pixels, point, size};

/// Coordinates are window-relative so a link form and a local selection
/// toolbar can share the chapter's actual viewport, including its gutters.
pub(super) fn place(stage: Bounds<Pixels>, anchor: Bounds<Pixels>, width: f32, height: f32) -> Option<Bounds<Pixels>> {
    let left = stage.left() + px(8.);
    let top = stage.top() + px(8.);
    let right = stage.right() - px(8.);
    let bottom = stage.bottom() - px(8.);
    if right <= left || bottom <= top || anchor.bottom() < top || anchor.top() > bottom
        || anchor.left() > right || anchor.right() < left { return None; }
    let w = px(width).min(right - left);
    let h = px(height).min(bottom - top);
    let x = (anchor.left().max(left) + anchor.right().min(right) - w) * 0.5;
    let above = anchor.top() - h - px(8.);
    let below = anchor.bottom() + px(8.);
    let y = if above < top && below + h <= bottom { below } else { above };
    Some(Bounds::new(point(x.min(right - w).max(left), y.min(bottom - h).max(top)), size(w, h)))
}

pub(super) fn shell(c: Colors, rect: Bounds<Pixels>) -> Div {
    col().absolute().left(rect.left()).top(rect.top()).w(rect.size.width).h(rect.size.height)
        .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).rounded(px(8.)).p(px(7.))
        .shadow(c.floating_shadow()).occlude()
}

#[cfg(test)]
mod tests {
    use super::{Bounds, place, point, px, size};

    #[test]
    fn selection_toolbar_uses_visible_area_and_keeps_a_gap() {
        let stage = Bounds::new(point(px(24.), px(80.)), size(px(420.), px(180.)));
        let anchor = |x, y| Bounds::new(point(px(x), px(y)), size(px(36.), px(15.)));
        let at = |x, y| place(stage, anchor(x, y), 100., 48.).unwrap().origin;
        assert_eq!(at(140., 180.), point(px(108.), px(124.)));
        assert_eq!(at(26., 100.), point(px(32.), px(123.)));
        assert_eq!(at(429., 200.), point(px(336.), px(144.)));
        assert!(place(stage, anchor(55., 63.), 50., 48.).is_none());
        let panel = place(stage, anchor(28., 110.), 476., 210.).unwrap();
        assert_eq!(panel.size, size(px(404.), px(164.)));
        assert_eq!(panel.origin, point(px(32.), px(88.)));
    }
}

use super::*;
use crate::{interface, style};

const INSET: f32 = 8.;
const GAP: f32 = 4.;
const PAD: f32 = 6.; // 5px padding and the 1px panel border.

struct Toolbar {
    bounds: Bounds<Pixels>,
    buttons: [Bounds<Pixels>; 6],
}

fn arrange(editor: Bounds<Pixels>, anchor: Bounds<Pixels>, widths: [Pixels; 6], height: Pixels) -> Option<Toolbar> {
    let inset = px(INSET);
    let limit = editor.size.width - inset * 2.;
    if limit <= px(0.) || editor.size.height <= inset * 2.
        || anchor.bottom() < editor.top() || anchor.top() > editor.bottom()
        || anchor.right() < editor.left() || anchor.left() > editor.right() { return None; }
    let width = limit.min(widths.iter().copied().sum::<Pixels>() + px(PAD * 2. + GAP * 5.));
    let mut cursor = point(px(PAD), px(PAD));
    let buttons = widths.map(|width_of_button| {
        if cursor.x > px(PAD) && cursor.x + width_of_button > width - px(PAD) + px(0.01) {
            cursor.x = px(PAD);
            cursor.y += height + px(GAP);
        }
        let bounds = Bounds::new(cursor, size(width_of_button, height));
        cursor.x += width_of_button + px(GAP);
        bounds
    });
    let height = cursor.y + height + px(PAD);
    let left = (anchor.left() - width * 0.5).min(editor.right() - inset - width).max(editor.left() + inset);
    let above = anchor.top() - height - inset;
    let top = if above >= editor.top() + inset { above } else { anchor.bottom() + inset };
    let top = top.min(editor.bottom() - inset - height).max(editor.top() + inset);
    Some(Toolbar { bounds: Bounds::new(point(left, top), size(width, height)), buttons })
}

#[test]
fn quote_toolbar_flips_and_wraps_inside_the_editor() {
    let editor = Bounds::new(point(px(100.), px(200.)), size(px(470.), px(240.)));
    let anchor = |x, y| Bounds::new(point(px(x), px(y)), size(px(1.), px(16.)));
    let toolbar = |editor, x, y| arrange(editor, anchor(x, y), [px(40.); 6], px(29.));
    let below = toolbar(editor, 116., 218.).unwrap();
    assert_eq!(below.bounds, Bounds::new(point(px(108.), px(242.)), size(px(272.), px(41.))));
    let above = toolbar(editor, 560., 280.).unwrap();
    assert_eq!(above.bounds.origin, point(px(290.), px(231.)));
    let narrow = Bounds::new(editor.origin, size(px(160.), px(240.)));
    let wrapped = toolbar(narrow, 200., 230.).unwrap();
    assert_eq!(wrapped.bounds.size, size(px(144.), px(74.)));
    assert_eq!(wrapped.buttons[3].origin, point(px(6.), px(39.)));
    assert!(toolbar(editor, 110., 441.).is_none());
    assert!(toolbar(editor, 110., 183.).is_none());
}

impl Manuscript {
    #[cfg(feature = "visual-checks")]
    pub(crate) fn quote_center(&self, w: &Window, index: usize) -> Option<Point<Pixels>> {
        let (panel, _, _) = self.quote_layout(&self.layout, w)?;
        Some(panel.bounds.origin + panel.buttons[index].center())
    }

    fn quote_layout(&self, layout: &Layout, w: &Window) -> Option<(Toolbar, [ShapedLine; 6], f32)> {
        if !self.floating || self.locked || self.composing() || self.range().is_empty() { return None; }
        if !self.focus.is_focused(w) || !self.automated && !w.is_window_active() { return None; }
        let anchor = layout.code_caret(self.head())?;
        let font = style::Lettering::workspace(12., 400., style::frame_colors().ink);
        let leading = (font.size * 1.42).round();
        let labels = CLEANER_QUOTES.map(|index| {
            let (open, close) = QUOTES[index];
            font.shape(&format!("{open}…{close}"), w)
        });
        let widths = labels.each_ref().map(|line| (line.width + px(16.)).max(px(36.)));
        let toolbar = arrange(layout.bounds, anchor, widths, px(leading + 12.))?;
        Some((toolbar, labels, leading))
    }

    fn quote_toolbar(&self, panel: &Toolbar, labels: [ShapedLine; 6], leading: f32, cx: &Context<Self>) -> gpui::AnyElement {
        let c = style::frame_colors();
        let mut node = div().relative().size_full()
            .cursor_default().occlude().bg(rgb(c.card)).border_1().border_color(rgb(c.edge)).rounded(c.round(4.))
            .shadow(style::shadow(0x00000066, 4., 8.))
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            });
        for ((label, bounds), index) in labels.into_iter().zip(panel.buttons).zip(CLEANER_QUOTES) {
            let pair = QUOTES[index];
            let title = interface::translated!("{} 따옴표로 감싸기", format!("{}{}", pair.0, pair.1));
            let button = center().absolute().left(bounds.left() - px(1.)).top(bounds.top() - px(1.))
                .w(bounds.size.width).h(bounds.size.height).rounded(c.round(4.)).border_1().border_color(rgba(0))
                .id(("quote", index)).cursor_pointer().child(style::shaped_caption(label, leading))
                .hover(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    if s.range().is_empty() { return; }
                    s.focus.focus(w, cx);
                    s.wrap(pair, false, w, cx);
                    s.floating = false;
                }));
            node = node.child(style::title_hint(button, title, c));
        }
        node.into_any_element()
    }
}

// Use the same layout as the caret, even when a review command just
// scrolled to a paragraph that was outside the previous frame.
pub(super) fn prepaint_toolbar(editor: &Entity<Manuscript>, layout: &Layout, w: &mut Window, cx: &mut App) -> Option<gpui::AnyElement> {
    let (panel, labels, leading) = editor.read(cx).quote_layout(layout, w)?;
    let mut node = editor.update(cx, |m, cx| m.quote_toolbar(&panel, labels, leading, cx));
    node.layout_as_root(panel.bounds.size.map(gpui::AvailableSpace::Definite), w, cx);
    node.prepaint_at(panel.bounds.origin, w, cx);
    Some(node)
}

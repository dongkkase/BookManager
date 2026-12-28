//! Drag a guide over the workspace. Only releasing the mouse reflows the shelf.
use super::*;
use crate::shell::BarButton;

impl Desk {
    fn detail_bottom(&self) -> f32 {
        self.height - self.footer_height()
    }

    pub(super) fn detail_area_height(&self) -> f32 {
        self.detail_bottom() - self.shelf_content_top() - self.status_bar_height()
    }

    pub(crate) fn detail_resize(&self, side: bool, anchor: f32, at: Point<Pixels>) -> f32 {
        if side {
            layout::panel_width(self.width - self.left(), Some(anchor - f32::from(at.x)))
        } else {
            layout::panel_height(self.detail_area_height(), Some(anchor - f32::from(at.y)), false, 0.)
        }
    }

    pub(crate) fn resize_guide(&self) -> Option<Div> {
        let (vertical, position) = match self.drag? {
            Drag::Sidebar(_, width) => (true, width),
            Drag::Detail { side: true, pending, .. } => (true, self.width - pending),
            Drag::Detail { side: false, pending, .. } => (false, self.detail_bottom() - pending),
            _ => return None,
        };
        let mut layers = shadow(0x31a8ff73, 0., 10.);
        let mut border = shadow(0xffffff38, 0., 0.);
        border[0].spread_radius = px(1.);
        layers.extend(border);
        let at = px(position.round());
        Some(div().absolute().bg(rgb(self.c.accent)).shadow(layers)
            .when_else(vertical, |n| n.top_0().bottom_0().left(at).w(px(2.)),
                |n| n.left_0().right_0().top(at).h(px(2.))))
    }

    pub(crate) fn sidebar_resizer(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let key = BarButton::SidebarEdge;
        let t = self.bar_hover.amount(key);
        let resizing = matches!(self.drag, Some(Drag::Sidebar(..) | Drag::Detail { side: true, .. }));
        let marker = col().gap(px(2.)).opacity(t)
            .children((0..3).map(|_| dot(2., mix(c.muted, c.ink, t))));
        // This hit area straddles the edge and must paint above both panes.
        let grip = center().id("sidebar-resizer").absolute().top_0().bottom_0().left(px(self.left() - 4.))
            .w(px(8.)).occlude().cursor(CursorStyle::ResizeLeftRight)
            .child(div().absolute().left(px(3.)).w(px(2.)).h_full().rounded(px(1.))
                .bg(rgb(c.accent)).opacity(if resizing { 1. } else { t }))
            .child(marker)
            .on_mouse_down(MouseButton::Left, cx.listener(|s, e: &MouseDownEvent, _, cx| {
                s.drag = Some(Drag::Sidebar(s.left() - f32::from(e.position.x), s.left()));
                cx.stop_propagation();
                cx.notify();
            }));
        self.bar_button(grip, key, cx)
    }

    pub(super) fn detail_resizer(&self, cx: &Context<Self>) -> Div {
        let side = self.right_detail;
        let end = px(self.detail_length() - 8.);
        let color = self.c.accent;
        div().absolute().occlude().group("detail-resize")
            .when_else(side, |n| n.right(end).top_0().w(px(10.)).h_full().cursor(CursorStyle::ResizeLeftRight),
                |n| n.bottom(end).left_0().w_full().h(px(10.)).cursor(CursorStyle::ResizeUpDown))
            .child(div().absolute().when_else(side, |n| n.top_0().left(px(1.)).w(px(2.)).h_full(),
                |n| n.left_0().top(px(1.)).h(px(2.)).w_full())
                .group_hover("detail-resize", move |n| n.bg(rgb(color))))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, event: &MouseDownEvent, _, cx| {
                let pending = s.expanded_detail_length();
                let anchor = pending + f32::from(if side { event.position.x } else { event.position.y });
                s.drag = Some(Drag::Detail { side, anchor, pending });
                cx.stop_propagation();
                cx.notify();
            }))
    }

    pub(super) fn detail_edge(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let side = self.right_detail;
        let arrow = match (side, self.detail) {
            (true, true) => "ChevronRight",
            (true, false) => "ChevronLeft",
            (false, true) => "ChevronDown",
            (false, false) => "ChevronUp",
        };
        let t = self.bar_hover.amount(BarButton::DetailEdge);
        let height = footer_hit();
        let toggle = center().flex_none().occlude().rounded(px(8.)).bg(rgb(mix(c.card, c.hover, t)))
            .border_1().border_color(rgb(mix(c.edge, c.accent, t))).shadow(c.card_shadow())
            .when_else(side, |n| n.w(px(17.)).h(px(38.)), |n| n.w(px(38.)).h(px(height)))
            .child(icon(arrow, 15., mix(c.muted, c.accent, t)));
        let trigger = click(toggle, "detail-handle", cx, |s, _, _| s.detail = !s.detail);
        let trigger = self.bar_button(trigger, BarButton::DetailEdge, cx);
        let title = if self.detail { "상세 패널 접기" } else { "상세 패널 열기" };
        let gap = if self.detail { (self.detail_length() - if side { 11.5 } else { 3. + height * 0.5 }).max(0.) }
            else if side { 12. } else { 3. };
        center().absolute().when_else(side, |n| n.top_0().bottom_0().right(px(gap)).w(px(17.)),
            |n| n.left_0().right_0().bottom(px(gap)).h(px(height)))
            .child(explain(trigger, title, c))
    }
}

use super::*;

pub(in crate::audio) struct Thumb {
    handle: ScrollHandle,
    start: Pixels,
    offset: Pixels,
    factor: f32,
}

impl Panel {
    pub(super) fn scroll_thumb(&mut self, y: Pixels, end: bool, cx: &mut Context<Self>) -> bool {
        let Some(drag) = &self.scrollbar else { return false; };
        let offset = drag.offset - (y - drag.start) * drag.factor;
        drag.handle.set_offset(point(px(0.), offset.clamp(-drag.handle.max_offset().y, px(0.))));
        if end { self.scrollbar = None; }
        cx.notify();
        true
    }

    pub(super) fn with_bar(&self, node: Div, scroll: &ScrollHandle, id: &'static str, cx: &Context<Self>) -> Div {
        self.with_pinned_bar(node, scroll, id, 0., cx)
    }

    pub(super) fn with_pinned_bar(&self, node: Div, scroll: &ScrollHandle, id: &'static str, pinned: f32, cx: &Context<Self>) -> Div {
        let handle = scroll.clone();
        let height = f32::from(handle.bounds().size.height) + pinned;
        let max = f32::from(handle.max_offset().y);
        let prev = (handle.offset(), handle.bounds().size, handle.max_offset());
        let check = handle.clone();
        let entity = cx.entity_id();
        let node = node.relative().on_children_prepainted(move |_, w, _| {
            if prev != (check.offset(), check.bounds().size, check.max_offset()) {
                w.on_next_frame(move |_, cx| cx.notify(entity));
            }
        });
        if max <= 0. || height <= 24. { return node; }
        let track = height - 4.;
        let size = (track * height / (height + max)).max(20.).min(track - 1.);
        let factor = max / (track - size);
        let top = 2. - f32::from(handle.offset().y) / factor;
        let c = self.c;
        node.child(div().id(id).absolute().top(px(top)).right(px(2.)).w(px(6.)).h(px(size))
            .rounded_full().bg(rgb(c.edge)).hover(move |n| n.bg(rgb(c.muted)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                s.scrollbar = Some(Thumb { handle: handle.clone(), start: e.position.y, offset: handle.offset().y, factor });
                cx.stop_propagation();
            })))
    }
}

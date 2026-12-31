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
        let (top, size) = document_thumb(height, f64::from(max), -f32::from(handle.offset().y) / max);
        let factor = max / (height - size).max(1.);
        let (over, amount) = self.buttons.hover(&id.into());
        let inset = if over { 0. } else { 2. };
        let c = self.c;
        let thumb = div().id(id).absolute().top(px(top)).w_full().h(px(size)).p(px(inset))
            .child(div().size_full().rounded_full().bg(rgb(mix(c.edge, c.disabled, amount))));
        let thumb = self.watch_hover(thumb, id.into(), cx);
        let wheel = handle.clone();
        let rail = div().absolute().right_0().top_0().w(px(10.)).h(px(height)).child(thumb)
            .on_scroll(cx.listener(move |_, e: &ScrollEvent, _, cx| {
                let y = wheel.offset().y + e.delta.pixel_delta(px(42.)).y;
                wheel.set_offset(point(px(0.), y.clamp(-wheel.max_offset().y, px(0.))));
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                let y = f32::from(e.position.y - handle.bounds().top()) + pinned;
                if (top..top + size).contains(&y) {
                    s.scrollbar = Some(Thumb { handle: handle.clone(), start: e.position.y, offset: handle.offset().y, factor });
                } else {
                    // A track click always advances 7/8 of the viewport.
                    // The 40px overlap limit only applies to keyboard paging.
                    let step = px((height * 0.875).round());
                    let offset = handle.offset().y + if y < top { step } else { -step };
                    handle.set_offset(point(px(0.), offset.clamp(-handle.max_offset().y, px(0.))));
                }
                cx.stop_propagation();
                cx.notify();
            }));
        node.child(rail)
    }
}

use super::*;
use gpui::Bounds;
use std::{cell::Cell, rc::Rc};

pub(super) struct Picker {
    pub(super) focus: FocusHandle,
    pub(super) cursor: Option<usize>,
    pub(super) bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) scroll: UniformListScrollHandle,
}

impl Picker {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            cursor: None,
            bounds: Default::default(),
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn highlight(&mut self, index: usize) {
        self.cursor = Some(index);
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }
}

impl Service {
    fn address_count(&self) -> usize {
        if self.direct.open {
            let d = &self.direct;
            if d.busy || d.base.is_none() || d.server.is_some() || d.choices.is_empty() { 0 }
            else { d.choices.len() + 1 }
        } else if self.enabled() && self.count() == 0 { self.devices.len() } else { 0 }
    }

    fn active_address(&self, cx: &App) -> usize {
        let d = &self.direct;
        if d.open {
            if d.manual { return d.choices.len(); }
            let ip = d.fields[0].read(cx).content.parse::<Ipv4Addr>().ok();
            d.choices.iter().position(|entry| Some(entry.ip) == ip).unwrap_or(d.choices.len())
        } else {
            self.devices.iter().position(|entry| entry.ip == self.draft.address).unwrap_or(0)
        }
    }

    fn address_label(&self, index: usize) -> String {
        if self.direct.open {
            self.direct.choices.get(index).map_or_else(|| interface::tr("IP 직접 입력").into(),
                |v| format!("{} · {}", v.name, v.ip))
        } else {
            self.devices.get(index).map(|v| format!("{} · {}", v.name, v.ip)).unwrap_or_default()
        }
    }
}

impl Desk {
    fn select_address(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let m = &mut self.work.share;
        m.direct.picker.cursor = None;
        if index >= m.address_count() { return; }
        let d = &mut m.direct;
        d.picker.focus.focus(w, cx);
        if d.open {
            let ip = d.choices.get(index).map(|entry| entry.ip.to_string());
            let manual = ip.is_none();
            if !manual || !d.manual { d.set(0, ip.as_deref().unwrap_or_default(), w, cx); }
            d.manual = manual;
        } else if let Some(device) = m.devices.get(index) && device.ip != m.draft.address {
            m.draft.address = device.ip;
            self.save_services(cx);
        }
        cx.notify();
    }

    pub(super) fn address_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = &mut self.work.share;
        let count = m.address_count();
        let current = m.direct.picker.cursor;
        if count == 0 || !m.direct.picker.focus.is_focused(w) { return false; }
        let next = match (current, key) {
            (None, "up") => count - 1,
            (None, "down") => 0,
            (None, "enter" | "space") => m.active_address(cx),
            (None, _) => return false,
            (Some(_), "escape" | "tab") => {
                m.direct.picker.cursor = None;
                return key != "tab";
            }
            (Some(i), "enter" | "space") => {
                self.select_address(i, w, cx);
                return true;
            }
            (Some(i), "up") => (i + count - 1) % count,
            (Some(i), "down") => (i + 1) % count,
            (Some(_), "home") => 0,
            (Some(_), "end") => count - 1,
            (Some(_), _) => return true,
        };
        m.direct.picker.highlight(next);
        true
    }

    pub(in crate::work::sharing) fn sharing_address_picker(&self, select: Div, direct: bool, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let picker = &self.work.share.direct.picker;
        let id = if direct { "readive-address" } else { "network-list" };
        let bounds = picker.bounds.clone();
        let field = select.relative().when(picker.cursor.is_some(), |n| n.border_color(rgb(c.accent)))
            .child(canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().left_0().top_0().size_full());
        keyboard::click_with_focus(field, id.into(), Some(&picker.focus), cx, |s, w, cx| {
            let m = &mut s.work.share;
            if m.address_count() == 0 { return; }
            m.direct.picker.focus.focus(w, cx);
            m.direct.picker.highlight(m.active_address(cx));
        }).hover(move |n| n.bg(rgb(c.soft)).border_color(rgb(c.edge))).active(move |n| n.bg(rgb(c.tint)))
    }

    pub(in crate::work::sharing) fn service_address_options(&self, cx: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let m = &self.work.share;
        let d = &m.direct;
        let cursor = d.picker.cursor?;
        let count = m.address_count();
        if count == 0 { return None; }
        let rect = d.picker.bounds.get()?;
        let viewport = self.service_scroll(58).bounds();
        let selected = m.active_address(cx);
        let line_h = px(interface::row_height(34.));
        let above = rect.top() - viewport.top() - px(12.);
        let below = viewport.bottom() - rect.bottom() - px(12.);
        let header = if d.open { 0. } else { interface::row_height(34.) };
        let height = (line_h * count as f32 + px(10. + header)).min(px(320.)).min(above.max(below));
        let y = if below >= height { rect.bottom() + px(4.) } else { rect.top() - height - px(4.) };
        let width = rect.size.width.max(px(interface::size(236.))).min(viewport.size.width - px(16.));
        let left = (rect.right() - viewport.left() - width).max(px(8.));
        let rows = uniform_list("service-addresses", count, cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
            range.map(|i| {
                row().id(("address-option", i)).w_full().h(line_h).rounded(px(6.)).gap(px(7.)).px(px(9.))
                    .cursor_pointer().when(cursor == i, |n| n.bg(rgb(c.tint)))
                    .hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint)))
                    .child(line(s.work.share.address_label(i), 13., 500., if i == selected { c.accent } else { c.ink })
                        .flex_1().min_w_0())
                    .when(i == selected, |n| n.child(icon("Check", 15., c.accent)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                        s.select_address(i, w, cx);
                        cx.stop_propagation();
                    }))
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&d.picker.scroll);
        let surface = col().absolute().left(left).top(y - viewport.top()).w(width).h(height).p(px(4.)).occlude()
            .border_1().border_color(rgb(c.line)).rounded(px(10.)).shadow(c.floating_shadow()).bg(rgb(c.card))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!d.open, |n| n.child(row().flex_none().h(px(header)).px(px(9.))
                .child(label("서버 주소", 12., 650., c.muted))))
            .child(div().flex_1().min_h_0().child(rows));
        Some(div().absolute().inset_0().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                s.work.share.direct.picker.cursor = None;
                cx.stop_propagation();
                cx.notify();
            })).child(surface))
    }
}

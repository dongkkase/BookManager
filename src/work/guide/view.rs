use super::*;
use crate::shell::BarButton;

pub(super) fn pill(name: String, selected: bool, c: Colors) -> Div {
    row().flex_none().min_h(px(interface::row_height(31.))).px(px(11.)).py(px(6.)).rounded(px(7.))
        .when(selected, |n| n.bg(rgb(c.tint)))
        .font(interface::ui_font(if selected { 690. } else { 550. }))
        .text_size(px(interface::size(12.))).line_height(px(interface::size(12.) * 1.45))
        .text_color(rgb(if selected { c.accent } else { c.muted })).whitespace_nowrap().child(name)
}

pub(super) fn paragraph(text: String, points: f32, color: u32) -> Div {
    div().text_size(px(interface::size(points))).line_height(px(interface::size(points) * 1.55))
        .text_color(rgb(color)).child(text)
}

pub(super) fn section(c: Colors) -> Div {
    card(c).bg(rgb(c.card)).min_w_0().rounded(px(12.)).px(px(20.)).py(px(18.))
}

pub(super) fn heading(title: impl interface::Caption, c: Colors) -> Div {
    label(title, 13., 700., c.ink).line_height(px(interface::size(13.) * 1.55))
}

impl Desk {
    pub(super) fn guide_button(&self, g: &Guide, action: Action, id: usize, node: Div, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let active = g.highlight == Some(action);
        let card = matches!(action, Action::Manage | Action::Shortcut | Action::History);
        let key = if action == Action::Close { BarButton::GuideClose } else { BarButton::Guide(g.dialog, id) };
        let inactive = match action {
            Action::Topic(i) => g.section != i,
            Action::Platform(mac) => g.mac != mac,
            Action::Page(page) => g.page != page,
            _ => false,
        };
        let item = node.relative()
            .when(card, |n| n.border_color(rgb(mix(c.line, c.accent, self.bar_hover.amount(key)))))
            .when(inactive, |n| {
                let (ink, background) = self.bar_colors(key, false);
                n.bg(background).text_color(rgb(ink))
            })
            .when(active, |n| n.child(keyboard_ring(c, if card { 16. } else { 11. }, 4.)));
        let item = if active && g.reveal.get() == Some(action) && !matches!(action, Action::Close | Action::Page(_)) {
            let show = g.reveal.clone();
            let topic = matches!(action, Action::Topic(_));
            let scroll = if topic { g.topics.clone() } else { g.support.clone() };
            let entity = cx.entity_id();
            item.on_children_prepainted(move |bounds, w, _| {
                if show.get() != Some(action) { return; }
                show.set(None);
                let Some(b) = bounds.last() else { return; };
                let viewport = scroll.bounds();
                let mut offset = scroll.offset();
                if topic {
                    let shift = (viewport.left() - b.left()).max(px(0.)) + (viewport.right() - b.right()).min(px(0.));
                    offset.x = (offset.x + shift).clamp(-scroll.max_offset().x.max(px(0.)), px(0.));
                } else {
                    let shift = (viewport.top() + px(10.) - b.top()).max(px(0.))
                        + (viewport.bottom() - px(10.) - b.bottom()).min(px(0.));
                    offset.y = (offset.y + shift).clamp(-scroll.max_offset().y.max(px(0.)), px(0.));
                }
                if offset != scroll.offset() {
                    scroll.set_offset(offset);
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            })
        } else { item };
        let id = (if g.dialog { "guide-dialog" } else { "guide" }, id);
        let button = click(item, id, cx, move |s, w, cx| s.activate_guide(action, w, cx));
        match action {
            Action::Follow(_) | Action::Link(0..=1) => button.hover(|s| s.underline()),
            Action::Close => self.bar_button(button.active(move |n| n.bg(rgb(c.tint))), key, cx),
            Action::Manage | Action::Shortcut | Action::History
                | Action::Topic(_) | Action::Platform(_) | Action::Page(_) => self.bar_button(button, key, cx),
            _ => button,
        }
    }

    pub(super) fn guide_scroller(&self, g: &Guide, body: Stateful<Div>, cx: &Context<Self>) -> Div {
        let results = g.page == Page::Keys;
        let scroll = if results { &g.results } else { &g.support };
        let active = g.highlight == Some(if results { Action::Results } else { Action::Region });
        self.scroll_region(body, scroll, 4, cx)
            .when(active, |n| n.child(keyboard_ring(self.c, 0., 0.)))
    }

    fn guide_content(&self, g: &Guide, width: f32, cx: &Context<Self>) -> Div {
        let inset = if g.dialog { 22. } else { 2. };
        let inner = width - inset * 2.;
        if g.page == Page::Keys {
            return div().w_full().flex_1().min_w_0().min_h_0().px(px(inset))
                .pt(px(if g.dialog { 4. } else { 0. })).pb(px(if g.dialog { 20. } else { 12. }))
                .child(self.shortcuts_view(g, inner, cx));
        }
        self.guide_scroller(g, self.help_view(g, inner, cx), cx)
    }

    pub(in crate::work) fn guide_header(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let g = &self.work.guide;
        let mut nav = row().id("guide-nav").flex_none().max_w_full().overflow_x_scroll()
            .p(px(4.)).gap(px(4.)).rounded(px(10.)).bg(rgb(c.soft));
        for (i, (title, name, page)) in [("업데이트", "History", Page::News), ("단축키 안내", "Keyboard", Page::Keys),
            ("도움말·문의", "CircleHelp", Page::Support)].into_iter().enumerate() {
            let active = g.page == page;
            let item = row().flex_none().min_h(px(interface::row_height(31.))).px(px(11.)).py(px(6.)).gap(px(6.)).rounded(px(7.))
                .when(active, |n| n.bg(rgb(c.tint))).text_color(rgb(if active { c.accent } else { c.muted }))
                .font(interface::ui_font(if active { 690. } else { 550. }))
                .text_size(px(interface::size(12.))).line_height(px(interface::size(12.) * 1.45))
                .whitespace_nowrap().child(icon(name, 15., if active { c.accent } else {
                    self.bar_colors(BarButton::Guide(false, i), false).0
                })).child(interface::tr(title));
            nav = nav.child(self.guide_button(g, Action::Page(page), i, item, cx));
        }
        let title = match g.page {
            Page::News => "업데이트 및 릴리즈 노트",
            Page::Keys => "단축키 안내",
            Page::Support => "도움말·문의",
        };
        row().w_full().flex_none().flex_wrap().justify_between().pt(px(if self.width < 740. { 10. } else { (self.width * 0.02).clamp(14., 28.) }))
            .pb(px(if self.width < 740. { 10. } else { 18. })).gap(px(10.)).child(c.heading(title, 20., 740.)).child(nav)
    }

    pub(in crate::work) fn guide_workspace(&self, width: f32, cx: &Context<Self>) -> Div {
        center().size_full().items_start().bg(rgb(self.c.bg)).child(col().w(px(width)).h_full()
            .child(self.guide_header(cx)).child(self.guide_content(&self.work.guide, width, cx)))
    }

    pub(crate) fn guide_window(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let g = &self.work.guide_dialog;
        let width = 1090f32.min(self.width - 32.);
        let height = 840f32.min(self.height * 0.86);
        let (name, title) = if g.page == Page::Keys { ("Keyboard", "단축키 안내") } else { ("CircleHelp", "도움말·문의") };
        let bar = row().w_full().flex_none().gap(px(9.)).pl(px(22.)).pr(px(16.)).pt(px(14.)).pb(px(12.))
            .child(icon(name, 18., c.accent)).child(label(title, 16., 740., c.ink)).child(grow())
            .child(explain(self.guide_button(g, Action::Close, 9, self.bar_icon("X", BarButton::GuideClose, false), cx), "닫기", c));
        let pane = card(c).w(px(width)).h(px(height)).overflow_hidden().occlude()
            .bg(rgb(c.card)).shadow(c.floating_shadow()).child(bar)
            .child(self.guide_content(g, width - 2., cx))
            .when_some(self.status.as_deref(), |n, text| n.child(line(interface::tr(text).to_owned(), 12.5, 620., c.accent)
                .w_full().px(px(18.)).pb(px(12.))));
        center().absolute().left_0().top_0().size_full().items_start().pt(px((self.height * 0.11).clamp(18., 112.)))
            .child(div().absolute().left_0().top_0().size_full().occlude().child(crate::style::backdrop(c.scrim(), 4.))
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    s.close_guide(w, cx);
                    cx.stop_propagation();
                })))
            .child(pane)
    }
}

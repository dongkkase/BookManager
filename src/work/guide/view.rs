use super::*;
use crate::shell::BarButton;

pub(super) fn section(c: Colors) -> Div {
    card(c).bg(rgb(c.card)).min_w_0().rounded(px(12.)).px(px(20.)).py(px(18.))
}

impl Desk {
    pub(super) fn guide_button(&self, g: &Guide, action: Action, id: usize, node: Div, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let active = g.highlight == Some(action);
        let card = matches!(action, Action::Manage | Action::Shortcut | Action::History);
        let key = if action == Action::Close { BarButton::GuideClose } else { BarButton::Guide(g.dialog, id) };
        let item = node.relative()
            .when(card, |n| n.border_color(rgb(mix(c.line, c.accent, self.bar_hover.amount(key)))))
            .when(active && self.workspace_focus_visible(), |n| {
                if !g.dialog {
                    let radius = match action {
                        Action::Question(_) => 0.,
                        Action::Link(2..) => 5.,
                        _ if card => 12.,
                        _ => 7.,
                    };
                    n.child(visible_ring(c.accent, radius, 0.))
                } else if matches!(action, Action::Question(_)) { n.child(crate::style::disclosure_ring(c)) }
                else if matches!(action, Action::Link(2..)) { n.child(visible_ring(c.accent, 4., -1.)) }
                else { n.child(visible_ring(c.accent, if card { 16. } else { 11. }, 4.)) }
            });
        let item = if active && g.reveal.get() == Some(action) && !matches!(action, Action::Close | Action::Page(_)) {
            let show = g.reveal.clone();
            let topic = matches!(action, Action::Topic(_));
            let scroll = if topic { g.topics.clone() } else { g.support.clone() };
            let entity = cx.entity_id();
            item.on_children_prepainted(move |bounds, w, _| {
                if show.get() != Some(action) { return; }
                show.set(None);
                let Some(b) = bounds.last() else { return; };
                let moved = if topic {
                    let viewport = scroll.bounds();
                    let mut offset = scroll.offset();
                    let shift = (viewport.left() - b.left()).max(px(0.)) + (viewport.right() - b.right()).min(px(0.));
                    offset.x = (offset.x + shift).clamp(-scroll.max_offset().x.max(px(0.)), px(0.));
                    let moved = offset != scroll.offset();
                    if moved { scroll.set_offset(offset); }
                    moved
                } else {
                    let moved = crate::keyboard::reveal_navigation(&scroll, *b) != px(0.);
                    let viewport = scroll.bounds();
                    let end = viewport.right() - if scroll.max_offset().y > px(0.) { px(10.) } else { px(0.) };
                    if b.left() >= end || b.right() <= viewport.left() {
                        let offset = scroll.offset();
                        let x = (offset.x + viewport.center().x - b.center().x).clamp(-scroll.max_offset().x, px(0.));
                        scroll.set_offset(point(x, offset.y));
                        moved || x != offset.x
                    } else { moved }
                };
                if moved { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
        } else { item };
        let id = (if g.dialog { "guide-dialog" } else { "guide" }, id);
        let focus = (action == Action::Page(Page::News) && g.page == Page::News).then_some(&g.news_button);
        let button = keyboard::click_with_focus(item, id.into(), focus, cx, move |s, w, cx| s.activate_guide(action, w, cx));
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
        let area = if results { Action::Results } else { Action::Region };
        let body = body.capture_any_mouse_down(cx.listener(move |s, e: &MouseDownEvent, w, cx| {
            if e.button == MouseButton::Left { s.focus_guide(area, w, cx); }
        }));
        self.scroll_region(body, scroll, 4, cx)
            .when(g.highlight == Some(area) && self.workspace_focus_visible(), |n| n.child(visible_ring(self.c.accent, 0., 4.)))
    }

    fn guide_content(&self, g: &Guide, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let inset = if g.dialog { 22. } else { 2. };
        let inner = width - inset * 2.;
        if g.page == Page::Keys {
            return div().w_full().flex_1().min_w_0().min_h_0().px(px(inset))
                .pt(px(if g.dialog { 4. } else { 0. })).pb(px(if g.dialog { 20. } else { 12. }))
                .child(self.shortcuts_view(g, inner, w, cx));
        }
        self.help_view(g, inner, w, cx)
    }

    pub(in crate::work) fn guide_header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let g = &self.work.guide;
        let mut nav = row().id("guide-nav").flex_none().max_w_full().overflow_x_scroll()
            .p(px(4.)).gap(px(4.)).rounded(px(10.)).bg(rgb(c.soft));
        for (i, (title, name, page)) in [("업데이트", "History", Page::News), ("단축키 안내", "Keyboard", Page::Keys),
            ("도움말·문의", "CircleHelp", Page::Support)].into_iter().enumerate() {
            let active = g.page == page;
            let (ink, background) = self.bar_colors(BarButton::Guide(false, i), active);
            let face = Lettering::workspace(12., if active { 690. } else { 550. }, ink);
            let item = row().flex_none().min_h(px(header_hit().max(31.))).px(px(11.)).py(px(6.)).gap(px(6.)).rounded(px(7.))
                .bg(background).child(icon(name, 15., ink))
                .child(shaped_caption(face.shape(interface::tr(title), w), face.size * 1.45));
            nav = nav.child(self.guide_button(g, Action::Page(page), i, item, cx));
        }
        let title = match g.page {
            Page::News => "업데이트 및 릴리즈 노트",
            Page::Keys => "단축키 안내",
            Page::Support => "도움말·문의",
        };
        row().w_full().flex_none().flex_wrap().justify_between().pt(px(if self.width < 740. { 10. } else { (self.width * 0.02).clamp(14., 28.) }))
            .pb(px(if self.width < 740. { 10. } else { 18. })).gap(px(10.))
            .child(if c.classic { c.heading(title, 20., 740.) } else {
                let face = Lettering { size: interface::size(20.), spacing: -0.04, weight: 740., ink: c.ink };
                shaped_caption(face.shape(interface::tr(title), w), (face.size * 1.44).round())
            }).child(crate::style::scroll::Area(nav))
    }

    pub(in crate::work) fn guide_workspace(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        center().size_full().items_start().bg(rgb(self.c.bg)).child(col().w(px(width)).h_full()
            .child(self.guide_header(w, cx)).child(self.guide_content(&self.work.guide, width, w, cx)))
    }

    pub(crate) fn guide_window(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let g = &self.work.guide_dialog;
        let width = 1090f32.min(self.width - 32.);
        let height = 840f32.min(self.height * 0.86);
        let (name, title) = if g.page == Page::Keys { ("Keyboard", "단축키 안내") } else { ("CircleHelp", "도움말·문의") };
        let bar = row().w_full().flex_none().gap(px(9.)).pl(px(22.)).pr(px(16.)).pt(px(14.)).pb(px(12.))
            .child(icon(name, 18., c.accent))
            .child(shaped_caption(Lettering::workspace(16., 740., c.ink).shape(interface::tr(title), w), interface::size(16.) * 1.44).relative().top(px(1.)))
            .child(grow())
            .child(self.guide_button(g, Action::Close, 9, self.bar_icon("X", BarButton::GuideClose, false), cx));
        let left = ((self.width - width) * 0.5 * w.scale_factor()).round() / w.scale_factor();
        let pane = card(c).absolute().left(px(left)).top(px((self.height * 0.11).clamp(18., 112.)))
            .w(px(width)).h(px(height)).overflow_hidden().occlude()
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .bg(rgb(c.card)).shadow(c.floating_shadow()).child(bar)
            .child(self.guide_content(g, width - 2., w, cx))
            .when_some(self.status.as_deref(), |n, text| n.child(line(interface::tr(text).to_owned(), 12.5, 620., c.accent)
                .w_full().px(px(18.)).pb(px(12.))));
        div().absolute().left_0().top_0().size_full()
            .child(div().absolute().left_0().top_0().size_full().occlude().child(crate::style::backdrop(c.scrim(), 4.))
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    s.close_guide(w, cx);
                    cx.stop_propagation();
                })))
            .child(pane)
    }
}

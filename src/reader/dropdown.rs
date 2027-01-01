//! Paper sizes and typefaces share a floating, independently scrolling list.
use super::*;
use crate::reader::menus::Dropdown;

impl Dropdown {
    fn trigger(self) -> &'static str {
        if self == Self::Paper { "paper-select" } else { "font-select" }
    }

    fn width(self, end: f32) -> f32 { 340. - 17. - end - if self == Self::Paper { 0. } else { 26. } }
    fn height(self) -> f32 { if self == Self::Paper { 40. } else { 28. } }
}

fn paper_icon(index: usize, large: bool, selected: bool) -> Div {
    let side = if large { 48. } else { 32. };
    let height = if large { 40. } else { 27. };
    let ratio = layout::PAPER[index].1;
    let cell = center().size(px(side)).flex_none();
    if ratio == 0. { return cell.child(icon("Monitor", height * 0.84, chrome().edge)); }
    cell.child(div().h(px(height)).w(px(height * ratio)).rounded(px(1.5))
        .bg(rgb(if selected { 0xd3e9fa } else { 0xf2ead9 }))
        .border_1().border_color(rgb(if selected { 0x7fc3f1 } else { 0xbeb7a5 })))
}

impl Reader {
    pub(super) fn paper_choices(&self, cx: &Context<Self>) -> Div {
        let index = self.prefs.paper.min(layout::PAPER_LABELS.len() - 1);
        let button = row().child(paper_icon(index, false, false))
            .child(line(layout::PAPER_LABELS[index], 12., 400., chrome().ink).flex_1());
        self.dropdown(Dropdown::Paper, button, self.paper_open, cx)
    }

    pub(super) fn font_list(&self, cx: &Context<Self>) -> Div {
        let button = row().child(line(self.active_font().to_owned(), 12., 400., chrome().ink).flex_1());
        self.dropdown(Dropdown::Typeface, button, self.typefaces.open, cx)
    }

    fn dropdown(&self, which: Dropdown, button: Div, open: bool, cx: &Context<Self>) -> Div {
        let c = chrome();
        let action = if which == Dropdown::Paper { Action::PaperList } else { Action::Fonts };
        let key = Button::Panel(which.trigger(), 0);
        let t = if open { 1. } else { key.amount(self) };
        let button = button.w_full().h(px(which.height())).px(px(5.)).gap(px(8.)).flex_none()
            .rounded(px(8.)).border_1().border_color(rgb(mix(c.line, c.edge, t)))
            .bg(rgb(mix(c.card, c.hover, t))).child(icon("ToolCaretDown", 11., c.ink));
        let trigger = Controls::bordered_target(button, which.trigger(), 8., cx);
        let button = key.watch(activate(trigger, action, cx), cx);
        let button = if which == Dropdown::Paper {
            explain(button, "용지 판형", c)
        } else { explain(button, self.active_font().to_owned(), c) };
        let field = div().relative().w_full().flex_none().h(px(which.height())).child(button);
        let Some(frame) = self.chrome_motion.menus.dropdown(which) else { return field; };
        let live = open && !crate::keyboard::is_passive();
        let draw = || self.dropdown_list(which, frame, live, cx);
        let menu = if live { draw() } else { crate::keyboard::passive(draw) };
        let width = which.width(self.settings_end());
        let offset = which.height() + 6. + frame.y;
        // The list stays attached to its field while the settings pane scrolls.
        // Clip the part above the pane, without moving the menu over the toolbar.
        let scroll = &self.sides.right;
        let top = self.sides.dropdown_bottom.map_or(0., |bottom| {
            bottom + 6. + frame.y + f32::from(scroll.bounds().top() + scroll.offset().y) - self.page_top_in_window()
        });
        let clip = (-top).max(0.);
        let menu = if clip > 0. {
            div().relative().w(px(width)).h(px((360. - clip).max(0.))).overflow_hidden()
                .child(at(0., -clip, width, 360.).child(menu))
        } else { menu };
        field.child(at(0., offset + clip, width, 0.).child(gpui::deferred(menu.flex_none())))
    }

    fn dropdown_list(&self, which: Dropdown, frame: MenuFrame, live: bool, cx: &Context<Self>) -> Div {
        let c = chrome();
        let paper = which == Dropdown::Paper;
        let handle = if paper { &self.paper_scroll } else { &self.typefaces.scroll };
        let total = if paper { layout::PAPER.len() as f32 * 54. }
            else { self.typefaces.edges.last().copied().unwrap_or(35.) };
        let height = (total + 12.).min(360.);
        let width = which.width(self.settings_end());
        let max = (total + 12. - height).max(0.);
        let mut list = col().size_full().px(px(5.)).py(px(5.)).when(max > 0., |n| n.pr(px(15.)))
            .id(if paper { "paper-options" } else { "font-options" });
        list = if live {
            list.overflow_y_scroll().smooth_scroll(handle).on_scroll(cx.listener(|_, _, _, cx| {
                cx.notify();
                cx.stop_propagation();
            }))
        } else { list.overflow_hidden() };
        if paper {
            for (i, &name) in layout::PAPER_LABELS.iter().enumerate() {
                let selected = self.prefs.paper == i;
                let key = Button::Panel("paper", i);
                let hover = key.amount(self);
                let color = if selected { c.accent } else { mix(c.ink, c.accent, hover) };
                let cell = row().flex_none().w_full().h(px(54.)).px(px(6.)).gap(px(10.)).rounded(px(6.))
                    .when(selected, |n| n.bg(rgb(c.tint))).child(paper_icon(i, true, selected))
                    .child(label(name,13.,450.,color).whitespace_normal().flex_1().min_w_0())
                    .child(center().w(px(16.)).when(selected, |n| n.child(icon("Check",13.,color))));
                let cell = cell.when(!selected && hover > 0., |n| n.bg(rgb(mix(c.card, c.hover, hover))));
                list = list.child(key.watch(tap(cx, ("paper", i), Action::Paper(i), cell), cx));
            }
        } else {
            let menu = &self.typefaces;
            let active = self.active_font();
            let mut next = 0;
            for i in menu.rows() {
                if i > next {
                    list = list.child(div().flex_none().h(px(menu.edges[i] - menu.edges[next])));
                }
                next = i + 1;
                let (name, header) = &menu.items[i];
                if *header {
                    list = list.child(row().w_full().h(px(25.)).pt(px(4.)).px(px(7.)).flex_none()
                        .child(line(panel_text(name).to_owned(), 11., 700., c.muted)));
                    continue;
                }
                let selected = name.eq_ignore_ascii_case(active);
                let key = Button::Panel("typeface", i);
                let hover = key.amount(self);
                let color = if selected { c.accent } else { mix(c.ink, c.accent, hover) };
                let cell = row().w_full().h(px(35.)).px(px(10.)).gap(px(10.)).flex_none().rounded(px(6.))
                    .when(selected, |n| n.bg(rgb(c.tint)))
                    .child(line(name.clone(),13.,450.,color).flex_1())
                    .when(selected, |n| n.child(icon("Check",13.,color)));
                let cell = cell.when(!selected && hover > 0., |n| n.bg(rgb(mix(c.card, c.hover, hover))));
                list = list.child(key.watch(tap(cx, ("typeface", i), Action::Typeface(i), cell), cx));
            }
            if next < menu.items.len() {
                list = list.child(div().flex_none().h(px(total - menu.edges[next])));
            }
        }
        let mut surface = div().relative().w(px(width)).h(px(height)).opacity(frame.alpha).rounded(px(10.))
            .border_1().border_color(rgb(c.edge)).bg(rgb(c.card)).shadow(c.floating_shadow())
            .overflow_hidden().child(list).when(live, |n| n.occlude()
                .on_mouse_down_out(cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                    if s.controls.bounds(which.trigger()).is_some_and(|b| b.contains(&e.position)) { return; }
                    if paper { s.paper_open = false; } else { s.typefaces.open = false; }
                    cx.notify();
                })));
        if max > 0. {
            let track = height - 4.;
            let thumb = (track * height / (total + 12.)).clamp(24., track);
            let scale = max / (track - thumb);
            let top = 1. + (-f32::from(handle.offset().y)).clamp(0., max) / scale;
            surface = surface.child(at(width - 10., top, 6., thumb).rounded_full().bg(rgb(c.edge))
                .id("option-bar").when(live, |n| n.hover(|n| n.bg(rgb(c.muted)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                        let list = if paper { &s.paper_scroll } else { &s.typefaces.scroll };
                        let grab = f32::from(e.position.y - list.bounds().top()) - top + 1.;
                        s.drag = Some(Drag::OptionThumb(grab, scale));
                        cx.notify();
                        cx.stop_propagation();
                    }))));
        }
        surface
    }
}

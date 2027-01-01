use super::*;

pub(crate) enum FolderAction {
    Normal,
    Primary,
    Danger,
}

impl Desk {
    pub(crate) fn folder_action(&self, (id, title): (&'static str, &'static str), kind: FolderAction, enabled: bool,
        w: &Window, cx: &Context<Self>, action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> AnyElement {
        let c = self.c;
        let key = shell::BarButton::Context(self.menu, id, 0);
        let hover = if enabled { self.bar_hover.amount(key) } else { 0. };
        let (bg, border, ink) = match kind {
            FolderAction::Normal => (mix(c.soft, c.hover, hover), mix(c.line, c.edge, hover), c.ink),
            FolderAction::Primary => {
                let fill = mix(c.accent, c.ink, 0.14 * hover);
                (fill, fill, mix(c.button, c.ink, hover))
            }
            FolderAction::Danger => (mix(c.card, c.danger, 0.11), mix(c.edge, c.danger, hover), c.danger),
        };
        // CSS composites the entire disabled button once. GPUI opacity on
        // individual layers would show the border through the fill and caption.
        let opacity = |tone| if enabled { tone } else { mix(c.panel, tone, 0.45) };
        let (bg, border, ink) = (opacity(bg), opacity(border), opacity(ink));
        let face = Lettering::listing(12., 600., ink);
        let text = face.shape(interface::tr(title), w);
        let node = center().flex_none().min_w(px(80.)).min_h(px(33.)).px(px(15.)).rounded(px(7.))
            .bg(rgb(bg)).border_1().border_color(rgb(border))
            .child(shaped_caption(text, leading(face.size, 1.4)));
        if enabled {
            self.bar_button(click(node, id, cx, action), key, cx).into_any_element()
        } else {
            node.into_any_element()
        }
    }

    pub(crate) fn folder_input(&self, title: &'static str, message: &'static str,
        field: &Entity<TextInput>, error: Option<&str>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let card = self.folder_card(title, 420., cx);
        let target = field.focus_handle(cx);
        let focused = target.is_focused(w);
        let input_height = (leading(interface::size(12.), 1.3) + 12.).max(32.);
        let input = row().w_full().flex_none().h(px(input_height)).px(px(10.))
            .text_size(px(interface::size(12.))).font(interface::ui_font(400.))
            .border_1().border_color(rgb(c.line))
            .rounded(px(4.)).bg(rgb(c.panel));
        let input = TextInput::padded(field, input)
            .when(self.menu == Menu::SaveLayout, |n| n.on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "enter" && !e.prefer_character_input && !s.exit.active() && !s.work_busy() {
                    cx.stop_propagation();
                    if !e.is_held { s.finish_preset(w, cx); }
                }
            })))
            .when(focused, |n| n.relative().child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                w.paint_quad(gpui::outline(bounds.inset(px(-5.)), rgb(c.accent), BorderStyle::default())
                    .corner_radii(px(8.)).border_widths(px(2.)));
            }).absolute().inset_0().size_full()));
        let body = col().w_full().p(px(16.)).gap(px(10.))
            .child(shaped_paragraph(
                Lettering::listing(12., 400., c.ink).normal_lines(interface::tr(message), px(386.), None, w),
                386., leading(interface::size(12.), 1.5))
                .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| target.focus(w, cx))))
            .child(input)
            .when_some(error, |n, value| {
                let face = Lettering::listing(11., 400., c.danger);
                n.child(shaped_paragraph(face.normal_lines(value, px(386.), None, w),
                    386., leading(face.size, 1.5)))
            });
        let footer = row().w_full().min_h(px(63.)).flex_none().rounded_b(px(13.)).px(px(20.)).py(px(14.))
            .gap(px(8.)).bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line)).child(grow())
            .child(self.folder_action(("entry-cancel", "취소"), FolderAction::Normal, true, w, cx, Self::close_folder_dialog))
            .child(self.folder_action(("entry-confirm", "확인"), FolderAction::Primary, true, w, cx, |s,w,cx| match s.menu {
                Menu::SaveLayout => s.finish_preset(w, cx),
                Menu::Rename => s.submit_filename(w, cx),
                _ => {}
            }));
        card.child(body).child(footer)
    }
}

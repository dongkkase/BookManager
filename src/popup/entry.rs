use super::*;

impl Desk {
    pub(crate) fn folder_input(&self, title: &'static str, message: &'static str,
        field: &Entity<TextInput>, error: Option<&str>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let card = self.folder_card(title, 420., cx);
        let focused = field.focus_handle(cx).is_focused(w);
        let input = row().w_full().flex_none().h(px(interface::row_height(32.))).px(px(10.))
            .border_1().border_color(rgb(if error.is_some() { c.danger } else { c.line }))
            .rounded(px(4.)).bg(rgb(c.panel)).child(field.clone())
            .when(focused, |n| n.shadow(vec![
                BoxShadow { color: rgb(c.accent).into(), inset: false, offset: Point::default(),
                    blur_radius: px(0.), spread_radius: px(4.) },
                BoxShadow { color: rgb(c.card).into(), inset: false, offset: Point::default(),
                    blur_radius: px(0.), spread_radius: px(2.) },
            ]));
        let body = col().w_full().p(px(16.)).gap(px(10.))
            .child(label(message, 12., 400., c.ink).whitespace_normal().line_height(px(interface::size(18.))))
            .child(input)
            .when_some(error, |n, value| n.child(label(value.to_owned(), 12., 500., c.danger).whitespace_normal()));
        let action = || center().flex_none().min_w(px(80.)).h(px(interface::row_height(33.))).px(px(14.)).rounded(px(8.));
        let cancel = action().bg(rgb(c.soft)).border_1().border_color(rgb(c.line)).child(label("취소", 12., 600., c.ink));
        let apply = action().bg(rgb(c.accent)).child(label("확인", 12., 600., c.button));
        let footer = row().w_full().min_h(px(63.)).flex_none().rounded_b(px(13.)).px(px(20.)).py(px(14.))
            .gap(px(8.)).bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line)).child(grow())
            .child(button(cancel, "entry-cancel", c, cx, Self::close_folder_dialog))
            .child(click(apply, "entry-confirm", cx, |s,w,cx| match s.menu {
                Menu::SaveLayout => s.finish_preset(w, cx),
                Menu::Rename => s.submit_filename(w, cx),
                _ => {}
            }).hover(|n| n.opacity(0.9)).active(|n| n.opacity(0.8)));
        card.child(body).child(footer)
    }
}

use super::*;
use crate::reader::scroll::Field;

impl Reader {
    pub(super) fn scroll_controls(&self, mut root: Div, cx: &Context<Self>) -> Div {
        let y = self.top();
        let center_x = self.viewport.w / 2.;
        let handle = at(center_x - 23., y + self.stage().h - 25., 46., 25.)
            .bg(rgb(0x242424)).rounded_t(px(9.)).border_1().border_color(rgb(0x424242))
            .shadow(shadow(0x00000050,-2.,14.)).flex().items_center().justify_center()
            .child(icon(if self.prefs.tray {"ChevronDown"} else {"ChevronUp"}, 16., WHITE));
        root = root.child(tap(cx, "scroll-tray", Action::ToggleTray, handle).hover(|s| s.bg(rgb(0x393939))));
        if !self.toolbar { return root; }

        let x = center_x - 293.;
        let mut bar = at(x, y+10., 586., 46.).bg(rgb(0x202020)).border_1().border_color(rgb(0x555555))
            .rounded(px(8.)).shadow(shadow(0x00000066,10.,29.)).occlude();
        let mut menu = None;
        for (id, (field, caption, left, start, width)) in [
            (Field::Behavior, "방식", 8., 33., 108.),
            (Field::Wheel, "휠", 151., 166., 84.),
            (Field::Keyboard, "키보드", 260., 296., 50.),
            (Field::Seconds, "자동", 370., 395., 106.),
        ].into_iter().enumerate() {
            let choices = field.choices();
            let selected = field.selected(&self.prefs);
            let active = self.scroller.menu == Some(field);
            let list = field != Field::Keyboard;
            let choice = at(start, 8., width, 28.).flex().items_center().pl(px(10.)).pr(px(6.))
                .justify_between().border_1().border_color(rgb(if active {0x86bbde} else {0x484848}))
                .bg(rgb(0x2b2b2b)).rounded(px(4.)).child(label(choices[selected].clone(), 11., 500., WHITE))
                .when(list, |b| b.child(icon("ChevronDown", 12., WHITE)));
            bar = bar.child(at(left, 8., start-left, 28.).flex().items_center().child(label(caption, 11., 500., 0xd8d8d8)))
                .child(tap(cx, ("scroll-field",id), Action::ScrollMenu(field), choice).hover(|b| b.bg(rgb(0x393939))));
            if active {
                let height = (choices.len() as f32 * 26. + 10.).min(self.stage().h - 68.);
                let mut items = at(x+start, y+52., width.max(86.), height).flex().flex_col()
                    .p(px(4.)).occlude().bg(rgb(0x272727)).rounded(px(7.)).border_1()
                    .border_color(rgb(0x515151)).shadow(shadow(0x00000060,6.,20.))
                    .id(("scroll-choices",id)).overflow_y_scroll();
                for (i, text) in choices.into_iter().enumerate() {
                    let cell = row().w_full().h(px(26.)).flex_none().pl(px(8.)).rounded(px(4.))
                        .when(i == selected, |b| b.bg(rgb(0x245576)))
                        .child(label(if list {text} else {format!("{text}%")}, 11., 500., WHITE));
                    items = items.child(tap(cx, ("scroll-item",id*32+i), Action::ScrollSet(field,i), cell)
                        .hover(|b| b.bg(rgb(0x347da9))));
                }
                menu = Some(items);
            }
        }
        let running = self.scroller.auto;
        let toggle = at(520., 8., 58., 28.).flex().items_center().justify_center().gap(px(5.))
            .bg(rgb(if running {0x9a4d29} else {0x227bab})).rounded(px(4.))
            .child(icon(if running {"Pause"} else {"Play"}, 11., WHITE))
            .child(label(if running {"정지"} else {"시작"}, 11., 600., WHITE));
        bar = bar.child(at(349., 8., 14., 28.).flex().items_center().child(label("%",11.,500.,0xd8d8d8)))
            .child(at(511., 8., 1., 28.).bg(rgb(0x474747)))
            .child(tap(cx, "scroll-auto", Action::AutoScroll, toggle).hover(|b| b.bg(rgb(0x336c92))));
        root.child(bar).children(menu)
    }
}

use super::*;
use crate::reader::scroll::Field;

const TEXT: u32 = 0xe8e8e8;
const BLUE: u32 = 0x267daf;

fn field(caption: &'static str, control: Div) -> Div {
    col().flex_none().w_full().gap(px(5.))
        .child(label(caption, 11., 500., 0xcecece).h(px(16.)))
        .child(control)
}

impl Reader {
    fn amount(&self) -> usize {
        if let Some(Drag::ScrollAmount(index)) = self.drag { 10 + 5 * index } else { self.prefs.keyboard }
    }

    fn scroll_number(&self, settings: bool, cx: &Context<Self>) -> Div {
        let editing = self.scroller.editing == Some(settings);
        let input = center().w(px(50.)).h(px(28.)).rounded(px(4.)).px(px(4.))
            .bg(rgb(0x2b2b2b)).border_1().border_color(rgb(if editing { 0x70b9e8 } else { 0x4a4a4a }))
            .text_color(rgb(TEXT)).text_size(px(11.)).cursor_text();
        if editing {
            input.child(self.scroll_input.clone())
        } else {
            let id = if settings { "settings-amount" } else { "toolbar-amount" };
            div().flex_none().child(tap(cx, id, Action::EditAmount(settings),
                input.child(label(self.amount().to_string(), 11., 500., TEXT))).cursor_text())
        }
    }

    fn scroll_select(&self, option: Field, settings: bool, width: f32, cx: &Context<Self>) -> Div {
        let options = option.choices(settings);
        let selected = option.selected(&self.prefs);
        let active = self.scroller.menu == Some((option, settings));
        let id = option as usize + if settings { 4 } else { 0 };
        let choice = row().w_full().h(px(28.)).pl(px(8.)).pr(px(6.)).gap(px(3.))
            .border_1().border_color(rgb(if active { 0x70b9e8 } else { 0x4a4a4a }))
            .bg(rgb(0x2b2b2b)).rounded(px(4.))
            .child(label(options[selected].clone(), 11., 500., TEXT).truncate().flex_1())
            .child(icon("ChevronDown", 12., TEXT));
        let mut control = div().relative().flex_none().w(px(width)).h(px(28.))
            .child(tap(cx, ("scroll-field", id), Action::ScrollMenu(option, settings), choice)
                .hover(|b| b.bg(rgb(0x393939))));
        if active {
            let mut list = col().w(px(width.max(112.))).p(px(4.)).occlude().bg(rgb(0x272727))
                .rounded(px(7.)).border_1().border_color(rgb(0x515151)).shadow(shadow(0x00000060, 6., 20.));
            for (i, text) in options.into_iter().enumerate() {
                let cell = row().w_full().h(px(26.)).flex_none().px(px(8.)).rounded(px(4.))
                    .when(i == selected, |b| b.bg(rgb(0x245576)))
                    .child(label(text, 11., 500., WHITE).truncate());
                list = list.child(tap(cx, ("scroll-item", id * 32 + i), Action::ScrollSet(option, i), cell)
                    .hover(|b| b.bg(rgb(0x347da9))));
            }
            control = control.child(at(0., 30., width, 0.).child(gpui::deferred(
                gpui::anchored().snap_to_window_with_margin(px(6.)).child(list)
            )));
        }
        control
    }

    fn auto_button(&self, settings: bool, cx: &Context<Self>) -> Div {
        let running = self.scroller.auto;
        let id = if settings { "settings-auto" } else { "toolbar-auto" };
        let toggle = center().w(px(if settings { 72. } else { 58. })).h(px(28.)).gap(px(6.))
            .bg(rgb(if running { 0x343434 } else { BLUE })).border_1()
            .border_color(rgb(if running { 0x666666 } else { 0x438fb9 })).rounded(px(4.))
            .child(icon(if running { "Pause" } else { "Play" }, 11., WHITE))
            .child(label(if running { "정지" } else { "시작" }, 11., 600., WHITE));
        if self.voice.open || self.reflowing || self.fatal || self.count() == 0 {
            return toggle.opacity(0.5);
        }
        div().child(tap(cx, id, Action::AutoScroll, toggle).hover(|b| b.bg(rgb(if running { 0x444444 } else { 0x3095cc }))))
    }

    pub(super) fn scroll_preferences(&self, cx: &Context<Self>) -> Div {
        let mut segments = row().w_full().h(px(28.)).border_1().border_color(rgb(0x4a4a4a)).rounded(px(4.)).overflow_hidden();
        for (i, text) in Field::Behavior.choices(true).into_iter().enumerate() {
            let selected = self.prefs.smooth == (i == 1);
            let option = center().flex_1().h_full().bg(rgb(if selected { BLUE } else { 0x2b2b2b }))
                .child(label(text, 11., 500., TEXT));
            segments = segments.child(tap(cx, ("scroll-method", i), Action::ScrollSet(Field::Behavior, i), option)
                .hover(move |b| b.bg(rgb(if selected { 0x3095cc } else { 0x393939 }))));
        }
        let radius = 7.;
        let step = (self.amount() - 10) as f32 / 90. * 161.;
        let track = div().relative().w(px(177.)).h(px(28.)).flex_none().cursor_pointer()
            .child(at(8., 12., 161., 4.).rounded_full().bg(rgb(0x656565)))
            .child(at(8., 12., step, 4.).rounded_full().bg(rgb(0x3498db)))
            .child(at(8. + step - radius, 7., radius * 2., radius * 2.).rounded_full().bg(rgb(0x3498db)))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, e: &gpui::MouseDownEvent, w, cx| {
                w.focus(&s.focus, cx);
                s.scroller.menu = None;
                s.preview_amount(e.position.x.into(), cx);
                cx.stop_propagation();
            }));
        let keyboard = row().w_full().h(px(28.)).gap(px(4.)).child(track).child(grow())
            .child(label("화면", 11., 500., 0xbababa))
            .child(self.scroll_number(true, cx)).child(label("%", 11., 500., 0xbababa));
        let running = self.scroller.auto;
        col().w_full().flex_none().gap(px(10.)).p(px(10.)).bg(rgb(0x1c1c1c)).border_1().border_color(rgb(0x424242))
            .rounded(px(6.)).child(field("스크롤 방식", segments))
            .child(field("마우스 휠 이동량", self.scroll_select(Field::Wheel, true, 275., cx)))
            .child(field("키보드 이동량", keyboard))
            .child(field("자동 스크롤 속도", self.scroll_select(Field::Seconds, true, 275., cx)))
            .child(row().w_full().border_t_1().border_color(rgb(0x3b3b3b)).pt(px(8.)).justify_between()
                .child(label(if running { "자동 스크롤 중" } else { "자동 스크롤 정지" }, 11., 500., if running { 0x8dcdf5 } else { 0xaaaaaa }))
                .child(self.auto_button(true, cx)))
    }

    pub(super) fn scroll_controls(&self, mut root: Div, cx: &Context<Self>) -> Div {
        let center_x = self.viewport.w / 2.;
        let handle = at(center_x - 23., self.top() + self.stage().h - 25., 46., 25.)
            .bg(rgb(0x242424)).rounded_t(px(9.)).border_1().border_color(rgb(0x424242))
            .shadow(shadow(0x00000050, -2., 14.)).flex().items_center().justify_center()
            .child(icon(if self.prefs.tray { "ChevronDown" } else { "ChevronUp" }, 16., WHITE));
        root = root.child(tap(cx, "scroll-tray", Action::ToggleTray, handle).hover(|s| s.bg(rgb(0x393939))));
        if self.voice.open || !(self.toolbar || self.peek) { return root; }

        let y = self.tool_layout().height + if self.panel == Panel::Zoom { 46. } else { 10. };
        let mut bar = at(center_x - 293., y, 586., 46.).bg(rgb(0x1f1f1f)).border_1().border_color(rgb(0x555555))
            .rounded(px(6.)).shadow(shadow(0x0000007a, 12., 28.)).occlude();
        for (option, caption, left, start, width) in [
            (Field::Behavior, "방식", 8., 33., 108.),
            (Field::Wheel, "휠", 151., 166., 84.),
            (Field::Keyboard, "키보드", 260., 296., 50.),
            (Field::Seconds, "자동", 370., 395., 106.),
        ] {
            let control = if option == Field::Keyboard {
                self.scroll_number(false, cx)
            } else {
                self.scroll_select(option, false, width, cx)
            };
            bar = bar.child(at(left, 8., start - left, 28.).flex().items_center().child(label(caption, 11., 500., 0xcecece)))
                .child(at(start, 8., width, 28.).child(control));
        }
        root.child(bar.child(at(349., 8., 14., 28.).flex().items_center().child(label("%", 11., 500., 0xbababa)))
            .child(at(511., 8., 1., 28.).bg(rgb(0x474747)))
            .child(at(520., 8., 58., 28.).child(self.auto_button(false, cx))))
    }
}

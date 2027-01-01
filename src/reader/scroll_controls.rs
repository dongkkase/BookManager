use super::*;
use crate::reader::scroll::Field;

const TEXT: u32 = 0xe8e8e8;
const BLUE: u32 = 0x267daf;

fn caption(option: Field, text: &'static str, settings: bool, cx: &Context<Reader>) -> Stateful<Div> {
    let node = label(text, 11., 400., 0xcecece).h(px(16.5)).id(("scroll-label", option.id(settings)));
    let node = if option != Field::Behavior && !crate::keyboard::is_passive() {
        node.on_click(cx.listener(move |s, _, w, cx| {
            if option != Field::Keyboard {
                s.action(Action::ScrollMenu(option, settings), w, cx);
            } else if s.scroller.editing != Some(settings) {
                s.action(Action::EditAmount(settings), w, cx);
            }
            cx.stop_propagation();
        }))
    } else { node };
    title_hint(node, option.title(), chrome())
}

impl Reader {
    fn amount(&self) -> usize {
        if let Some(Drag::ScrollAmount(index)) = self.drag { 10 + 5 * index } else { self.prefs.keyboard }
    }

    fn scroll_number(&self, settings: bool, cx: &Context<Self>) -> Div {
        let editing = self.scroller.editing == Some(settings);
        let id = if settings { "settings-amount" } else { "toolbar-amount" };
        let arrows = self.number_stepper(&self.scroll_input, 16., editing, cx, move |s, up, w, cx| {
            if s.scroller.editing != Some(settings) { s.edit_amount(settings, w, cx); }
            s.step_amount(up, w, cx);
            true
        });
        let value = center().flex_1().min_w_0().line_height(px(16.));
        let value = if editing {
            TextInput::padded(&self.scroll_input, value.h_full().py(px(5.)))
        } else {
            value.h(px(16.)).child(label(self.amount().to_string(), 11., 400., 0xededed))
        };
        let input = center().relative().group("number-input").w(px(50.)).h(px(28.)).rounded(px(4.)).px(px(4.))
            .bg(rgb(0x2b2b2b)).border_1().border_color(rgb(0x4a4a4a))
            .text_color(rgb(0xededed)).text_size(px(11.)).child(value).child(arrows);
        let node = if editing {
            input.id(id).child(visible_ring(chrome().accent, 7., 4.))
        } else {
            tap(cx, id, Action::EditAmount(settings), input)
        };
        let title = crate::interface::translated!("화면의 {}%", self.prefs.keyboard);
        div().flex_none().child(title_hint(node.cursor_text(), title, chrome()))
    }

    fn scroll_select(&self, option: Field, settings: bool, width: f32, cx: &Context<Self>) -> Div {
        let options = option.choices(settings);
        let selected = option.selected(&self.prefs);
        let id = option.id(settings);
        let choice = row().w_full().h(px(28.)).pl(px(11.)).pr(px(3.)).gap(px(3.))
            .border_1().border_color(rgb(0x4a4a4a))
            .bg(rgb(0x2b2b2b)).rounded(px(4.))
            .child(label(options[selected].clone(), 11., 400., TEXT).truncate().flex_1())
            .child(icon("ReaderAngleDown", 12., TEXT));
        let button = Controls::select_target(choice, ("scroll-field", id), 4., cx)
            .when(!crate::keyboard::is_passive(), |node| node.cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    s.action(Action::ScrollMenu(option, settings), w, cx);
                }))
                .on_click(cx.listener(move |s, e, w, cx| {
                    cx.stop_propagation();
                    if !matches!(e, gpui::ClickEvent::Keyboard(_)) { return; }
                    let action = match s.scroller.menu.as_ref() {
                        Some(menu) if !menu.motion.closing && menu.field == (option, settings) =>
                            Action::ScrollSet(option, menu.cursor),
                        _ => Action::ScrollMenu(option, settings),
                    };
                    s.action(action, w, cx);
                })));
        div().flex_none().w(px(width)).h(px(28.)).child(title_hint(button, option.title(), chrome()))
    }

    pub(super) fn scroll_popup(&mut self, controls: &Controls, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let menu = self.scroller.menu.as_mut()?;
        let (option, settings) = menu.field;
        let id = option.id(settings);
        if !menu.anchored(controls.indexed_bounds("scroll-field", id), w)
            || !menu.motion.closing && (controls.current(w).map(|(name, _)| name) != Some("scroll-field")
                || controls.index(w) != Some(id)) {
            self.scroller.menu = None;
            return None;
        }
        let Some(list) = menu.view(option.selected(&self.prefs), chrome(), w, cx, move |s, i, w, cx| {
            s.action(Action::ScrollSet(option, i), w, cx);
        }) else {
            self.scroller.menu = None;
            return None;
        };
        let closing = menu.motion.closing;
        let anchor = menu.anchor;
        let scroll = menu.scroll.clone();
        let list = self.select_with_scrollbar(list, scroll, cx);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) { s.close_scroll_menu(cx); }
        })))
    }

    fn auto_button(&self, settings: bool, cx: &Context<Self>) -> Div {
        let running = self.scroller.auto;
        let id = if settings { "settings-auto" } else { "toolbar-auto" };
        let title = if running { "정지" } else { "시작" };
        let toggle = center().w(px(if settings { 72. } else { 58. })).h(px(28.)).gap(px(6.))
            .bg(rgb(if running { 0x343434 } else { BLUE })).border_1()
            .border_color(rgb(if running { 0x666666 } else { 0x438fb9 })).rounded(px(4.))
            .child(icon(if running { "ReaderCircleStop" } else { "ReaderPlay" }, 11., WHITE))
            .child(label(title, 11., 400., WHITE));
        if self.voice.open || self.reflowing || self.fatal || self.count() == 0 {
            return toggle.opacity(0.5);
        }
        let button = activate(Controls::bordered_target(toggle, id, 4., cx), Action::AutoScroll, cx).hover(move |b| {
            b.bg(rgb(if running { 0x3d3d3d } else { 0x2d94ce }))
                .border_color(rgb(if running { 0x787878 } else { 0x4fa9da }))
        });
        div().child(title_hint(button, title, chrome()))
    }

    pub(super) fn scroll_preferences(&self, cx: &Context<Self>) -> Div {
        let mut segments = row().w_full().h(px(28.)).border_1().border_color(rgb(0x4a4a4a)).rounded(px(4.)).overflow_hidden();
        for (i, text) in Field::Behavior.choices(true).into_iter().enumerate() {
            let selected = self.prefs.smooth == (i == 1);
            let option = center().flex_1().h_full().bg(rgb(if selected { BLUE } else { 0x2b2b2b }))
                .when(i == 1, |n| n.border_l_1().border_color(rgb(0x4a4a4a)))
                .child(label(text, 11., 400., if selected { WHITE } else { TEXT }));
            segments = segments.child(activate(Controls::rounded_target(option, ("scroll-method", i), 0., cx),
                Action::ScrollSet(Field::Behavior, i), cx)
                .hover(move |b| b.bg(rgb(if selected { 0x2d94ce } else { 0x333333 }))));
        }
        let mut colors = chrome();
        colors.dark = true;
        colors.accent = 0x3498db;
        let ratio = (self.amount() - 10) as f32 / 90.;
        let pressed = matches!(self.drag, Some(Drag::ScrollAmount(_)));
        let range = native_slider(colors, ratio, pressed, "scroll-percent-thumb", |_| {}).w_full();
        let track = center().flex_1().min_w(px(28.)).h(px(20.)).cursor_pointer().child(range)
            .map(|n| Controls::rounded_target(n, "scroll-amount-range", 7., cx))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, e: &gpui::MouseDownEvent, w, cx| {
                s.controls.focus("scroll-amount-range", w, cx);
                s.scroller.menu = None;
                s.preview_amount(e.position.x.into(), cx);
                cx.stop_propagation();
            }));
        let percent = row().flex_none().gap(px(4.)).child(label("화면", 11., 400., 0xbababa))
            .child(self.scroll_number(true, cx)).child(label("%", 11., 400., 0xbababa));
        let keyboard = row().w_full().h(px(28.)).gap(px(8.)).child(track).child(percent);
        let running = self.scroller.auto;
        let field = |option: Field, control| col().flex_none().w_full().gap(px(5.))
            .child(caption(option, option.title(), true, cx)).child(control);
        col().w_full().flex_none().mt(px(-5.)).mb(px(2.)).gap(px(10.)).p(px(10.)).bg(rgb(0x1c1c1c)).border_1().border_color(rgb(0x424242))
            .rounded(px(6.)).child(field(Field::Behavior, segments))
            .child(field(Field::Wheel, self.scroll_select(Field::Wheel, true, 275., cx)))
            .child(field(Field::Keyboard, keyboard))
            .child(field(Field::Seconds, self.scroll_select(Field::Seconds, true, 275., cx)))
            .child(row().w_full().border_t_1().border_color(rgb(0x3b3b3b)).pt(px(8.)).justify_between()
                .child(label(if running { "자동 스크롤 중" } else { "자동 스크롤 정지" }, 11., 400., if running { 0x8dcdf5 } else { 0xaaaaaa }))
                .child(self.auto_button(true, cx)))
    }

    pub(super) fn tray_handle(&self, root: Div, slide: f32, cx: &Context<Self>) -> Div {
        let button = Button::Tray("scroll-tray", 0);
        let t = button.amount(self);
        let background = gpui::linear_gradient(180.,
            gpui::linear_color_stop(rgb(mix(0x2d2d2d, 0x363636, t)), 0.),
            gpui::linear_color_stop(rgb(mix(0x202020, 0x242424, t)), 1.));
        let handle = at(self.viewport.w * 0.5 - 23., self.viewport.h - 25. - 116. * slide, 46., 25.)
            .bg(background).rounded_t(px(10.)).border_1().border_color(rgb(mix(0x3f3f3f, 0x6a6a6a, t)))
            .shadow(shadow(0x00000052, -6., 8.)).flex().items_center().justify_center()
            .child(icon(if self.prefs.tray { "ReaderAngleDown" } else { "ReaderAngleUp" }, 14., 0xeeeeee));
        root.child(explain(button.watch(tap(cx, "scroll-tray", Action::ToggleTray, handle), cx)
            .opacity(0.4 + 0.6 * t.max(slide)).focus_visible(|s| s.opacity(1.).border_color(rgb(0x5d9cec))),
            if self.prefs.tray { "페이지 네비게이션 닫기" } else { "페이지 네비게이션 열기" }, chrome()))
    }

    pub(super) fn scroll_controls(&self, root: Div, slide: f32, cx: &Context<Self>) -> Div {
        if self.voice.open { return self.tray_handle(root, slide, cx); }

        let y = self.tool_layout().height + if self.panel == Panel::Zoom { 46. } else { 10. };
        let mut bar = row().flex_none().h(px(46.)).px(px(8.)).gap(px(10.))
            .bg(rgb(0x1f1f1f)).border_1().border_color(rgb(0x555555))
            .rounded(px(8.)).shadow(css_shadow(0x0000007a, 12., 28.)).occlude();
        for (option, text, width) in [
            (Field::Behavior, "방식", 108.),
            (Field::Wheel, "휠", 84.),
            (Field::Keyboard, "키보드", 50.),
            (Field::Seconds, "자동", 106.),
        ] {
            let control = if option == Field::Keyboard {
                row().flex_none().gap(px(4.)).child(self.scroll_number(false, cx))
                    .child(label("%", 11., 400., 0xbababa))
            } else {
                self.scroll_select(option, false, width, cx)
            };
            bar = bar.child(row().flex_none().gap(px(5.)).child(caption(option, text, false, cx)).child(control));
        }
        let action = row().flex_none().border_l_1().border_color(rgb(0x444444)).pl(px(8.))
            .child(self.auto_button(false, cx));
        let layer = at(0., 0., self.viewport.w, self.viewport.h).tab_group().tab_index(2).tab_stop(false)
            .child(at(0., y, self.viewport.w, 46.).flex().justify_center().child(bar.child(action)));
        root.child(self.tray_handle(layer, slide, cx))
    }
}

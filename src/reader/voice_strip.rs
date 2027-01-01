//! The TTS toolbar keeps the pin, book title and current position in place.
use super::*;
use crate::reader::voice::Choice;

// Chromium reserves 8px padding and a 1px border at each end of the
// 112px range. A 15px thumb travels between the two inset centers.
const RATE_TOP: f32 = 16.5;
const RATE_SPAN: f32 = 79.;

fn rate_center(rate: f32) -> f32 {
    RATE_TOP + RATE_SPAN * (2. - rate).clamp(0., 1.5) / 1.5
}

fn rate_value(y: f32) -> i32 {
    (20. - (y - RATE_TOP) * 15. / RATE_SPAN).round().clamp(5., 20.) as i32 * 10
}

struct Strip {
    left: f32,
    top: f32,
    picker: f32,
    styled: bool,
}

impl Reader {
    fn strip_layout(&self) -> Strip {
        let styled = self.voice.settings.engine == Engine::Supertonic;
        let fixed = if styled { 272. } else { 238. };
        let picker = (self.viewport.w - fixed - 83.).clamp(36., 168.);
        let left = self.viewport.w - 14. - fixed - picker;
        let top = self.tool_layout().height - if self.viewport.w < 1120. { 40. } else { 41. };
        Strip { left, top, picker, styled }
    }

    pub(in crate::reader::view) fn voice_title_end(&self) -> f32 {
        if self.viewport.w < 1120. { self.viewport.w - 14. } else { self.strip_layout().left - 40. }
    }

    pub(in crate::reader::view) fn voice_toolbar(&self, bar: Div, w: &Window, cx: &Context<Self>) -> Div {
        let Strip { left, top, picker, styled } = self.strip_layout();
        let v = &self.voice;
        let o = &v.settings;
        let (running, paused, waiting) = v.state();
        let playing = running && !paused && v.preview.is_none();
        let remote = waiting && matches!(o.engine, Engine::Openai | Engine::Google);
        let play_icon = if remote { "ReaderSpinner" } else if playing { "ReaderPause" } else { "ReaderPlay" };
        let play_tip = if remote { "음성 준비 중" } else if playing { "TTS 일시정지 (Space)" } else { "TTS 재생 (Space)" };
        let c = chrome();
        let button = |id: &'static str, name, cmd, hint: &'static str, active: bool, ready: bool| {
            let key = Button::Speech(id);
            let ink = if active { c.accent } else { c.ink };
            let focused = ready && !crate::keyboard::is_passive() && crate::keyboard::was_focus_visible(id, w);
            let cell = center().size(px(30.)).flex_none().rounded(px(5.)).border_1()
                .border_color(rgb(if active { c.accent } else { c.edge }))
                .bg(rgb(if active { c.tint } else if focused { c.line } else { mix(c.panel, c.line, key.amount(self)) }));
            let cell = if id == "tts-rate" {
                cell.child(label(format!("{:.1}x", o.rate), 11., 700., ink))
            } else if id == "tts-play" && remote {
                cell.child(voice_spinner("tts-preparing", 14., c.accent, self.reduce(cx)))
            } else { cell.child(icon(name, 14., ink)) };
            if !ready { return cell.opacity(0.45); }
            let target = Controls::bordered_target(cell, id, 5., cx);
            let node = key.watch(activate(target, Voice(cmd), cx), cx);
            div().flex_none().child(explain(node, hint, c))
        };
        let sheet = |s| self.panel == Panel::Speech && v.sheet == s;
        let name = if styled { o.label(&v.voices) } else { v.voice_name(o.engine, v.voice_index()) };
        let hint = format!("{}: {name}", crate::interface::tr("음성"));
        let picker_button = Button::Speech("tts-voices");
        let t = if sheet(Sheet::Voices) { 1. } else { picker_button.amount(self) };
        let voice = row().w(px(picker)).h(px(30.)).px(px(7.)).gap(px(6.)).rounded(px(8.)).border_1()
            .border_color(rgb(c.edge)).bg(rgb(mix(c.panel, c.hover, t)))
            .child(icon("voice_selection", 17., c.ink))
            .when(picker >= 56., |n| n.child(chrome_type(12., 400., c.ink).ellipsis(name, 16.).flex_1().min_w_0())
                .child(icon("ToolCaretDown", 8., c.ink)));
        let picker = Controls::bordered_target(voice, "tts-voices", 8., cx);
        let voice = explain(picker_button.watch(activate(picker, Voice(Cmd::Sheet(Sheet::Voices)), cx), cx), hint, c);
        let strip = row().flex_none().gap(px(4.))
            .child(button("tts-prev", "ReaderAngleLeft", Cmd::Move(-1), "이전 페이지 읽기", false, self.page > 0))
            .child(button("tts-play", play_icon, Cmd::Play, play_tip, playing, v.ready && self.count() > 0 && !remote))
            .child(button("tts-stop", "ReaderCircleStop", Cmd::Stop, "TTS 정지", false, running))
            .child(button("tts-next", "ReaderAngleRight", Cmd::Move(1), "다음 페이지 읽기", false, self.neighbor(self.page, 1).is_some()))
            .child(button("tts-rate", "", Cmd::Sheet(Sheet::Rate), "속도", sheet(Sheet::Rate), true))
            .child(voice)
            .child(button("tts-auto", "person-running", Cmd::Auto, "페이지 끝에서 다음 페이지 읽기", o.auto_advance, true))
            .when(styled, |n| n.child(button("tts-styles", "ReaderGear", Cmd::Sheet(Sheet::Style),
                "Supertonic 낭독 스타일", sheet(Sheet::Style), true)))
            .child(button("tts-close", "ReaderXmark", Cmd::Close, "닫기 (Esc)", false, true));
        bar.when(left > 94., |n| n.child(at(left - 40., top, 32., 30.).flex().items_center().justify_end()
            .child(label("TTS", 12., 600., c.accent))))
            .child(at(left, top, self.viewport.w - left - 14., 30.).child(strip))
    }

    fn rate_origin(&self) -> f32 {
        self.titlebar + self.strip_layout().top + 38. + 11.
    }

    pub(in crate::reader) fn rate_at(&self, y: f32) -> i32 {
        rate_value(y - self.rate_origin())
    }

    pub(in crate::reader::view::panels) fn rate_panel(&self, cx: &Context<Self>) -> Div {
        let Strip { left, top, .. } = self.strip_layout();
        let c = chrome();
        let frame = self.chrome_motion.menus.frame();
        let rate = self.voice.settings.rate;
        let y = rate_center(rate as f32);
        let thumb = reader_range_input(div().relative().w(px(26.)).h(px(112.)).flex_none(),
            at(9., 1., 8., 110.), at(9., y, 8., 111. - y), at(5.5, y - 7.5, 15., 15.),
            matches!(self.drag, Some(Drag::SpeechRate(_))));
        let range = Controls::target(thumb, "tts-rate-range", cx).cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &gpui::MouseDownEvent, w, cx| {
                s.controls.focus("tts-rate-range", w, cx);
                let pointer = f32::from(e.position.y);
                let offset = pointer - s.rate_origin() - y;
                let grab = (offset.abs() <= 7.5).then_some(pointer);
                if grab.is_none() { s.set_speech_rate(s.rate_at(pointer), w, cx); }
                s.drag = Some(Drag::SpeechRate(grab));
                cx.notify();
                cx.stop_propagation();
            }));
        let range = explain(Button::Speech("tts-rate-range").watch(range, cx), "속도", c);
        at(left + 129., top + 38. + frame.y, 44., 152.).opacity(frame.alpha).occlude()
            .flex().flex_col().items_center().gap(px(8.)).pt(px(10.))
            .border_1().border_color(rgb(c.edge)).rounded(px(8.)).bg(rgb(c.card)).shadow(c.floating_shadow())
            .child(range).child(label(format!("{rate:.1}x"), 12., 400., c.ink))
    }
}

impl Reader {
    pub(in crate::reader::view::panels) fn voice_choices(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        let Strip { left, top, picker, .. } = self.strip_layout();
        let v = &self.voice;
        let choices = v.choices(voice::language());
        let width = (self.viewport.w - 132.).clamp(170., 320.);
        let total = choices.iter().map(|row| row.height()).sum::<f32>() + 12.;
        let height = total.min(300.).min((self.viewport.h - top - 48.).max(55.));
        let frame = self.chrome_motion.menus.frame();
        let x = (left + 170. + picker - width).max(5.);
        let active = v.voice_index();
        let mut list = col().w_full().h_full().px(px(5.)).py(px(5.)).when(total > height, |n| n.pr(px(15.)))
            .id("voice-list").overflow_y_scroll().smooth_scroll(&self.panel_scroll);
        for (id, option) in choices.into_iter().enumerate() {
            let cell = row().w_full().h(px(option.height())).flex_none().rounded(px(6.));
            list = match option {
                Choice::Heading(name) => list.child(cell.pl(px(7.)).pt(px(4.)).child(label(name, 11., 700., c.muted))),
                Choice::Notice(text) => {
                    let notice = Button::Panel("voice-manage", id);
                    let highlight = mix(c.card, c.gold, 0.10);
                    let focused = !crate::keyboard::is_passive() && crate::keyboard::was_focus_visible(("voice-manage", id), w);
                    let link = cell.px(px(7.)).gap(px(8.)).rounded(px(4.))
                        .bg(rgb(if focused { highlight } else { mix(c.card, highlight, notice.amount(self)) }))
                        .child(line(text, 12., 400., c.gold).flex_1())
                        .child(icon("ReaderGear", 11., c.gold));
                    let link = Controls::rounded_target(link, ("voice-manage", id), 7., cx);
                    list.child(notice.watch(activate(link, Voice(Cmd::Manage), cx), cx))
                }
                Choice::Voice(engine, i) => {
                    let selected = engine == v.settings.engine && i == active;
                    let listening = v.listening == Some((engine, i));
                    let name = v.voice_name(engine, i);
                    let hint = format!("{name} {}", crate::interface::tr("음성 미리듣기"));
                    let key = engine as usize * 10000 + i;
                    let choice = Button::Panel("voice-select", key);
                    let preview_key = Button::Panel("voice-preview", key);
                    let t = choice.amount(self);
                    let color = if selected { c.accent } else { mix(c.ink, c.accent, t) };
                    let focused = !crate::keyboard::is_passive() && crate::keyboard::was_focus_visible(("voice-select", key), w);
                    let select = row().h_full().min_w_0().flex_1().pl(px(10.)).pr(px(6.)).gap(px(10.))
                        .child(line(name, 13., 450., color).min_w_0().flex_1())
                        .child(div().w(px(16.)).flex_none().when(selected, |n| n.child(icon("Check", 13., color))));
                    let select = Controls::focus_target(select, ("voice-select", key), false, cx);
                    let select = choice.watch(activate(select, Voice(Cmd::Pick(engine, i)), cx), cx);
                    let hover = if listening { 1. } else { preview_key.amount(self) };
                    let bg = if selected { c.tint } else { mix(c.card, c.hover, t) };
                    let preview = center().w(px(26.)).h(px(24.)).flex_none().rounded(px(4.)).bg(rgb(mix(bg, c.tint, hover)));
                    let preview = if listening {
                        preview.child(voice_spinner("voice-previewing", 11., c.accent, self.reduce(cx)))
                    } else {
                        preview.child(icon("ReaderVolumeHigh", 11., mix(c.muted, c.accent, hover)))
                    };
                    let preview = Controls::rounded_target(preview, ("voice-preview", key), 7., cx);
                    let preview = preview_key.watch(activate(preview, Voice(Cmd::Listen(engine, i)), cx), cx);
                    // The option's inset outline surrounds the separate preview button, too.
                    list.child(cell.relative().bg(rgb(bg)).pr(px(2.)).child(select)
                        .child(explain(preview, hint, c))
                        .when(focused, |n| n.child(div().absolute().inset_0().rounded(px(6.)).border_1().border_color(rgb(c.accent)))))
                }
            };
        }
        at(x, top + 38. + frame.y, width, height).opacity(frame.alpha).flex().flex_col()
            .border_1().border_color(rgb(c.edge)).bg(rgb(c.card)).rounded(px(10.)).overflow_hidden()
            .shadow(c.floating_shadow()).when(!crate::keyboard::is_passive(), |n| n.occlude())
            .child(self.scrolling_panel(list, cx))
    }
}


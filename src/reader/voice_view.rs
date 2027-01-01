use super::*;
use crate::narration::options::Engine;
use crate::reader::voice::{Cmd, Sheet, StyleImport, StyleRange as Range};
use Action::Voice;

#[path = "voice_strip.rs"]
mod voice_strip;
#[path = "voice_fields.rs"]
mod voice_fields;

fn description(text: &'static str) -> Div {
    label(text, 12., 400., chrome().muted).whitespace_normal().line_height(px(18.))
}

fn instructions(text: &'static str, width: f32, w: &Window) -> Div {
    let font = chrome_type(12., 400., chrome().muted);
    let lines = font.keep_all_lines(crate::interface::tr(text), px(width.max(1.)), w);
    shaped_paragraph(lines, width, 18.)
}

fn reading_switch(id: impl Into<ElementId>, on: bool, command: Cmd, cx: &Context<Reader>) -> Stateful<Div> {
    let c = chrome();
    let track = row().flex_none().w(px(36.)).h(px(22.)).px(px(3.)).rounded_full()
        .bg(rgb(if on { c.accent } else { c.edge })).when(on, |n| n.justify_end())
        .child(div().size(px(16.)).rounded_full().bg(rgb(if on { c.button } else { 0xffffff }))
            .shadow(shadow(0x091a341f, 1., 1.5)));
    activate(Controls::bordered_target(track, id, 11., cx), Voice(command), cx)
}

impl Reader {
    fn style_button(&self, id: impl Into<ElementId>, command: Cmd, glyph: Option<&'static str>, text: &'static str,
        cx: &Context<Self>) -> Stateful<Div> {
        let c = chrome();
        let (key, ink) = match command {
            Cmd::Clear(i) => (Button::Panel("role-clear", i), c.danger),
            Cmd::Import(i) => (Button::Panel("role-import", i), c.ink),
            _ => (Button::Panel("style-reset", 0), c.ink),
        };
        let import = matches!(command, Cmd::Import(_));
        let t = if import { 0. } else { key.amount(self) };
        let button = center().gap(px(6.)).h(px(30.)).flex_none().px(px(10.))
            .border_1().border_color(rgb(mix(c.line, c.edge, t))).rounded(px(8.))
            .bg(rgb(mix(c.card, c.hover, t)))
            .when_some(glyph, |n, name| n.child(icon(name, 14., ink)))
            .child(label(text, 12., 600., ink));
        let build = || activate(Controls::spaced_target(button, id, 8., import, cx), Voice(command), cx);
        if import {
            if self.voice.style_import == StyleImport::Reading { return crate::keyboard::passive(build); }
            build().hover(move |n| n.bg(rgb(c.hover)).border_color(rgb(c.edge)))
        } else {
            key.watch(build(), cx)
        }
    }

    pub(super) fn voice_panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        match self.voice.sheet {
            Sheet::Voices => return self.voice_choices(w, cx),
            Sheet::Rate => return self.rate_panel(cx),
            Sheet::Style => {}
        }
        let c = chrome();
        let frame = self.chrome_motion.menus.frame();
        let stack = self.viewport.w < 980.;
        let pad = if self.viewport.w <= 520. { 12. } else { 18. };
        let width = (self.viewport.w - 36.).min(if stack { 528. } else { 1110. });
        let toolbar_height = self.tool_layout().height;
        let top = toolbar_height + frame.y + if self.viewport.w < 1120. { 2. } else { 1. };
        let gutter = if self.panel_scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let inner = width - 2. - 2. * pad - gutter;
        let column = if stack { inner } else { (inner - 24.) / 3. };
        let height = (self.viewport.h - toolbar_height - 28.).clamp(174., 680.);
        let header = row().w_full().flex_none().px(px(pad)).py(px(13.)).gap(px(12.))
            .border_b_1().border_color(rgb(c.line))
            .when(self.viewport.w > 520., |n| n.child(icon("AudioLines", 22., c.accent)))
            .child(col().flex_1().min_w_0().child(label("Supertonic 낭독 스타일", 16., 850., c.ink).line_height(px(24.)))
                .child(description("문장 종류에 맞춰 음성, 속도와 쉼을 조절하세요.").line_height(px(18.))))
            .child(explain(tap(cx, "dismiss", Action::Dismiss, center().size(px(30.)).rounded_full()
                .bg(rgb(c.soft)).child(icon("X", 17., c.ink))).hover(move |n| n.bg(rgb(c.hover))), "닫기", c));
        let footer = row().w_full().flex_none().px(px(pad)).py(px(13.)).gap(px(12.))
            .border_t_1().border_color(rgb(c.line))
            .child(self.style_button("style-reset", Cmd::Reset, Some("RotateCcw"), "초기화", cx)).child(grow())
            .when(!stack, |n| n.child(description("전체 재생 배속은 위쪽 속도 설정에서 조절합니다.")))
            .child(self.voice_preview(None, cx));
        let roles = div().flex().w_full().flex_none().items_start().gap(px(12.))
            .when(stack, |n| n.flex_col())
            .children((0..3).map(|i| self.role_card(i, column - 30., w, cx).when(!stack, |n| n.flex_1()).when(stack, |n| n.w_full())));
        let body = col().w_full().min_h_0().gap(px(12.)).p(px(pad))
            .pr(px(pad + gutter))
            .max_h(px(height - 132.)).id("tts-list").overflow_y_scroll().smooth_scroll(&self.panel_scroll)
            .child(roles)
            .child(row().items_start().gap(px(7.)).flex_none().mx(px(2.)).mb(px(6.))
                .child(icon("Info", 14., c.muted).mt(px(2.)))
                .child(instructions("속마음은 기본적으로 조금 느리게 읽습니다. 대사 속 인용은 대사로, 자동 구분을 끈 부분은 일반 문장으로 읽습니다.", inner - 25., w)))
            .when(self.voice.style_import == StyleImport::Failed, |n| {
                let text = crate::interface::tr("1MB 이하의 올바른 Supertonic 3 스타일 JSON 파일을 선택하세요.");
                let lines = chrome_type(12., 400., c.danger).keep_all_lines(text, px(inner), w);
                n.child(shaped_paragraph(lines, inner, 18.).mb(px(-2.)))
            })
            .child(self.voice_mix(stack, column, w, cx));
        at(self.viewport.w - 14. - width, top, width, height).flex().flex_col().items_start()
            .child(col().w_full().max_h(px(height)).opacity(frame.alpha).overflow_hidden()
                .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).rounded(c.round(8.))
                .when(!crate::keyboard::is_passive(), |n| n.occlude()).shadow(c.floating_shadow())
                .child(header).child(self.scrolling_panel(body, cx).min_h_0().flex_initial()).child(footer))
    }

    fn voice_preview(&self, role: Option<usize>, cx: &Context<Self>) -> Stateful<Div> {
        let c = chrome();
        let playing = self.voice.preview == Some(role) && self.voice.listening.is_none();
        let sample = role.is_none();
        let title = if playing { "정지" } else if sample { "전체 미리듣기" } else { "미리듣기" };
        let enabled = match role {
            Some(1) => self.voice.settings.supertonic_reading.dialogue_enabled,
            Some(2) => self.voice.settings.supertonic_reading.thought_enabled,
            _ => true,
        };
        let primary = sample && !playing;
        let index = role.unwrap_or(3);
        let key = Button::Panel("role-try", index);
        let t = key.amount(self);
        let ink = if !enabled { c.disabled } else if primary { c.button } else { c.accent };
        let fill = if !enabled { c.soft } else if playing { c.tint }
            else if primary { mix(c.accent, c.ink, t * 0.14) } else { mix(c.tint, c.hover, t) };
        let node = center().flex_none().h(px(if sample { 34. } else { 30. })).gap(px(6.))
            .px(px(if sample { 14. } else { 10. })).rounded(px(8.)).bg(rgb(fill))
            .border_1().border_color(gpui::rgba(0))
            .when(!enabled, |n| n.border_color(rgb(c.line)))
            .when(playing, |n| n.border_color(rgb(c.accent)))
            .when(enabled && !playing && t > 0., |n| n.border_color(gpui::rgba((c.edge << 8) | (255. * t).round() as u32)))
            .child(icon(if playing { "Square" } else { "ReaderPlay" }, 13., ink)).child(label(title, 12., 600., ink));
        let button = activate(Controls::spaced_target(node, ("role-try", index), 8., false, cx), Voice(Cmd::Preview(role)), cx);
        key.watch(button, cx).when(primary, |n| explain(n, "일반 문장·대사·속마음·비명 미리듣기", c))
    }

    fn role_card(&self, i: usize, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        let bar = &self.voice;
        let s = &bar.settings.supertonic_reading;
        let p = bar.role(i);
        let enabled = [true, s.dialogue_enabled, s.thought_enabled][i];
        let heading = row().w_full().h(px(22.)).flex_none().gap(px(7.))
            .child(icon(["BookOpenText", "Quote", "TextQuote"][i], 16., if enabled { c.accent } else { c.muted }))
            .child(label(["일반 문장", "대사", "속마음"][i], 14., 850., c.ink)).child(grow())
            .when(i > 0, |n| n.child(reading_switch(("role-on", i), enabled, Cmd::Allow(i), cx))
                .when(!crate::keyboard::is_passive(), |n| n.on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    s.controls.focus_index("role-on", i, w, cx);
                }))));
        let heading = if i > 0 {
            activate(heading.id(("role-label", i)), Voice(Cmd::Allow(i)), cx).into_any_element()
        } else { heading.into_any_element() };
        let fields = || {
            let advanced = bar.advanced[i];
            let summary = crate::interface::translated!("{}× · 쉼 {}초", p.speed, p.pause);
            let button = Button::Panel("role-adv", i);
            let ink = if !enabled { c.disabled } else if button.hovered(self) { c.accent } else { c.ink };
            let advanced_button = row().w_full().h(px(29.)).pt(px(10.)).gap(px(7.)).flex_none()
                .border_t_1().border_color(rgb(c.line))
                .child(icon("SlidersHorizontal", 14., ink))
                .child(label("고급 설정", 12., 600., ink)).child(grow())
                .child(icon(if advanced { "ChevronUp" } else { "ChevronDown" }, 13., ink));
            col().w_full().flex_none().gap(px(11.))
                .child(description(["따로 구분하지 않은 문장에 적용", "큰따옴표 안의 대사 자동 구분", "작은따옴표·백틱 안의 속마음 자동 구분"][i])
                    .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| w.focus(&s.focus, cx))))
                .child(row().w_full().flex_none().gap(px(10.))
                    .child(self.role_select(i * 2, enabled, cx)).child(self.role_select(i * 2 + 1, enabled, cx)))
                .child(row().w_full().h(px(30.)).flex_none().gap(px(7.))
                    .child(icon("Clock3", 13., if enabled { c.muted } else { c.disabled }))
                    .child(line(summary, 12., 600., if enabled { c.muted } else { c.disabled }).flex_1()).child(self.voice_preview(Some(i), cx)))
                .child(button.watch(tap(cx, ("role-adv", i), Voice(Cmd::Advanced(i)), advanced_button), cx))
                .when(advanced, |n| n.child(col().w_full().flex_none().gap(px(10.)).mt(px(-1.))
                    .child(self.voice_range(Range::Speed(i), cx))
                    .child(self.voice_range(Range::Pause(i), cx))
                    .child(row().w_full().flex_none()
                        .child(self.style_button(("role-import", i), Cmd::Import(i), Some("FilePlus2"), "스타일 가져오기", cx)))
                    .when_some(p.custom_style.as_ref(), |n, style| {
                        let name = line(style.name.clone(), 12., 400., c.ink).min_w_0().id(("style-name", i));
                        let clear = ["해제", "Remove", "解除"][crate::interface::current()];
                        n.child(row().w_full().gap(px(7.)).flex_none()
                            .child(title_hint(name, style.name.clone(), c))
                            .child(self.style_button(("role-clear", i), Cmd::Clear(i), None, clear, cx)))
                    })
                    .child(instructions("별도로 준비한 Supertonic 3 스타일 JSON이 있을 때만 가져오기를 사용하세요.", width, w))))
        };
        col().min_w_0().p(px(14.)).rounded(c.round(12.)).border_1().border_color(rgb(c.line))
            .gap(px(4.)).bg(rgb(if enabled { c.card } else { c.panel }))
            .when(enabled, |n| n.shadow(c.card_shadow())).child(heading)
            .child(if enabled { fields() } else { crate::keyboard::passive(fields) })
    }

    fn voice_mix(&self, stack: bool, column: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        let s = &self.voice.settings.supertonic_reading;
        let effects_width = if stack { column } else { column * 2. + 12. - 14. };
        let steps_width = if stack { column } else { column - 19. };
        let tabs = row().p(px(3.)).rounded(px(9.)).bg(rgb(c.soft))
            .children(["원문대로 읽기", "짧고 작게 읽기", "생략"].into_iter().enumerate().map(|(i, name)| {
                let active = s.effects_mode == ["original", "shorten", "skip"][i];
                let cell = center().h(px(28.)).px(px(if self.viewport.w < 520. { 7. } else { 12. })).rounded(px(7.))
                    .border_1().border_color(gpui::rgba(0))
                    .when(active, |n| n.bg(rgb(c.card)).border_color(rgb(c.line)).shadow(shadow(0x091a340c, 1., 1.5)))
                    .child(shaped_caption(chrome_type(12., 600., if active { c.accent } else { c.muted })
                        .shape_weighted(crate::interface::tr(name), w), 18.));
                // A radio group contributes one Tab stop. Its other labels remain clickable.
                if active {
                    activate(Controls::spaced_target(cell, ("effects", i), 7., false, cx), Voice(Cmd::Effects(i)), cx)
                } else {
                    activate(cell.id(("effects-label", i)), Voice(Cmd::Effects(i)), cx)
                        .hover(move |n| n.bg(rgb(c.hover)))
                }
            }));
        let effects = col().min_w_0().when(stack, |n| n.w_full()).when(!stack, |n| n.flex_1().pr(px(14.)))
            .child(row().w_full().flex_wrap().gap_x(px(18.)).gap_y(px(8.)).child(shaped_caption(
                chrome_type(14., 850., c.ink).shape_weighted(crate::interface::tr("비명 표현"), w), 21.)).child(tabs))
            .child(instructions("아아악·으아악처럼 인식되는 비명에만 적용합니다. 웃음과 책의 원문은 유지합니다.", effects_width, w).mt(px(8.)))
            .when(s.effects_mode == "shorten", |n| {
                let soften = row().flex_none().gap(px(12.)).when(stack, |n| n.w_full().justify_between())
                    .child(label("비명 고음 완화", 12., 600., c.ink))
                    .child(reading_switch("fx-soften", s.effects_soften, Cmd::Soften, cx))
                    .when(!crate::keyboard::is_passive(), |n| n.on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                        s.controls.focus("fx-soften", w, cx);
                    })));
                let soften = activate(soften.id("fx-soften-label"), Voice(Cmd::Soften), cx);
                let controls = row().w_full().mt(px(14.)).gap(px(if stack { 12. } else { 20. }))
                    .child(self.voice_range(Range::Volume, cx).flex_1())
                    .child(self.voice_range(Range::Duration, cx).flex_1());
                if stack { n.child(controls).child(soften.mt(px(12.))) } else { n.child(controls.child(soften)) }
            });
        let steps = col().gap(px(8.)).when(stack, |n| n.w_full().pt(px(12.)))
            .when(!stack, |n| n.w(px(column)).flex_none().pl(px(18.)).border_l_1().border_color(rgb(c.line)))
            .child(self.voice_range(Range::Steps, cx))
            .child(instructions("단계가 높을수록 생성 시간이 늘어납니다. 기본값은 8입니다.", steps_width, w));
        div().flex().items_start().w_full().pt(px(16.)).border_t_1().border_color(rgb(c.line)).flex_none()
            .gap(px(12.)).when(stack, |n| n.flex_col()).child(effects).child(steps)
    }
}

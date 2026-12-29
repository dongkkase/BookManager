use super::*;
use crate::narration::options::Engine;
use crate::reader::voice::{Cmd, Sheet, StyleRange as Range, option_limit};
use Action::Voice;

#[path = "voice_strip.rs"]
mod voice_strip;
#[path = "voice_fields.rs"]
mod voice_fields;

fn description(text: &'static str) -> Div {
    label(text, 12., 400., chrome().muted).whitespace_normal().line_height(px(crate::interface::size(18.6)))
}

fn outlined(cx: &Context<Reader>, id: impl Into<ElementId>, command: Cmd, name: &'static str, text: &'static str) -> Stateful<Div> {
    let c = chrome();
    tap(cx, id, Voice(command), center().gap(px(6.)).h(px(30.)).flex_none().px(px(10.))
        .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(px(8.))
        .child(icon(name, 14., c.muted)).child(label(text, 12., 600., c.ink)))
        .hover(move |n| n.bg(rgb(c.hover)))
}

impl Reader {
    pub(super) fn voice_panel(&self, cx: &Context<Self>) -> Div {
        match self.voice.sheet {
            Sheet::Voices => return self.voice_choices(cx),
            Sheet::Rate => return self.rate_panel(cx),
            Sheet::Style => {}
        }
        let c = chrome();
        let frame = self.chrome_motion.menus.frame();
        let stack = self.viewport.w < 980.;
        let pad = if self.viewport.w <= 520. { 12. } else { 18. };
        let width = (self.viewport.w - 36.).min(if stack { 528. } else { 1110. });
        let toolbar_height = self.tool_layout().height;
        let top = toolbar_height + 1. + frame.y;
        let height = (self.viewport.h - toolbar_height - 28.).clamp(174., 680.);
        let header = row().w_full().flex_none().px(px(pad)).py(px(13.)).gap(px(12.))
            .border_b_1().border_color(rgb(c.line))
            .when(self.viewport.w > 520., |n| n.child(icon("AudioLines", 22., c.accent)))
            .child(col().flex_1().min_w_0().child(label("Supertonic 낭독 스타일", 16., 750., c.ink).line_height(px(24.)))
                .child(description("문장 종류에 맞춰 음성, 속도와 쉼을 조절하세요.").line_height(px(18.))))
            .child(explain(tap(cx, "dismiss", Action::Dismiss, center().size(px(30.)).rounded_full()
                .bg(rgb(c.soft)).child(icon("X", 17., c.ink))).hover(move |n| n.bg(rgb(c.hover))), "닫기", c));
        let footer = row().w_full().flex_none().px(px(pad)).py(px(13.)).gap(px(12.))
            .border_t_1().border_color(rgb(c.line))
            .child(outlined(cx, "style-reset", Cmd::Reset, "RotateCcw", "초기화")).child(grow())
            .when(!stack, |n| n.child(description("전체 재생 배속은 위쪽 속도 설정에서 조절합니다.")))
            .child(self.voice_preview(None, cx));
        let roles = div().flex().w_full().flex_none().items_start().gap(px(12.))
            .when(stack, |n| n.flex_col())
            .children((0..3).map(|i| self.role_card(i, cx).when(!stack, |n| n.flex_1()).when(stack, |n| n.w_full())));
        let body = col().w_full().min_h_0().gap(px(11.)).p(px(pad))
            .when(self.panel_scroll.max_offset().y > px(0.), |n| n.pr(px(pad + 10.)))
            .max_h(px(height - 132.)).id("tts-list").overflow_y_scroll().track_scroll(&self.panel_scroll)
            .child(roles)
            .child(row().items_start().gap(px(6.)).flex_none().mb(px(6.))
                .child(icon("Info", 14., c.muted))
                .child(description("속마음은 기본적으로 조금 느리게 읽습니다. 대사 속 인용은 대사로, 자동 구분을 끈 부분은 일반 문장으로 읽습니다.").flex_1()))
            .child(self.voice_mix(stack, cx));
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
        let ink = if sample { 0xffffff } else { c.accent };
        let node = center().flex_none().h(px(if sample { 34. } else { 30. })).gap(px(6.))
            .px(px(if sample { 15. } else { 10. })).rounded(px(8.)).bg(rgb(if sample { c.accent } else { c.tint }))
            .child(icon(if playing { "Square" } else { "ReaderPlay" }, 13., ink)).child(label(title, 12., 600., ink));
        tap(cx, ("role-try", role.unwrap_or(3)), Voice(Cmd::Preview(role)), node)
            .when(sample && !playing, |n| explain(n, "일반 문장·대사·속마음·비명 미리듣기", c))
            .hover(move |n| n.bg(rgb(if sample { mix(c.accent, 0, 0.08) } else { mix(c.tint, c.accent, 0.08) })))
    }

    fn role_card(&self, i: usize, cx: &Context<Self>) -> Div {
        let c = chrome();
        let bar = &self.voice;
        let s = &bar.settings.supertonic_reading;
        let p = bar.role(i);
        let enabled = [true, s.dialogue_enabled, s.thought_enabled][i];
        let heading = row().w_full().h(px(22.)).flex_none().gap(px(7.))
            .child(icon(["BookOpenText", "Quote", "TextQuote"][i], 16., c.accent))
            .child(label(["일반 문장", "대사", "속마음"][i], 14., 700., c.ink)).child(grow())
            .when(i > 0, |n| n.child(tap(cx, ("role-on", i), Voice(Cmd::Allow(i)),
                bar.switches[i].sized(c, enabled, 36., 22., self.reduce(cx))).hover(|n| n.opacity(0.88))));
        let fields = || {
            let advanced = bar.advanced[i];
            let summary = crate::interface::translated!("{}× · 쉼 {}초", p.speed, p.pause);
            let button = Button::Panel("role-adv", i);
            let ink = if enabled && button.hovered(self) { c.accent } else { c.ink };
            let advanced_button = row().w_full().h(px(29.)).pt(px(10.)).gap(px(7.)).flex_none()
                .border_t_1().border_color(rgb(c.line))
                .child(icon("SlidersHorizontal", 14., ink))
                .child(label("고급 설정", 12., 600., ink)).child(grow())
                .child(icon(if advanced { "ChevronUp" } else { "ChevronDown" }, 13., ink));
            col().w_full().flex_none().gap(px(10.))
                .child(description(["따로 구분하지 않은 문장에 적용", "큰따옴표 안의 대사 자동 구분", "작은따옴표·백틱 안의 속마음 자동 구분"][i]))
                .child(row().w_full().flex_none().gap(px(10.))
                    .child(self.role_select(i * 2, cx)).child(self.role_select(i * 2 + 1, cx)))
                .child(row().w_full().h(px(32.)).flex_none().gap(px(6.))
                    .child(icon("Clock3", 13., c.muted))
                    .child(line(summary, 12., 500., c.muted).flex_1()).child(self.voice_preview(Some(i), cx)))
                .child(button.watch(tap(cx, ("role-adv", i), Voice(Cmd::Advanced(i)), advanced_button), cx))
                .when(advanced, |n| n.child(self.voice_range(Range::Speed(i), cx))
                    .child(self.voice_range(Range::Pause(i), cx))
                    .child(row().w_full().flex_wrap().gap(px(6.)).flex_none()
                        .child(outlined(cx, ("role-import", i), Cmd::Import(i), "FilePlus2", "스타일 가져오기"))
                        .when_some(p.custom_style.as_ref(), |n, style| n
                            .child(line(style.name.clone(), 12., 500., c.ink).flex_1().min_w_0())
                            .child(outlined(cx, ("role-clear", i), Cmd::Clear(i), "X",
                                ["해제", "Remove", "解除"][crate::interface::current()]))))
                    .child(description("별도로 준비한 Supertonic 3 스타일 JSON이 있을 때만 가져오기를 사용하세요.")))
        };
        col().min_w_0().p(px(14.)).rounded(c.round(12.)).border_1().border_color(rgb(c.line))
            .gap(px(4.)).bg(rgb(c.card)).shadow(c.card_shadow()).child(heading)
            .child(if enabled { fields() } else { crate::keyboard::passive(fields).opacity(0.5) })
    }

    fn voice_mix(&self, stack: bool, cx: &Context<Self>) -> Div {
        let c = chrome();
        let s = &self.voice.settings.supertonic_reading;
        let tabs = row().gap(px(1.)).p(px(3.)).rounded(px(9.)).bg(rgb(c.soft))
            .children(["원문대로 읽기", "짧고 작게 읽기", "생략"].into_iter().enumerate().map(|(i, name)| {
                let active = s.effects_mode == ["original", "shorten", "skip"][i];
                let cell = center().h(px(28.)).px(px(if self.viewport.w < 520. { 7. } else { 11. })).rounded(px(6.))
                    .when(active, |n| n.bg(rgb(c.card)).border_1().border_color(rgb(c.line)))
                    .child(label(name, 12., 600., if active { c.accent } else { c.muted }));
                // A radio group contributes one Tab stop. Its other labels remain clickable.
                if active {
                    tap(cx, ("effects", i), Voice(Cmd::Effects(i)), cell)
                } else {
                    activate(cell.id(("effects-label", i)), Voice(Cmd::Effects(i)), cx)
                        .hover(move |n| n.bg(rgb(c.hover)))
                }
            }));
        let effects = col().min_w_0().gap(px(11.)).when(stack, |n| n.w_full()).when(!stack, |n| n.flex_1().pr(px(14.)))
            .child(row().w_full().flex_wrap().gap(px(14.)).child(label("비명 표현", 14., 700., c.ink)).child(tabs))
            .child(description("아아악·으아악처럼 인식되는 비명에만 적용합니다. 웃음과 책의 원문은 유지합니다."))
            .when(s.effects_mode == "shorten", |n| {
                let soften = row().flex_none().gap(px(12.)).when(stack, |n| n.w_full().justify_between())
                    .child(label("비명 고음 완화", 12., 600., c.ink))
                    .child(tap(cx, "fx-soften", Voice(Cmd::Soften),
                        self.voice.switches[0].sized(c, s.effects_soften, 36., 22., self.reduce(cx))));
                let controls = row().w_full().gap(px(if stack { 12. } else { 20. }))
                    .child(self.voice_range(Range::Volume, cx).flex_1())
                    .child(self.voice_range(Range::Duration, cx).flex_1());
                if stack { n.child(controls).child(soften) } else { n.child(controls.child(soften)) }
            });
        let steps = col().gap(px(9.)).when(stack, |n| n.w_full().pt(px(12.)))
            .when(!stack, |n| n.w(gpui::relative(0.326)).pl(px(18.)).border_l_1().border_color(rgb(c.line)))
            .child(self.voice_range(Range::Steps, cx))
            .child(description("단계가 높을수록 생성 시간이 늘어납니다. 기본값은 8입니다."));
        div().flex().items_start().w_full().pt(px(16.)).border_t_1().border_color(rgb(c.line)).flex_none()
            .gap(px(12.)).when(stack, |n| n.flex_col()).child(effects).child(steps)
    }
}

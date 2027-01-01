use super::*;
use super::super::sound::Cmd;
use crate::audio::embedded::State;

const LIT:u32=0x8dd7ff;
const TEXT:u32=0xe7eef4;
const HINT:u32=0xb5c3ce;

fn audio_button(cx: &Context<Reader>, id: &'static str, glyph: &'static str, cmd: Cmd, enabled: bool, reduced: bool) -> Div {
    let body = center().size(px(28.)).flex_none().rounded(px(4.)).bg(rgb(0x30383f))
        .border_1().border_color(rgb(0x555f68)).text_color(rgb(TEXT));
    let body = if glyph == "ReaderSpinner" {
        body.child(voice_spinner("cue-loading", 14., TEXT, reduced))
    } else {
        body.child(icon(glyph, 14., TEXT))
    };
    if !enabled { return body.opacity(0.5); }
    let button = activate(Controls::bordered_target(body, id, 4., cx), Action::Sound(cmd), cx);
    let hint = match cmd {
        Cmd::Mute => if glyph == "ReaderVolumeXmark" { "음소거 해제" } else { "음소거" },
        Cmd::Play => if glyph == "ReaderPlay" { "재생" } else { "일시정지" },
        _ => return div().flex_none().child(button),
    };
    div().flex_none().child(title_hint(button, hint, chrome()))
}

fn playing_indicator(since: Option<Instant>) -> gpui::AnyElement {
    let reduced = since.is_none();
    use gpui::{AnimationExt, Transformation, radians};
    let frame = move |mut node: Div, _: f32| {
        let time = since.map_or(0., |start| start.elapsed().as_secs_f32());
        let mut levels = row().h(px(12.)).gap(px(2.)).ml(px(4.));
        for delay in [0., 0.3, 0.6] {
            let phase = ((time + delay) / 0.8) % 2.;
            let t = if reduced { 1. } else { bezier(1. - (1. - phase).abs(), [0.42, 0., 0.58, 1.]) };
            levels = levels.child(div().w(px(2.)).h(px(9. * (0.35 + 0.65 * t))).rounded(px(1.)).bg(rgb(LIT)));
        }
        node = node.child(levels);
        if reduced { return node; }
        for (glyph, x, delay) in [("ReaderNote", 8., 0.), ("ReaderNotes", 22., 0.9)] {
            if time < delay { continue; }
            let t = ((time - delay) / 1.8).fract();
            let ease = |p| bezier(p, [0., 0., 0.58, 1.]);
            let alpha = if t < 0.25 { ease(t * 4.) } else { 1. - ease((t - 0.25) / 0.75) };
            let k = ease(t);
            let angle = (-8. + 20. * k).to_radians();
            node = node.child(at(x + 5. * k, -15. * k, 13., 13.).opacity(0.8 * alpha)
                .child(icon(glyph, 13., LIT).with_transformation(Transformation::rotate(radians(angle)))));
        }
        node
    };
    let node = center().size_full().relative().child(icon("ToolMusic", 14., LIT));
    if reduced { return frame(node, 0.).into_any_element(); }
    node.with_animation("cue-playing", gpui::Animation::new(Duration::from_millis(1800))
        .repeat().with_max_fps(30.), frame).into_any_element()
}

impl Reader {
    pub(super) fn sound_inline(&self,c:&leaf::epub::Cue,dx:f32,dy:f32)->Div {
        let r=c.rect;
        let track=&c.tracks[0];
        let active=self.soundtrack.active(track.id);
        let ink=self.layout.ink;
        at(r.x*dx,r.y*dy,r.w*dx,r.h*dy).flex().items_center().overflow_hidden()
            .rounded(px(5.*dx)).bg(rgba(0x30608022)).border_1().border_color(rgb(0x6c8fa4)).cursor_pointer()
            .px(px(10.*dx)).gap(px(6.*dx)).child(icon(if active {"Pause"}else{"Play"},12.*dx,ink))
            .child(label(track.title.clone(),12.*dy,500.,ink).truncate())
    }

    fn track_field(&self, enabled: bool, cx: &Context<Self>) -> Div {
        let title = self.soundtrack.entry().map_or_else(|| crate::interface::tr("현재 본문에 오디오가 없습니다").to_owned(),
            |it| it.track.title.clone());
        let field = row().w_full().h(px(28.)).rounded(px(4.)).bg(rgb(0x30383f)).border_1().border_color(rgb(0x555f68))
            .px(px(6.)).child(label(title, 12., 400., TEXT).truncate().flex_1().min_w_0())
            .child(icon("ReaderAngleDown", 12., TEXT));
        if !enabled { return field.flex_1().min_w_0().opacity(0.5); }
        let select = Controls::select_target(field, "cue-pick", 4., cx).cursor_default()
            .when(!crate::keyboard::is_passive(), |node| node
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    w.prevent_default();
                    s.sound_cmd(Cmd::Choices, w, cx);
                }))
                .on_click(cx.listener(|s, e, w, cx| {
                    cx.stop_propagation();
                    if !matches!(e, gpui::ClickEvent::Keyboard(_)) { return; }
                    if let Some(i) = s.soundtrack.cursor() { s.choose_track(i, w, cx); }
                    else { s.sound_cmd(Cmd::Choices, w, cx); }
                })));
        div().flex_1().min_w_0().child(select)
    }

    pub(super) fn track_popup(&mut self, controls: &Controls, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let mut menu = self.soundtrack.choices.take()?;
        let closing = menu.motion.closing;
        if !self.soundtrack.menu || self.soundtrack.suspended || !menu.anchored(controls.bounds("cue-pick"), w)
            || !closing && controls.current(w).map(|p| p.0) != Some("cue-pick") {
            return None;
        }
        // The list is mounted outside the audio panel in legacy2. Clicking
        // a track closes both surfaces, while Enter only closes the list.
        let list = menu.view(self.soundtrack.selected(), chrome(), w, cx, |s, i, w, cx| {
            s.choose_track(i, w, cx);
            s.sound_cmd(Cmd::Close, w, cx);
        })?;
        let list = self.select_with_scrollbar(list, menu.scroll.clone(), cx);
        let anchor = menu.anchor;
        self.soundtrack.choices = Some(menu);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) { s.close_tracks(cx); }
        })))
    }

    fn audio_options(&self, reduced: bool, cx: &Context<Self>) -> Div {
        let o = self.prefs.audio.unwrap_or_default();
        let check = native_checkbox(15., o.autoplay, chrome());
        let check = Controls::rounded_target(div().relative().size(px(15.)).child(check), "cue-auto", 3., cx)
            .when(!crate::keyboard::is_passive(), |node| node.on_click(cx.listener(|s, e, w, cx| {
                let gpui::ClickEvent::Keyboard(key) = e else { return; };
                cx.stop_propagation();
                if matches!(key.button, gpui::KeyboardButton::Space) { s.sound_cmd(Cmd::Auto, w, cx); }
            })));
        let body = row().flex_none().gap(px(4.)).group("checkbox-label")
            .child(check)
            .child(label("자동 재생", 12., 400., TEXT));
        let autoplay = body.id("cue-label").when(!crate::keyboard::is_passive(), |node| node
            .on_click(cx.listener(|s, _, w, cx| {
                cx.stop_propagation();
                s.sound_cmd(Cmd::Auto, w, cx);
            })));
        let mut colors = chrome();
        colors.accent = 0x5ab8ea;
        let range = inset_slider(colors, o.volume, matches!(self.drag, Some(Drag::Volume(..))),
            "cue-volume-thumb", 12., |_| {}).w_full();
        let volume = Controls::rounded_target(center().flex_1().min_w_0().h(px(34.)).child(range), "cue-volume", 4., cx)
            .when(!crate::keyboard::is_passive(), |node| node.on_mouse_down(MouseButton::Left,
                cx.listener(|s, e: &gpui::MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    let Some(bounds) = s.controls.bounds("cue-volume") else { return; };
                    s.controls.focus("cue-volume", w, cx);
                    let left = f32::from(bounds.left()) + 19.5;
                    let width = (f32::from(bounds.size.width) - 39.).max(1.);
                    s.drag = Some(Drag::Volume(left, width));
                    s.sound_volume(e.position.x.into(), left, width, w, cx);
                    cx.notify();
                })));
        let mute = if o.muted { "ReaderVolumeXmark" } else { "ReaderVolumeHigh" };
        row().w_full().gap(px(8.)).child(autoplay)
            .child(audio_button(cx, "cue-mute", mute, Cmd::Mute, true, reduced))
            .child(volume).child(label(format!("{:.0}%", o.volume * 100.), 10., 400., HINT).w(px(30.)).text_right())
    }

    fn sound_menu(&self, status: &'static str, frame: MenuFrame, reduced: bool, cx: &Context<Self>) -> Div {
        let s = &self.soundtrack;
        let allowed = !s.items.is_empty() && !s.suspended;
        let play = match s.state {
            State::Loading => "ReaderSpinner",
            State::Playing => "ReaderPause",
            _ => "ReaderPlay",
        };
        let header = row().w_full().gap(px(8.)).child(label("책 속 오디오", 12., 400., TEXT).flex_none())
            .child(label(status, 10., 400., HINT).flex_1().min_w_0().whitespace_normal())
            .child(audio_button(cx, "audio-close", "ReaderXmark", Cmd::Close, true, reduced));
        let tracks = row().w_full().gap(px(8.)).child(audio_button(cx, "cue-play", play, Cmd::Play, allowed, reduced))
            .child(self.track_field(allowed, cx));
        col().absolute().right_0().bottom(px(44. - frame.y)).w(px(320. * frame.scale)).opacity(frame.alpha)
            .when(s.menu, |n| n.occlude().on_mouse_down_out(cx.listener(|s, e: &gpui::MouseDownEvent, w, cx| {
                if s.controls.bounds("epub-audio").is_some_and(|r| r.inset(px(-1.)).contains(&e.position))
                    || s.soundtrack.choices.as_ref().is_some_and(|p| p.contains(e.position, w)) { return; }
                s.soundtrack.dismiss();
                cx.notify();
            })))
            .gap(px(8.)).p(px(10.))
            .bg(rgba(0x23282def)).border_1().border_color(rgb(0x535c64)).rounded(px(8.))
            .shadow(css_shadow(0x00000077, 6., 22.)).child(header).child(tracks).child(self.audio_options(reduced, cx))
    }

    pub(super) fn sound_controls(&mut self, root: Div, focused: bool, reduced: bool, w: &Window, cx: &Context<Self>) -> Div {
        let o = self.prefs.audio.unwrap_or_default();
        let s = &mut self.soundtrack;
        let status = if s.suspended { "TTS 재생 중" }
        else if s.state == State::Failed { "오디오를 재생할 수 없습니다" }
        else if s.items.is_empty() { "현재 본문에 오디오가 없습니다" }
        else { match s.state {
            State::Loading => "불러오는 중",
            State::Playing => "재생 중",
            _ => "정지됨",
        }};
        let lit = s.state == State::Playing && o.gain() > 0.;
        if !lit || reduced { s.playing_since = None; }
        let indicator = if lit {
            if !reduced { s.playing_since.get_or_insert_with(Instant::now); }
            playing_indicator(s.playing_since)
        } else {
            icon("ToolMusic", 14., 0xc3ccd3).into_any_element()
        };
        let alpha = 0.4 + 0.6 * s.opacity.ease_in_out(s.menu || focused || s.hovered, 300., reduced, w);
        let body = center().size_full().occlude().rounded(px(18.)).bg(rgba(0x222a30e8))
            .border_1().border_color(rgb(if lit { 0x4391b8 } else { 0x616971 }))
            .shadow(css_shadow(0x00000055, 2., 8.)).opacity(alpha).child(indicator)
            .when(focused, |node| node.child(visible_ring(LIT, 22., 5.)));
        let lamp = activate(Controls::focus_target(body, "epub-audio", false, cx), Action::Sound(Cmd::Menu), cx)
            .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|s, over: &bool, _, cx| {
                s.soundtrack.hovered = *over;
                cx.notify();
            }));
        let title = format!("{} · {}", crate::interface::tr("책 속 오디오"), crate::interface::tr(status));
        let mut layer = at(self.viewport.w - 56., self.viewport.h - if self.prefs.tray { 204. } else { 54. }, 38., 36.)
            .tab_group().tab_index(0).tab_stop(false).child(title_hint(lamp, title, chrome()));
        let now = Instant::now();
        if reduced { s.surface = None; }
        else if s.menu && s.surface.is_none() { s.surface = Some(MenuMotion::new(now, true)); }
        if let Some(surface) = &mut s.surface {
            surface.advance(s.menu, now);
            if surface.running() { w.request_animation_frame(); }
            else if !s.menu { s.surface = None; }
        }
        if let Some(frame) = s.surface.as_ref().map(|p| p.frame).or_else(|| s.menu.then_some(MenuFrame::OPEN)) {
            let menu = if s.menu { self.sound_menu(status, frame, reduced, cx) }
            else { crate::keyboard::passive(|| self.sound_menu(status, frame, reduced, cx)) };
            layer = layer.child(menu);
        }
        root.child(layer)
    }
}

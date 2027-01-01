//! Toasts share their appearance and motion, with separate offsets and durations for the reader.
use super::*;

const DURATION:Duration=Duration::from_millis(2500);
pub(crate) const VIEWER_DURATION: Duration = Duration::from_millis(3200);
const FADE:Duration=Duration::from_millis(160);

#[derive(Default,Clone,Copy,PartialEq)]
pub(crate) enum Tone {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Default)]
pub(crate) struct Notice {
    revision:usize,
    shown:Option<Instant>,
    tone:Tone,
}

impl Notice {
    #[cfg(feature = "visual-checks")]
    pub(crate) fn entering(&self) -> bool {
        self.shown.is_some_and(|when| when.elapsed() < FADE)
    }

    pub(crate) fn accept(&mut self,tone:Tone,duplicate:bool,now:Instant)->bool {
        if duplicate && self.tone==tone && self.shown.is_some_and(|last|now.duration_since(last)<Duration::from_secs(1)) {
            return false;
        }
        self.tone=tone;
        self.shown=Some(now);
        self.revision=self.revision.wrapping_add(1);
        true
    }
}

fn bottom_offset(height: f32, control: f32, mini: bool) -> f32 {
    let base = if mini { 104_f32 } else { 92_f32 };
    base.max(2. * control + 30.).min(height * 0.22)
}

fn transition(elapsed:Duration,duration:Duration,reduced:bool)->(f32,f32) {
    if reduced {return (1.,0.);}
    if elapsed<FADE {
        let t=elapsed.as_secs_f32()/FADE.as_secs_f32();
        let remaining = 1. - style::bezier(t, [0., 0., 0.58, 1.]);
        (1.-remaining,6.*remaining)
    } else if elapsed>duration-FADE {
        let t=duration.saturating_sub(elapsed).as_secs_f32()/FADE.as_secs_f32();
        let gone = 1. - style::bezier(t, [0., 0., 0.58, 1.]);
        (1.-gone,3.*gone)
    } else {(1.,0.)}
}

impl Desk {
    pub(crate) fn search_cache_notice(&mut self,cx:&mut Context<Self>) {
        let cleared=interface::tr("검색 캐시 및 표지 이미지가 모두 초기화되었습니다.");
        let next=interface::tr("다음에 검색할 때 서버에서 최신 데이터를 가져옵니다.");
        self.message(format!("{cleared}\n{next}"),cx);
    }

    pub(crate) fn message(&mut self,text:impl Into<String>,cx:&mut Context<Self>) {
        self.notice(Tone::Info,text,cx);
    }

    pub(crate) fn notice(&mut self,tone:Tone,text:impl Into<String>,cx:&mut Context<Self>) {
        let text=text.into();
        if !self.notice.accept(tone,self.status.as_ref()==Some(&text),Instant::now()) {return;}
        self.status=Some(text);
        cx.notify();
        self.notice.schedule(DURATION, cx, |s| (&s.notice, &mut s.status));
    }

    pub(crate) fn status_view(&self,w:&mut Window,cx:&App)->Option<Div> {
        if matches!(self.menu,Menu::Help|Menu::About) {return None;}
        let busy=if self.progress_targets > 0 {
            Some("읽기 상태를 변경하는 중...")
        } else if self.saving_catalog {
            Some("서재 변경 내용을 저장하고 있습니다…")
        } else if self.pending && !self.lib.roots.is_empty() {
            Some("서재를 불러오고 있습니다…")
        } else if self.checking_book_drop() {
            Some("드롭한 경로를 확인하고 있습니다…    Esc  취소")
        } else if self.opening_book {
            Some("책을 열고 있습니다. 저장소 연결과 접근 권한을 확인해 주세요.    Esc  취소")
        } else {None};
        let text=busy.or(self.status.as_deref())?;
        let surface = Surface::Workspace { mini: self.mini_visible(), colors: &self.c };
        Some(self.notice.view(surface, text, busy.map(|_| Tone::Info), (self.width, self.height),
            cx.global::<settings::Motion>().reduced(cx), w))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Surface<'a> {
    Workspace { mini: bool, colors: &'a Colors },
    Viewer,
}

impl Surface<'_> {
    fn duration(self) -> Duration {
        match self {
            Self::Viewer => VIEWER_DURATION,
            Self::Workspace { .. } => DURATION,
        }
    }

    fn bottom(self, height: f32) -> f32 {
        match self {
            Self::Viewer => 82_f32.min(height * 0.18),
            Self::Workspace { mini, .. } => bottom_offset(height, interface::size(28.), mini),
        }
    }
}

impl Notice {
    // Wake once before the exit transition, then remove this specific notice.
    // Page rendering and audio playback can remain idle in between.
    pub(crate) fn schedule<T: 'static>(&self, duration: Duration, cx: &mut Context<T>,
        current: fn(&mut T) -> (&Notice, &mut Option<String>)) {
        let revision = self.revision;
        cx.spawn(async move |view, cx| {
            for delay in [duration - FADE, FADE] {
                cx.background_executor().timer(delay).await;
                if view.update(cx, |s, cx| {
                    let (state, status) = current(s);
                    if revision != state.revision || status.is_none() { return false; }
                    if delay == FADE { *status = None; }
                    cx.notify();
                    true
                }).ok() != Some(true) { break; }
            }
        }).detach();
    }

    pub(crate) fn view(&self, surface: Surface, text: &str, persistent: Option<Tone>,
        (width, height): (f32, f32), reduced: bool, w: &mut Window) -> Div {
        let duration = surface.duration();
        let (alpha, y) = match (persistent, self.shown) {
            (None, Some(started)) => {
                let elapsed = started.elapsed();
                let frame = transition(elapsed, duration, reduced);
                if frame.0 < 1. && elapsed < duration { w.request_animation_frame(); }
                frame
            }
            _ => (1., 0.),
        };
        let c = match surface {
            Surface::Workspace { colors, .. } => *colors,
            Surface::Viewer => chrome(),
        };
        let (name,ink) = match persistent.unwrap_or(self.tone) {
            Tone::Info=>("Info",c.accent),
            Tone::Warning=>("AlertTriangle",c.gold),
            Tone::Success=>("Check",c.good),
            Tone::Error=>("AlertCircle",c.danger),
        };
        let bottom = surface.bottom(height);
        let max_width = (width - 32.).min(640.);
        let available = (max_width - 66.).max(1.);
        let face = match surface {
            Surface::Workspace { .. } => Lettering::workspace(14., 550., c.card),
            // The toolbar's tightened letter spacing does not apply to the toast.
            Surface::Viewer => Lettering { size: 14., weight: 600., ink: c.card, spacing: 0. },
        };
        let mut lines = Vec::new();
        let mut width = 0_f32;
        for paragraph in interface::tr(text).split('\n') {
            let start = lines.len();
            if paragraph.trim().is_empty() { lines.push(face.shape("", w)); }
            else if matches!(surface, Surface::Viewer) { lines.extend(face.viewer_toast_lines(paragraph, px(available), w)); }
            else { lines.extend(face.wrap_lines(paragraph, px(available), None, w)); }
            // The flex item reaches its maximum width before it wraps. An
            // explicit newline alone still sizes to the longest paragraph.
            match &lines[start..] {
                [] => (),
                [line] => width = width.max(f32::from(line.width)).min(available),
                _ => width = available,
            }
        }
        let message = shaped_paragraph(lines, width, leading(face.size, 1.5));
        let mut layers = shadow(0x0b1a2821, 4., 16.);
        layers.extend(shadow(0x0b1a2812, 1., 3.));
        center().absolute().bottom(px(bottom-y)).left_0().right_0().opacity(alpha)
            .child(row().min_h(px(48.)).max_w(px(max_width))
                .pl(px(13.)).pr(px(17.)).py(px(11.)).gap(px(10.)).bg(rgb(c.ink)).rounded(c.round(8.) + px(4.))
                .border_1().border_color(rgb(mix(c.ink, c.card, 0.1))).shadow(layers)
                .child(center().size(px(24.)).flex_none().rounded_full().bg(rgb(mix(c.card, ink, 0.1))).child(icon(name,17.,ink)))
                .child(crate::style::scroll::Area(col().min_w_0().w(px(width)).max_h(px((height-bottom-64.).max(80.)))
                    .id(("notice",self.revision)).overflow_y_scroll().child(message))))
    }
}

#[cfg(test)]
mod tests {
    use super::{DURATION,FADE,Notice,Tone,transition};
    use std::time::{Duration,Instant};

    #[test]
    fn toast_clears_scaled_controls_and_stays_in_the_lower_part_of_the_window() {
        assert_eq!(super::bottom_offset(722., 28., false), 92.);
        assert_eq!(super::bottom_offset(722., 28., true), 104.);
        assert_eq!(super::bottom_offset(722., 43., false), 116.);
        assert_eq!(super::bottom_offset(400., 56., false), 88.);
    }

    #[test]
    fn viewer_notices_stay_above_the_position_bar_even_with_the_tray_open() {
        let viewer = super::Surface::Viewer;
        assert_eq!(viewer.bottom(900.), 82.);
        assert_eq!(viewer.bottom(400.), 72.);
        let lifetime = viewer.duration();
        assert_eq!(lifetime, Duration::from_millis(3200));
        assert_eq!(transition(DURATION, lifetime, false), (1., 0.));
        let (alpha, y) = transition(lifetime - FADE / 2, lifetime, false);
        assert!(0. < alpha && alpha < 1. && 0. < y && y < 3.);
        assert_eq!(transition(lifetime - FADE / 2, lifetime, true), (1., 0.));
        assert_eq!(transition(lifetime, lifetime, false), (0., 3.));
    }

    #[test]
    fn suppresses_the_same_notice_for_one_second_without_postponing_close() {
        let mut toast=Notice::default();
        let now=Instant::now();
        assert!(toast.accept(Tone::Info,false,now));
        assert!(!toast.accept(Tone::Info,true,now+Duration::from_millis(999)));
        assert_eq!(toast.revision,1);
        assert!(toast.accept(Tone::Info,true,now+Duration::from_secs(1)));
        assert!(toast.accept(Tone::Warning,true,now+Duration::from_secs(1)));
        assert!(toast.accept(Tone::Warning,false,now+Duration::from_secs(1)));
    }

    #[test]
    fn full_motion_only_moves_at_the_edges_and_reduced_is_immediate() {
        assert_eq!(transition(Duration::ZERO,DURATION,false),(0.,6.));
        assert_eq!(transition(FADE,DURATION,false),(1.,0.));
        assert_eq!(transition(DURATION-FADE,DURATION,false),(1.,0.));
        assert_eq!(transition(DURATION,DURATION,false),(0.,3.));
        for t in [Duration::ZERO,FADE/2,DURATION] {assert_eq!(transition(t,DURATION,true),(1.,0.));}
    }
}

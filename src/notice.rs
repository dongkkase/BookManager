//! Main-window notices, matching the lifetime and movement of the original toast.
use super::*;

const DURATION:Duration=Duration::from_millis(2500);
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
    fn accept(&mut self,tone:Tone,duplicate:bool,now:Instant)->bool {
        if duplicate && self.tone==tone && self.shown.is_some_and(|last|now.duration_since(last)<Duration::from_secs(1)) {
            return false;
        }
        self.tone=tone;
        self.shown=Some(now);
        self.revision=self.revision.wrapping_add(1);
        true
    }
}

fn transition(elapsed:Duration,reduced:bool)->(f32,f32) {
    if reduced {return (1.,0.);}
    if elapsed<FADE {
        let t=elapsed.as_secs_f32()/FADE.as_secs_f32();
        let remaining=(1.-t).powi(2);
        (1.-remaining,6.*remaining)
    } else if elapsed>DURATION-FADE {
        let t=DURATION.saturating_sub(elapsed).as_secs_f32()/FADE.as_secs_f32();
        let gone=(1.-t).powi(2);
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
        let revision=self.notice.revision;
        cx.notify();
        cx.spawn(async move |view,cx| {
            // During the still portion no continuous frames are requested.
            for delay in [DURATION-FADE,FADE] {
                cx.background_executor().timer(delay).await;
                if view.update(cx,|s,cx|{
                    if revision!=s.notice.revision || s.status.is_none() {return false;}
                    if delay==FADE {s.status=None;}
                    cx.notify();
                    true
                }).ok()!=Some(true) {break;}
            }
        }).detach();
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
        let (alpha,y)=if busy.is_some() {(1.,0.)} else {
            let elapsed=self.notice.shown?.elapsed();
            let frame=transition(elapsed,cx.global::<settings::Motion>().reduced(cx));
            if frame.0<1. && elapsed<DURATION {w.request_animation_frame();}
            frame
        };
        let c=self.c;
        let (name,ink)=match if busy.is_some(){Tone::Info}else{self.notice.tone} {
            Tone::Info=>("Info",c.accent),
            Tone::Warning=>("AlertTriangle",c.gold),
            Tone::Success=>("Check",c.good),
            Tone::Error=>("AlertCircle",c.danger),
        };
        let bottom=if self.mini_visible() {104.} else {92_f32.min(self.height*0.22)};
        let mut layers = shadow(0x0b1a2821, 4., 16.);
        layers.extend(shadow(0x0b1a2812, 1., 3.));
        Some(center().absolute().bottom(px(bottom-y)).left_0().right_0().opacity(alpha)
            .child(row().min_h(px(48.)).max_w(px((self.width-32.).min(640.)))
                .pl(px(13.)).pr(px(17.)).py(px(11.)).gap(px(10.)).bg(rgb(c.ink)).rounded(c.round(8.) + px(4.))
                .border_1().border_color(rgb(mix(c.ink, c.card, 0.1))).shadow(layers)
                .child(center().size(px(24.)).flex_none().rounded_full().bg(rgb(mix(c.card, ink, 0.1))).child(icon(name,17.,ink)))
                .child(col().min_w_0().max_h(px((self.height-bottom-64.).max(80.)))
                    .id(("notice",self.notice.revision)).overflow_y_scroll()
                    .child(label(interface::tr(text).to_owned(),14.,550.,c.card).line_height(px(interface::size(14.) * 1.5)).whitespace_normal().flex_none()))))
    }
}

#[cfg(test)]
mod tests {
    use super::{DURATION,FADE,Notice,Tone,transition};
    use std::time::{Duration,Instant};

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
        assert_eq!(transition(Duration::ZERO,false),(0.,6.));
        assert_eq!(transition(FADE,false),(1.,0.));
        assert_eq!(transition(DURATION-FADE,false),(1.,0.));
        assert_eq!(transition(DURATION,false),(0.,3.));
        for t in [Duration::ZERO,FADE/2,DURATION] {assert_eq!(transition(t,true),(1.,0.));}
    }
}

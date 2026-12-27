//! Match the folder search placeholder, including the pause at each end.
use super::*;
use std::{cell::Cell, time::{Duration, Instant}};

#[derive(Default)]
pub(super) struct Slide {
    start: Cell<Option<(Instant, Pixels)>>,
    wake: Cell<Option<Instant>>,
}

fn frame(time: f32, overflow: f32) -> (f32, f32) {
    let duration = (3. + overflow / 22.).max(7.);
    let phase = (time / duration) % 2.;
    let progress = 1. - (phase - 1.).abs();
    let pause = if phase < 0.2 { 0.2 - phase } else if phase < 0.8 { 0. }
        else if phase < 1.2 { 1.2 - phase } else if phase < 1.8 { 0. }
        else { 2.2 - phase };
    let eased = crate::style::bezier((progress - 0.2) / 0.6, [0.42, 0., 0.58, 1.]);
    (eased * overflow, pause * duration)
}

impl Slide {
    pub(super) fn offset(field: &Entity<TextInput>, overflow: Pixels, w: &mut Window, cx: &mut App) -> Pixels {
        let input = field.read(cx);
        let Some(slide) = &input.slide else { return px(0.); };
        if !input.content.is_empty() || overflow <= px(0.) || !w.is_window_active()
            || cx.try_global::<crate::settings::Motion>().is_some_and(|motion| motion.reduced(cx)) {
            slide.start.set(None);
            slide.wake.set(None);
            return px(0.);
        }
        let now = Instant::now();
        let start = slide.start.get().filter(|(_, distance)| *distance == overflow)
            .map_or(now, |(start, _)| start);
        slide.start.set(Some((start, overflow)));
        let (x, delay) = frame((now - start).as_secs_f32(), f32::from(overflow));
        if delay <= 0.001 {
            slide.wake.set(None);
            w.request_animation_frame();
        } else {
            let wake = now + Duration::from_secs_f32(delay);
            if slide.wake.get().is_none_or(|t| t <= now || wake + Duration::from_millis(2) < t) {
                slide.wake.set(Some(wake));
                let field = field.downgrade();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(wake.saturating_duration_since(Instant::now())).await;
                    let _ = field.update(cx, |input,cx| {
                        if input.slide.as_ref().is_some_and(|slide| slide.wake.get() == Some(wake)) { cx.notify(); }
                    });
                }).detach();
            }
        }
        px(x)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_hint_pauses_reverses_and_moves_by_the_overflow_only() {
        let at = |t| super::frame(t, 44.).0;
        assert_eq!(at(1.), 0.);
        assert!((at(3.5) - 22.).abs() < 0.01);
        assert_eq!(at(6.), 44.);
        assert_eq!(at(8.), 44.);
        assert!((at(10.5) - at(3.5)).abs() < 0.01);
        assert_eq!(at(14.), 0.);
        assert!((super::frame(6.5, 220.).0 - 110.).abs() < 0.01);
    }
}

use super::{Bar, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::reader) struct Layers {
    pub tools: f32,
    pub speech: f32,
}

impl Layers {
    fn settled(open: bool) -> Self {
        if open { Self { tools: 0., speech: 1. } } else { Self { tools: 1., speech: 0. } }
    }
}

pub(in crate::reader) struct Transition {
    start: Instant,
    from: Layers,
}

impl Bar {
    pub(super) fn show(&mut self, open: bool, now: Instant) {
        if self.open == open { return; }
        let from = self.layers(now, false);
        self.changed = Some(Transition { start: now, from });
        self.open = open;
    }

    pub(in crate::reader) fn layers(&mut self, now: Instant, reduced: bool) -> Layers {
        let target = Layers::settled(self.open);
        let Some(change) = &self.changed else { return target; };
        let elapsed = now.saturating_duration_since(change.start).as_secs_f32() * 1000.;
        let (tools, speech) = if self.open { (120., 200.) } else { (180., 140.) };
        if reduced || elapsed >= f32::max(tools, speech) {
            self.changed = None;
            return target;
        }
        let fade = |from: f32, to: f32, duration: f32| {
            if elapsed >= duration { return to; }
            let t = crate::style::bezier(elapsed / duration, [0.22, 1., 0.36, 1.]);
            from + (to - from) * t
        };
        Layers {
            tools: fade(change.from.tools, target.tools, tools),
            speech: fade(change.from.speech, target.speech, speech),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn returning_mid_transition_starts_at_the_current_opacities() {
        let mut bar = Bar::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        bar.show(true, start);
        assert_eq!(bar.layers(start, false), Layers::settled(false));
        let opening = bar.layers(at(120), false);
        assert_eq!(opening.tools, 0.);
        assert!(opening.speech > 0. && opening.speech < 1.);
        bar.show(false, at(120));
        assert_eq!(bar.layers(at(120), false), opening);
        let closing = bar.layers(at(260), false);
        assert_eq!(closing.speech, 0.);
        assert!(closing.tools > 0. && closing.tools < 1.);
        assert_eq!(bar.layers(at(300), false), Layers::settled(false));
        assert!(bar.changed.is_none());
        bar.show(true, at(310));
        assert_eq!(bar.layers(at(310), true), Layers::settled(true));
        assert!(bar.changed.is_none());
    }
}

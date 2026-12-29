//! Supertonic values are stored as seconds and ratios. Keep the slider ticks
//! integral so the pause in a dialogue preset (0.18 s) survives a key press.
use super::*;
use crate::interface::{tr, translated};
use leaf::neural::PRESETS;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::reader) enum Range { Speed(usize), Pause(usize), Volume, Duration, Steps }

impl Range {
    pub(in crate::reader) const ALL: [Self; 9] = [
        Self::Speed(0), Self::Pause(0), Self::Speed(1), Self::Pause(1), Self::Speed(2), Self::Pause(2),
        Self::Volume, Self::Duration, Self::Steps,
    ];

    pub(in crate::reader) fn id(self) -> usize {
        match self {
            Self::Speed(i) => i * 2,
            Self::Pause(i) => i * 2 + 1,
            Self::Volume => 6,
            Self::Duration => 7,
            Self::Steps => 8,
        }
    }

    pub(in crate::reader) fn spec(self) -> (&'static str, i32, i32) {
        match self {
            Self::Speed(_) => ("낭독 속도", 10, 40),
            Self::Pause(_) => ("구간 사이 쉼", 0, 150),
            Self::Volume => ("비명 음량", 2, 20),
            Self::Duration => ("비명 최대 길이", 1, 10),
            Self::Steps => ("합성 단계", 2, 12),
        }
    }

    pub(in crate::reader) fn read(self, bar: &Bar) -> i32 {
        let s = &bar.settings.supertonic_reading;
        let ticks = match self {
            Self::Speed(i) => bar.role(i).speed * 20.,
            Self::Pause(i) => bar.role(i).pause * 100.,
            Self::Volume => s.effects_volume * 20.,
            Self::Duration => s.effects_max_seconds * 2.,
            Self::Steps => s.total_step as f64,
        };
        let (_, min, max) = self.spec();
        (ticks.round() as i32).clamp(min, max)
    }

    pub(in crate::reader) fn display(self, value: i32) -> String {
        match self {
            Self::Speed(_) => format!("{}×", value as f64 / 20.),
            Self::Pause(_) => translated!("{}초", value as f64 / 100.),
            Self::Volume => format!("{}%", value * 5),
            Self::Duration => translated!("{}초", value as f64 / 2.),
            Self::Steps => value.to_string(),
        }
    }

    pub(super) fn apply(self, settings: &mut Settings, value: i32) {
        let (_, min, max) = self.spec();
        let value = value.clamp(min, max);
        match self {
            Self::Speed(i) => actions::role(settings, i).speed = value as f64 / 20.,
            Self::Pause(i) => actions::role(settings, i).pause = value as f64 / 100.,
            Self::Volume => settings.effects_volume = value as f64 / 20.,
            Self::Duration => settings.effects_max_seconds = value as f64 / 2.,
            Self::Steps => settings.total_step = value as u8,
        }
    }

    pub(in crate::reader) fn at(self, x: f32, bounds: Bounds<gpui::Pixels>) -> i32 {
        let (_, min, max) = self.spec();
        let span = (f32::from(bounds.size.width) - 14.).max(1.);
        let ratio = ((x - f32::from(bounds.left()) - 7.) / span).clamp(0., 1.);
        min + (ratio * (max - min) as f32).round() as i32
    }
}

impl Bar {
    pub(in crate::reader) fn style_index(&self, field: usize) -> usize {
        let role = self.role(field / 2);
        if field.is_multiple_of(2) { return role.preset().unwrap_or(PRESETS.len()); }
        if role.custom_style.is_some() { return VOICES.len() + 1; }
        VOICES.iter().position(|&v| v == role.voice).map_or(0, |i| i + 1)
    }

    pub(in crate::reader) fn style_label(&self, field: usize, i: usize) -> String {
        let profile = self.role(field / 2);
        if field.is_multiple_of(2) {
            let custom = if profile.custom_style.is_some() { "가져온 스타일" } else { "직접 설정" };
            return tr(PRESETS.get(i).map_or(custom, |p| p.0)).to_owned();
        }
        if i == 0 { return translated!("기본 ({})", crate::narration::options::voice_name(&self.settings.supertonic_voice)); }
        VOICES.get(i - 1).map_or_else(|| profile.custom_style.as_ref().map_or_else(String::new, |v| v.name.clone()),
            |id| crate::narration::options::voice_name(id).to_owned())
    }
}

fn tick(key: &str, now: i32, min: i32, max: i32, slider: bool) -> Option<i32> {
    let page = ((max - min) / 10).max(1);
    Some(match key {
        "home" => min,
        "end" => max,
        "pageup" if slider => now + page,
        "pagedown" if slider => now - page,
        "pageup" => min,
        "pagedown" => max,
        "left" => now - 1,
        "right" => now + 1,
        "up" => now + if slider { 1 } else { -1 },
        "down" => now + if slider { -1 } else { 1 },
        _ => return None,
    }.clamp(min, max))
}

pub(in crate::reader) fn option_limit(field: usize) -> usize {
    if field.is_multiple_of(2) { PRESETS.len() - 1 } else { VOICES.len() }
}

impl Reader {
    pub(in crate::reader) fn style_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.voice.open || self.voice.sheet != Sheet::Style || self.panel != Panel::Speech { return false; }
        if self.voice.dropdown.is_some() && matches!(key, "escape" | "tab") {
            self.voice.dropdown = None;
            cx.notify();
            return key == "escape";
        }
        let Some(id) = self.controls.index(w) else { return false; };
        let Some((control, _)) = self.controls.current(w) else { return false; };
        let action = match control {
            "effects" => match key {
                "left" | "up" => Cmd::Effects((id + 2) % 3),
                "right" | "down" => Cmd::Effects((id + 1) % 3),
                _ => return false,
            },
            "role-field" => {
                let selected = self.voice.dropdown.map_or_else(|| self.voice.style_index(id), |(_, i)| i);
                let Some(i) = tick(key, selected as i32, 0, option_limit(id) as i32, false) else { return false; };
                if self.voice.dropdown.is_some() {
                    self.voice.dropdown = Some((id, i as usize));
                    cx.notify();
                    return true;
                }
                Cmd::PickStyle(id, i as usize)
            }
            "role-range" => {
                let range = Range::ALL[id];
                let (_, min, max) = range.spec();
                let Some(value) = tick(key, range.read(&self.voice), min, max, true) else { return false; };
                Cmd::Adjust(range, value)
            }
            _ => return false,
        };
        self.voice_cmd(action, w, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_steps_keep_short_pauses_and_do_not_leak_between_roles() {
        let mut bar = Bar::default();
        for range in Range::ALL { assert_eq!(Range::ALL[range.id()], range); }
        let pause = Range::Pause(1);
        let before = pause.read(&bar);
        assert_eq!(before, 18);
        let next = tick("right", before, 0, 150, true).unwrap();
        pause.apply(&mut Arc::make_mut(&mut bar.settings).supertonic_reading, next);
        assert_eq!(bar.role(1).pause, 0.19);
        assert_eq!(bar.role(0).pause, 0.3);
        assert_eq!(tick("up", 3, 1, 10, false), Some(2));
        assert_eq!(tick("up", 3, 1, 10, true), Some(4));
    }
}

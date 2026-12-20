use super::palette::{TONES, BACKGROUNDS, WORLD};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

pub const MODES: [(&str, &str); 3] = [("light", "라이트"), ("dark", "다크"), ("system", "시스템")];
pub const STYLES: [(&str, &str); 2] = [("standard", "기본"), ("classic", "클래식")];
pub const RADII: [(&str, &str); 4] = [("square", "직각"), ("default", "기본"), ("round", "둥글게"), ("pill", "캡슐")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slider { Scale, Density, Glow, Opacity, Brightness }

impl Slider {
    pub fn range(self) -> (u8, u8, u8) {
        match self {
            Self::Scale => (55, 200, 5),
            Self::Density => (0, 35, 1),
            Self::Glow => (0, 200, 10),
            Self::Opacity => (80, 100, 1),
            Self::Brightness => (0, 100, 5),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Scale => "문양 크기",
            Self::Density => "배경 농도",
            Self::Glow => "상단 빛 번짐",
            Self::Opacity => "패널 불투명도",
            Self::Brightness => "패널 밝기",
        }
    }

    pub fn normalize(self, raw: f64) -> u8 {
        let (min, max, step) = self.range();
        ((raw / f64::from(step)).round() * f64::from(step)).clamp(min.into(), max.into()) as u8
    }

    pub fn set(self, theme: &mut Theme, raw: f64) {
        let value = self.normalize(raw);
        match self {
            Self::Scale => theme.scale = value,
            Self::Density => theme.density = Some(value),
            Self::Glow => theme.glow = value,
            Self::Opacity => theme.opacity = value,
            Self::Brightness => theme.brightness = value,
        }
    }

    pub fn value(self, theme: Theme, dark: bool) -> u8 {
        match self {
            Self::Scale => theme.scale,
            Self::Density => theme.density.unwrap_or(if dark { 18 } else { 13 }),
            Self::Glow => theme.glow,
            Self::Opacity => theme.opacity,
            Self::Brightness => theme.brightness,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "Value", into = "Value")]
pub struct Theme {
    pub mode: usize,
    pub accent: usize,
    pub style: usize,
    pub background: usize,
    pub radius: usize,
    pub scale: u8,
    pub density: Option<u8>,
    pub glow: u8,
    pub opacity: u8,
    pub brightness: u8,
}

impl Default for Theme {
    fn default() -> Self {
        Self { mode: 0, accent: 0, style: 0, background: 0, radius: 1,
            scale: 100, density: None, glow: 0, opacity: 92, brightness: 50 }
    }
}

impl From<Value> for Theme {
    fn from(raw: Value) -> Self { Self::read(&raw) }
}

impl From<Theme> for Value {
    fn from(v: Theme) -> Value {
        json!({
            "app_color_mode": MODES[v.mode].0,
            "app_accent": TONES[v.accent].key,
            "app_style": STYLES[v.style].0,
            "app_background": BACKGROUNDS[v.background].key,
            "app_radius": RADII[v.radius].0,
            "app_pattern_scale": v.scale,
            "app_pattern_density": v.density,
            "app_top_glow": v.glow,
            "app_surface_opacity": v.opacity,
            "app_surface_brightness": v.brightness,
        })
    }
}

impl Theme {
    pub fn read(raw: &Value) -> Self {
        let accent = match raw["app_accent"].as_str() {
            Some("forest") => "green",
            Some("plum") => "purple",
            Some("slate") => "graphite",
            Some(key) => key,
            _ => "blue",
        };
        let mut value = Self {
            mode: MODES.iter().position(|m| raw["app_color_mode"] == m.0).unwrap_or(0),
            accent: TONES.iter().position(|t| t.key == accent).unwrap_or(0),
            style: STYLES.iter().position(|s| raw["app_style"] == s.0).unwrap_or(0),
            background: BACKGROUNDS.iter().position(|b| raw["app_background"] == b.key).unwrap_or(0),
            radius: RADII.iter().position(|r| raw["app_radius"] == r.0).unwrap_or(1),
            ..Self::default()
        };
        for (slider, key) in [
            (Slider::Scale, "app_pattern_scale"), (Slider::Density, "app_pattern_density"),
            (Slider::Glow, "app_top_glow"), (Slider::Opacity, "app_surface_opacity"),
            (Slider::Brightness, "app_surface_brightness"),
        ] {
            if let Some(n) = raw[key].as_f64() { slider.set(&mut value, n); }
        }
        value
    }

    pub fn backdrop(self) -> bool { self.background != 0 || self.glow != 0 || self.opacity != 92 }

    pub fn tiled(self) -> bool { (1..10).contains(&self.background) || self.background >= WORLD }

    pub fn is_dark(self, system_dark: bool) -> bool { self.mode == 1 || self.mode == 2 && system_dark }

    pub fn reset_pattern(&mut self) {
        self.density = None;
        if self.tiled() { self.scale = 100; }
    }

    // Only apply edits made since the last acknowledged write. Unrelated settings,
    // including another window's appearance changes, remain byte-for-value intact.
    pub fn commit(self, old: Self, raw: &mut Value) -> Result<Self> {
        let changes = Value::from(self);
        let previous = Value::from(old);
        let current = Value::from(Self::read(raw));
        let edits: Vec<_> = changes.as_object().unwrap().iter()
            .filter(|(k, v)| previous[*k] != **v).collect();
        for (key, desired) in &edits {
            ensure!(current[*key] == previous[*key] || current[*key] == **desired,
                "다른 창에서 화면 꾸미기를 변경했습니다. F5로 다시 확인하세요.");
        }
        for (key, desired) in edits { raw[key] = desired.clone(); }
        Ok(Self::read(raw))
    }

    pub fn pending(self, submitted: Self, saved: Self) -> Self {
        let desired = Value::from(self);
        let previous = Value::from(submitted);
        let mut next = Value::from(saved);
        for (key, value) in desired.as_object().unwrap() {
            if previous[key] != *value { next[key] = value.clone(); }
        }
        Self::from(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::palette::PICKS;

    #[test]
    fn legacy_palette_order_and_appearance_keys_round_trip() {
        let source = include_str!("../../backup/legacy2/src/appAppearance.js");
        let swatches = source.split_once("ACCENT_SWATCHES = Object.freeze({").unwrap().1
            .split_once("});").unwrap().0.lines().map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        assert_eq!(swatches.len(), PICKS.len());
        for (&index, line) in PICKS.iter().zip(swatches) {
            let tone = &TONES[index];
            assert_eq!(line, format!("{}: '#{:06x}',", tone.key, tone.swatch));
            for background in 0..BACKGROUNDS.len() {
                let value = Theme { mode: index % 3, accent: index, background,
                    style: 1, radius: index % 4, density: Some(0), ..Default::default() };
                assert_eq!(Theme::read(&Value::from(value)), value);
            }
        }
    }

    #[test]
    fn system_density_rounding_and_gradient_reset_match_workspace() {
        let mut theme = Theme::read(&json!({
            "app_color_mode": "system", "app_accent": null, "app_pattern_scale": 62.5,
            "app_surface_opacity": 24, "app_surface_brightness": 500, "app_top_glow": "0",
            "app_radius": "bad", "app_background": "ocean"
        }));
        assert!(theme.is_dark(true) && !theme.is_dark(false));
        assert_eq!((theme.accent, theme.radius, theme.scale, theme.opacity, theme.brightness), (0, 1, 65, 80, 100));
        assert_eq!((Slider::Density.value(theme, false), Slider::Density.value(theme, true)), (13, 18));
        Slider::Density.set(&mut theme, 0.);
        assert_eq!(Slider::Density.value(theme, true), 0);
        theme.reset_pattern();
        assert_eq!((theme.scale, theme.density), (65, None));
        theme.background = WORLD;
        theme.reset_pattern();
        assert_eq!(theme.scale, 100);
    }

    #[test]
    fn concurrent_appearance_edit_is_surgical_and_pending_clicks_rebase() {
        let old = Theme::default();
        let sent = Theme { mode: 2, ..old };
        let next = Theme { mode: 0, glow: 80, ..sent };
        let mut raw = json!({"app_accent":"mint", "untouched": [true, 3], "app_pattern_density": 0});
        let saved = sent.commit(old, &mut raw).unwrap();
        assert_eq!(raw, json!({"app_accent":"mint", "untouched": [true, 3], "app_pattern_density": 0, "app_color_mode":"system"}));
        assert_eq!(next.pending(sent, saved), Theme { accent: 2, density: Some(0), ..next });
        let before = raw.clone();
        assert!(Theme { mode: 1, glow: 180, ..old }.commit(old, &mut raw).is_err());
        assert_eq!(raw, before);
    }
}

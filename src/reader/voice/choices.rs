//! Availability is refreshed outside the renderer. Preview a copy of the
//! settings so a sample never becomes the next voice for this book.
use super::*;
use crate::interface::tr;
use crate::narration::options::{GOOGLE, OPENAI, voice_name};

#[derive(Clone, Copy)]
pub(in crate::reader) enum Choice {
    Heading(&'static str),
    Notice(&'static str),
    Voice(Engine, usize),
}

impl Choice {
    pub(in crate::reader) fn height(self) -> f32 {
        if matches!(self, Self::Heading(_)) { 25. } else { 35. }
    }
}

fn system_label(voice: &Voice) -> String {
    if voice.lang.is_empty() { voice.name.clone() } else { format!("{} ({})", voice.name, voice.lang) }
}

pub(super) fn select(options: &mut Options, voices: &[Voice], engine: Engine, i: usize) {
    options.engine = engine;
    match engine {
        Engine::System => options.voice_uri = i.checked_sub(1).and_then(|n| voices.get(n)).map(|v| v.id.clone()).unwrap_or_default(),
        Engine::Supertonic => options.supertonic_voice = VOICES[i].into(),
        Engine::Openai => options.openai_voice = OPENAI[i].into(),
        Engine::Google => options.google_voice = GOOGLE[i].into(),
    }
}

impl Bar {
    pub(in crate::reader) fn voice_name(&self, engine: Engine, i: usize) -> String {
        match engine {
            Engine::System => i.checked_sub(1).and_then(|n| self.voices.get(n)).map(system_label)
                .unwrap_or_else(|| tr("시스템 기본 음성").to_owned()),
            Engine::Supertonic => voice_name(VOICES[i]).to_owned(),
            Engine::Openai => {
                let name = OPENAI[i];
                name[..1].to_ascii_uppercase() + &name[1..]
            }
            Engine::Google => tr(["한국어", "영어(미국)", "일본어"][i]).to_owned(),
        }
    }

    pub(in crate::reader) fn voice_index(&self) -> usize {
        let o = &self.settings;
        match o.engine {
            Engine::System => self.voices.iter().position(|v| v.id == o.voice_uri).map(|i| i + 1),
            Engine::Supertonic => VOICES.iter().position(|&id| id == o.supertonic_voice),
            Engine::Openai => OPENAI.iter().position(|&id| id == o.openai_voice),
            Engine::Google => GOOGLE.iter().position(|&id| id == o.google_voice),
        }.unwrap_or_default()
    }

    pub(in crate::reader) fn choices(&self, lang: &str) -> Vec<Choice> {
        let mut choices = Vec::new();
        let [openai, google, local] = self.available;
        for (engine, name, count, ready) in [
            (Engine::Google, "Google 음성", GOOGLE.len(), google),
            (Engine::Openai, "OpenAI 음성", OPENAI.len(), openai),
            (Engine::Supertonic, "Supertonic 3 로컬 음성", VOICES.len(), local),
        ] {
            choices.push(Choice::Heading(name));
            if ready {
                choices.extend((0..count).rev().map(|i| Choice::Voice(engine, i)));
            } else {
                choices.push(Choice::Notice(if engine == Engine::Supertonic {
                    "모델 설치가 필요합니다"
                } else { "api key 설정이 필요합니다" }));
            }
        }
        choices.push(Choice::Heading("시스템 음성"));
        choices.extend(self.voices.iter().enumerate().rev()
            .filter(|(_, v)| v.lang.is_empty() || v.supports(lang))
            .map(|(i, _)| Choice::Voice(Engine::System, i + 1)));
        choices.push(Choice::Voice(Engine::System, 0));
        choices
    }
}

impl Reader {
    pub(super) fn refresh_voice_choices(&mut self, cx: &mut Context<Self>) {
        if self.automated { return; }
        let link = self.session.shared.clone();
        let task = cx.background_spawn(async move {
            let keys = link.and_then(|link| link.voice_status().ok()).unwrap_or_default();
            [keys.present(0), keys.present(1), crate::narration::installed_model().is_some()]
        });
        self.voice.request = self.voice.request.wrapping_add(1);
        let ticket = self.voice.request;
        cx.spawn(async move |weak, cx| {
            let available = task.await;
            let _ = weak.update(cx, |s, cx| {
                if ticket != s.voice.request || available == s.voice.available { return; }
                s.voice.available = available;
                if s.panel == Panel::Speech && s.voice.sheet == Sheet::Voices {
                    s.voice.focus_selected = true;
                    cx.notify();
                }
            });
        }).detach();
    }
}

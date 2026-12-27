use super::*;
use crate::audio::cues::{Clip, Cues};
use leaf::Rect;

#[derive(Default)]
pub(super) struct Timeline {
    parts: HashMap<usize, Vec<(Rect, u64)>>,
    clips: HashMap<u64, Clip>,
}

impl Timeline {
    pub(super) fn new(doc: &leaf::epub::Document, files: &HashMap<String, Arc<[u8]>>) -> Self {
        let mut sound = Self::default();
        for (page, cues) in doc.screen_cues().enumerate() {
            for cue in cues.iter().filter(|cue| cue.active) {
                for track in cue.tracks.iter() {
                    if let std::collections::hash_map::Entry::Vacant(slot) = sound.clips.entry(track.id) {
                        let Some(bytes) = track.sources.iter().find_map(|name| files.get(name)) else { continue; };
                        slot.insert(Clip {
                            key: track.id.to_string(), bytes: bytes.clone(),
                            repeat: track.repeat, volume: track.volume,
                        });
                    }
                    sound.parts.entry(page).or_default().push((cue.rect, track.id));
                }
            }
        }
        sound
    }

    fn visible(&self, page: usize, top: f32, area: Rect, ids: &mut HashSet<u64>) {
        let Some(entries) = self.parts.get(&page) else { return; };
        for (r, id) in entries {
            if r.x < area.x + area.w && r.x + r.w > area.x && r.y + top < area.y + area.h && r.y + top + r.h >= area.y {
                ids.insert(*id);
            }
        }
    }
}

impl Camera {
    fn visible_rect(self, at: Position) -> Rect {
        let [x, y] = self.origin(at);
        let left = (-x).max(0.);
        let top = (-y).max(0.);
        Rect {
            x: left / self.scale, y: at.top + top / self.scale,
            w: (self.size[0].min(self.space[0] - x) - left).max(0.) / self.scale,
            h: (self.size[1].min(self.space[1] - y) - top).max(0.) / self.scale,
        }
    }
}

#[derive(Default)]
pub(super) struct Playback {
    bank: Cues,
    visible: HashSet<u64>,
    failure: Option<String>,
}

impl Playback {
    pub(super) fn stop(&mut self) {
        self.bank.stop();
        self.visible.clear();
        self.failure = None;
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn count(&self) -> usize { self.visible.len() }

    pub(super) fn error(&self) -> Option<String> {
        if self.visible.is_empty() { return None; }
        self.failure.clone().or_else(|| self.bank.status().1)
    }
}

impl Desk {
    pub(crate) fn play_device_audio(&mut self, w: &Window, cx: &mut Context<Self>) {
        let silent = self.automated;
        let active = self.in_studio() && !self.work_busy() && (silent || w.is_window_active());
        let t = self.studio_mut();
        let d = &mut t.device;
        let ready = active && d.open && !t.leaving && d.error.is_none() && d.bounds.get().size.height > px(1.)
            && t.session.as_ref().zip(d.current.as_ref()).is_some_and(|(s, request)|
                s.project().revision == request.revision && s.current().id == request.chapter);
        let Some(p) = d.pages.as_ref().filter(|p| ready && !p.sound.clips.is_empty()) else {
            if !d.sound.visible.is_empty() { d.sound.stop(); }
            return;
        };
        let area = d.camera().visible_rect(d.position);
        let mut ids = HashSet::new();
        for page in d.visible(p).filter(|i| p.pictures.contains_key(i)) {
            p.sound.visible(page, p.offsets[page], area, &mut ids);
        }
        if ids == d.sound.visible { return; }
        let clips = ids.iter().filter_map(|key| p.sound.clips.get(key).cloned()).collect();
        d.sound.visible = ids;
        d.sound.failure = d.sound.bank.present(clips, silent).err().map(|e| e.to_string());
        if !d.sound.visible.is_empty() {
            cx.spawn(async move |desk, cx| {
                cx.background_executor().timer(Duration::from_millis(160)).await;
                let _ = desk.update(cx, |s, cx| {
                    if s.studio().device.sound.error().is_some() { cx.notify(); }
                });
            }).detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn inner_scroll_and_outer_pan_both_clip_sound_ranges() {
        let camera = Camera::new([300., 200.], [480, 320], 1200., Some(150.));
        let at = Position { pan: [150., 60.], top: 400. };
        let area = camera.visible_rect(at);
        assert_eq!([area.x, area.y, area.w], [100., 440., 200.]);
        assert!((area.h - 133.333).abs() < 0.01);
        let rect = |x, y| Rect { x, y, w: 22., h: 12. };
        let mut track = Timeline::default();
        track.parts.insert(1, vec![
            (rect(40., 132.), 0), (rect(223., 119.), 1), (rect(220., 181.), 1),
            (rect(225., 225.), 1), (rect(105., 280.), 2), (rect(313., 205.), 3),
        ]);
        let mut ids = HashSet::new();
        track.visible(1, 320., area, &mut ids);
        assert_eq!(ids, HashSet::from([1]));
        ids.clear();
        track.visible(1, 320., camera.visible_rect(Position { top: 800., ..at }), &mut ids);
        assert!(ids.is_empty());
    }
}

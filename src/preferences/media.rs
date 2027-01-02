//! The two pickers share upload and deletion semantics. A preview always
//! uses the explicit choice, even when the next real job will use shuffle.
use super::*;
use crate::custom_media::{Collection, Managed, Upload};
use std::path::Path;

mod fields;
use fields::SOUND_SITES;
pub(super) use fields::SITES;

pub(super) fn sources(kind: Kind) -> std::ops::Range<usize> {
    match kind {
        Kind::Image => SOUND_SITES..SITES.len(),
        Kind::Sound => 0..SOUND_SITES,
    }
}

impl Values {
    fn collection(&self, kind: Kind) -> &Collection {
        match kind {
            Kind::Image => &self.loading_images,
            Kind::Sound => &self.completion_sounds,
        }
    }

    pub(super) fn collection_mut(&mut self, kind: Kind) -> &mut Collection {
        match kind {
            Kind::Image => &mut self.loading_images,
            Kind::Sound => &mut self.completion_sounds,
        }
    }
}

impl List {
    pub(super) fn uploads(self) -> Option<(Kind, usize)> {
        match self {
            Self::Loading => Some((Kind::Image, 1)),
            Self::Sound => Some((Kind::Sound, sound::SOUNDS.len())),
            _ => None,
        }
    }

    pub(super) fn display(self, index: usize, name: &str) -> String {
        if self.uploads().is_some_and(|(_, first)| index >= first) { return name.to_owned(); }
        view::choice_name(self, name)
    }
}

pub(super) struct Audition {
    pub(super) index: usize,
    _sound: Option<sound::Preview>,
    _finished: Option<Task<()>>,
}

#[derive(Default)]
pub(super) struct Draft {
    pub(super) audition: Option<Audition>,
    pub(super) busy: Option<Kind>,
    pending: Vec<Upload>,
    lifetime: std::sync::Arc<()>,
    pub(super) message: Option<(Kind, &'static str)>,
}

impl Draft {
    pub(super) fn applied(&mut self, root: &Path, before: &Values, submitted: &Values, saved: &Values) -> bool {
        let mut cleaned = true;
        for kind in [Kind::Sound, Kind::Image] {
            let old = before.collection(kind);
            let next = submitted.collection(kind);
            if old == next { continue; }
            let current = saved.collection(kind);
            for item in &old.items {
                if !next.items.iter().chain(&current.items).any(|v| v.id == item.id)
                    && item.file(kind, root).remove().is_err() { cleaned = false; }
            }
            for upload in &mut self.pending {
                if current.items.iter().any(|v| v.id == upload.item.id) { upload.commit(); }
            }
        }
        self.pending.clear();
        cleaned
    }
}

impl Panel {
    pub(super) fn media_root(&self) -> &Path {
        self.session_media.as_ref().map_or(self.data.as_path(), |dir| dir.path())
    }

    pub(crate) fn random_chime(&self) -> bool { self.saved.completion_sounds.random }

    pub(crate) fn chime(&self, preview: bool) -> Option<Managed> {
        let values = if preview { &self.draft } else { &self.saved };
        let list = &values.completion_sounds;
        let i = list.choose(preview, self.last_chime.get())?;
        if !preview { self.last_chime.set(Some(i)); }
        Some(list.items[i].file(Kind::Sound, self.media_root()))
    }

    fn can_upload(&self, kind: Kind) -> bool {
        self.opened && self.page == 0 && self.interactive() && self.confirm_reset.is_none()
            && (kind != Kind::Sound || self.draft.archive.play_sound)
    }

    pub(super) fn delete_media(&mut self, list: List, index: usize) {
        if !self.selected.is_some_and(|(open, _)| open == list) { return; }
        let Some((kind, first)) = list.uploads() else { return; };
        let Some(item) = index.checked_sub(first) else { return; };
        if !self.can_upload(kind) { return; }
        let files = self.draft.collection_mut(kind);
        if item >= files.items.len() { return; }
        let entry = files.items.remove(item);
        let last = first + files.items.len() - 1;
        if files.selected.as_ref() == Some(&entry.id) {
            files.selected = None;
            if kind == Kind::Sound { self.draft.archive.sound = sound::SOUNDS[0].0.to_owned(); }
        }
        if kind == Kind::Sound {
            self.media.audition = None;
            self.preview = None;
        }
        self.media.pending.retain(|p| p.item.id != entry.id);
        self.media.message = None;
        self.selected = Some((list, index.min(last)));
        self.typeahead = None;
        self.changed();
    }
}

impl Desk {
    pub(super) fn preview_chime(&mut self, index: usize, cx: &mut Context<Self>) {
        let p = &mut self.prefs;
        if !p.can_upload(Kind::Sound) || !matches!(p.selected, Some((List::Sound, _))) { return; }
        p.preview = None;
        if p.media.audition.take().is_some_and(|preview| preview.index == index) { return; }
        let mut row = Audition { index, _sound: None, _finished: None };
        let (name, file) = if let Some(&(name, _)) = sound::SOUNDS.get(index) {
            (name, None)
        } else {
            let Some(item) = p.draft.completion_sounds.items.get(index - sound::SOUNDS.len()) else { return; };
            (sound::SOUNDS[0].0, Some(item.file(Kind::Sound, p.media_root())))
        };
        if !self.automated {
            let (sound, done) = sound::preview(name, file);
            row._sound = Some(sound);
            row._finished = Some(cx.spawn(async move |weak, cx| {
                let _ = done.recv().await;
                let _ = weak.update(cx, |s, cx| {
                    s.prefs.media.audition = None;
                    cx.notify();
                });
            }));
        }
        p.media.audition = Some(row);
    }

    // The settings overlay occludes the workspace. Both normal OS drops and
    // its capture-phase release must use the visible field's actual bounds.
    pub(crate) fn drop_preference_media(&mut self, paths: &[PathBuf], position: Point<Pixels>, cx: &mut Context<Self>) {
        let p = &self.prefs;
        if p.selected.is_some() || !p.scroll.bounds().contains(&position) { return; }
        for kind in [Kind::Image, Kind::Sound] {
            if p.can_upload(kind) && let Some(slot) = p.form.slot(PrefAction::Upload(kind))
                && p.form.bounds(slot).is_some_and(|b| b.contains(&position)) {
                self.add_media(kind, paths.to_vec(), cx);
                break;
            }
        }
    }

    pub(super) fn pick_media(&mut self, kind: Kind, w: &mut Window, cx: &mut Context<Self>) {
        if self.automated || !self.prefs.can_upload(kind) { return; }
        let caption = match kind { Kind::Image => "이미지 선택", Kind::Sound => "알림음 선택" };
        let picker = crate::popup::open_files(interface::tr(caption), kind.extensions(), w, cx);
        self.prefs.media.busy = Some(kind);
        let revision = self.prefs.revision;
        cx.spawn_in(w, async move |weak, cx| {
            let result = picker.await;
            let _ = weak.update_in(cx, |s, w, cx| {
                if !s.prefs.opened || s.prefs.revision != revision { return; }
                s.prefs.media.busy = None;
                if s.menu == Menu::Preferences {
                    s.focus.focus(w, cx);
                    match result {
                        Ok(paths) => s.add_media(kind, paths, cx),
                        Err(_) => s.prefs.media.message = Some((kind, "파일을 선택하지 못했습니다.")),
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn add_media(&mut self, kind: Kind, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let p = &mut self.prefs;
        if paths.is_empty() || !p.can_upload(kind) { return; }
        p.selected = None;
        p.preview = None;
        p.media.busy = Some(kind);
        p.media.message = None;
        let revision = p.revision;
        let standalone = self.lib.shared.is_none();
        let temporary = standalone && self.workspace.temporary();
        let data = p.data.clone();
        let session = p.session_media.clone();
        let owner = std::sync::Arc::downgrade(&p.media.lifetime);
        // A multi-file selection is one edit. If any validation fails the
        // already staged members are dropped together, leaving the list intact.
        let task = cx.background_spawn(async move {
            let failed = "파일을 등록하지 못했습니다. 파일과 데이터 폴더 권한을 확인하세요.";
            // A demo session has no workspace file to own durable copies.
            let session = if temporary && session.is_none() {
                Some(std::sync::Arc::new(tempfile::tempdir().map_err(|_| failed)?))
            } else { session };
            let root = session.as_ref().map_or(data.as_path(), |dir| dir.path());
            if standalone && !root.try_exists().unwrap_or(true) {
                profile::ensure_private(root).map_err(|_| failed)?;
            }
            let files = paths.iter().map(|path| Upload::prepare(kind, root, path, || owner.strong_count() > 0))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((files, session))
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                let p = &mut s.prefs;
                if !p.opened || p.revision != revision { return; }
                p.media.busy = None;
                match result {
                    Ok((files, session)) => {
                        p.session_media = session;
                        for file in files {
                            p.draft.collection_mut(kind).push(file.item.clone());
                            p.media.pending.push(file);
                        }
                        p.changed();
                        if kind == Kind::Sound && p.page == 0 { s.listen(); }
                    }
                    Err(message) => p.media.message = Some((kind, message)),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Panel};
    use crate::custom_media::Item;

    #[test]
    fn preview_uses_the_draft_without_consuming_or_changing_the_next_chime() {
        let mut panel = Panel::default();
        let first = Item { id: format!("{:032x}.wav", 1), name: "A.wav".to_owned() };
        let second = Item { id: format!("{:032x}.wav", 2), name: "B.wav".to_owned() };
        panel.saved.completion_sounds.push(first.clone());
        panel.saved.completion_sounds.push(second.clone());
        panel.saved.completion_sounds.random = true;
        panel.draft = panel.saved.clone();
        panel.draft.completion_sounds.selected = Some(first.id.clone());
        let manual = first.file(Kind::Sound, &panel.data);
        let other = second.file(Kind::Sound, &panel.data);
        panel.last_chime.set(Some(1));
        assert_eq!(panel.chime(true).unwrap(), manual);
        assert_eq!(panel.chime(false).unwrap(), manual);
        assert_eq!(panel.chime(false).unwrap(), other);
        panel.saved.completion_sounds.random = false;
        panel.saved.loading_images.random = true;
        assert_eq!(panel.chime(false).unwrap(), other);
        assert_eq!(panel.chime(false).unwrap(), other);
        panel.saved.completion_sounds.items.clear();
        panel.saved.completion_sounds.random = true;
        assert!(panel.chime(false).is_none());
    }
}

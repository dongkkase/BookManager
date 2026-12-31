//! Folder notices use the displayed directory's own files, independent of the library scan.
use super::*;
use gpui::{AsyncWindowContext, WeakEntity};
use std::{path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant}};

const DELAY: Duration = Duration::from_secs(1);
const REPEAT: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct Alert {
    pending: Option<Arc<AtomicBool>>,
    last: Option<(PathBuf, Instant)>,
}

impl Alert {
    pub(super) fn cancel(&mut self) {
        if let Some(flag) = self.pending.take() { flag.store(true, Ordering::Relaxed); }
    }

    fn recent(&self, path: &Path, now: Instant) -> bool {
        self.last.as_ref().is_some_and(|(prev, at)| prev == path && now.duration_since(*at) < REPEAT)
    }
}

impl Drop for Alert {
    fn drop(&mut self) { self.cancel(); }
}

// Copy only a bounded number of file names per UI turn. Never enumerate the
// filesystem, touch descendants or use the search-filtered list here.
pub(super) async fn inspect(
    view: &WeakEntity<Desk>, cx: &mut AsyncWindowContext, id: usize, flag: Arc<AtomicBool>,
) -> Option<BTreeMap<usize, Gap>> {
    let mut files = Vec::new();
    let mut start = 0;
    let name = loop {
        if flag.load(Ordering::Relaxed) { return None; }
        let end = view.update_in(cx, |s, _, _| {
            if s.browser.route != Route::Folder(id) || !s.work.folder() { return None; }
            let dir = s.lib.folders.get(id)?;
            let batch = s.lib.visible_files(id).get(start..)?;
            let take = batch.len().min(1024);
            files.extend(batch[..take].iter().filter_map(|&book| input(&s.lib, book, 0)));
            start += take;
            Some((take == batch.len()).then(|| dir.name.clone()))
        }).ok()??;
        if let Some(name) = end { break name; }
        cx.background_executor().timer(Duration::from_millis(1)).await;
    };
    if files.len() < 2 { return Some(BTreeMap::new()); }
    Some(cx.background_spawn(async move {
        find_interruptible(files, vec![name], || flag.load(Ordering::Relaxed))
    }).await)
}

impl Desk {
    pub(crate) fn cancel_folder_alert(&mut self) {
        self.volumes.folder.cancel();
    }

    pub(crate) fn schedule_folder_alert(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let standalone = self.lib.local && self.lib.roots.is_empty() && self.lib.offline.is_empty();
        if standalone && self.browser.route != Route::Missing {
            self.stop_volumes();
            self.lib.gaps = None;
            self.volumes.results.clear();
        } else {
            self.cancel_folder_alert();
        }
        let Route::Folder(id) = self.browser.route else { return; };
        let dir = &self.lib.folders[id];
        if !self.lib.local || !self.work.folder() || self.directories.busy(id) { return; }
        let notify = self.lib.visible_files(id).len() >= 2 && !self.volumes.folder.recent(&dir.path, Instant::now());
        if !notify && !standalone { return; }
        let flag = Arc::new(AtomicBool::new(false));
        self.volumes.folder.pending = Some(flag.clone());
        cx.spawn_in(w, async move |view, cx| {
            let started = Instant::now();
            let delay = if notify { DELAY } else { scope::BACKGROUND_DELAY };
            cx.background_executor().timer(delay).await;
            let Some(gaps) = inspect(&view, cx, id, flag.clone()).await else { return; };
            if flag.load(Ordering::Relaxed) { return; }
            if notify && !gaps.is_empty() {
                let _ = view.update_in(cx, |s, _, cx| {
                    if s.pending || !s.work.folder() || s.browser.route != Route::Folder(id)
                        || !matches!(s.menu, crate::Menu::None | crate::Menu::MissingVolumes) || s.work_busy() { return; }
                    s.volumes.folder.last = Some((s.lib.folders[id].path.clone(), Instant::now()));
                    s.notice(crate::notice::Tone::Warning,
                        crate::interface::translated!("현재 폴더에 누락된 권/화가 있는 시리즈가 {}건 있습니다.", gaps.len()), cx);
                });
            }
            // With no registered libraries, the sidebar represents this directory.
            // Reuse its scan instead of parsing the same filenames a second time.
            if !standalone { return; }
            if let Some(left) = scope::BACKGROUND_DELAY.checked_sub(started.elapsed()) {
                cx.background_executor().timer(left).await;
            }
            if flag.load(Ordering::Relaxed) { return; }
            let _ = view.update_in(cx, |s, w, cx| {
                if !s.pending && s.work.folder() && s.browser.route == Route::Folder(id) {
                    s.finish_volumes(gaps, false, 0, w, cx);
                }
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_belongs_to_the_last_shown_directory_and_expires_at_five_seconds() {
        let now = Instant::now();
        let path = Path::new("library/a");
        let mut alert = Alert::default();
        assert!(!alert.recent(path, now));
        alert.last = Some((path.to_owned(), now));
        assert!(alert.recent(path, now + Duration::from_millis(4999)));
        assert!(!alert.recent(Path::new("library/b"), now));
        assert!(!alert.recent(path, now + REPEAT));
    }
}

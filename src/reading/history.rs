use super::*;
use reader::storage::recent;
use shared::Update;

pub(crate) enum History {
    Shared(shared::History),
    Local(recent::History),
}

impl History {
    fn count(&self) -> usize {
        match self {
            Self::Shared(h) => h.count(),
            Self::Local(h) => h.count(),
        }
    }
}

pub(crate) const CONFIRM: &str = "최근 읽은 기록을 모두 삭제할까요? 책의 마지막 읽기 위치는 유지됩니다.";

impl Desk {
    pub(crate) fn editable_history(&self) -> bool {
        self.lib.local && (self.lib.shared.is_some() || self.lib.snapshot.is_none())
    }

    pub fn confirm_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || !self.editable_history() { return; }
        if reader::active() || self.audio.is_some() || self.opening_book {
            self.message("열린 책과 오디오북을 닫은 뒤 다시 시도하세요.", cx);
            return;
        }
        let link = self.lib.shared.clone();
        let generation = self.generation;
        self.saving_catalog = true;
        let task = cx.background_spawn(async move {
            match link {
                Some(link) => link.history().map(History::Shared),
                None => recent::history().map(History::Local),
            }
        });
        cx.spawn_in(w, async move |desk, cx| {
            let result = task.await;
            let _ = desk.update_in(cx, |s, w, cx| {
                s.saving_catalog = false;
                match result {
                    Err(e) => s.message(e.to_string(), cx),
                    Ok(records) if records.count() == 0 => s.message("비울 독서 기록이 없습니다.", cx),
                    Ok(records) if s.browser.route == Route::Recent && s.generation == generation => {
                        if !s.automated && let Some(reply) = popup::yes_no(w, interface::tr("최근 기록 전체 삭제"), interface::tr(CONFIRM), cx) {
                            cx.spawn_in(w, async move |desk, cx| {
                                if !reply.await { return; }
                                let _ = desk.update_in(cx, |s, w, cx| {
                                    if generation == s.generation {
                                        s.history_reset = Some(records);
                                        s.clear_history(w, cx);
                                    }
                                });
                            }).detach();
                        } else {
                            s.history_reset = Some(records);
                            s.pop(Menu::ClearHistory, w, cx);
                        }
                    }
                    _ => {}
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn clear_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || self.browser.route != Route::Recent { return; }
        let Some(expected) = self.history_reset.take() else { return };
        if reader::active() || self.audio.is_some() || self.opening_book {
            self.message("열린 책과 오디오북을 닫은 뒤 다시 시도하세요.", cx);
            return;
        }
        let link = self.lib.shared.clone();
        let generation = self.generation;
        self.saving_catalog = true;
        let task = cx.background_spawn(async move {
            match (link, expected) {
                (Some(db), History::Shared(h)) => db.clear_history(h, recent::keep),
                (None, History::Local(h)) => h.clear(),
                _ => anyhow::bail!("독서 이력이 바뀌었습니다. 내역을 다시 확인해 주세요."),
            }
        });
        cx.spawn_in(w, async move |desk, cx| {
            let result = task.await;
            let _ = desk.update_in(cx, |s, w, cx| {
                s.saving_catalog = false;
                match result {
                    Err(e) => s.message(e.to_string(), cx),
                    Ok(_) if generation == s.generation && s.lib.shared.is_none() && s.lib.snapshot.is_none() => {
                        recent::Changes::clear(&mut s.lib);
                        s.present_progress(true, String::new(), w, cx);
                    }
                    Ok(_) => s.progress_changed(true, String::new(), w, cx),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn progress_changed(&mut self, clear: bool, notice: String, w: &mut Window, cx: &mut Context<Self>) {
        let reload = if self.lib.shared.is_some() {
            snapshot::Snapshot::reload_progress(&mut self.lib)
        } else { reader::storage::apply(&mut self.lib) };
        if reload.is_err() {
            self.message("저장을 마쳤습니다. F5로 최신 상태를 확인하세요.", cx);
            return;
        }
        self.present_progress(clear, notice, w, cx);
    }

    fn present_progress(&mut self, clear: bool, notice: String, w: &mut Window, cx: &mut Context<Self>) {
        self.hero = 0;
        if clear { self.refresh(w, cx); } else { self.rebuild_directory(); }
        if !notice.is_empty() { self.message(notice, cx); }
    }

    pub(crate) fn forget_recent(&mut self, entry: Entry, w: &mut Window, cx: &mut Context<Self>) {
        if !self.editable_history() || self.browser.route != Route::Recent { return; }
        self.set_reading_progress(vec![entry], Update::Forget, w, cx);
    }

    pub(crate) fn set_reading_progress(&mut self, mut stack: Vec<Entry>, action: Update, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || !self.lib.local { return; }
        if action == Update::Forget && (stack.len() != 1 || !matches!(stack[0], Entry::Book(_))) { return; }
        // A folder opened from the filesystem may only have a handful of
        // cover candidates. Its expanded tree is not its reading list.
        let mut folders = Vec::new();
        stack.retain(|entry| {
            if let Entry::Folder(id) = *entry && self.lib.folders[id].transient {
                folders.push(self.lib.folders[id].path.clone());
                return false;
            }
            true
        });
        if folders.is_empty() {
            self.update_progress_entries(stack, action, 0, w, cx);
            return;
        }
        self.saving_catalog = true;
        self.progress_targets = folders.len();
        let generation = self.generation;
        let task = cx.background_spawn(async move {
            let mut skipped = Vec::new();
            let paths = work::walk_book_files(folders, &work::Progress::default(), supported, &mut skipped)?;
            anyhow::ensure!(paths.len() <= 10_000, "한 번에 1만 권까지 읽기 상태를 변경할 수 있습니다.");
            Ok::<_, anyhow::Error>((paths, skipped.len()))
        });
        cx.spawn_in(w, async move |desk, cx| {
            let result = task.await;
            let _ = desk.update_in(cx, |s, w, cx| {
                s.progress_targets = 0;
                s.saving_catalog = false;
                cx.notify();
                if s.generation != generation { return; }
                let (paths, skipped) = match result {
                    Ok(value) => value,
                    Err(error) => { s.message(error.to_string(), cx); return; }
                };
                for path in paths {
                    let Some(parent) = path.parent().and_then(|p| s.lib.reference_folder(p)) else { continue; };
                    let indexed = if s.lib.folders[parent].transient { None } else { s.lib.lookup(&path) };
                    if let Some(id) = indexed.or_else(|| s.lib.unregistered_book(&path, Some(parent))) {
                        stack.push(Entry::Book(id));
                    }
                }
                s.update_progress_entries(stack, action, skipped, w, cx);
            });
        }).detach();
        cx.notify();
    }

    fn update_progress_entries(&mut self, mut stack: Vec<Entry>, action: Update, skipped: usize, w: &mut Window, cx: &mut Context<Self>) {
        let mut seen = HashSet::new();
        let mut targets = Vec::new();
        let active = reader::open_path(cx);
        let playing = self.audio.as_ref().map(|a| a.path());
        let mut busy = 0;
        while let Some(entry) = stack.pop() {
            if !seen.insert(entry) { continue; }
            match entry {
                Entry::Folder(id) => {
                    stack.extend(self.lib.visible_files(id).iter().copied().map(Entry::Book));
                    stack.extend(self.lib.visible_children(id).iter().copied().map(Entry::Folder));
                }
                Entry::Book(id) => {
                    let Some(path) = self.lib.path(id) else { continue; };
                    if action != Update::Forget && !supported(&path) { continue; }
                    if Some(&path) == active.as_ref() || Some(path.as_path()) == playing {
                        busy += 1;
                        continue;
                    }
                    let duration = if self.lib.shared.is_none() && audio::supports(&path) {
                        self.lib.field(id, metadata::Field::Duration).parse::<f64>().ok()
                            .filter(|v| v.is_finite() && *v > 0.).unwrap_or(0.)
                    } else { 0. };
                    targets.push(recent::Target { id, path, pages: self.lib.books[id].pages, duration });
                }
                _ => {}
            }
            if targets.len() > 10_000 {
                self.message("한 번에 1만 권까지 읽기 상태를 변경할 수 있습니다.", cx);
                return;
            }
        }
        if targets.is_empty() {
            self.message(summary(action, 0, busy + skipped, busy, None), cx);
            return;
        }
        let generation = self.generation;
        self.progress_targets = targets.len();
        self.saving_catalog = true;
        let link = self.lib.shared.clone();
        let task = cx.background_spawn(async move {
            let total = targets.len() + busy + skipped;
            let mut ready = targets.into_iter().filter(|t| action == Update::Forget
                || leaf::book_file::locate(&t.path).is_ok_and(|(path, meta)| meta.is_file() && !path.is_symlink()))
                .collect::<Vec<_>>();
            let mut completed = 0;
            let mut changes = None;
            let result = if let Some(db) = link {
                if action == Update::Forget {
                    db.remove_recent(&ready[0].path, recent::keep).map(|_| completed = 1)
                } else {
                    ready.chunks_mut(500).try_for_each(|chunk| {
                        let paths = chunk.iter_mut().map(|t| std::mem::take(&mut t.path)).collect::<Vec<_>>();
                        db.update_reading(&paths, action)?;
                        completed += paths.len();
                        Ok(())
                    })
                }
            } else {
                recent::change(&ready, action).map(|edits| {
                    completed = ready.len();
                    changes = Some(edits);
                })
            };
            (completed, changes, summary(action, completed, total - completed, busy, result.err()))
        });
        cx.spawn_in(w, async move |desk, cx| {
            let (completed, changes, notice) = task.await;
            let _ = desk.update_in(cx, |s, w, cx| {
                s.progress_targets = 0;
                s.saving_catalog = false;
                if completed == 0 {
                    s.message(notice, cx);
                } else if let Some(edits) = changes && s.generation == generation && s.lib.shared.is_none() {
                    edits.apply(&mut s.lib);
                    s.present_progress(action == Update::Forget, notice, w, cx);
                } else {
                    s.progress_changed(action == Update::Forget, notice, w, cx);
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

fn summary(action: Update, done: usize, failed: usize, busy: usize, error: Option<anyhow::Error>) -> String {
    if done == 0 && let Some(e) = error {
        return interface::translated!("읽기 상태를 변경하지 못했습니다: {}", interface::tr(&e.to_string()));
    }
    if failed > 0 {
        let mut notice = interface::translated!("{}개 파일을 변경했습니다. {}개 항목은 처리하지 못했습니다.", done, failed);
        if busy > 0 {
            notice.push(' ');
            notice.push_str(interface::tr("현재 열려 있는 파일은 뷰어를 닫은 뒤 다시 시도해 주세요."));
        }
        return notice;
    }
    match action {
        _ if done == 0 => interface::tr("읽기 상태를 변경할 수 있는 파일이 없습니다.").to_owned(),
        Update::Read => interface::translated!("{}개 파일을 읽음으로 표시했습니다.", done),
        Update::Reset => interface::translated!("{}개 파일의 읽기 진행률을 초기화했습니다.", done),
        Update::Forget => String::new(),
    }
}

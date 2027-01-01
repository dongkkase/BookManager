//! Poll cheap file identities, not the full catalog. Never replace an edit in progress.
use super::*;
use crate::{Desk,Menu,Route,reader};
use gpui::{App,AppContext,Context as ViewContext,Window,Focusable};
use import::Identity;

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct Revision([Option<Identity>;3]);

impl Revision {
    // Only acknowledge our own history write when the entire older config
    // was already displayed. Other DB and settings changes still force reload.
    pub(super) fn accept_history(&mut self,before:Identity,after:Option<Identity>) {
        if self.0[2].as_ref()==Some(&before) && after.is_some() {self.0[2]=after;}
    }
}

impl Shared {
    pub(super) fn revision(&self) -> Result<Revision> {
        self.verify_paths()?;
        let home = &self.0.source;
        Ok(Revision([identity(&home.join("library.db"))?,identity(&home.join("library.db-wal"))?,
            identity(&home.join("config.json"))?]))
    }

    pub(super) fn changed(&self, previous: Option<&Revision>) -> Result<Option<Library>> {
        let current = self.revision()?;
        if previous == Some(&current) { return Ok(None); }
        let lib = self.load()?;
        // When both processes save concurrently, retry after the next activation
        // instead of painting an intermediate catalog over a more recent edit.
        if lib.source_version.as_ref() != Some(&self.revision()?) { return Ok(None); }
        Ok(Some(lib))
    }
}

impl Desk {
    fn can_refresh(&self, w: &Window, cx: &App) -> bool {
        self.lib.shared.is_some() && !self.history_writing() && !self.appearance_writing() && self.menu == Menu::None && !self.work_busy() && !self.lifting() && !self.pending && !self.saving_catalog
            && !self.opening_book && self.drag.is_none() && !self.find.index.busy() && !self.table.exporting
            && !self.notebook.search.focus_handle(cx).is_focused(w)
            && !self.search.focus_handle(cx).is_focused(w) && !self.jump.focus_handle(cx).is_focused(w)
            && !matches!(self.browser.route,Route::Checked(_)) && !self.lib.detecting_gaps
            && !self.tracking_reader && (w.is_window_active() || self.automated)
    }

    pub fn refresh_if_changed(&mut self, w: &mut Window, cx: &mut ViewContext<Self>) {
        if self.checking_changes || !self.can_refresh(w,cx) { return; }
        let Some(link) = self.lib.shared.clone() else { return };
        self.checking_changes = true;
        let before = self.lib.source_version.clone();
        let generation = self.generation;
        let revision = self.lib.catalog_revision;
        let history=self.history_saves.serial;
        let reader_version = reader::version();
        let roots = self.lib.registrations.clone();
        let mut scans = self.lib.scan_states.clone();
        let task = cx.background_spawn(async move {
            let mut updated = link.changed(before.as_ref())?;
            if let Some(lib) = &mut updated {
                reader::storage::apply(lib)?;
            } else {
                // A lost heartbeat or a changed directory need not touch the DB.
                // Check only the registered roots, off the UI thread.
                let now = chrono::Utc::now().timestamp_millis();
                for (status, root) in scans.iter_mut().zip(&roots) {
                    status.refresh(root, now);
                }
            }
            Ok::<_,anyhow::Error>((updated, scans, roots))
        });
        cx.spawn_in(w,async move |desk,cx| {
            let result = task.await;
            let _ = desk.update_in(cx,|s,w,cx| {
                s.checking_changes = false;
                if s.generation != generation || s.lib.catalog_revision != revision || s.history_saves.serial!=history
                    || reader::version() != reader_version || !s.can_refresh(w,cx) { return; }
                match result {
                    Ok((Some(mut lib), _, _)) => {
                        lib.sidebar_links = s.lib.sidebar_links.clone();
                        lib.library_display=s.lib.library_display;
                        lib.legacy_sections=s.lib.legacy_sections;
                        lib.initial_daily = s.lib.initial_daily.clone();
                        lib.profiles = std::mem::take(&mut s.lib.profiles);
                        lib.annotations_deferred = s.lib.annotations_deferred;
                        let position = s.home_scroll.offset();
                        let (year,month,day) = (s.year,s.month,s.day);
                        s.install_library(lib,false,false,w,cx);
                        if s.browser.route == Route::Dashboard {
                            s.home_scroll.set_offset(position);
                            s.calendar_date(year,month,day);
                        }
                    }
                    Ok((None, scans, roots)) => {
                        if roots == s.lib.registrations { s.lib.scan_states = scans; }
                        s.expire_periods(cx);
                    }
                    Err(_) => {
                        if !s.change_warning {
                            s.message("공유 서재를 갱신할 수 없어 이전 목록을 유지합니다. F5로 다시 확인하세요.",cx);
                            s.change_warning = true;
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn watch_library(window: &mut Window, cx: &mut ViewContext<Self>) {
        cx.observe_window_activation(window,|s,w,cx| {
            if w.is_window_active() {
                s.refresh_if_changed(w,cx);
                s.recheck_covers(w,cx);
                s.check_location(w, cx);
                s.poll_folder_cards(w, cx);
                s.validate_daily(w,cx);
            }
        }).detach();
        cx.spawn_in(window, async move |desk, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                if desk.update_in(cx, |s,w,cx| {
                    if w.is_window_active() && s.drag.is_none() && s.shelf_tab_stop() {
                        s.poll_folder_cards(w, cx);
                    }
                }).is_err() { break; }
            }
        }).detach();
        cx.spawn_in(window,async move |desk,cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                if desk.update_in(cx,|s,w,cx| {
                    s.recheck_covers(w,cx);
                    if w.is_window_active() {s.check_location(w, cx);}
                    s.validate_daily(w,cx);
                    if s.lib.shared.is_some() { s.refresh_if_changed(w,cx); }
                    else if w.is_window_active() && s.menu == Menu::None && s.lib.local && !s.pending {
                        s.expire_periods(cx);
                    }
                }).is_err() { break; }
            }
        }).detach();
    }
}

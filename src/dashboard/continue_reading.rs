use super::*;
use std::cmp::Reverse;
use std::path::Path;

#[derive(Default)]
pub(crate) struct Journey {
    book: Option<usize>,
    transition: Option<crate::style::Visibility>,
    backdrop: Option<((ImageId, u32), Picture)>,
}

impl Journey {
    pub(crate) fn clear(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        if let Some((_, image)) = self.backdrop.take() { cx.drop_image(image, Some(w)); }
        self.book = None;
        self.transition = None;
    }

    pub(super) fn update(&mut self, id: Option<usize>, cover: Option<Picture>, size: (f32, f32),
        w: &mut Window, cx: &mut Context<Desk>) -> (Option<Picture>, f32) {
        if self.book != id {
            self.clear(w, cx);
            self.book = id;
            self.transition = id.map(|_| crate::style::Visibility::new(false));
        }
        // The cropped background is rendered at 128px wide. Reuse it during
        // resizing until its sampled height changes.
        let height = cover::journey_height(size.0, size.1);
        if self.backdrop.as_ref().map(|(key, _)| *key) != cover.as_ref().map(|image| (image.id, height)) {
            if let Some((_, image)) = self.backdrop.take() { cx.drop_image(image, Some(w)); }
            self.backdrop = cover.and_then(|image| cover::journey_art(&image, size.0, size.1).map(|bg| ((image.id, height), bg)));
        }
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let opacity = self.transition.as_mut().map_or(1., |motion| motion.ease_out(true, 180., reduced, w));
        (self.backdrop.as_ref().map(|(_, image)| image.clone()), opacity)
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn moving(&self) -> bool { self.transition.as_ref().is_some_and(|t| t.running()) }
}

impl Library {
    /// The dashboard spans the whole catalog. The linked activity list has
    /// its own 14-day window, so an old but valid catalog can still have a shelf.
    pub fn latest_books(&mut self) {
        let mut latest = snapshot::LatestBooks::default();
        for (id,book) in self.registered().iter().enumerate() {
            let stamp = self.activity.added_at.get(id).copied().filter(|&time| time>0)
                .unwrap_or_else(|| if book.created>0 { book.created } else { book.modified }.saturating_mul(1000));
            latest.consider(id, stamp as f64, || self.path(id));
        }
        self.activity.latest = latest.into_ids();
    }

    fn resume_candidates(&self) -> Vec<(usize,PathBuf)> {
        let mut seen = HashSet::new();
        let mut candidates = self.recent.iter().take(50).filter_map(|&id| {
            let path = self.path(id)?;
            seen.insert(snapshot::key(&path)).then_some((id,path))
        }).collect::<Vec<_>>();
        candidates.sort_by_key(|(id,_)| (self.books[*id].percent == 100, Reverse(Route::Recent.date(self,*id))));
        candidates
    }
}

fn available(candidates: Vec<(usize,PathBuf)>, exists: impl Fn(&Path) -> bool) -> Vec<usize> {
    candidates.into_iter().filter(|(_,path)| exists(path)).map(|(id,_)| id).take(3).collect()
}

impl Desk {
    pub(super) fn resume_details(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.go(Route::Recent, w, cx);
        let find = |s: &Self| s.browser.entries.iter().position(|e| e.book(&s.lib) == Some(id));
        if find(self).is_none() && self.lib.recent.contains(&id) {
            // Retain the user's sort when a prior search or filter hides this book.
            let order = (self.browser.sort, self.browser.descending);
            self.browser.reset_filters();
            (self.browser.sort, self.browser.descending) = order;
            self.search.update(cx, |field, cx| field.reset(w, cx));
            self.browser.rebuild(&self.lib);
        }
        if let Some(index) = find(self) {
            self.detail = true;
            self.choose(index, false, false, w, cx);
            self.grid = self.measure_grid();
            self.reveal(index, ScrollStrategy::Center);
        }
    }

    pub(crate) fn cycle_journey(&mut self, backwards: bool) {
        let count = self.continuations().len();
        if count > 1 { self.hero = (self.hero + if backwards { count - 1 } else { 1 }) % count; }
    }

    pub(super) fn continuations(&self) -> &[usize] {
        if !self.lib.local { return &self.lib.reading[..self.lib.reading.len().min(3)]; }
        self.lib.activity.resume.as_deref().unwrap_or_default()
    }

    pub(super) fn check_recent(&mut self, cx: &mut Context<Self>) {
        if !self.lib.local || self.lib.activity.checking || self.lib.activity.resume.is_some() { return; }
        self.checking_recent += 1;
        let request = self.checking_recent;
        let generation = self.generation;
        self.hero = 0;
        let candidates = self.lib.resume_candidates();
        if candidates.is_empty() { self.lib.activity.resume = Some(Vec::new()); return; }
        self.lib.activity.checking = true;
        // Never block the UI thread on a disconnected volume. Check in order
        // and stop as soon as the three usable paths are known.
        let task = cx.background_spawn(async move {
            available(candidates,|p| leaf::book_file::locate(p).is_ok_and(|(_,m)| m.is_file()))
        });
        cx.spawn(async move |view,cx| {
            let result = task.await;
            let _ = view.update(cx,|s,cx| {
                if s.checking_recent == request && s.generation == generation && s.lib.activity.checking {
                    s.lib.activity.checking = false;
                    s.lib.activity.resume = Some(result);
                    cx.notify();
                }
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Library,available};
    use crate::library::Book;
    use std::path::{Path,PathBuf};

    #[test]
    fn missing_and_duplicate_paths_do_not_displace_recent_unfinished_books() {
        let mut lib = Library::empty();
        let folder = lib.add_folder("Books".into(),PathBuf::from("Books"),String::new(),None);
        for (i,name) in ["a","b","c","d","b","e"].into_iter().enumerate() {
            lib.books.push(Book { folder,file:Some(PathBuf::from(name)),percent:if i<2 {100} else {10},
                modified:11-i as i64, ..Default::default() });
            lib.recent.push(i);
            lib.activity.dates[0].insert(i,[120,100,95,90,85,93][i]);
        }
        assert_eq!(available(lib.resume_candidates(),|_| true),[2,5,3]);
        assert_eq!(available(lib.resume_candidates(),|p| p.file_name()!=Path::new("c").file_name()),[5,3,0]);
        assert_eq!(lib.resume_candidates().len(),5);
        lib.activity.added_at = vec![45,78,79,0,0,0];
        lib.latest_books();
        assert_eq!(lib.activity.latest,[3,4,5,2,1,0]);
    }
}

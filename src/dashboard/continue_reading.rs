use super::*;
use std::cmp::Reverse;
use std::path::Path;

impl Library {
    /// The dashboard spans the whole catalog. The linked activity list has
    /// its own 14-day window, so an old but valid catalog can still have a shelf.
    pub fn latest_books(&mut self) {
        let mut latest: Vec<(i64,PathBuf,usize)> = Vec::with_capacity(13);
        for (id,book) in self.registered().iter().enumerate() {
            let stamp = self.activity.added_at.get(id).copied().filter(|&time| time>0)
                .unwrap_or_else(|| if book.created>0 { book.created } else { book.modified }.saturating_mul(1000));
            if latest.len()==12 && latest[11].0>stamp { continue; }
            let Some(path) = self.path(id) else { continue };
            let at = latest.partition_point(|(time,name,_)| *time>stamp || (*time==stamp && name<&path));
            if at<12 {
                latest.insert(at,(stamp,path,id));
                latest.truncate(12);
            }
        }
        self.activity.latest = latest.into_iter().map(|(_,_,id)| id).collect();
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

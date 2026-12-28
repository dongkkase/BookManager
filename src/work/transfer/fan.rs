//! The library drag fan takes one snapshot at drag start. A directory
//! counts as a single target until the receiving queue actually expands it.
use super::*;

mod paint;
pub(super) use paint::Renderer;

#[derive(Clone, Copy)]
enum Target {
    Archive,
    Document,
    Unsupported,
}

impl Target {
    fn allows(self, tab: Tab) -> bool {
        match self {
            Self::Archive => true,
            Self::Document => tab == Tab::Metadata,
            Self::Unsupported => false,
        }
    }
}

pub(super) struct Selection {
    paths: Vec<PathBuf>,
    kinds: Vec<Target>,
    pub counts: [usize; 3],
    pub total: usize,
}

impl Selection {
    pub fn new(paths: Vec<PathBuf>, directory: impl Fn(&Path) -> bool) -> Self {
        // Keep the original spelling for the filename tool. The three cards
        // share the work queues' case and Unicode duplicate rules.
        let paths = intake::unique(paths, true);
        let mut seen = HashSet::with_capacity(paths.len());
        let mut counts = [0; 3];
        let kinds = paths.iter().map(|path| {
            if !seen.insert(intake::key(path)) { return Target::Unsupported; }
            let ext = intake::ext(path);
            let kind = if directory(path) || matches!(ext.as_str(), "zip" | "cbz" | "cbr" | "rar" | "7z") {
                Target::Archive
            } else if matches!(ext.as_str(), "epub" | "pdf" | "txt") || crate::audio::EXTENSIONS.contains(&ext.as_str()) {
                Target::Document
            } else {
                Target::Unsupported
            };
            for (i, tab) in TARGETS.into_iter().enumerate() {
                counts[i] += usize::from(kind.allows(tab));
            }
            kind
        }).collect();
        Self { paths, kinds, counts, total: seen.len() }
    }

    pub fn take(self, card: Option<Tab>) -> Vec<PathBuf> {
        let Some(tab) = card else { return self.paths; };
        self.paths.into_iter().zip(self.kinds)
            .filter_map(|(path, target)| target.allows(tab).then_some(path)).collect()
    }

    pub fn status(&self, i: usize, active: bool) -> String {
        let n = self.counts[i];
        if n == 0 { return interface::tr("지원하는 항목 없음").to_owned(); }
        let count = number(n);
        if active { return interface::translated!("{}개 여기에 놓기", count); }
        if n == self.total { return interface::translated!("{}개 항목", count); }
        let total = number(self.total);
        if interface::current() == 1 {
            interface::translated!("{}개 중 {}개", count, total)
        } else {
            interface::translated!("{}개 중 {}개", total, count)
        }
    }
}

pub(super) fn card_rect(width: f32, height: f32, i: usize) -> (f32, f32, f32, f32) {
    let w = (width * 0.29).min((width * 0.145).clamp(184., 220.));
    let h = (height * 0.19).clamp(155., 198.);
    let bottom = (height * 0.056).clamp(30., 70.);
    let lift = if i == 1 { (height * 0.032).clamp(17., 32.) } else { 0. };
    ((width - w) * 0.5 + (w + 5.) * (i as f32 - 1.), height - bottom - h - lift, w, h)
}

fn angle(i: usize) -> f32 { (i as f32 - 1.) * 11. }

pub(super) fn hit(width: f32, height: f32, x: f32, y: f32, active: Option<usize>) -> Option<usize> {
    // The rotating outer element receives the drop. Its child animates
    // independently so the hovered area cannot oscillate under the pointer.
    let contains = |i| {
        let (left, top, w, h) = card_rect(width, height, i);
        let (dx, dy) = (x - left - w * 0.5, y - top - h * 0.5);
        let (sin, cos) = angle(i).to_radians().sin_cos();
        (dx * cos + dy * sin).abs() <= w * 0.5 && (dy * cos - dx * sin).abs() <= h * 0.5
    };
    active.into_iter().chain([1, 2, 0]).find(|&i| contains(i))
}

#[cfg(test)]
mod tests {
    use super::{Path, PathBuf, Selection, Tab, card_rect, hit};

    fn snapshot() -> Selection {
        Selection::new(["/books/sub", "/books/1.CBZ", "/books/2.epub", "/books/3.m4b", "/books/4.unknown", "/books/1.CBZ"]
            .map(PathBuf::from).into(), |p| p == Path::new("/books/sub"))
    }

    #[test]
    fn fan_counts_and_delivers_the_same_paths_without_reading_the_disk() {
        assert_eq!(snapshot().total, 5);
        assert_eq!(snapshot().counts, [2, 2, 4]);
        let archives = snapshot().take(Some(Tab::Organizer));
        assert_eq!(archives, [PathBuf::from("/books/sub"), PathBuf::from("/books/1.CBZ")]);
        assert_eq!(snapshot().take(Some(Tab::Renamer)), archives);
        let metadata = snapshot().take(Some(Tab::Metadata));
        assert_eq!(metadata.len(), 4);
        assert_eq!(metadata[0..2], archives);
        assert_eq!(metadata[3], Path::new("/books/3.m4b"));
        assert_eq!(snapshot().take(None).len(), 5);
        let documents = Selection::new(vec!["file.PDF".into(), "a.txt".into(), "file.md".into()], |_| false);
        assert_eq!(documents.counts, [0, 0, 2]);
        assert!(documents.take(Some(Tab::Renamer)).is_empty());
    }

    #[test]
    fn fan_hit_testing_uses_the_rotated_targets_and_ignores_animated_lift() {
        for (width, height) in [(808., 590.), (1280., 720.), (1920., 1108.)] {
            for i in 0..3 {
                let (x, y, w, h) = card_rect(width, height, i);
                assert_eq!(hit(width, height, x + w / 2., y + h / 2., None), Some(i));
            }
            let (x, y, w, h) = card_rect(width, height, 0);
            assert_eq!(hit(width, height, x + 1., y + h - 1., None), None);
            assert_eq!(hit(width, height, x - 2., y + h * 0.25, None), Some(0));
            assert_eq!(hit(width, height, x + w * 0.5, y - 15., Some(0)), None);
        }
    }
}

//! Keep the actual reading coordinates for the dashboard. A 0% or 100%
//! display value can still belong to an in-progress book.
use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Position {
    Audio { elapsed: f64, duration: f64 },
    Pages { index: u32, count: u32, scroll: f64 },
    Normalized(f64),
}

impl Position {
    pub(crate) fn percent(self) -> u8 {
        let ratio = match self {
            Self::Audio { elapsed, duration } => if duration > 0. { elapsed / duration * 100. } else { 0. },
            Self::Pages { index, count, scroll } => {
                let page = if count > 0 { (f64::from(index) + 1.) / f64::from(count) * 100. } else { 0. };
                page.max(scroll)
            }
            Self::Normalized(percent) => percent,
        };
        ratio.round().clamp(0., 100.) as u8
    }

    fn label(self) -> Option<String> {
        match self {
            Self::Audio { elapsed, duration } =>
                Some(format!("{} / {}", crate::audio::clock(elapsed), crate::audio::clock(duration))),
            Self::Pages { index, count, .. } if count > 0 => Some(format!("{} / {count}p", index.saturating_add(1))),
            Self::Pages { index, .. } if index > 0 => Some(format!("{}p", index.saturating_add(1))),
            _ => None,
        }
    }
}

impl Library {
    // The current PDF can have a different page count after a replacement.
    // The displayed fill must not change the saved position or completion flag.
    pub(crate) fn cover_progress(&self, id: usize, pages: Option<u32>) -> u8 {
        let status = self.books[id].percent;
        if matches!(status, 0 | 100) { return status; }
        self.shelf_position(id, pages).map_or(status, Position::percent)
    }

    fn shelf_position(&self, id: usize, pages: Option<u32>) -> Option<Position> {
        Some(match *self.activity.positions.get(&id)? {
            Position::Pages { index, count, scroll } => Position::Pages { index, count: pages.unwrap_or(count), scroll },
            position => position,
        })
    }

    pub(crate) fn progress_hint(&self, id: usize, pages: Option<u32>, percent: u8) -> String {
        let state = crate::interface::tr(if self.books[id].percent == 100 { "모두 읽음" } else { "읽는 중" });
        let label = self.shelf_position(id, pages).and_then(|position| match position {
            Position::Pages { index: 0, count: 0, .. } => Some("1p".to_owned()),
            _ => position.label(),
        });
        let progress = format!("{state} {percent}%");
        match label {
            Some(label) => format!("{progress} · {label}"),
            None => progress,
        }
    }

    pub(crate) fn progress_label(&self, id: usize) -> (String, u8) {
        let book = &self.books[id];
        if book.percent == 100 { return (crate::interface::tr("모두 읽음").to_owned(), 100); }
        let (label, percent) = if let Some(&position) = self.activity.positions.get(&id) {
            (position.label(), position.percent())
        } else if book.file.as_deref().is_some_and(crate::audio::supports) {
            (None, book.percent)
        } else if book.pages > 0 {
            (Some(format!("{} / {}p", book.page(), book.pages)), book.percent)
        } else {
            (None, book.percent)
        };
        (label.unwrap_or_else(|| crate::interface::tr("읽는 중").to_owned()), percent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_progress_tracks_current_pages_independently_of_completion() {
        let mut lib = Library::default();
        lib.books.push(Book { percent: 43, ..Book::default() });
        lib.activity.positions.insert(0, Position::Pages { index: 2, count: 7, scroll: 43. });
        assert_eq!(lib.cover_progress(0, Some(1)), 100);
        assert_eq!(lib.cover_progress(0, Some(5)), 60);
        assert_eq!(lib.progress_hint(0, Some(5), 60), "읽는 중 60% · 3 / 5p");
        assert_eq!(lib.cover_progress(0, Some(10)), 43);
        assert_eq!(lib.progress_label(0), ("3 / 7p".into(), 43));
        lib.activity.positions.insert(0, Position::Normalized(0.2));
        assert_eq!(lib.cover_progress(0, Some(1)), 0);
        assert_eq!(lib.progress_hint(0, Some(1), 0), "읽는 중 0%");
        lib.activity.positions.insert(0, Position::Audio { elapsed: 64., duration: 128. });
        assert_eq!(lib.progress_hint(0, None, 50), "읽는 중 50% · 1:04 / 2:08");
        lib.books[0].percent = 100;
        assert_eq!(lib.cover_progress(0, Some(1)), 100);
    }

    #[test]
    fn labels_keep_audio_time_and_normalized_progress_out_of_page_counts() {
        let mut lib = Library::default();
        lib.books.push(Book { file: Some("라디오.mp3".into()), percent: 23, ..Book::default() });
        assert_eq!(lib.progress_label(0), ("읽는 중".into(), 23));
        for (position, text, percent) in [
            (Position::Audio { elapsed: 105., duration: 4482. }, "1:45 / 1:14:42", 2),
            (Position::Audio { elapsed: 105., duration: 0. }, "1:45 / 0:00", 0),
            (Position::Audio { elapsed: 1., duration: 7200. }, "0:01 / 2:00:00", 0),
            (Position::Normalized(4.06), "읽는 중", 4),
            (Position::Pages { index: 8, count: 100, scroll: 5. }, "9 / 100p", 9),
            (Position::Pages { index: 8, count: 100, scroll: 51.6 }, "9 / 100p", 52),
            (Position::Pages { index: 2, count: 0, scroll: 0. }, "3p", 0),
        ] {
            lib.activity.positions.insert(0, position);
            assert_eq!(lib.progress_label(0), (text.into(), percent));
        }
        lib.books[0].percent = 100;
        assert_eq!(lib.progress_label(0), ("모두 읽음".into(), 100));
    }
}

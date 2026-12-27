use crate::library::{bytes, number};
use async_channel::{Receiver, Sender};
use std::{cell::OnceCell, thread::{self, JoinHandle}};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Progress {
    Starting,
    Opening,
    CheckingFiles,
    Migrating { done: usize, total: usize },
    Copying { done: u64, total: u64 },
    Checking,
    Books { done: usize, total: usize, live: bool },
    Folders(usize),
    Indexing,
    Activity,
    Annotations,
    Catalog,
    Ready,
}

// Only the dedicated startup thread reports. The same DB routines also run
// during normal refreshes and must not send updates to the startup window.
thread_local! {
    static UPDATES: OnceCell<Sender<Progress>> = const { OnceCell::new() };
}

pub(crate) fn load<T: Send + 'static>(task: impl FnOnce() -> T + Send + 'static)
    -> (JoinHandle<T>, Receiver<Progress>)
{
    let (sender, updates) = async_channel::bounded(1);
    let worker = thread::spawn(move || {
        UPDATES.with(|slot| slot.set(sender).unwrap());
        task()
    });
    (worker, updates)
}

impl Progress {
    pub(crate) fn report(self) {
        UPDATES.with(|slot| {
            if let Some(sender) = slot.get() {
                // A slow frame or a window that hasn't opened yet only needs the latest value.
                let _ = sender.force_send(self);
            }
        });
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Starting => "북매니저를 준비하고 있습니다",
            Self::Opening => "라이브러리를 준비하고 있습니다",
            Self::CheckingFiles => "이전할 서재 파일을 확인하고 있습니다",
            Self::Migrating { .. } => "기존 서재를 이전하고 있습니다",
            Self::Copying { .. } => "데이터베이스를 복사하고 있습니다",
            Self::Checking => "DB 사본의 무결성을 검사하고 있습니다",
            Self::Books { live: false, .. } => "사본의 도서 정보를 읽고 있습니다",
            Self::Books { live: true, .. } => "서재의 도서 정보를 읽고 있습니다",
            Self::Folders(_) => "도서 폴더를 확인하고 있습니다",
            Self::Indexing => "도서 목록을 정리하고 있습니다",
            Self::Activity => "독서 기록을 불러오고 있습니다",
            Self::Annotations => "기존 주석을 가져오고 있습니다",
            Self::Catalog => "서재 변경 사항을 적용하고 있습니다",
            Self::Ready => "준비가 완료되었습니다",
        }
    }

    // Each measured operation has its own unit. Never estimate the remaining
    // time for SQLite checks, indexing or processing reading history.
    pub(super) fn meter(self) -> (String, Option<f32>) {
        match self {
            Self::Books { done, total, .. } | Self::Migrating { done, total } if total > 0 => {
                (format!("{} / {}", number(done), number(total)), Some(done as f32 / total as f32))
            }
            Self::Copying { done, total } if total > 0 => {
                (format!("{} / {}", bytes(done), bytes(total)), Some(done as f32 / total as f32))
            }
            Self::Folders(done) => (crate::interface::translated!("폴더 {}개", number(done)), None),
            Self::Ready => ("100%".into(), Some(1.)),
            _ => (String::new(), None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_keeps_only_the_latest_measurement_and_closes_with_the_worker() {
        let (worker, updates) = load(|| {
            Progress::Opening.report();
            for done in 0..=750 {
                Progress::Books { done, total: 1000, live: true }.report();
            }
        });
        worker.join().unwrap();
        assert_eq!(updates.try_recv().unwrap().meter(), ("750 / 1,000".into(), Some(0.75)));
        assert!(updates.is_closed());
    }

    #[test]
    fn only_measured_tasks_and_ready_have_a_fill() {
        assert_eq!(Progress::Books { done: 0, total: 0, live: false }.meter().1, None);
        assert_eq!(Progress::Checking.meter().1, None);
        assert_eq!(Progress::Copying { done: 1024, total: 4096 }.meter(), ("1.0 KB / 4.0 KB".into(), Some(0.25)));
        assert_eq!(Progress::Activity.meter().1, None);
        assert_eq!(Progress::Ready.meter().1, Some(1.));
    }
}
